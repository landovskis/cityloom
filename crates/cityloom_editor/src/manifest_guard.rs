//! What each editor crate's `Cargo.toml` may name. The compiler refuses only a cycle, so this holds the rest of the
//! crate split: a slice's crate depends on another's only where `DEPENDS` lists it, with the reason, and never on one
//! that is not before it in `dependency_guard::ORDER`. `cityloom_shared` is under all of them: any may depend on it, and
//! it depends on none. `cityloom_editor`, the composition root, is over all of them and may depend on any. A
//! dependency for the tests is held as any other is, except a crate's on itself.
//!
//! A `testing` feature opens what a crate keeps private, and Leptos's `ssr` puts a server's rendering in what is
//! shipped, so only the tests may turn either on: not a dependency of the crate or of its build, and not a feature of
//! its own other than `testing`. And every editor crate asks for the same `wasm-bindgen`.
//!
//! Cargo turns a feature on for a crate if anything in the build asks for it, so the rule on `testing` and `ssr` holds for
//! every crate of the workspace that an editor crate is shipped with: what it depends on, or builds with, and what those
//! do. None of them may depend on an editor crate. A crate from a registry or a git
//! repository is not read; one named by a path and not found under `crates/` is a fault.
//!
//! The manifests are read with a TOML parser, `[workspace.dependencies]` standing for `workspace = true`. What it cannot
//! make out is a fault, not a pass.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use toml::{Table, Value};

use crate::dependency_guard::ORDER;
use crate::guard_sources::tests::crates_under;
use crate::guard_sources::{CRATES, crates_dir};

/// A slice's crate that another's may depend on.
struct Dependency {
    of: &'static str,
    on: &'static str,
    why: &'static str,
}

