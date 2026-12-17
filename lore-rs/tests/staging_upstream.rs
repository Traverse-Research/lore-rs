//! Holds `staging::LoreIgnore` to the Lore it copies: the matching in
//! `lore-rs/src/staging/ignore.rs` is a copy of `lore-revision/src/filter.rs`
//! at the revision of the `lore` submodule, so moving the submodule has to
//! bring the copy along.

use std::path::Path;

fn upstream(path: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../lore")
        .join(path);
    let bytes = std::fs::read(&path).unwrap_or_else(|error| {
        panic!(
            "reading `{}`: {error}. The `lore` submodule has to be checked out",
            path.display()
        )
    });
    // A checkout may have turned `\n` into `\r\n`.
    bytes.into_iter().filter(|byte| *byte != b'\r').collect()
}

/// FNV-1a, which needs no dependency and does not change with the toolchain.
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// Fails when the submodule brings a `filter.rs` the copy was not checked
/// against. Then: diff the two revisions of `filter.rs`, carry what changes a
/// verdict into `staging/ignore.rs`, and only then update the hash.
#[test]
fn the_copy_is_of_the_filter_in_the_submodule() {
    let hash = fnv1a(&upstream("lore-revision/src/filter.rs"));
    assert_eq!(
        hash, 0x7b76_f7d8_69fb_0d04,
        "lore-revision/src/filter.rs changed (now {hash:#018x}): bring staging/ignore.rs in step with it, then update this hash"
    );
}

/// The built-in exclusions `staging/ignore.rs` adds after the authored rules
/// are spelled out there; Lore takes them from these constants.
#[test]
fn the_built_in_exclusions_are_lores() {
    let repository = String::from_utf8(upstream("lore-revision/src/repository.rs")).unwrap();
    for constant in [
        r#"pub const DOT_URC: &str = ".urc";"#,
        r#"pub const DOT_LORE: &str = ".lore";"#,
        r#"pub const DOT_URCIGNORE: &str = ".urcignore";"#,
        r#"pub const DOT_LOREIGNORE: &str = ".loreignore";"#,
        r#"pub const TEMP_FILE_EXTENSION: &str = ".~loretemp";"#,
        r#"pub const BASE_SUFFIX: &str = "~base";"#,
        r#"pub const THEIRS_SUFFIX: &str = "~theirs";"#,
        r#"pub const MINE_SUFFIX: &str = "~mine";"#,
    ] {
        assert!(
            repository.contains(constant),
            "lore-revision/src/repository.rs no longer has `{constant}`"
        );
    }
}
