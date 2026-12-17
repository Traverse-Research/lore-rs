//! What a breda project lets into Lore, and in what form: the rules `bonk`'s
//! staging and breda's own tools share, so that a file staged by either reads
//! back as the same bytes.
//!
//! - [`LoreIgnore`]: whether Lore takes a path at all, with Lore's own matcher.
//!   Lore's C API does not expose it, so this is a copy kept in step with the
//!   `lore` submodule.
//! - [`AssetAttributes`]: which files are text, whose line endings are
//!   normalized before they are hashed or committed. Paths are relative to the
//!   workspace root, see [`find_workspace`]; the workspace gets the default
//!   rules the first time any tool reads them.
//! - [`is_manifest`]: breda's manifests, which belong to the code and stay in
//!   git.
//!
//! None of it calls into the Lore library, so it works where the library is
//! not loaded.

mod attributes;
mod ignore;

pub use attributes::{
    find_workspace, normalize_line_endings, AssetAttributes, AttributesError, FileKind,
    LoadAttributesError, ASSET_ATTRIBUTES, DEFAULT_ASSET_ATTRIBUTES, WORKSPACE_DIR,
};
pub use ignore::{IgnoreError, LoreIgnore, LEGACY_IGNORE, LOREIGNORE};

/// The names of breda's manifests. They list a crate's assets and belong to its
/// code, so they are never staged into Lore, whatever `.loreignore` says.
pub const MANIFEST_FILE_NAMES: [&str; 2] = ["breda.yaml", "breda.dev.yaml"];

/// Whether the file at `path` is a breda manifest, by its name, ignoring case.
pub fn is_manifest(path: &str) -> bool {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    MANIFEST_FILE_NAMES
        .iter()
        .any(|manifest| name.eq_ignore_ascii_case(manifest))
}
