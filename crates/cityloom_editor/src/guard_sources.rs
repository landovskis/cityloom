//! What the guards read: the `.rs` files of every editor crate, each by its path under its crate's `src/`, so a guard
//! says the same of a file whichever crate holds it, and a slice split between crates is one slice.
//!
//! An editor crate is one whose `Cargo.toml` has `editor = true` under `[package.metadata.cityloom]`. `CRATES` names
//! them, and a test holds it to the manifests.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The crates the editor is made of.
pub const CRATES: &[&str] = &[
    "cityloom_editor",
    "cityloom_shared",
    "cityloom_sync",
    "cityloom_standards",
    "cityloom_shell",
    "cityloom_street",
    "cityloom_junction",
    "cityloom_city",
    "cityloom_restriction",
    "cityloom_presentation",
    "cityloom_timeline",
    "cityloom_place",
    "cityloom_project",
    "cityloom_archive",
    "cityloom_share",
    "cityloom_account",
    "cityloom_map",
];

/// The text of each file, by its path from its crate's `src/` with `/` between the folders; a crate's `lib.rs`, which
/// every crate has, is `<crate>/lib.rs`.
pub type Sources = BTreeMap<String, String>;

/// `crates/`.
pub fn crates_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// Every `.rs` file of every editor crate.
pub fn sources() -> Sources {
    read(&crates_dir(), CRATES)
}

/// `sources`, of `crates` under `dir`. A crate without a `src/lib.rs`, and a path two of them have, are a panic.
pub(crate) fn read(dir: &Path, crates: &[&str]) -> Sources {
    let mut out = Sources::new();
    let mut held_by = BTreeMap::new();
    for &krate in crates {
        let src = dir.join(krate).join("src");
        assert!(src.join("lib.rs").is_file(), "{} has no lib.rs", src.display());
        let mut files = Sources::new();
        add(&src, "", &mut files);
        for (path, text) in files {
            let key = if path == "lib.rs" { format!("{krate}/lib.rs") } else { path };
            if let Some(other) = held_by.insert(key.clone(), krate) {
                panic!("src/{key} is in both {other} and {krate}: the guards know a file by this path alone");
            }
            out.insert(key, text);
        }
    }
    out
}

/// Adds the `.rs` files under `dir`, whose own path from `src/` is `prefix`: empty, or ending in `/`.
fn add(dir: &Path, prefix: &str, out: &mut Sources) {
    for entry in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
        let entry = entry.unwrap();
        let path = format!("{prefix}{}", entry.file_name().into_string().unwrap());
        // Through links: Bazel's runfiles are links to the files.
        if entry.path().is_dir() {
            add(&entry.path(), &format!("{path}/"), out);
        } else if path.ends_with(".rs") {
            out.insert(path, std::fs::read_to_string(entry.path()).unwrap());
        }
    }
}

/// Where the file or folder `key` of `sources` is, from the repository's root, for a person to find it. One that no
/// editor crate has (a fixture's) is `src/<key>`.
pub fn path(key: &str) -> String {
    path_in(&crates_dir(), CRATES, key)
}

/// `path`, of `crates` under `dir`.
pub(crate) fn path_in(dir: &Path, crates: &[&str], key: &str) -> String {
    let (krate, rest) = match key.split_once('/') {
        Some((krate, rest)) if crates.contains(&krate) => (Some(krate), rest),
        _ => (crates.iter().copied().find(|krate| dir.join(krate).join("src").join(key).exists()), key),
    };
    krate.map_or_else(|| format!("src/{key}"), |krate| format!("crates/{krate}/src/{rest}"))
}

/// The folder of `slice` in each editor crate that has one, for a guard that looks at the folder itself.
pub fn slice_dirs(slice: &str) -> Vec<PathBuf> {
    slice_dirs_in(&crates_dir(), CRATES, slice)
}

