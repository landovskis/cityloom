# Plugin Type Contracts Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A library for each plugin type, page plugin and map plugin, each defining its contract, implemented by the features.

**Architecture:** `cityloom_plugin` keeps what every plugin has. `cityloom_page_plugin` adds `PagePlugin: Plugin`, `cityloom_map_plugin` adds `MapPlugin: PagePlugin`. `cityloom_editor` lists the implementers beside `PLUGINS`.

**Tech Stack:** Rust, Bazel (`bazel/crate.bzl` macros), no new third-party crate.

**Spec:** `Documentation/superpowers/specs/2026-12-30-plugin-type-contracts-design.md`

## Global Constraints

- No new WebAssembly module, no change to what any page shows or loads, no contract for other kinds of plugin.
- Folders `crates/editor/plugins/page` and `crates/editor/plugins/map`, crates `cityloom_page_plugin` and `cityloom_map_plugin`, each with a `RENAMED_FOLDERS` entry in `bazel/slices.bzl`.
- The two libraries are not editor crates: nothing is added to `ORDER`, `EDITOR_CRATES` or `PLUGINS` of `slices.bzl`.
- Test first. `just format` before each commit. Run `/verify` before committing, as far as the user wants it: they asked for no browser tests on the last change.
- Commit messages end with the attribution line of the session.
- Host tests need `DATABASE_URL` (`just db`, `just db-stop` after).

## Review Focus

- A feature implements a contract and is left out of the list: the count test of Task 1 and Task 2 must fail.
- A map plugin left out of the page plugins: Task 2's subset test.
- A map page opened with `?project=…&view=1`: still its plugin's tools (existing test in `across/category_pages.rs`).
- A map plugin of a kind other than travel: no rail item, takes no tools (existing test, kept).

---

### Task 1: The page plugin contract

**Files:**
- Delete: `crates/editor/plugins/BUILD.bazel`, `crates/editor/plugins/src/` (untracked copy of the editor; the owner approved)
- Create: `crates/editor/plugins/page/BUILD.bazel`, `crates/editor/plugins/page/src/lib.rs`
- Modify: the `mod.rs` and `BUILD.bazel` of street, junction, transit, cycling, presentation_screen; `crates/editor/cityloom_editor/{BUILD.bazel,src/lib.rs,src/across/category_pages.rs}`; `bazel/slices.bzl`; `scripts/ci/{spec-map,features}.json`; `sonar-project.properties`

**Interfaces:**
- Produces: `cityloom_page_plugin::PagePlugin`:
  ```rust
  pub trait PagePlugin: cityloom_plugin::Plugin {
      /// Its page's file in web/.
      fn file(&self) -> &'static str;
  }
  ```
- Produces: `#[cfg(test)] pub(crate) const PAGES: &[&dyn PagePlugin]` in the editor's `lib.rs` (nothing shipped reads it)

- [ ] **Step 1: Delete the copy**

Check first: `find crates/editor/plugins -newer crates/editor/plugins/BUILD.bazel -type f` prints nothing and the folder holds only `BUILD.bazel` and `src/`. Otherwise stop and ask. Then `rm -r crates/editor/plugins/BUILD.bazel crates/editor/plugins/src`.

- [ ] **Step 2: Create the library with the trait**

`BUILD.bazel` follows `crates/cityloom_plugin/BUILD.bazel` without the `server` variant and unit test: `cityloom_library(crate_name = "cityloom_page_plugin", deps = ["//crates/cityloom_plugin:lib"])`. Add `"crates/editor/plugins/page": "cityloom_page_plugin"` to `RENAMED_FOLDERS`.

Run: `bazel build //crates/editor/plugins/page:lib //crates/editor/plugins/page:web`
Expected: success

- [ ] **Step 3: Write the failing tests** in `across/category_pages.rs`

