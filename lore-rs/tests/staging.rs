//! The rules `lore_rs::staging` adds on top of Lore's matcher, and the
//! `.loreignore`s breda projects actually have.

use std::path::{Path, PathBuf};

use lore_rs::staging::{
    find_workspace, is_manifest, normalize_line_endings, AssetAttributes, FileKind, LoreIgnore,
    ASSET_ATTRIBUTES, DEFAULT_ASSET_ATTRIBUTES,
};

/// An empty directory of the test's own, under the target directory.
fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// What `bonk init` writes: everything out, then the directories Lore
/// versions back in, with all below them.
#[test]
fn a_bonk_loreignore_takes_whole_directories_back_in() {
    let ignore = LoreIgnore::for_working_tree(b"# Added by bonk.\n*\n!/models/\n").unwrap();
    assert!(!ignore.excludes("models", true));
    assert!(!ignore.excludes("models/cube/cube.gltf", false));
    assert!(!ignore.excludes("Models/Cube/Cube.GLTF", false));
    assert!(ignore.excludes("worlds/w.yaml", false));
    assert!(ignore.excludes("readme.md", false));
}

/// breda's own checkout.
#[test]
fn an_anchored_loreignore_keeps_only_what_it_names() {
    let ignore =
        LoreIgnore::for_working_tree(b"/*\r\n\r\n!/.loreignore\r\n!/local-assets/\r\n").unwrap();
    assert!(!ignore.excludes(".loreignore", false));
    assert!(!ignore.excludes("local-assets/textures/rock.png", false));
    assert!(!ignore.excludes("LOCAL-ASSETS\\a.hlsl", false));
    assert!(ignore.excludes("crates/breda/assets/models/x.gltf", false));
    assert!(ignore.excludes("breda.yaml", false));
}

#[test]
fn lores_own_files_stay_out_whatever_the_rules() {
    let ignore = LoreIgnore::for_working_tree(b"!/.lore/\n!*~mine\n").unwrap();
    assert!(ignore.excludes(".lore/config.toml", false));
    assert!(ignore.excludes("models/a.gltf~mine", false));
    assert!(ignore.excludes("models/a.gltf.~loretemp", false));
    assert!(!ignore.excludes("models/a.gltf", false));
}

#[test]
fn no_loreignore_lets_everything_but_lores_own_files_in() {
    let ignore = LoreIgnore::for_working_tree(b"").unwrap();
    assert!(!ignore.excludes("anything/at/all.bin", false));
    assert!(ignore.excludes(".lore", true));
}

#[test]
fn a_rule_lore_refuses_is_an_error() {
    let error = LoreIgnore::for_working_tree(b"*\n!**/a/b\n").unwrap_err();
    assert_eq!(error.rule, "**/a/b");
}

#[test]
fn manifests_by_name() {
    assert!(is_manifest("crates/breda/breda.yaml"));
    assert!(is_manifest("crates\\breda\\BREDA.DEV.YAML"));
    assert!(is_manifest("breda.yaml"));
    assert!(!is_manifest("worlds/breda.yaml.bak"));
    assert!(!is_manifest("worlds/w.yaml"));
}

#[test]
fn the_default_attributes_name_breda_text_formats() {
    let attributes = AssetAttributes::parse(DEFAULT_ASSET_ATTRIBUTES).unwrap();
    for text in [
        "a.hlsl",
        "s/a.HLSLI",
        "a.h",
        "w.yaml",
        "w.yml",
        "m/x.gltf",
        "x.json",
        "lut.cube",
    ] {
        assert_eq!(attributes.kind(text), FileKind::Text, "{text}");
    }
    for binary in ["x.glb", "t.png", "t.dds", "noextension", "a.txt"] {
        assert_eq!(attributes.kind(binary), FileKind::Binary, "{binary}");
    }
}

#[test]
fn no_attributes_means_no_text() {
    assert_eq!(AssetAttributes::default().kind("w.yaml"), FileKind::Binary);
}