/// The dependencies between the slices' crates, by slice names: stage 3 adds one with each crate it moves.
const DEPENDS: &[Dependency] = &[
    Dependency { of: "shell", on: "sync", why: "The shell builds the sync's view-model over the record sources it is handed." },
    Dependency {
        of: "standards",
        on: "sync",
        why: "A project's standards profile is a record that syncs: it is marked, and the sync reads it through `records`.",
    },
    Dependency { of: "street", on: "shell", why: "The street page mounts the shell around itself, and its view-model is the shell's target." },
    Dependency { of: "street", on: "standards", why: "A street's checks, and the widths its pieces may take, follow the figures of the standards in force." },
    Dependency { of: "street", on: "sync", why: "The street's view-model reloads a street that a sync has changed." },
    Dependency { of: "junction", on: "shell", why: "The junction page mounts the shell around itself, and its view-model is the shell's target." },
    Dependency { of: "junction", on: "standards", why: "A junction's checks follow the figures of the standards in force." },
    Dependency { of: "junction", on: "street", why: "A junction is made of the streets that meet at it: its model reads each arm's street." },
    Dependency { of: "junction", on: "sync", why: "The junction's view-model reloads a junction that a sync has changed." },
    Dependency { of: "city", on: "junction", why: "A city keeps its junctions' designs, and its binding is the junction page's home." },
    Dependency { of: "city", on: "standards", why: "A city's junctions are laid out by the built-in figures, whatever the profile in force." },
    Dependency { of: "city", on: "street", why: "A city keeps its streets' designs, and its binding is the street page's home." },
    Dependency { of: "city", on: "sync", why: "A city's edits are records that sync: each is marked, and the sync reads them through `records`." },
    Dependency { of: "restriction", on: "city", why: "A rule checks the streets of the city, placed by the city's projection." },
    Dependency { of: "restriction", on: "street", why: "A rule checks each street's design, and is the street page's check of the areas a street lies in." },
    Dependency { of: "restriction", on: "sync", why: "A rule is a record that syncs: it is marked, and the sync reads it through `records`." },
    Dependency { of: "presentation", on: "city", why: "A step is a street or a junction of the city, named and drawn from it." },
    Dependency { of: "presentation", on: "junction", why: "A junction step shows the junction's figure." },
    Dependency { of: "presentation", on: "street", why: "A street step shows the street's figures where no map can be drawn, and words its pieces." },
    Dependency {
        of: "presentation",
        on: "sync",
        why: "The presentation and its photos are records that sync: each is marked, and the sync reads them through `records`.",
    },
    Dependency { of: "timeline", on: "city", why: "A milestone is a snapshot of the city's edits, read from their store and restored to it." },
    Dependency { of: "timeline", on: "restriction", why: "A milestone holds the rules as well as the designs." },
    Dependency { of: "timeline", on: "standards", why: "A milestone records the standards profile it was made under." },
    Dependency { of: "timeline", on: "sync", why: "Milestones are records that sync: each is marked, and the sync reads them through `records`." },
    Dependency { of: "place", on: "city", why: "The roads got for a place are kept in the city's store." },
    Dependency {
        of: "project",
        on: "city",
        why: "A project's area, streets and edits are the city's documents: the project lists them, moves and deletes them.",
    },
    Dependency {
        of: "project",
        on: "place",
        why: "A new project's place is chosen from those the place slice finds, and its roads are got through that slice's loader.",
    },
    Dependency { of: "project", on: "presentation", why: "A project's presentation is among its records, which deleting it blanks and a copy takes." },
    Dependency { of: "project", on: "restriction", why: "A project's rules are among its records." },
    Dependency { of: "project", on: "shell", why: "The projects are what the shell asks about the page's own: they implement its port." },
    Dependency { of: "project", on: "standards", why: "A project's standards profile is one of its records." },
    Dependency { of: "project", on: "sync", why: "Projects are records that sync: each is marked, and the sync reads them through `records`." },
    Dependency { of: "project", on: "timeline", why: "A project's milestones are among its records." },
    Dependency { of: "archive", on: "city", why: "An archive carries the city's edits, and is read into its store." },
    Dependency { of: "archive", on: "presentation", why: "A presentation and its photos travel with the design." },
    Dependency { of: "archive", on: "project", why: "The archive is of the project the page is opened in, whose record names its area." },
    Dependency { of: "archive", on: "restriction", why: "An archive carries the rules with the designs." },
    Dependency { of: "archive", on: "shell", why: "The archive is what the shell's Share menu exports with: it implements the shell's port." },
    Dependency { of: "archive", on: "standards", why: "A project's standards profile travels with its design." },
    Dependency { of: "archive", on: "sync", why: "What an import writes is marked to sync." },
    Dependency { of: "share", on: "archive", why: "A shared design is read as an archive's edits and rules are." },
    Dependency { of: "share", on: "city", why: "A shared design carries the city's edits." },
    Dependency { of: "share", on: "presentation", why: "A presentation and its photos travel with the design." },
    Dependency { of: "share", on: "project", why: "A shared design opens as a copy the project slice keeps, and a project's links end before it does." },
    Dependency { of: "share", on: "restriction", why: "A shared design carries the rules with the designs." },
    Dependency { of: "share", on: "standards", why: "A project's standards profile travels with its design." },
    Dependency { of: "share", on: "sync", why: "A link's times are stamped as the sync's are." },
    Dependency { of: "account", on: "archive", why: "The account page mounts the archive panel." },
    Dependency { of: "account", on: "shell", why: "The account page mounts the shell around itself." },
    Dependency { of: "account", on: "sync", why: "The account's choice of where the work is kept starts and stops the sync, through its hub." },
    Dependency { of: "map", on: "city", why: "The map draws the city, and reaches its documents and projection." },
    Dependency { of: "map", on: "junction", why: "The map words the junctions' checks, and its report draws the junctions' figures." },
    Dependency { of: "map", on: "place", why: "The map page asks for the roads around its place, and shows why there are none." },
    Dependency { of: "map", on: "presentation", why: "The presentation's plan is painted as the map draws a place: the map implements the port." },
    Dependency { of: "map", on: "project", why: "The map asks which project a page is opened in, and that project's area." },
    Dependency { of: "map", on: "restriction", why: "The map declares the area rules, draws their outlines and tints the streets that break them." },
    Dependency { of: "map", on: "shell", why: "The map page mounts the shell around itself, and its view-model is the shell's target." },
    Dependency { of: "map", on: "standards", why: "The map activates the standards profile and judges designs by it." },
    Dependency { of: "map", on: "street", why: "The map words the streets' checks, and its report draws the streets' figures." },
];

/// The features only the tests may turn on: what opens a crate's private parts, and Leptos's server-side rendering.
const TEST_FEATURES: &[&str] = &["testing", "ssr"];

