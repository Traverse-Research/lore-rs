// The matching in this file is copied from Lore's `lore-revision/src/filter.rs`
// at the revision of the `lore` submodule:
//
// SPDX-FileCopyrightText: 2026 Epic Games, Inc.
// SPDX-License-Identifier: MIT
//
// Only what decides one path's verdict is copied: parsing a rule, the subtree
// companion of a path re-inclusion, case folding, and folding the lines over a
// path's ancestors. Lore's ancestor memo and re-inclusion index are left out:
// they make a tree walk cheaper and change no verdict. Keep the copy in step
// with the submodule; `tests/staging_upstream.rs` fails when that file moves.

//! Lore's `.loreignore`, as Lore applies it to a working tree.

use std::{fmt, path::Path};

/// The file Lore reads its ignore rules from, at the root of a working tree.
pub const LOREIGNORE: &str = ".loreignore";

/// What Lore reads when there is no [`LOREIGNORE`].
pub const LEGACY_IGNORE: &str = ".urcignore";

/// What Lore excludes from every working tree after the authored rules, so no
/// rule can take it back in: its own directories, the copies a conflicted
/// merge leaves beside a file, and its temporary files. From `filter::load`.
const BUILT_IN_EXCLUSIONS: [&str; 6] = [
    ".urc",
    ".lore",
    "*~mine",
    "*~theirs",
    "*~base",
    "*.~loretemp",
];

/// A rule Lore refuses, which makes Lore load no filter at all.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IgnoreError {
    /// The rule as written, without its `!`.
    pub rule: String,
}

impl fmt::Display for IgnoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "`!{}`: filter inclusions cannot start with ** as that will force traversal of the entire revision tree",
            self.rule
        )
    }
}

impl std::error::Error for IgnoreError {}

/// The rules of a `.loreignore`, matched the way Lore matches them.
///
/// gitignore syntax, with Lore's departures: matching is case-insensitive, a
/// re-included path takes its whole subtree back in (`!/models/` re-includes
/// `models/a/b.gltf` after a blanket `*`), and an inclusion starting with `**`
/// that names more than one component is refused.
#[derive(Clone, Debug, Default)]
pub struct LoreIgnore {
    /// In authored order; a later line that matches overrides an earlier one.
    lines: Vec<Line>,
}

#[derive(Clone, Debug)]
struct Line {
    glob: String,
    negated: bool,
    /// Matches directories only.
    directory: bool,
    /// Matched against the last component rather than the whole path.
    filename: bool,
    /// Fewest components a path needs for this line to match it.
    min_depth: u32,
    /// No metacharacter: a comparison decides it.
    literal: bool,
}

/// The verdict for the directory a fold stands in, and the line that gave it.
#[derive(Clone, Copy)]
struct State {
    excluded: bool,
    decided_at: usize,
}

impl State {
    const ROOT: Self = Self {
        excluded: false,
        decided_at: 0,
    };
}

impl LoreIgnore {
    /// The filter Lore applies to the working tree at `root`: the rules of its
    /// [`LOREIGNORE`], or of its [`LEGACY_IGNORE`] when it has none, then
    /// Lore's built-in exclusions. A working tree with neither file only has
    /// the built-in ones.
    ///
    /// # Errors
    ///
    /// When a rule is one Lore refuses. Lore itself then drops the whole
    /// filter and takes every path in; staging has to stop instead, not stage
    /// unfiltered.
    pub fn load(root: &Path) -> Result<Self, IgnoreError> {
        let mut path = root.join(LOREIGNORE);
        if !path.exists() {
            let legacy = root.join(LEGACY_IGNORE);
            if legacy.exists() {
                path = legacy;
            }
        }
        let text = std::fs::read(&path).unwrap_or_default();
        Self::for_working_tree(&text)
    }

    /// [`Self::load`], from the content of the ignore file instead.
    pub fn for_working_tree(content: &[u8]) -> Result<Self, IgnoreError> {
        let mut filter = Self::parse(content)?;
        for glob in BUILT_IN_EXCLUSIONS {
            filter.add_exclusion(glob)?;
        }
        Ok(filter)
    }

