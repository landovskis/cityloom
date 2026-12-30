//! The large slices keep their files in `model/`, `draw/` (the pure renderers of a model crate), `vm/` and `view/`: at a slice's root only `mod.rs`, `i18n/`,
//! `words.rs` (a model crate's `RESOURCES`) and `CLAUDE.md`, in every editor crate that has a folder of the slice. And the composition root keeps no folder of
//! production code: a slice has its own crate.

use std::path::{Path, PathBuf};

use crate::guard_sources::{self, tests::crates_with};

pub(crate) const LAYERED: &[&str] = &["street", "junction", "map"];
const ROOT_DIRS: &[&str] = &["model", "draw", "vm", "view", "i18n"];
const ROOT_FILES: &[&str] = &["mod.rs", "words.rs", "CLAUDE.md"];

/// What lies at a slice's root that belongs in one of its layers, sorted.
fn strays(dir: &Path) -> Vec<String> {
    let mut stray = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name().into_string().unwrap();
        // A hidden file (`.DS_Store`, an editor's swap file) is the system's or an editor's, not the slice's.
        if name.starts_with('.') {
            continue;
        }
        let allowed = if entry.file_type().unwrap().is_dir() { ROOT_DIRS } else { ROOT_FILES };
        if !allowed.contains(&name.as_str()) {
            stray.push(name);
        }
    }
    stray.sort();
    stray
}

/// The strays at the root of each of `folders`, the folders of `slice` (`guard_sources::slice_dirs`), that has any, each
/// with its path from the repository's root. No folder at all is a panic.
fn stray_folders(folders: Vec<PathBuf>, slice: &str) -> Vec<(String, Vec<String>)> {
    assert!(!folders.is_empty(), "no editor crate has {slice}/");
    folders
        .into_iter()
        .map(|folder| {
            // `<dir>/<crate>/src/<slice>`
            let krate = folder.ancestors().nth(2).and_then(Path::file_name).unwrap().to_str().unwrap();
            (format!("crates/{krate}/src/{slice}/"), strays(&folder))
        })
        .filter(|(_, stray)| !stray.is_empty())
        .collect()
}

/// The words of a split slice are its model crate's, in a file of their own: that crate has no `mod.rs`.
#[test]
fn a_slice_s_words_may_stand_at_its_root() {
    let dir = slice_with("words", &["words.rs", "model/"]);
    assert_eq!(strays(&dir), Vec::<String>::new());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn layered_slices_keep_their_files_in_model_vm_and_view() {
    for slice in LAYERED {
        let found = stray_folders(guard_sources::slice_dirs(slice), slice);
        assert!(found.is_empty(), "{found:?} at a slice's root; each belongs in model/, vm/ or view/");
    }
}

/// The folders of `src`, sorted. A hidden one is the system's or an editor's.
fn folders(src: &Path) -> Vec<String> {
    let mut folders: Vec<String> = std::fs::read_dir(src)
        .unwrap()
        .map(|entry| entry.unwrap())
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().into_string().unwrap())
        .filter(|name| !name.starts_with('.'))
        .collect();
    folders.sort();
    folders
}

/// Every slice has a crate of its own: the composition root's `src/` is `lib.rs`, the guards, `atlas_contract.rs` and
/// the tests of `across/`.
#[test]
fn the_composition_root_holds_no_folder_but_across() {
    let src = guard_sources::crates_dir().join("editor/cityloom_editor/src");
    assert_eq!(folders(&src), ["across"], "a slice goes in its own crate, crates/cityloom_<slice>");
}

/// A slice root made of `names` (a name ending in `/` is a folder), in a folder of its own under the temp dir.
fn slice_with(test: &str, names: &[&str]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cityloom-layout-guard-{}-{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for name in names {
        match name.strip_suffix('/') {
            Some(folder) => std::fs::create_dir(dir.join(folder)).unwrap(),
            None => std::fs::write(dir.join(name), "").unwrap(),
        }
    }
    dir
}

#[test]
fn a_file_at_a_slice_root_is_a_stray() {
    let dir = slice_with("file", &["mod.rs", "CLAUDE.md", "model/", "draw/", "vm/", "view/", "i18n/", "page.rs", "iso/"]);
    assert_eq!(strays(&dir), ["iso", "page.rs"]);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_hidden_file_at_a_slice_root_is_not_a_stray() {
    let dir = slice_with("hidden", &["mod.rs", "model/", ".DS_Store", ".mod.rs.swp"]);
    assert_eq!(strays(&dir), Vec::<String>::new(), "files the system or an editor leaves are not the slice's");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_stray_is_found_in_whichever_crate_holds_the_slice() {
    let dir = crates_with(
        "layout",
        &[("upper/src/street/vm/mod.rs", ""), ("lower/src/street/model/mod.rs", ""), ("lower/src/street/pieces.rs", ""), ("other/src/lib.rs", "")],
    );
    let found = stray_folders(guard_sources::slice_dirs_in(&dir, &["upper", "lower", "other"], "street"), "street");
    assert_eq!(found, [("crates/lower/src/street/".to_string(), vec!["pieces.rs".to_string()])]);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
#[should_panic(expected = "no editor crate has map/")]
fn a_layered_slice_no_crate_has_is_a_panic() {
    stray_folders(guard_sources::slice_dirs("nothing"), "map");
}