/// `slice_dirs`, of `crates` under `dir`.
pub(crate) fn slice_dirs_in(dir: &Path, crates: &[&str], slice: &str) -> Vec<PathBuf> {
    crates.iter().map(|krate| dir.join(krate).join("src").join(slice)).filter(|folder| folder.is_dir()).collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::dependency_guard::ORDER;

    /// Whether a `Cargo.toml` marks its crate as part of the editor.
    fn marks_an_editor_crate(manifest: &str) -> bool {
        let mut lines = manifest.lines().map(str::trim).skip_while(|line| *line != "[package.metadata.cityloom]").skip(1);
        lines.by_ref().take_while(|line| !line.starts_with('[')).any(|line| line.split_whitespace().collect::<String>() == "editor=true")
    }

    /// Each crate under `dir`, the workspace's `crates/`: its folder's name, its folder and its manifest. A folder with no
    /// manifest of its own groups crates (`crates/streets/`).
    pub(crate) fn crates_under(dir: &Path) -> Vec<(String, PathBuf, String)> {
        let mut out = Vec::new();
        for entry in std::fs::read_dir(dir).into_iter().flatten() {
            let krate = entry.unwrap().path();
            match std::fs::read_to_string(krate.join("Cargo.toml")) {
                Ok(manifest) => out.push((krate.file_name().unwrap().to_str().unwrap().to_string(), krate, manifest)),
                Err(_) if krate.is_dir() => out.extend(crates_under(&krate)),
                Err(_) => {}
            }
        }
        out
    }

    #[test]
    fn the_guards_see_every_editor_crate() {
        let mut marked: Vec<String> =
            crates_under(&crates_dir()).into_iter().filter(|(_, _, manifest)| marks_an_editor_crate(manifest)).map(|(name, ..)| name).collect();
        marked.sort();
        let mut listed = CRATES.to_vec();
        listed.sort_unstable();
        assert_eq!(listed, marked, "CRATES against the crates of crates/ whose Cargo.toml marks them");
        let sources = sources();
        assert!(sources.len() >= 344, "only {} files of the editor crates are read", sources.len());
    }

    #[test]
    fn a_manifest_marks_its_crate_only_in_its_own_table() {
        assert!(marks_an_editor_crate("[package]\nname = \"a\"\n\n[package.metadata.cityloom]\neditor = true\n\n[dependencies]\n"));
        for manifest in ["", "[package.metadata.cityloom]\neditor = false\n", "[package.metadata.cityloom]\n[features]\neditor = true\n", "editor = true\n"] {
            assert!(!marks_an_editor_crate(manifest), "{manifest}");
        }
    }

    /// Whether `manifest` depends on the crate `name`, other than for its tests: in a table of dependencies or of the
    /// build's, a target's included, by its key or its `package`, or in a table of its own.
    fn depends_on(manifest: &str, name: &str) -> bool {
        let renamed = format!("package=\"{name}\"");
        let mut dependencies = false;
        let mut of_one = false;
        manifest.lines().map(str::trim).filter(|line| !line.starts_with('#')).any(|line| {
            let squeezed: String = line.split_whitespace().collect();
            if let Some(header) = squeezed.strip_prefix('[') {
                let header = header.split(']').next().unwrap_or_default();
                let (table, one) = match header.split_once("dependencies.") {
                    Some((before, one)) => (format!("{before}dependencies"), Some(one.trim_matches(['"', '\'']))),
                    None => (header.to_string(), None),
                };
                let counted = ["dependencies", "build-dependencies"].iter().any(|kind| table == *kind || table.ends_with(&format!(".{kind}")));
                dependencies = counted && one.is_none();
                of_one = counted && one.is_some();
                return counted && one == Some(name);
            }
            let key = squeezed.split(['=', '.']).next().unwrap_or_default().trim_matches(['"', '\'']);
            dependencies && key == name || (dependencies || of_one) && squeezed.contains(&renamed)
        })
    }

    /// Whether the crate name `name` is the kernel's or a slice's: `cityloom_shared`, or `cityloom_<slice in ORDER>`, a
    /// `-` read as a `_`, as Rust names the crate.
    fn is_the_editor_s_name(name: &str) -> bool {
        name.replace('-', "_").strip_prefix("cityloom_").is_some_and(|slice| slice == "shared" || ORDER.contains(&slice))
    }

    /// The crates under `dir` that are not marked as the editor's but look it: named as the kernel's or a slice's crate
    /// is, by folder or package, with words of their own (`src/*/i18n/`), or depending on a marked one other than for
    /// their tests. Sorted.
    ///
    /// A dependency for the tests does not count: `cityloom_streetmodel_builder` has one on the editor, to hold what it imports to
    /// what the editor reads, and is no part of the editor. Were it to need the editor to build, it would be listed here.
    fn unmarked_editor_crates(dir: &Path) -> Vec<String> {
        let entries = |dir: &Path| std::fs::read_dir(dir).into_iter().flatten().map(|entry| entry.unwrap().path());
        let manifests = crates_under(dir);
        let marked: Vec<&str> = manifests.iter().filter(|(_, _, manifest)| marks_an_editor_crate(manifest)).map(|(name, ..)| name.as_str()).collect();
        let mut unmarked: Vec<String> = manifests
            .iter()
            .filter(|(name, krate, manifest)| {
                let package = toml::from_str::<toml::Table>(manifest).ok();
                let package = package.as_ref().and_then(|manifest| manifest.get("package")?.get("name")?.as_str());
                !marked.contains(&name.as_str())
                    && (is_the_editor_s_name(name)
                        || package.is_some_and(is_the_editor_s_name)
                        || entries(&krate.join("src")).any(|slice| slice.join("i18n").is_dir())
                        || marked.iter().any(|editor| depends_on(manifest, editor)))
            })
            .map(|(name, ..)| name.clone())
            .collect();
        unmarked.sort();
        unmarked
    }

    #[test]
    fn no_crate_that_is_part_of_the_editor_goes_unmarked() {
        assert_eq!(unmarked_editor_crates(&crates_dir()), Vec::<String>::new(), "mark these with `editor = true` and add them to CRATES");
    }

    #[test]
    fn a_dependency_outside_the_tests_is_one_however_it_is_written() {
        for manifest in [
            "[dependencies]\ncityloom_editor = { path = \"../cityloom_editor\" }\n",
            "[dependencies]\ncityloom_editor.workspace = true\n",
            "[dependencies]\neditor = { package = \"cityloom_editor\", path = \"../cityloom_editor\" }\n",
            "[dependencies.cityloom_editor]\npath = \"../cityloom_editor\"\n",
            "[build-dependencies]\ncityloom_editor = \"1\"\n",
            "[target.'cfg(unix)'.dependencies]\ncityloom_editor = \"1\"\n",
        ] {
            assert!(depends_on(manifest, "cityloom_editor"), "{manifest}");
        }
        for manifest in [
            "[package]\nname = \"cityloom_editor\"\n",
            "[dev-dependencies]\ncityloom_editor = \"1\"\n",
            "[dev-dependencies.cityloom_editor]\npath = \"..\"\n",
            "[target.'cfg(unix)'.dev-dependencies]\ncityloom_editor = \"1\"\n",
            "[dependencies]\ncityloom_editor_extra = \"1\"\n# cityloom_editor = \"1\"\n",
        ] {
            assert!(!depends_on(manifest, "cityloom_editor"), "{manifest}");
        }
    }

    #[test]
    fn an_unmarked_crate_with_words_or_on_an_editor_crate_is_found() {
        let marked = "[package.metadata.cityloom]\neditor = true\n";
        let user = "[dependencies]\ncityloom_editor = { path = \"../cityloom_editor\" }\n";
        let tester = "[dev-dependencies]\ncityloom_editor = { path = \"../cityloom_editor\" }\n";
        let dir = crates_with(
            "unmarked",
            &[
                ("cityloom_editor/Cargo.toml", marked),
                ("cityloom_editor/src/street/i18n/en.ftl", ""),
                ("cityloom_records/Cargo.toml", &format!("{marked}{user}")),
                ("worded/Cargo.toml", ""),
                ("worded/src/sync/i18n/en.ftl", ""),
                ("dependent/Cargo.toml", user),
                ("tester/Cargo.toml", tester),
                ("tester/src/sync/store.rs", ""),
                ("group/deep_dependent/Cargo.toml", user),
                ("group/deep_worded/Cargo.toml", ""),
                ("group/deep_worded/src/sync/i18n/en.ftl", ""),
                ("group/deep_tester/Cargo.toml", tester),
            ],
        );
        assert_eq!(unmarked_editor_crates(&dir), ["deep_dependent", "deep_worded", "dependent", "worded"]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A `crates/` of its own under the temp dir, holding `files`.
    pub(crate) fn crates_with(test: &str, files: &[(&str, &str)]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cityloom-guard-sources-{}-{test}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (path, text) in files {
            let path = dir.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        dir
    }

    const TWO: &[&str] = &["upper", "lower"];

    #[test]
    fn a_slice_split_between_two_crates_is_read_as_one() {
        let dir = crates_with(
            "split",
            &[
                ("upper/src/lib.rs", "upper"),
                ("upper/src/street/mod.rs", ""),
                ("upper/src/notes.md", ""),
                ("lower/src/lib.rs", "lower"),
                ("lower/src/street/model/mod.rs", ""),
                ("lower/src/city/store.rs", "stored"),
            ],
        );
        let sources = read(&dir, TWO);
        let keys: Vec<&str> = sources.keys().map(String::as_str).collect();
        assert_eq!(keys, ["city/store.rs", "lower/lib.rs", "street/mod.rs", "street/model/mod.rs", "upper/lib.rs"]);
        assert_eq!((sources["upper/lib.rs"].as_str(), sources["city/store.rs"].as_str()), ("upper", "stored"));
        assert_eq!(path_in(&dir, TWO, "city/store.rs"), "crates/lower/src/city/store.rs");
        assert_eq!(path_in(&dir, TWO, "upper/lib.rs"), "crates/upper/src/lib.rs");
        assert_eq!(path_in(&dir, TWO, "street/mod.rs"), "crates/upper/src/street/mod.rs");
        assert_eq!(path_in(&dir, TWO, "junction/mod.rs"), "src/junction/mod.rs");
        assert_eq!(slice_dirs_in(&dir, TWO, "street"), [dir.join("upper/src/street"), dir.join("lower/src/street")]);
        assert_eq!(slice_dirs_in(&dir, TWO, "city"), [dir.join("lower/src/city")]);
        assert_eq!(slice_dirs_in(&dir, TWO, "junction"), Vec::<PathBuf>::new());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    #[should_panic(expected = "src/city/store.rs is in both upper and lower")]
    fn the_same_path_in_two_crates_is_a_panic() {
        let dir = crates_with("twice", &[("upper/src/lib.rs", ""), ("upper/src/city/store.rs", ""), ("lower/src/lib.rs", ""), ("lower/src/city/store.rs", "")]);
        read(&dir, TWO);
    }

    #[test]
    #[should_panic(expected = "has no lib.rs")]
    fn a_crate_that_is_not_there_is_a_panic() {
        let dir = crates_with("gone", &[("upper/src/lib.rs", "")]);
        read(&dir, TWO);
    }

    #[test]
    fn a_crate_named_for_the_kernel_or_a_slice_is_part_of_the_editor() {
        let marked = "[package.metadata.cityloom]\neditor = true\n";
        let dir = crates_with(
            "named",
            &[
                ("cityloom_shared/Cargo.toml", ""),
                ("cityloom_street/Cargo.toml", "[package]\nname = \"cityloom_street\"\n"),
                ("cityloom_city/Cargo.toml", marked),
                ("group/cityloom_map/Cargo.toml", ""),
                ("renamed/Cargo.toml", "[package]\nname = \"cityloom_sync\"\n"),
                ("cityloom_report/Cargo.toml", "[package]\nname = \"cityloom_report\"\n"),
                ("cityloom_streetmodel_builder/Cargo.toml", ""),
                ("street/Cargo.toml", ""),
                ("cityloom-junction/Cargo.toml", ""),
                ("hyphenated/Cargo.toml", "[package]\nname = \"cityloom-timeline\"\n"),
                ("cityloom-report/Cargo.toml", ""),
            ],
        );
        let expected = ["cityloom-junction", "cityloom_map", "cityloom_shared", "cityloom_street", "hyphenated", "renamed"];
        assert_eq!(unmarked_editor_crates(&dir), expected);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
