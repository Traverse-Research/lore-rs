//! Which files are text, whose line endings are normalized before they are
//! hashed or committed, so that a checkout with `\r\n` and one with `\n` read
//! and store the same bytes.

use std::{
    fmt,
    path::{Path, PathBuf},
};

/// The directory that marks the root of a breda workspace, and holds its
/// [`ASSET_ATTRIBUTES`].
pub const WORKSPACE_DIR: &str = ".breda";

/// Where a workspace names its text files, relative to its root.
pub const ASSET_ATTRIBUTES: &str = ".breda/.asset-attributes";

/// The workspace `path` is in: the nearest of it and its ancestors that holds
/// a [`WORKSPACE_DIR`]. `path` is used as given, so pass an absolute one to
/// look above the working directory.
pub fn find_workspace(path: &Path) -> Option<PathBuf> {
    path.ancestors()
        .find(|dir| dir.join(WORKSPACE_DIR).is_dir())
        .map(Path::to_path_buf)
}

/// What [`AssetAttributes::load_or_create`] writes into a workspace that has
/// no [`ASSET_ATTRIBUTES`], and what `bonk init` and `bonk new` start a project
/// with: the text formats breda reads as raw assets.
pub const DEFAULT_ASSET_ATTRIBUTES: &str = "\
# Which files are text: their line endings are normalized to `\\n` before they
# are hashed or committed, so every checkout reads and stores the same bytes.
# Anything not named here is binary and kept byte for byte.
#
# One rule a line: a pattern, then `text` or `binary`. The last rule that
# matches a file wins. A pattern without `/` matches a file name at any depth;
# one with `/` matches the path from the workspace root. Matching ignores case.
*.hlsl text
*.hlsli text
*.h text
*.yaml text
*.yml text
*.gltf text
*.json text
*.cube text
";

/// How a file is stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    /// Line endings are normalized to `\n`.
    Text,
    /// Kept byte for byte.
    Binary,
}

/// A line of an attributes file that is not a rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttributesError {
    /// 1-based.
    pub line: usize,
    pub text: String,
}

impl fmt::Display for AttributesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "line {}: `{}` is not `<pattern> text` or `<pattern> binary`",
            self.line, self.text
        )
    }
}

impl std::error::Error for AttributesError {}

/// The rules of an [`ASSET_ATTRIBUTES`] file. A file no rule names is
/// [`FileKind::Binary`]: treating text as binary only costs a second cook
/// somewhere, while treating binary as text would rewrite its bytes.
#[derive(Clone, Debug, Default)]
pub struct AssetAttributes {
    rules: Vec<Rule>,
}

#[derive(Clone, Debug)]
struct Rule {
    /// Lowercase.
    glob: String,
    /// Matched against the file name rather than the whole path.
    filename: bool,
    kind: FileKind,
}