/// What is wrong with the manifests of `crates`, each by its name under `crates/`, in a workspace whose root manifest is
/// `workspace`.
fn faults(workspace: &str, crates: &[(&str, &str)], depends: &[Dependency]) -> Vec<String> {
    let inherited = match workspace_dependencies(workspace) {
        Ok(inherited) => inherited,
        Err(fault) => return vec![fault],
    };
    let mut faults = Vec::new();
    let mut used = vec![false; depends.len()];
    // Each `wasm-bindgen` requirement, and the crates that ask for it.
    let mut bindgen: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
    for &(krate, text) in crates {
        let manifest = match toml::from_str::<Table>(text) {
            Ok(manifest) => manifest,
            Err(error) => {
                faults.push(format!("{krate}: its manifest is not TOML: {error}"));
                continue;
            }
        };
        let mut found = BTreeSet::new();
        if manifest.get("package").and_then(|package| package.get("name")).and_then(Value::as_str) != Some(krate) {
            found.insert("its package has another name".to_string());
        }
        let slice = slice_of(krate).filter(|slice| rank(slice).is_some());
        if slice.is_none() {
            found.insert("not named for a slice of ORDER, shared or editor".to_string());
        }
        for dependency in declared(&manifest, &inherited, &mut found) {
            turned_on(&dependency, &mut found);
            let Declared { package, version, .. } = dependency;
            if package == "wasm-bindgen" {
                match version {
                    Some(version) => {
                        bindgen.entry(version).or_default().insert(krate);
                    }
                    None => {
                        found.insert("cannot read the version of wasm-bindgen".to_string());
                    }
                }
            }
            // The crates of no slice, the model's and the like, are any crate's to use.
            let (Some(of), Some(on)) = (slice, slice_of(&package)) else { continue };
            let Some(below) = rank(on) else { continue };
            if of == on || of == "editor" {
                continue;
            }
            for (entry, used) in depends.iter().zip(&mut used) {
                *used |= entry.of == of && entry.on == on && of != "shared" && on != "shared";
            }
            if of == "shared" {
                found.insert(format!("depends on {package}, and depends on no slice"));
            } else if rank(of).is_some_and(|own| below >= own) {
                found.insert(format!("depends on {package}, which is not below it"));
            } else if on != "shared" && !depends.iter().any(|entry| entry.of == of && entry.on == on) {
                found.insert(format!("depends on {package}, which DEPENDS does not list"));
            }
        }
        own_test_features(&manifest, &mut found);
        faults.extend(found.into_iter().map(|fault| format!("{krate}: {fault}")));
    }
    for (&Dependency { of, on, why }, used) in depends.iter().zip(used) {
        if why.trim().is_empty() {
            faults.push(format!("DEPENDS: {of} on {on} gives no reason"));
        }
        if !used {
            faults.push(format!("DEPENDS: {of} on {on} is in no manifest"));
        }
    }
    if bindgen.len() > 1 {
        let asked: Vec<String> =
            bindgen.into_iter().map(|(version, crates)| format!("{version} ({})", crates.into_iter().collect::<Vec<_>>().join(", "))).collect();
        faults.push(format!("wasm-bindgen is asked for as {}", asked.join(" and ")));
    }
    faults
}

/// `[workspace.dependencies]` of the root manifest `workspace`.
fn workspace_dependencies(workspace: &str) -> Result<Table, String> {
    let root = toml::from_str::<Table>(workspace).map_err(|error| format!("the workspace: its manifest is not TOML: {error}"))?;
    Ok(root.get("workspace").and_then(|workspace| workspace.get("dependencies")).and_then(Value::as_table).cloned().unwrap_or_default())
}

/// Adds to `found` the test features that `dependency` turns on, unless it is for the tests.
fn turned_on(Declared { package, features, for_tests, .. }: &Declared, found: &mut BTreeSet<String>) {
    for feature in features.iter().filter(|feature| !for_tests && TEST_FEATURES.contains(&feature.as_str())) {
        found.insert(format!("turns on the {feature} feature of {package} outside [dev-dependencies]"));
    }
}

/// The slice, `shared` or `editor` that the crate `package` is named for, if it is named as such a crate is.
fn slice_of(package: &str) -> Option<&str> {
    package.strip_prefix("cityloom_")
}

/// Where `name` is in the order of the crates, `shared` under every slice and `editor` over them; a name that is none of
/// these has no place.
fn rank(name: &str) -> Option<usize> {
    match name {
        "shared" => Some(0),
        "editor" => Some(ORDER.len() + 1),
        _ => ORDER.iter().position(|slice| *slice == name).map(|at| at + 1),
    }
}

/// A dependency of a manifest.
struct Declared {
    /// The crate it is of, whatever name the manifest gives it.
    package: String,
    features: Vec<String>,
    version: Option<String>,
    path: bool,
    git: bool,
    /// Whether it is in a table of dev-dependencies.
    for_tests: bool,
}

/// Every dependency of `manifest`, in whichever table, `inherited` being the workspace's. What cannot be made out goes
/// to `found`.
fn declared(manifest: &Table, inherited: &Table, found: &mut BTreeSet<String>) -> Vec<Declared> {
    // The top level and each target's hold the same tables, by their names from the manifest's root.
    let mut tables = Vec::new();
    for (key, value) in manifest {
        if key != "target" {
            tables.push((String::new(), key, value));
            continue;
        }
        let Some(targets) = value.as_table() else {
            found.insert("cannot read the table target".to_string());
            continue;
        };
        for (target, of_target) in targets {
            match of_target.as_table() {
                Some(of_target) => tables.extend(of_target.iter().map(|(key, value)| (format!("target.{target}."), key, value))),
                None => {
                    found.insert(format!("cannot read the table target.{target}"));
                }
            }
        }
    }
    let mut out = Vec::new();
    for (under, key, value) in tables {
        let known = matches!(key.as_str(), "dependencies" | "build-dependencies" | "dev-dependencies");
        // In a target's table there is nothing but dependencies.
        if !known && under.is_empty() && !key.contains("dependencies") {
            continue;
        }
        let Some(table) = value.as_table().filter(|_| known) else {
            found.insert(format!("cannot read the table {under}{key}"));
            continue;
        };
        for (name, value) in table {
            match dependency(name, value, inherited, key == "dev-dependencies") {
                Some(dependency) => out.push(dependency),
                None => {
                    found.insert(format!("cannot read the dependency {name}"));
                }
            }
        }
    }
    out
}