#[test]
fn the_last_matching_attribute_wins() {
    let attributes = AssetAttributes::parse(
        "*.json text\nlocal-assets/raw/*.json binary\n/local-assets/raw/keep.json text\n",
    )
    .unwrap();
    assert_eq!(attributes.kind("a/b.json"), FileKind::Text);
    assert_eq!(attributes.kind("local-assets/raw/b.json"), FileKind::Binary);
    assert_eq!(
        attributes.kind("Local-Assets/Raw/Keep.json"),
        FileKind::Text
    );
    // A path pattern is anchored at the project root.
    assert_eq!(attributes.kind("x/local-assets/raw/b.json"), FileKind::Text);
}

#[test]
fn an_attribute_line_that_is_not_a_rule_is_an_error() {
    for bad in [
        "*.json",
        "*.json text extra",
        "*.json texts",
        "!*.json text",
        "dir/ text",
    ] {
        let error = AssetAttributes::parse(&format!("# fine\n{bad}\n")).unwrap_err();
        assert_eq!(error.line, 2, "{bad}");
    }
}

#[test]
fn text_is_normalized_and_binary_is_not() {
    let attributes = AssetAttributes::parse(DEFAULT_ASSET_ATTRIBUTES).unwrap();
    let mut text = b"a: 1\r\nb: 2\r\n".to_vec();
    attributes.normalize("w.yaml", &mut text);
    assert_eq!(text, b"a: 1\nb: 2\n");
    let mut binary = b"\x89PNG\r\n\x1a\n".to_vec();
    attributes.normalize("t.png", &mut binary);
    assert_eq!(binary, b"\x89PNG\r\n\x1a\n");
}

#[test]
fn only_crlf_pairs_collapse() {
    let mut data = b"\r\r\n\n\r\nx\r".to_vec();
    normalize_line_endings(&mut data);
    assert_eq!(data, b"\r\n\n\nx\r");
}

#[test]
fn a_workspace_without_attributes_gets_the_defaults_written() {
    let workspace = scratch("attributes-created");
    let attributes = AssetAttributes::load_or_create(&workspace).unwrap();
    assert_eq!(attributes.kind("w.yaml"), FileKind::Text);
    assert_eq!(
        std::fs::read_to_string(workspace.join(ASSET_ATTRIBUTES)).unwrap(),
        DEFAULT_ASSET_ATTRIBUTES
    );
}

#[test]
fn existing_attributes_are_read_not_replaced() {
    let workspace = scratch("attributes-kept");
    std::fs::create_dir_all(workspace.join(".breda")).unwrap();
    std::fs::write(workspace.join(ASSET_ATTRIBUTES), "*.txt text\n").unwrap();
    let attributes = AssetAttributes::load_or_create(&workspace).unwrap();
    assert_eq!(attributes.kind("notes.txt"), FileKind::Text);
    assert_eq!(attributes.kind("w.yaml"), FileKind::Binary);
    assert_eq!(
        std::fs::read_to_string(workspace.join(ASSET_ATTRIBUTES)).unwrap(),
        "*.txt text\n"
    );
}

#[test]
fn broken_attributes_are_an_error_not_a_reset() {
    let workspace = scratch("attributes-broken");
    std::fs::create_dir_all(workspace.join(".breda")).unwrap();
    std::fs::write(workspace.join(ASSET_ATTRIBUTES), "*.yaml txt\n").unwrap();
    assert!(AssetAttributes::load_or_create(&workspace).is_err());
}

#[test]
fn the_workspace_is_the_nearest_directory_with_a_breda_directory() {
    let root = scratch("workspace-found");
    std::fs::create_dir_all(root.join(".breda")).unwrap();
    let deep = root.join("local-assets/models/cube");
    std::fs::create_dir_all(&deep).unwrap();
    assert_eq!(find_workspace(&deep).as_deref(), Some(root.as_path()));
    assert_eq!(find_workspace(&root).as_deref(), Some(root.as_path()));
}

#[test]
fn attributes_match_the_path_from_the_workspace_root() {
    let attributes = AssetAttributes::parse("/local-assets/*.json text\n").unwrap();
    let workspace = Path::new("C:/work/project");
    assert_eq!(
        attributes.kind_in(workspace, &workspace.join("local-assets/a.json")),
        FileKind::Text
    );
    assert_eq!(
        attributes.kind_in(workspace, &workspace.join("sub/local-assets/a.json")),
        FileKind::Binary
    );
    assert_eq!(
        attributes.kind_in(workspace, Path::new("C:/elsewhere/local-assets/a.json")),
        FileKind::Binary
    );
}