    /// The authored rules of a `.loreignore` alone, without Lore's built-in
    /// exclusions: one rule a line, `#` comments, `!` (repeatable) to
    /// re-include, `\!` for a name that starts with `!`.
    ///
    /// Like Lore, reading stops at the first line that is not UTF-8.
    pub fn parse(content: &[u8]) -> Result<Self, IgnoreError> {
        let mut filter = Self::default();
        let mut has_include = false;
        let mut has_exclude = false;
        for line in content.split(|byte| *byte == b'\n') {
            let Ok(line) = std::str::from_utf8(line) else {
                break;
            };
            let mut glob = line.trim();
            if glob.is_empty() || glob.starts_with('#') {
                continue;
            }

            let mut negated = false;
            while let Some(rest) = glob.strip_prefix('!') {
                negated = !negated;
                glob = rest;
            }
            // Allow exclamation marks in path/file names through escape backslash
            if glob.starts_with("\\!") {
                glob = &glob[1..];
            }

            if negated {
                filter.add_inclusion(glob)?;
                has_include = true;
            } else {
                filter.add_exclusion(glob)?;
                has_exclude = true;
            }
        }
        if has_include && !has_exclude {
            log::warn!(
                "Filter only has inclusions but no exclusions, this will not have any effect - did you forget to exclude all?"
            );
        }
        Ok(filter)
    }

    /// Appends an exclusion, as `glob` in a `.loreignore` would.
    ///
    /// # Errors
    ///
    /// Never; a `Result` as in Lore, whose exclusions cannot fail either.
    pub fn add_exclusion(&mut self, glob: &str) -> Result<(), IgnoreError> {
        let (glob, filename, directory) = compile(glob);
        self.lines.push(Line {
            min_depth: min_depth(&glob, filename),
            literal: is_literal(&glob),
            glob,
            negated: false,
            directory,
            filename,
        });
        Ok(())
    }

    /// Appends a re-inclusion, as `!glob` in a `.loreignore` would. A path rule
    /// also gets the companion `<glob>/**` that carries it over its subtree,
    /// unless it already ends in a wildcard.
    ///
    /// # Errors
    ///
    /// For an inclusion that starts with `**` and names more than one
    /// component, which Lore refuses. `**/name` is the name rule `name`.
    pub fn add_inclusion(&mut self, raw: &str) -> Result<(), IgnoreError> {
        let (glob, filename, directory) = compile(raw);
        if raw.starts_with("**") && !filename {
            return Err(IgnoreError {
                rule: raw.to_owned(),
            });
        }

        let subtree = if !filename && !glob.ends_with('*') {
            Some(format!("{glob}/**"))
        } else {
            None
        };

        self.lines.push(Line {
            min_depth: min_depth(&glob, filename),
            literal: is_literal(&glob),
            glob,
            negated: true,
            directory,
            filename,
        });
        if let Some(subtree) = subtree {
            self.lines.push(Line {
                min_depth: min_depth(&subtree, false),
                literal: false,
                glob: subtree,
                negated: true,
                directory: false,
                filename: false,
            });
        }
        Ok(())
    }

    /// Whether Lore leaves `path` out of the working tree, its ancestors
    /// accounted for: a path below an excluded directory is out unless a later
    /// rule re-includes it.
    ///
    /// `path` is relative to the root of the working tree. Like Lore, leading
    /// and trailing separators are dropped, `\` is read as `/`, and repeated
    /// separators count as one. The empty path and `.` name the root, which is
    /// never excluded.
    pub fn excludes(&self, path: &str, is_directory: bool) -> bool {
        let path = lowercase(&clean(path));
        if self.lines.is_empty() || path.is_empty() || path == "." {
            return false;
        }
        let mut state = State::ROOT;
        for (prefix, name, prefix_is_directory, depth) in path_prefixes(&path, is_directory) {
            state = self.step(state, prefix, name, prefix_is_directory, depth);
        }
        state.excluded
    }