/// The dependency written `name = value`, or `None` if that cannot be made out. One with `workspace = true` is the
/// workspace's, with any features of its own added.
fn dependency(name: &str, value: &Value, inherited: &Table, for_tests: bool) -> Option<Declared> {
    let mut out = Declared { package: name.to_string(), features: Vec::new(), version: None, path: false, git: false, for_tests };
    let table = match value {
        Value::String(version) => {
            out.version = Some(version.clone());
            return Some(out);
        }
        Value::Table(table) => table,
        _ => return None,
    };
    if let Some(workspace) = table.get("workspace") {
        // The workspace's own entry cannot inherit, so this goes one step.
        let entry = inherited.get(name).filter(|entry| workspace.as_bool() == Some(true) && entry.get("workspace").is_none())?;
        out = dependency(name, entry, inherited, for_tests)?;
    }
    out.path |= table.contains_key("path");
    out.git |= table.contains_key("git");
    if let Some(package) = table.get("package") {
        out.package = package.as_str()?.to_string();
    }
    if let Some(version) = table.get("version") {
        out.version = Some(version.as_str()?.to_string());
    }
    if let Some(features) = table.get("features") {
        for feature in features.as_array()? {
            out.features.push(feature.as_str()?.to_string());
        }
    }
    Some(out)
}

/// The features of `manifest` other than `testing` that turn a test feature on: a `testing` one, its own or a
/// dependency's, or a dependency's `ssr`.
fn own_test_features(manifest: &Table, found: &mut BTreeSet<String>) {
    let Some(features) = manifest.get("features") else { return };
    let Some(features) = features.as_table() else {
        found.insert("cannot read the table features".to_string());
        return;
    };
    for (feature, items) in features {
        let Some(items) = items.as_array().and_then(|items| items.iter().map(Value::as_str).collect::<Option<Vec<_>>>()) else {
            found.insert(format!("cannot read the feature {feature}"));
            continue;
        };
        let opens = |item: &&str| *item == "testing" || item.rsplit_once('/').is_some_and(|(_, of)| TEST_FEATURES.contains(&of));
        for item in items.into_iter().filter(|item| feature != "testing" && opens(item)) {
            found.insert(format!("the feature {feature} turns on {item}"));
        }
    }
}

/// What is wrong with the crates that are shipped with the editor's `editor` crates, `others` being the workspace's
/// other crates, each by its folder's name.
fn shipped_faults(workspace: &str, editor: &[(&str, &str)], others: &[(&str, &str)]) -> Vec<String> {
    // `faults` says what is wrong with the root's manifest, and with the editor crates' own.
    let Ok(inherited) = workspace_dependencies(workspace) else { return Vec::new() };
    let mut faults = Vec::new();
    let mut by_package = BTreeMap::new();
    for &(folder, text) in others {
        match toml::from_str::<Table>(text) {
            Ok(manifest) => match manifest.get("package").and_then(|package| package.get("name")).and_then(Value::as_str) {
                Some(package) => {
                    by_package.insert(package.to_string(), manifest);
                }
                None => faults.push(format!("{folder}: cannot read its package name")),
            },
            Err(error) => faults.push(format!("{folder}: its manifest is not TOML: {error}")),
        }
    }
    let editors: BTreeSet<&str> = editor.iter().map(|(krate, _)| *krate).collect();
    // The crates still to be looked at, each with its manifest; the editor's, which `faults` holds, first.
    let mut next: Vec<(String, Table)> = editor.iter().filter_map(|&(krate, text)| Some((krate.to_string(), toml::from_str(text).ok()?))).collect();
    // Each crate reached, with what is wrong with it.
    let mut shipped: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    while let Some((krate, manifest)) = next.pop() {
        let own = editors.contains(krate.as_str());
        let mut found = BTreeSet::new();
        let mut unreadable = BTreeSet::new();
        let dependencies = declared(&manifest, &inherited, &mut unreadable);
        if !own {
            found = unreadable;
            own_test_features(&manifest, &mut found);
        }
        for dependency in dependencies {
            if !own {
                turned_on(&dependency, &mut found);
            }
            // A crate from a git repository is not the workspace's, whatever its name.
            if dependency.for_tests || dependency.git {
                continue;
            }
            let package = dependency.package.as_str();
            if editors.contains(package) {
                if !own {
                    found.insert(format!("depends on {package}, an editor crate"));
                }
            } else if let Some(manifest) = by_package.remove(package) {
                shipped.entry(package.to_string()).or_default();
                next.push((package.to_string(), manifest));
            } else if dependency.path && !shipped.contains_key(package) {
                found.insert(format!("depends on {package} by a path, and no crate of crates/ has that name"));
            }
        }
        shipped.entry(krate).or_default().extend(found);
    }
    faults.extend(shipped.into_iter().flat_map(|(krate, found)| found.into_iter().map(move |fault| format!("{krate}: {fault}"))));
    faults
}