impl AssetAttributes {
    /// The [`ASSET_ATTRIBUTES`] of the workspace at `workspace`, which is
    /// written with [`DEFAULT_ASSET_ATTRIBUTES`] first when it has none, so a
    /// workspace has the file whichever tool reads it first.
    ///
    /// Should the file not be writable, the defaults are still what is
    /// returned, which is what the file would have said.
    ///
    /// # Errors
    ///
    /// When the file cannot be read for any reason but its absence, or holds a
    /// line that is not a rule.
    pub fn load_or_create(workspace: &Path) -> Result<Self, LoadAttributesError> {
        let path = workspace.join(ASSET_ATTRIBUTES);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                if let Err(error) = write_new(&path, DEFAULT_ASSET_ATTRIBUTES) {
                    log::warn!(
                        "Could not write the default `{}`, using it unwritten: {error}",
                        path.display()
                    );
                }
                DEFAULT_ASSET_ATTRIBUTES.to_owned()
            }
            Err(error) => return Err(LoadAttributesError::Io(error)),
        };
        Self::parse(&text).map_err(LoadAttributesError::Parse)
    }

    /// Rules from the content of an attributes file: `<pattern> text` or
    /// `<pattern> binary`, one a line, `#` comments.
    ///
    /// # Errors
    ///
    /// For a line that is not a rule, so that a typo does not silently turn a
    /// text format binary.
    pub fn parse(text: &str) -> Result<Self, AttributesError> {
        let mut rules = Vec::new();
        for (index, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let error = || AttributesError {
                line: index + 1,
                text: line.to_owned(),
            };
            let mut parts = line.split_whitespace();
            let (Some(pattern), Some(kind), None) = (parts.next(), parts.next(), parts.next())
            else {
                return Err(error());
            };
            let kind = match kind {
                "text" => FileKind::Text,
                "binary" => FileKind::Binary,
                _ => return Err(error()),
            };
            // Attributes name files: a directory rule or a negation means
            // nothing here, and would only read as if it did.
            if pattern.starts_with('!') || pattern.ends_with('/') {
                return Err(error());
            }
            let anchored = pattern.contains('/');
            rules.push(Rule {
                glob: pattern.trim_start_matches('/').to_lowercase(),
                filename: !anchored,
                kind,
            });
        }
        Ok(Self { rules })
    }

    /// How the file at `file` in `workspace` is stored: [`Self::kind`] of its
    /// path relative to the workspace root. A file outside the workspace,
    /// or given in another form than `workspace` (one relative, the other
    /// absolute), is [`FileKind::Binary`].
    pub fn kind_in(&self, workspace: &Path, file: &Path) -> FileKind {
        match file.strip_prefix(workspace).ok().and_then(Path::to_str) {
            Some(relative) => self.kind(relative),
            None => FileKind::Binary,
        }
    }

    /// How the file at `path`, relative to the workspace root, is stored.
    pub fn kind(&self, path: &str) -> FileKind {
        let path = path.replace('\\', "/");
        let path = path
            .trim_start_matches("./")
            .trim_matches('/')
            .to_lowercase();
        let name = path.rsplit('/').next().unwrap_or(&path);
        self.rules
            .iter()
            .rev()
            .find(|rule| {
                let subject = if rule.filename { name } else { path.as_str() };
                glob_match::glob_match(&rule.glob, subject)
            })
            .map_or(FileKind::Binary, |rule| rule.kind)
    }

    /// Puts `data`, the content of the file at `path` relative to the
    /// workspace root, in the form it is hashed and committed in.
    pub fn normalize(&self, path: &str, data: &mut Vec<u8>) {
        if self.kind(path) == FileKind::Text {
            normalize_line_endings(data);
        }
    }
}

/// Writes `text` to `path`, its directory included, unless something is there
/// already: another process may have just written it.
fn write_new(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write as _;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
    {
        Ok(mut file) => file.write_all(text.as_bytes()),
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        Err(error) => Err(error),
    }
}

/// Why [`AssetAttributes::load_or_create`] failed.
#[derive(Debug)]
pub enum LoadAttributesError {
    Io(std::io::Error),
    Parse(AttributesError),
}

impl fmt::Display for LoadAttributesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "reading `{ASSET_ATTRIBUTES}`: {error}"),
            Self::Parse(error) => write!(f, "`{ASSET_ATTRIBUTES}`, {error}"),
        }
    }
}

impl std::error::Error for LoadAttributesError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Parse(error) => Some(error),
        }
    }
}

/// Collapses every `\r\n` in `data` to `\n`, in place. A lone `\r` is kept.
pub fn normalize_line_endings(data: &mut Vec<u8>) {
    let mut write = 0;
    let mut read = 0;
    while read < data.len() {
        let byte = data[read];
        if !(byte == b'\r' && data.get(read + 1) == Some(&b'\n')) {
            data[write] = byte;
            write += 1;
        }
        read += 1;
    }
    data.truncate(write);
}
