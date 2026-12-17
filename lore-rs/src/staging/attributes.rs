//! Which files are text, whose line endings are normalized before they are
//! hashed or committed, so that a checkout with `\r\n` and one with `\n` read
//! and store the same bytes.

use std::{fmt, path::Path};

/// Where a project names its text files, relative to its root.
pub const ASSET_ATTRIBUTES: &str = ".breda/.asset-attributes";

/// What a new project's [`ASSET_ATTRIBUTES`] starts with: the text formats
/// breda reads as raw assets.
pub const DEFAULT_ASSET_ATTRIBUTES: &str = "\
# Which files are text: their line endings are normalized to `\\n` before they
# are hashed or committed, so every checkout reads and stores the same bytes.
# Anything not named here is binary and kept byte for byte.
#
# One rule a line: a pattern, then `text` or `binary`. The last rule that
# matches a file wins. A pattern without `/` matches a file name at any depth;
# one with `/` matches the path from the project root. Matching ignores case.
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
    /// The [`ASSET_ATTRIBUTES`] of the project at `root`. A project without
    /// one has no text files.
    ///
    /// # Errors
    ///
    /// When the file cannot be read for any reason but its absence, or holds a
    /// line that is not a rule.
    pub fn load(root: &Path) -> Result<Self, LoadAttributesError> {
        match std::fs::read_to_string(root.join(ASSET_ATTRIBUTES)) {
            Ok(text) => Self::parse(&text).map_err(LoadAttributesError::Parse),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(LoadAttributesError::Io(error)),
        }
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

    /// How the file at `path`, relative to the project root, is stored.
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

    /// Puts `data`, the content of the file at `path`, in the form it is
    /// hashed and committed in.
    pub fn normalize(&self, path: &str, data: &mut Vec<u8>) {
        if self.kind(path) == FileKind::Text {
            normalize_line_endings(data);
        }
    }
}

/// Why [`AssetAttributes::load`] failed.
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