    /// Advances one level: the verdict for `match_path`, given its parent's.
    ///
    /// Lines apply in order and a later match overrides an earlier one. Below
    /// an excluded directory, the lines before the one that excluded it are
    /// skipped, and so are name re-inclusions: a walk prunes there, so neither
    /// can reach in.
    fn step(
        &self,
        parent: State,
        match_path: &str,
        match_name: &str,
        is_directory: bool,
        depth: u32,
    ) -> State {
        let floor = if parent.excluded {
            parent.decided_at
        } else {
            0
        };
        let pruned = parent.excluded;
        let mut state = parent;
        for (offset, line) in self.lines[floor..].iter().enumerate() {
            if line.negated != state.excluded {
                continue;
            }
            if line.directory && !is_directory {
                continue;
            }
            if pruned && line.negated && line.filename {
                continue;
            }
            if line.min_depth > depth {
                continue;
            }
            let to_match = if line.filename {
                match_name
            } else {
                match_path
            };
            let hit = if line.literal {
                line.glob == to_match
            } else {
                glob_match::glob_match(line.glob.as_str(), to_match)
            };
            if hit {
                state = State {
                    excluded: !line.negated,
                    decided_at: floor + offset,
                };
            }
        }
        state
    }
}

/// Normalizes an authored rule into `(glob, filename, directory)`: folded to
/// lowercase, with `**/name` turned into the name rule `name`.
fn compile(glob: &str) -> (String, bool, bool) {
    let leading_separator = glob.starts_with('/');
    let ending_separator = glob.ends_with('/');
    let mut glob = glob.trim_matches('/').to_lowercase();

    if !leading_separator {
        if let Some(rest) = glob.strip_prefix("**/") {
            if !rest.contains('/') && !rest.is_empty() {
                glob = rest.to_owned();
            }
        }
    }

    let filename = !leading_separator && !glob.contains('/') && glob != "**";
    (glob, filename, ending_separator)
}

/// Fewest path components `glob` can match: a `**` that is not the last may
/// absorb none, and a name rule applies at any depth.
fn min_depth(glob: &str, filename: bool) -> u32 {
    if filename {
        return 1;
    }
    let mut total = 0u32;
    let mut optional = 0u32;
    let mut previous_was_globstar = false;
    for component in glob.split('/') {
        optional += u32::from(previous_was_globstar);
        total += 1;
        previous_was_globstar = component == "**";
    }
    (total - optional).max(1)
}

/// Whether a whole glob is plain text, so a comparison decides it.
fn is_literal(glob: &str) -> bool {
    !glob.contains(['*', '?', '[', ']', '\\'])
}

/// Every ancestor of `full` from the root down, then `full` itself, each as
/// `(path, last component, is directory, depth)`. Only `full` carries the
/// caller's `is_directory`; an ancestor is a directory.
fn path_prefixes(full: &str, is_directory: bool) -> impl Iterator<Item = (&str, &str, bool, u32)> {
    let mut name_start = 0;
    let mut search_from = 0;
    let mut finished = false;
    let mut depth = 0u32;
    std::iter::from_fn(move || {
        while !finished {
            let Some(separator) = full[search_from..].find('/') else {
                finished = true;
                depth += 1;
                return Some((full, &full[name_start..], is_directory, depth));
            };
            let end = search_from + separator;
            let prefix = &full[..end];
            let name = &full[name_start..end];
            name_start = end + 1;
            search_from = end + 1;
            if !prefix.is_empty() {
                depth += 1;
                return Some((prefix, name, true, depth));
            }
        }
        None
    })
}

/// `path` the way Lore makes a relative path of what it is handed.
fn clean(path: &str) -> String {
    let mut path = path.replace('\\', "/");
    while path.contains("//") {
        path = path.replace("//", "/");
    }
    path.trim_matches('/').to_owned()
}

/// `path` folded to lowercase one component at a time, as Lore folds node
/// names.
fn lowercase(path: &str) -> String {
    path.split('/')
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join("/")
}
