//! What the guards read: the `.rs` files of every editor crate, each by its path under its crate's `src/`, so a guard
//! says the same of a file whichever crate holds it, and a slice split between crates is one slice.
//!
//! `CRATES` names the editor's crates, and a test holds it to `EDITOR_CRATES` of `bazel/slices.bzl`, which the Bazel
//! macros hold to the crate rules.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The crates the editor is made of.
pub const CRATES: &[&str] = &[
    "cityloom_editor",
    "cityloom_util_browser",
    "cityloom_util_design",
    "cityloom_util_design_model",
    "cityloom_util_draw_model",
    "cityloom_util_place_model",
    "cityloom_util_ports_model",
    "cityloom_util_text_model",
    "cityloom_util_view",
    "cityloom_storage",
    "cityloom_standards",
    "cityloom_standards_model",
    "cityloom_standard_qc_mtq",
    "cityloom_standard_qc_mtl",
    "cityloom_shell",
    "cityloom_street",
    "cityloom_street_map",
    "cityloom_street_model",
    "cityloom_junction",
    "cityloom_junction_model",
    "cityloom_cycling",
    "cityloom_cycling_map",
    "cityloom_city",
    "cityloom_city_model",
    "cityloom_restriction",
    "cityloom_restriction_model",
    "cityloom_presentation",
    "cityloom_presentation_junction",
    "cityloom_presentation_screen",
    "cityloom_presentation_street",
    "cityloom_timeline",
    "cityloom_place",
    "cityloom_transit",
    "cityloom_transit_map",
    "cityloom_project",
    "cityloom_archive",
    "cityloom_share",
    "cityloom_account",
    "cityloom_map",
    "cityloom_map_model",
    "cityloom_reporting",
    "cityloom_reporting_model",
];

/// The text of each file, by its path from its crate's `src/` with `/` between the folders; a crate's `lib.rs`, which
/// every crate has, is `<crate>/lib.rs`.
pub type Sources = BTreeMap<String, String>;

/// `crates/`.
pub fn crates_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The folder of the crate `krate` under `dir`: `dir/krate`, or that of a group of crates (`crates/standards/`).
pub(crate) fn crate_dir(dir: &Path, krate: &str) -> PathBuf {
    let direct = dir.join(krate);
    if krate == "cityloom_storage" {
        return dir.join("util/storage");
    }
    if direct.is_dir() {
        return direct;
    }
    let groups = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|entry| entry.path().join(krate));
    groups.into_iter().find(|folder| folder.is_dir()).unwrap_or(direct)
}

/// Every `.rs` file of every editor crate.
pub fn sources() -> Sources {
    let dir = crates_dir();
    let mut sources = read(&dir, CRATES);
    let contract = dir.join("editor/plugins/map/src/network.rs");
    let text = std::fs::read_to_string(&contract).unwrap_or_else(|e| panic!("{}: {e}", contract.display()));
    assert!(sources.insert("network.rs".to_owned(), text).is_none());
    sources
}