/// `faults` of the manifests of `crates` under `dir`, the workspace's `crates/`, and `shipped_faults` of what is shipped
/// with them.
fn broken(dir: &Path, crates: &[&str], depends: &[Dependency]) -> Vec<String> {
    let read = |path: PathBuf| std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let manifests: Vec<(&str, String)> = crates.iter().map(|&krate| (krate, read(dir.join(krate).join("Cargo.toml")))).collect();
    let manifests: Vec<(&str, &str)> = manifests.iter().map(|(krate, text)| (*krate, text.as_str())).collect();
    let workspace = read(dir.join("..").join("Cargo.toml"));
    let others: Vec<(String, PathBuf, String)> = crates_under(dir).into_iter().filter(|(name, ..)| !crates.contains(&name.as_str())).collect();
    let others: Vec<(&str, &str)> = others.iter().map(|(name, _, manifest)| (name.as_str(), manifest.as_str())).collect();
    let mut out = faults(&workspace, &manifests, depends);
    out.extend(shipped_faults(&workspace, &manifests, &others));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guard_sources::tests::crates_with;

    const WORKSPACE: &str = r#"
[workspace.dependencies]
wasm-bindgen = "0.2.130"
renamed = { package = "cityloom_city", path = "crates/cityloom_city" }
cityloom_street = { path = "crates/cityloom_street", features = ["testing"] }
"#;

    /// The manifest of the crate `name`, `rest` after its `[package]` table.
    fn manifest(name: &str, rest: &str) -> String {
        format!("[package]\nname = \"{name}\"\n{rest}")
    }

    /// `faults` of one crate, `cityloom_<slice>`.
    fn of(slice: &str, rest: &str, depends: &[Dependency]) -> Vec<String> {
        let name = format!("cityloom_{slice}");
        faults(WORKSPACE, &[(&name, &manifest(&name, rest))], depends)
    }

    fn listed(of: &'static str, on: &'static str) -> Dependency {
        Dependency { of, on, why: "a reason" }
    }

    /// Each way to write a dependency of a crate on `cityloom_city`.
    const SPELLINGS: &[&str] = &[
        "[dependencies]\ncityloom_city = \"1\"\n",
        "[dependencies]\ncityloom_city = { path = \"../cityloom_city\" }\n",
        "[dependencies]\nother = { package = \"cityloom_city\", path = \"../cityloom_city\" }\n",
        "[dependencies]\nrenamed.workspace = true\n",
        "[dependencies]\nrenamed = { workspace = true }\n",
        "[dependencies.cityloom_city]\npath = \"../cityloom_city\"\n",
        "[dependencies.other]\npackage = \"cityloom_city\"\npath = \"../cityloom_city\"\n",
        "[build-dependencies]\ncityloom_city = \"1\"\n",
        "[dev-dependencies]\ncityloom_city = \"1\"\n",
        "[target.'cfg(unix)'.dependencies]\ncityloom_city = \"1\"\n",
        "[target.'cfg(unix)'.dependencies.cityloom_city]\npath = \"..\"\n",
        "[target.wasm32-unknown-unknown.dev-dependencies]\ncityloom_city = \"1\"\n",
        "dependencies.cityloom_city.path = \"..\"\n",
    ];

    /// `spelling` with the package's table before it, or after it for one that must be at the manifest's top.
    fn spelled(name: &str, spelling: &str) -> String {
        if spelling.starts_with('[') { manifest(name, spelling) } else { format!("{spelling}{}", manifest(name, "")) }
    }

    #[test]
    fn a_dependency_on_a_slice_is_listed_however_it_is_written() {
        for spelling in SPELLINGS {
            let crates = [("cityloom_place", spelled("cityloom_place", spelling))];
            let crates: Vec<(&str, &str)> = crates.iter().map(|(name, text)| (*name, text.as_str())).collect();
            assert_eq!(faults(WORKSPACE, &crates, &[]), ["cityloom_place: depends on cityloom_city, which DEPENDS does not list"], "{spelling}");
            assert_eq!(faults(WORKSPACE, &crates, &[listed("place", "city")]), Vec::<String>::new(), "{spelling}");
        }
    }

    #[test]
    fn a_dependency_up_the_order_fails_even_when_listed() {
        for (slice, on) in [("street", "city"), ("city", "editor")] {
            let found = of(slice, &format!("[dependencies]\ncityloom_{on} = \"1\"\n"), &[listed(slice, on)]);
            assert_eq!(found, [format!("cityloom_{slice}: depends on cityloom_{on}, which is not below it")]);
        }
    }

    #[test]
    fn a_crate_may_depend_on_itself_for_its_tests() {
        let own = "[dev-dependencies]\ncityloom_city = { path = \".\", features = [\"testing\"] }\n";
        assert_eq!(of("city", own, &[]), Vec::<String>::new());
    }

    #[test]
    fn a_blank_reason_fails() {
        let blank = Dependency { of: "place", on: "city", why: " " };
        assert_eq!(of("place", "[dependencies]\ncityloom_city = \"1\"\n", &[blank]), ["DEPENDS: place on city gives no reason"]);
    }

    #[test]
    fn an_entry_no_manifest_has_fails() {
        assert_eq!(of("place", "", &[listed("place", "city")]), ["DEPENDS: place on city is in no manifest"]);
        assert_eq!(of("place", "[dependencies]\ncityloom_shared = \"1\"\n", &[listed("place", "shared")]), ["DEPENDS: place on shared is in no manifest"]);
    }

    #[test]
    fn the_composition_root_may_depend_on_any_slice() {
        let all: String = ORDER.iter().chain(&["shared"]).map(|slice| format!("cityloom_{slice} = \"1\"\n")).collect();
        assert_eq!(of("editor", &format!("[dependencies]\n{all}"), &[]), Vec::<String>::new());
    }

    #[test]
    fn every_slice_may_depend_on_shared_which_depends_on_none() {
        assert_eq!(
            of("sync", "[dependencies]\ncityloom_shared = \"1\"\ncityloom_streetsmodel = \"1\"\ncityloom_report_pdf = \"1\"\n", &[]),
            Vec::<String>::new()
        );
        for on in ["sync", "editor"] {
            let found = of("shared", &format!("[dependencies]\ncityloom_{on} = \"1\"\n"), &[listed("shared", on)]);
            assert_eq!(
                found,
                [format!("cityloom_shared: depends on cityloom_{on}, and depends on no slice"), format!("DEPENDS: shared on {on} is in no manifest")]
            );
        }
    }

    #[test]
    fn an_editor_crate_is_a_slice_shared_or_the_root() {
        assert_eq!(of("records", "", &[]), ["cityloom_records: not named for a slice of ORDER, shared or editor"]);
        let other = manifest("cityloom_city", "");
        assert_eq!(faults(WORKSPACE, &[("cityloom_street", &other)], &[]), ["cityloom_street: its package has another name"]);
    }

    #[test]
    fn a_testing_feature_is_for_the_tests_alone() {
        let on = "cityloom_shared: turns on the testing feature of cityloom_shared outside [dev-dependencies]";
        for rest in [
            "[dependencies]\ncityloom_shared = { path = \"..\", features = [\"testing\"] }\n",
            "[dependencies]\ncityloom_shared = { path = \"..\", features = [\n    \"a\",\n    'testing',\n] }\n",
            "[dependencies.cityloom_shared]\npath = \"..\"\nfeatures = [\"testing\"]\n",
            "[dependencies]\nother = { package = \"cityloom_shared\", features = [\"testing\"] }\n",
            "[build-dependencies]\ncityloom_shared = { features = [\"testing\"] }\n",
            "[target.'cfg(unix)'.dependencies]\ncityloom_shared = { features = [\"testing\"] }\n",
        ] {
            assert_eq!(of("sync", rest, &[]), [on.replacen("cityloom_shared", "cityloom_sync", 1)], "{rest}");
        }
        assert_eq!(
            of("place", "[dependencies]\ncityloom_street.workspace = true\n", &[listed("place", "street")]),
            ["cityloom_place: turns on the testing feature of cityloom_street outside [dev-dependencies]"]
        );
        for (rest, feature, item) in [
            ("[features]\ndefault = [\"testing\"]\ntesting = []\n", "default", "testing"),
            ("[features]\ntesting = []\nextra = [\"testing\"]\n", "extra", "testing"),
            ("[features]\ndefault = [\"cityloom_shared/testing\"]\n", "default", "cityloom_shared/testing"),
            ("[features]\nextra = [\"cityloom_shared?/testing\"]\n", "extra", "cityloom_shared?/testing"),
        ] {
            assert_eq!(of("sync", rest, &[]), [format!("cityloom_sync: the feature {feature} turns on {item}")], "{rest}");
        }
        for rest in [
            "[dev-dependencies]\ncityloom_shared = { path = \"..\", features = [\"testing\"] }\n",
            "[target.'cfg(unix)'.dev-dependencies]\ncityloom_shared = { features = [\"testing\"] }\n",
            "[features]\ntesting = [\"cityloom_shared/testing\"]\ndefault = [\"web\"]\nweb = []\n",
        ] {
            assert_eq!(of("sync", rest, &[]), Vec::<String>::new(), "{rest}");
        }
    }

    #[test]
    fn server_side_rendering_is_for_the_tests_alone() {
        let fault = "cityloom_sync: turns on the ssr feature of leptos outside [dev-dependencies]";
        for rest in [
            "[dependencies]\nleptos = { version = \"1\", features = [\"csr\", \"ssr\"] }\n",
            "[dependencies.leptos]\nfeatures = [\"ssr\"]\n",
            "[dependencies]\nother = { package = \"leptos\", features = [\"ssr\"] }\n",
            "[build-dependencies]\nleptos = { features = [\"ssr\"] }\n",
            "[target.'cfg(unix)'.dependencies]\nleptos = { features = [\"ssr\"] }\n",
        ] {
            assert_eq!(of("sync", rest, &[]), [fault], "{rest}");
        }
        let workspace = "[workspace.dependencies]\nleptos = { version = \"1\", features = [\"ssr\"] }\n";
        let inherits = manifest("cityloom_sync", "[dependencies]\nleptos.workspace = true\n");
        assert_eq!(faults(workspace, &[("cityloom_sync", &inherits)], &[]), [fault]);
        for (rest, feature, item) in
            [("[features]\ndefault = [\"leptos/ssr\"]\n", "default", "leptos/ssr"), ("[features]\nextra = [\"leptos?/ssr\"]\n", "extra", "leptos?/ssr")]
        {
            assert_eq!(of("sync", rest, &[]), [format!("cityloom_sync: the feature {feature} turns on {item}")], "{rest}");
        }
        for rest in ["[dev-dependencies]\nleptos = { features = [\"ssr\"] }\n", "[features]\ntesting = [\"leptos/ssr\"]\n"] {
            assert_eq!(of("sync", rest, &[]), Vec::<String>::new(), "{rest}");
        }
    }

    /// `shipped_faults` with `cityloom_editor`'s manifest ending in `editor`, beside the crates `others`, each with the
    /// rest of its manifest.
    fn shipped(editor: &str, others: &[(&str, &str)]) -> Vec<String> {
        let editor = manifest("cityloom_editor", editor);
        let others: Vec<(&str, String)> = others.iter().map(|&(name, rest)| (name, manifest(name, rest))).collect();
        let others: Vec<(&str, &str)> = others.iter().map(|(name, text)| (*name, text.as_str())).collect();
        shipped_faults(WORKSPACE, &[("cityloom_editor", &editor)], &others)
    }

    const SSR: &str = "[dependencies]\nleptos = { version = \"1\", features = [\"ssr\"] }\n";

    #[test]
    fn what_ships_with_the_editor_turns_on_no_test_feature() {
        let ssr = "model: turns on the ssr feature of leptos outside [dev-dependencies]";
        for editor in [
            "[dependencies]\nmodel = { path = \"../model\" }\n",
            "[dependencies]\nother = { package = \"model\", path = \"../model\" }\n",
            "[build-dependencies]\nmodel.path = \"../model\"\n",
            "[target.'cfg(unix)'.dependencies.model]\npath = \"../model\"\n",
        ] {
            assert_eq!(shipped(editor, &[("model", SSR)]), [ssr], "{editor}");
        }
        let editor = "[dependencies]\nupper = { path = \"../upper\" }\n";
        let upper = "[build-dependencies]\nlower = { path = \"../lower\" }\n[dependencies]\nupper = { path = \".\" }\n";
        let lower = "[features]\ndefault = [\"cityloom_city/testing\"]\n[dependencies]\nrenamed.workspace = true\n";
        let city = "[dependencies]\nupper = { path = \"../upper\" }\nleptos = { features = [\"testing\"] }\n";
        assert_eq!(
            shipped(editor, &[("cityloom_city", city), ("lower", lower), ("upper", upper)]),
            ["cityloom_city: turns on the testing feature of leptos outside [dev-dependencies]", "lower: the feature default turns on cityloom_city/testing",]
        );
    }

    #[test]
    fn what_does_not_ship_with_the_editor_is_left_alone() {
        for editor in ["", "[dev-dependencies]\nmodel = { path = \"../model\" }\n", "[dependencies]\nmodel = { git = \"https://example.com/model\" }\n"] {
            assert_eq!(shipped(editor, &[("model", SSR)]), Vec::<String>::new(), "{editor}");
        }
        let server = "[dependencies]\ncityloom_editor = { path = \"../cityloom_editor\" }\n";
        let model = "[dev-dependencies]\ncityloom_editor = { path = \"../cityloom_editor\" }\nserver = { path = \"../server\" }\n";
        assert_eq!(shipped("[dependencies]\nmodel = { path = \"../model\" }\n", &[("model", model), ("server", server)]), Vec::<String>::new());
    }

    #[test]
    fn what_ships_with_the_editor_does_not_depend_on_it() {
        let editor = "[dependencies]\nmodel = { path = \"../model\" }\n";
        for model in [
            "[dependencies]\ncityloom_editor = { path = \"../cityloom_editor\" }\n",
            "[build-dependencies]\nother = { package = \"cityloom_editor\", path = \"..\" }\n",
        ] {
            assert_eq!(shipped(editor, &[("model", model)]), ["model: depends on cityloom_editor, an editor crate"], "{model}");
        }
    }

    #[test]
    fn a_shipped_crate_that_cannot_be_read_is_a_fault() {
        let editor = "[dependencies]\nmodel = { path = \"../model\" }\n";
        assert_eq!(shipped(editor, &[]), ["cityloom_editor: depends on model by a path, and no crate of crates/ has that name"]);
        assert_eq!(shipped(editor, &[("model", "[dependencies]\na = 1\n")]), ["model: cannot read the dependency a"]);
        let editor = manifest("cityloom_editor", "");
        for (broken, fault) in [("[package\n", "broken: its manifest is not TOML"), ("[workspace]\n", "broken: cannot read its package name")] {
            let found = shipped_faults(WORKSPACE, &[("cityloom_editor", &editor)], &[("broken", broken)]);
            assert!(found.len() == 1 && found[0].starts_with(fault), "{broken}: {found:?}");
        }
    }

    #[test]
    fn two_editor_crates_ask_for_the_same_wasm_bindgen() {
        let both = |upper: &str, lower: &str| {
            let (upper, lower) = (manifest("cityloom_editor", upper), manifest("cityloom_sync", lower));
            faults(WORKSPACE, &[("cityloom_editor", &upper), ("cityloom_sync", &lower)], &[])
        };
        let new = "[dependencies]\nwasm-bindgen = \"0.2.130\"\n";
        for same in [new, "[dependencies]\nwasm-bindgen.workspace = true\n", "[dev-dependencies]\nwasm-bindgen = { version = \"0.2.130\" }\n"] {
            assert_eq!(both(new, same), Vec::<String>::new(), "{same}");
        }
        for other in [
            "[dependencies]\nwasm-bindgen = \"0.2.129\"\n",
            "[dependencies.wasm-bindgen]\nversion = \"0.2.129\"\n",
            "[target.'cfg(unix)'.dependencies]\nbindgen = { package = \"wasm-bindgen\", version = \"0.2.129\" }\n",
        ] {
            assert_eq!(both(new, other), ["wasm-bindgen is asked for as 0.2.129 (cityloom_sync) and 0.2.130 (cityloom_editor)"], "{other}");
        }
    }

    #[test]
    fn what_cannot_be_read_is_a_fault() {
        for (rest, fault) in [
            ("[dependencies\n", "its manifest is not TOML"),
            ("[dependencies]\ncityloom_city = 1\n", "cannot read the dependency cityloom_city"),
            ("[dependencies]\nmissing.workspace = true\n", "cannot read the dependency missing"),
            ("[dependencies]\na = { workspace = false }\n", "cannot read the dependency a"),
            ("[dependencies]\na = { package = 1 }\n", "cannot read the dependency a"),
            ("[dependencies]\na = { features = \"testing\" }\n", "cannot read the dependency a"),
            ("[dependencies]\na = { features = [1] }\n", "cannot read the dependency a"),
            ("[dependencies]\nwasm-bindgen = { git = \"x\" }\n", "cannot read the version of wasm-bindgen"),
            ("[dev_dependencies]\n", "cannot read the table dev_dependencies"),
            ("[target.'cfg(unix)'.rustflags]\n", "cannot read the table target.cfg(unix).rustflags"),
            ("[features]\ndefault = \"testing\"\n", "cannot read the feature default"),
        ] {
            let found = of("sync", rest, &[]);
            assert!(found.len() == 1 && found[0].starts_with(&format!("cityloom_sync: {fault}")), "{rest}: {found:?}");
        }
        let manifest = manifest("cityloom_sync", "");
        let found = faults("[workspace", &[("cityloom_sync", &manifest)], &[]);
        assert!(found.len() == 1 && found[0].starts_with("the workspace: its manifest is not TOML"), "{found:?}");
    }

    #[test]
    fn the_editor_crates_name_only_what_they_may() {
        assert_eq!(broken(&crates_dir(), CRATES, DEPENDS), Vec::<String>::new());
    }

    #[test]
    fn the_manifests_are_read_from_disk() {
        let marked = manifest("cityloom_place", "[dependencies]\nrenamed.workspace = true\nmodel = { path = \"../group/model\" }\n");
        let city = manifest("cityloom_city", "");
        let model = manifest("model", SSR);
        let dir = crates_with(
            "manifests",
            &[
                ("Cargo.toml", WORKSPACE),
                ("crates/cityloom_place/Cargo.toml", &marked),
                ("crates/cityloom_city/Cargo.toml", &city),
                ("crates/group/model/Cargo.toml", &model),
            ],
        );
        assert_eq!(
            broken(&dir.join("crates"), &["cityloom_place"], &[]),
            ["cityloom_place: depends on cityloom_city, which DEPENDS does not list", "model: turns on the ssr feature of leptos outside [dev-dependencies]",]
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