```rust
/// The types that implement `name` in the editor's sources, but for the tests' stand-ins.
fn implementations(name: &str) -> Vec<String> {
    let opening = format!("impl {name} for ");
    crate::guard_sources::sources()
        .values()
        .flat_map(|text| text.lines())
        .filter_map(|line| line.strip_prefix(&opening))
        .filter_map(|rest| rest.split_whitespace().next())
        .filter(|held| !held.starts_with("StandIn"))
        .map(str::to_string)
        .collect()
}

#[test]
fn every_page_plugin_is_listed_with_its_file() {
    let held: Vec<_> = PAGES.iter().map(|p| (p.id(), p.file())).collect();
    assert_eq!(
        held,
        [
            ("street", "street.html"),
            ("junction", "intersection.html"),
            ("transit", "transit.html"),
            ("cycling", "cycling.html"),
            ("presentation_screen", "present.html"),
        ]
    );
    assert_eq!(implementations("PagePlugin").len(), PAGES.len());
    let ids: Vec<_> = plugins().iter().map(|p| p.id()).collect();
    assert!(PAGES.iter().all(|p| ids.contains(&p.id())));
}
```

- [ ] **Step 4: Run to verify it fails**

Run: `bazel test --config=erase //crates/editor/cityloom_editor:unit --test_arg=category_pages`
Expected: compile error, `PAGES` not found

- [ ] **Step 5: Implement**

`impl PagePlugin for <X>Plugin` in the five `mod.rs`, returning the file named in the test; add `PAGES` to `lib.rs`. Add `//crates/editor/plugins/page:lib` to the deps of each of those crates and of the editor, in `lib` and `testing` targets alike, and its `:guard_inputs` wherever `//crates/cityloom_plugin:guard_inputs` is named (`git grep -n "cityloom_plugin" -- '*.bazel' '*.bzl'` shows the places). Make `every_plugin_s_page_opens_inside_a_project` loop over `PAGES` and `file()`.

- [ ] **Step 6: Run the tests**

Run: the command of Step 4, then `just test-host cityloom_<crate>` for transit, cycling, junction, presentation_screen, `just test-host streets/cityloom_street`, `just test-host editor/cityloom_editor`, `just test-wasm`
Expected: all pass

- [ ] **Step 7: CI metadata**

Add `crates/editor/plugins/**` to the `"specs": "all"` rule of `spec-map.json` that names `crates/cityloom_plugin/**`; add `crates/editor/plugins/page/src/lib.rs` beside `cityloom_plugin/src/lib.rs` in `features.json`; add `crates/editor/plugins/page/src` to `sonar.sources`.

Run: `for t in scripts/ci/test_*.py; do python3 "$t" || break; done`
Expected: every file passes

- [ ] **Step 8: Commit** `feat: a contract library for page plugins`

### Task 2: The map plugin contract

**Files:**
- Create: `crates/editor/plugins/map/BUILD.bazel`, `crates/editor/plugins/map/src/lib.rs`
- Modify: `crates/cityloom_plugin/src/lib.rs`; the five `mod.rs` above; transit's and cycling's `BUILD.bazel`; the editor's `BUILD.bazel`, `src/lib.rs`, `src/across/category_pages.rs`; `bazel/slices.bzl`; `features.json`; `sonar-project.properties`

**Interfaces:**
- Consumes: `cityloom_page_plugin::PagePlugin` with `file()`
- Produces: `cityloom_map_plugin::{MapTools, MapPlugin}`; `MapTools` moves unchanged (fields `goals`, `checks`, `title`, same derives)
  ```rust
  pub trait MapPlugin: cityloom_page_plugin::PagePlugin {
      fn tools(&self) -> MapTools;
  }
  ```
- Produces: `const MAPS: &[&dyn MapPlugin]`; `pub(crate) fn map_page(path: &str, maps: &[&dyn MapPlugin]) -> (Category, map::model::tools::Tools, Vec<shell::RailItem>)`
- Removes: `cityloom_plugin::{Page, MapTools}` and `Plugin::page`

- [ ] **Step 1: Create the library**