/// `sources`, of `crates` under `dir`. A crate without a `src/lib.rs`, and a path two of them have, are a panic.
pub(crate) fn read(dir: &Path, crates: &[&str]) -> Sources {
    let mut out = Sources::new();
    let mut held_by = BTreeMap::new();
    for &krate in crates {
        let src = crate_dir(dir, krate).join("src");
        assert!(src.join("lib.rs").is_file(), "{} has no lib.rs", src.display());
        let mut files = Sources::new();
        add(&src, "", &mut files);
        for (path, text) in files {
            let key = match (krate, path.as_str()) {
                ("cityloom_storage", "model.rs") => "cityloom_storage_model/lib.rs".to_string(),
                (_, "lib.rs") => format!("{krate}/lib.rs"),
                _ => path,
            };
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
    if key == "network.rs" {
        return "crates/editor/plugins/map/src/network.rs".to_owned();
    }
    path_in(&crates_dir(), CRATES, key)
}

/// `path`, of `crates` under `dir`.
pub(crate) fn path_in(dir: &Path, crates: &[&str], key: &str) -> String {
    let (krate, rest) = match key.split_once('/') {
        Some(("cityloom_storage_model", "lib.rs")) => (Some("cityloom_storage"), "model.rs"),
        Some((krate, rest)) if crates.contains(&krate) => (Some(krate), rest),
        _ => (crates.iter().copied().find(|krate| crate_dir(dir, krate).join("src").join(key).exists()), key),
    };
    let from_crates = |krate: &str| crate_dir(dir, krate).strip_prefix(dir).map_or_else(|_| krate.to_string(), |folder| folder.display().to_string());
    krate.map_or_else(|| format!("src/{key}"), |krate| format!("crates/{}/src/{rest}", from_crates(krate)))
}

/// The folder of `slice` in each editor crate that has one, for a guard that looks at the folder itself.
pub fn slice_dirs(slice: &str) -> Vec<PathBuf> {
    slice_dirs_in(&crates_dir(), CRATES, slice)
}

/// `slice_dirs`, of `crates` under `dir`.
pub(crate) fn slice_dirs_in(dir: &Path, crates: &[&str], slice: &str) -> Vec<PathBuf> {
    crates.iter().map(|krate| crate_dir(dir, krate).join("src").join(slice)).filter(|folder| folder.is_dir()).collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::layer_guard::SLICES;

    /// Each crate under `dir`, the workspace's `crates/`: its folder's name and its folder. A crate is a folder with a
    /// `BUILD.bazel`; one without groups crates (`crates/streets/`).
    fn crates_under(dir: &Path) -> Vec<(String, PathBuf)> {
        let mut out = Vec::new();
        for entry in std::fs::read_dir(dir).into_iter().flatten() {
            let krate = entry.unwrap().path();
            if krate.join("BUILD.bazel").is_file() {
                out.push((krate.file_name().unwrap().to_str().unwrap().to_string(), krate));
            } else if krate.is_dir() {
                out.extend(crates_under(&krate));
            }
        }
        out
    }

    /// The strings of the list that `text`, a `.bzl` file, gives `name` at its top level: one string to a line, as
    /// buildifier writes them.
    fn starlark_list(text: &str, name: &str) -> Vec<String> {
        let opening = format!("{name} = [");
        let mut lines = text.lines().skip_while(|line| *line != opening);
        assert!(lines.next().is_some(), "no list {name}");
        let mut out = Vec::new();
        for line in lines.map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')) {
            if line == "]" {
                return out;
            }
            let item = line.strip_suffix(',').unwrap_or(line);
            let item = item.strip_prefix('"').and_then(|item| item.strip_suffix('"'));
            out.push(item.unwrap_or_else(|| panic!("{name}: cannot read the line {line}")).to_string());
        }
        panic!("the list {name} does not end");
    }

    /// `starlark_list` for a dict of strings: one `"key": "value",` to a line.
    fn starlark_dict(text: &str, name: &str) -> BTreeMap<String, String> {
        let opening = format!("{name} = {{");
        let mut lines = text.lines().skip_while(|line| *line != opening);
        assert!(lines.next().is_some(), "no dict {name}");
        let mut out = BTreeMap::new();
        for line in lines.map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')) {
            if line == "}" {
                return out;
            }
            let item = line.strip_suffix(',').unwrap_or(line);
            let quoted = |text: &str| text.strip_prefix('"').and_then(|text| text.strip_suffix('"')).map(str::to_string);
            let entry = item.split_once(": ").and_then(|(key, value)| quoted(key).zip(quoted(value)));
            let (key, value) = entry.unwrap_or_else(|| panic!("{name}: cannot read the line {line}"));
            out.insert(key, value);
        }
        panic!("the dict {name} does not end");
    }

    /// `bazel/slices.bzl`, the rules of which crate may depend on which.
    fn slices_bzl() -> String {
        let path = crates_dir().join("../bazel/slices.bzl");
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    #[test]
    fn the_guards_see_every_editor_crate() {
        assert_eq!(CRATES, starlark_list(&slices_bzl(), "EDITOR_CRATES"), "CRATES against EDITOR_CRATES of bazel/slices.bzl");
        let sources = sources();
        assert!(sources.len() >= 344, "only {} files of the editor crates are read", sources.len());
    }

    #[test]
    fn the_layer_guard_knows_every_slice() {
        let mut slices = starlark_list(&slices_bzl(), "ORDER");
        slices.sort();
        assert_eq!(SLICES, slices);
    }

    #[test]
    fn a_list_of_a_bzl_file_is_read_line_by_line() {
        let text = "\"\"\"ORDER = [\"\"\"\nOTHER = [\n    \"c\",\n]\nORDER = [\n    # \"not this\"\n    \"a\",\n\n    \"b\"\n]\n";
        assert_eq!(starlark_list(text, "ORDER"), ["a", "b"]);
    }

    #[test]
    fn a_dict_of_a_bzl_file_is_read_line_by_line() {
        let text = "OTHER = {\n    \"c\": \"d\",\n}\nPLUGINS = {\n    # \"not\": \"this\",\n    \"a\": \"x\",\n\n    \"b\": \"y\"\n}\n";
        assert_eq!(starlark_dict(text, "PLUGINS"), BTreeMap::from([("a".into(), "x".into()), ("b".into(), "y".into())]));
    }

    #[test]
    fn the_crate_rules_give_each_plugin_the_kind_it_declares() {
        let declared: BTreeMap<String, String> = crate::plugins().iter().map(|p| (p.id().to_string(), p.kind().listed())).collect();
        assert_eq!(starlark_dict(&slices_bzl(), "PLUGINS"), declared, "PLUGINS of bazel/slices.bzl against what the registry's plugins declare");
    }

    #[test]
    #[should_panic(expected = "cannot read the line")]
    fn a_list_written_otherwise_is_a_panic() {
        starlark_list("ORDER = [\n    \"a\", \"b\",\n    other,\n]\n", "ORDER");
    }

    /// Whether the crate name `name` is a utility's or a slice's: `cityloom_util_*`, or `cityloom_<slice in ORDER>`, or
    /// either's model crate, a `-` read as a `_`, as Rust names the crate.
    fn is_the_editor_s_name(name: &str) -> bool {
        name.replace('-', "_").strip_prefix("cityloom_").is_some_and(|name| {
            let slice = name.strip_suffix("_model").or_else(|| name.strip_suffix("_map")).unwrap_or(name);
            slice.starts_with("util_") || SLICES.contains(&slice)
        })
    }

    /// The crates under `dir` that are not among the editor's `editors` but look it: named as a utility's or a slice's
    /// crate is, or with words of their own (`src/*/i18n/`). Sorted. One that depends on an editor crate is refused by
    /// Bazel (bazel/slices.bzl).
    fn unmarked_editor_crates(dir: &Path, editors: &[&str]) -> Vec<String> {
        let entries = |dir: &Path| std::fs::read_dir(dir).into_iter().flatten().map(|entry| entry.unwrap().path());
        let mut unmarked: Vec<String> = crates_under(dir)
            .into_iter()
            .filter(|(name, krate)| {
                !editors.iter().any(|editor| crate_dir(dir, editor) == *krate)
                    && (is_the_editor_s_name(name) || entries(&krate.join("src")).any(|slice| slice.join("i18n").is_dir()))
            })
            .map(|(name, _)| name)
            .collect();
        unmarked.sort();
        unmarked
    }

    #[test]
    fn no_crate_that_is_part_of_the_editor_goes_unmarked() {
        assert_eq!(unmarked_editor_crates(&crates_dir(), CRATES), Vec::<String>::new(), "add these to CRATES and to EDITOR_CRATES of bazel/slices.bzl");
    }

    #[test]
    fn a_model_crate_is_named_as_the_editor_s() {
        assert!(is_the_editor_s_name("cityloom_street_map"));
        assert!(is_the_editor_s_name("cityloom_street_model") && is_the_editor_s_name("cityloom_util_ports_model"));
        assert!(!is_the_editor_s_name("cityloom_records_model") && !is_the_editor_s_name("cityloom_transitmodel"));
    }

    #[test]
    fn an_unmarked_crate_with_words_is_found() {
        let dir = crates_with(
            "unmarked",
            &[
                ("cityloom_editor/BUILD.bazel", ""),
                ("cityloom_editor/src/street/i18n/en.ftl", ""),
                ("worded/BUILD.bazel", ""),
                ("worded/src/sync/i18n/en.ftl", ""),
                ("wordless/BUILD.bazel", ""),
                ("wordless/src/sync/store.rs", ""),
                ("group/deep_worded/BUILD.bazel", ""),
                ("group/deep_worded/src/sync/i18n/en.ftl", ""),
            ],
        );
        assert_eq!(unmarked_editor_crates(&dir, &["cityloom_editor"]), ["deep_worded", "worded"]);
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
    fn a_crate_named_for_a_utility_or_a_slice_is_part_of_the_editor() {
        let names = [
            "cityloom_util_browser",
            "cityloom_street",
            "cityloom_city",
            "group/cityloom_map",
            "cityloom_report",
            "cityloom_streetmodel_builder",
            "street",
            "cityloom-junction",
            "cityloom-report",
        ];
        let files: Vec<String> = names.iter().map(|name| format!("{name}/BUILD.bazel")).collect();
        let dir = crates_with("named", &files.iter().map(|file| (file.as_str(), "")).collect::<Vec<_>>());
        let expected = ["cityloom-junction", "cityloom_map", "cityloom_street", "cityloom_util_browser"];
        assert_eq!(unmarked_editor_crates(&dir, &["cityloom_city"]), expected);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