As Task 1 Step 2, with `crate_name = "cityloom_map_plugin"`, deps on `cityloom_plugin` and `//crates/editor/plugins/page:lib`, and its `RENAMED_FOLDERS` entry.

- [ ] **Step 2: Change the tests**

In `across/category_pages.rs`, a stand-in that is a map plugin, in the editor's `lib.rs` beside `StandIn`:

```rust
#[cfg(test)]
pub(crate) struct StandInMap {
    pub id: &'static str,
    pub kind: PluginKind,
    pub file: &'static str,
    pub tools: cityloom_map_plugin::MapTools,
}
```

`StandIn` loses its `page` field. The two stand-in map tests keep their values and assertions, passing a slice of `&dyn MapPlugin` to `map_page` (`MAPS` with cycling replaced; `MAPS` with the output stand-in appended). Every other `map_page(path, &plugins())` becomes `map_page(path, MAPS)`. The goals-and-checks test and `renamed` read `tools()`. New test:

```rust
#[test]
fn every_map_plugin_is_listed_with_its_tools() {
    let held: Vec<_> = MAPS.iter().map(|p| (p.id(), p.tools())).collect();
    let transit = MapTools { goals: &["buses"], checks: &["transit", "routes", "route-stops"], title: "transit-page-title" };
    let cycling = MapTools { goals: &[], checks: &["cycling"], title: "cycling-page-title" };
    assert_eq!(held, [("transit", transit), ("cycling", cycling)]);
    assert_eq!(implementations("MapPlugin").len(), MAPS.len());
    assert!(MAPS.iter().all(|map| PAGES.iter().any(|page| page.id() == map.id())));
}
```

Remove `each_plugin_declares_its_page` from `lib.rs`'s tests (this test and Task 1's replace it) and `page()` from the assertion of `a_plugin_says_nothing_and_has_no_page_unless_it_says_so` in `cityloom_plugin`, renamed `a_plugin_says_nothing_unless_it_says_so`.

- [ ] **Step 3: Run to verify it fails**

Run: `bazel test --config=erase //crates/editor/cityloom_editor:unit --test_arg=category_pages`
Expected: compile error, `MAPS` not found

- [ ] **Step 4: Implement**

Move `MapTools`; delete `Page` and `page()` and the five overrides; implement `MapPlugin` for transit and cycling; add `MAPS`; `mount_map` calls `map_page(&ports.page.path(), MAPS)`. `map_page` keeps its three rules: the rail's file is the first map plugin of the category's travel kind, else `map.html`; a travel map plugin whose `file()` is the path's file gives `Tools::only`; any other path gives `Tools::without` all travel map plugins' tools. BUILD deps as in Task 1 Step 5, for transit, cycling and the editor. Add the new `src/lib.rs` to `features.json` and `src` to `sonar.sources`.

- [ ] **Step 5: Run the tests**

Run: `just test-host` and `just test-wasm`
Expected: all pass

Run: `git grep -nE "cityloom_plugin::(Page|MapTools)|fn page\(&self\)" -- crates`
Expected: no output

- [ ] **Step 6: Commit** `feat: a contract library for map plugins`

### Task 3: Documentation

**Files:**
- Modify: `CLAUDE.md` (the Layout paragraph; the last sentence of the **Plugins** bullet); `Documentation/site/docs/software/{architecture/index.md,project-layout.md}` and their copies under `Documentation/site/i18n/fr-CA/docusaurus-plugin-content-docs/current/software/`

- [ ] **Step 1: Update the text**

Say where the two libraries are, what each contract holds, that `Plugin` no longer declares a page, and that `lib.rs` lists the implementers in `PAGES` and `MAPS`. Add both crates to the project-layout table and the architecture diagram (beside `plugin[cityloom_plugin]`). fr-CA follows `Documentation/glossary-fr-ca.md`.

- [ ] **Step 2: Check**

Run: `just docs-build` then `just check-format`
Expected: both succeed

- [ ] **Step 3: Commit** `docs: the plugin type contracts`
