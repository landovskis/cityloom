# Add a Feature Without Editing `cityloom_editor`: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A new plugin needs no edit of `cityloom_editor`.

**Architecture:** A Bazel rule writes the crate `cityloom_registry` from `PLUGINS` of `bazel/slices.bzl`; the editor reads its lists from it. Each place a plugin can fill gets a contract of its own, and the joining code of `lib.rs` moves to bridge crates.

**Tech Stack:** Rust (edition 2024), Leptos 0.8, wasm-bindgen, Bazel (rules_rust), Starlark.

**Spec:** `Documentation/superpowers/specs/2026-12-30-editor-driven-by-plugins-design.md`

## Global Constraints

- What every page shows, loads and stores does not change.
- One WebAssembly module. No new third-party crate.
- Each stage is one pull request from `main`, after the one before it has merged. Stage 1 starts after pull request 563.
- Each pull request says `Release: patch` and leaves `VERSION` as it is.
- Test first. Before a pull request: `just test-host`, `just test-wasm`, `just check-format`, `just docs-build` when `Documentation/site/` changed, and `just verify`.
- A new crate or source folder goes into `scripts/ci/features.json` and `scripts/ci/spec-map.json`; a new crate also into `Documentation/site/docs/software/project-layout.md` and its fr-CA page.

## Review Focus

- A plugin in `PLUGINS` but missing from the built module: its words, tools or page silently absent. Expected: a build or test failure.
- The order of `PLUGINS` changing: the rail, tool lists, standards list or step kinds reordered. Expected: a test pins each.
- A test linking a plugin twice (`lib` and `testing`): expected to be impossible, since the registry has its own `testing` variant.
- A path or `?view=1` link to a page after stage 4: the same page, read-only where asked.
- A page opened offline (the present page) after stage 4: its cached script list includes `page.js`.

## How this plan is staged

Stage 1 (which holds the design's stage 0 spike as its first task) is detailed below. Stages 2 to 5 are outlined with their decisions, and each gets its own detailed plan when it starts: their interfaces depend on what stage 1 settles.

---

## Stage 1: the registry

**Rulings against the design:** standards need no contract library, since the registry can name `standards::shipped::Shipped` itself. The tests that pin which plugins exist stay in the editor, whose tests may name plugins.

### Task 1: The crate rules know a registry

**Files:**
- Modify: `bazel/slices.bzl` (`REGISTRY`, `RENAMED_FOLDERS`, `editor_faults`, `PLUGINS`)
- Test: `bazel/slices_test.bzl`

**Interfaces:**
- Produces: `REGISTRY = "cityloom_registry"`, at `crates/editor/registry`. `PLUGINS` written in the order `street, junction, transit, cycling, reporting, presentation, presentation_street, presentation_junction, presentation_screen, standard_qc_mtq, standard_qc_mtl`.

- [ ] **Step 1: Write the failing test**, load `REGISTRY`, and add `_registry_test` to the suite:

```python
def _registry_impl(ctx):
    env = unittest.begin(ctx)
    asserts.equals(env, [], editor_faults(REGISTRY, [_lib("street"), _lib("reporting"), _lib("standard_qc_mtq")], []))
    asserts.equals(
        env,
        ["cityloom_city: depends on cityloom_registry, which only cityloom_editor may"],
        editor_faults("cityloom_city", ["//crates/editor/registry:lib"], [], depends = {}, editors = _EDITORS),
    )
    asserts.equals(env, [], editor_faults("cityloom_editor", ["//crates/editor/registry:lib"], []))
    return unittest.end(env)

_registry_test = unittest.make(_registry_impl)
```

- [ ] **Step 2:** Run `bazel test //bazel:all`. Expected: FAIL, `REGISTRY` is not exported.
- [ ] **Step 3:** In `slices.bzl`: export `REGISTRY`; add `"crates/editor/registry": REGISTRY` to `RENAMED_FOLDERS`; in `editor_faults` return `[]` for `crate == REGISTRY` before the other checks, and add the fault above for any crate but `cityloom_editor` that names it. Reorder `PLUGINS`.
- [ ] **Step 4:** Run `bazel test //bazel:all` and `just test-host editor/cityloom_editor`. Expected: PASS.
- [ ] **Step 5:** Commit: `build: crate rules for a generated plugin registry`.

### Task 2: The generated crate, and proof that it keeps exports

**Files:**
- Create: `bazel/registry.bzl`, `crates/editor/registry/BUILD.bazel`
- Modify: `bazel/crate.bzl` (`srcs` parameter), `bazel/slices.bzl` (`PLUGIN_PLACES`), `crates/cycling/cityloom_cycling/BUILD.bazel` (a `testing` variant), `crates/editor/cityloom_editor/BUILD.bazel`, `scripts/ci/features.json`, `scripts/ci/spec-map.json`
- Test: `crates/editor/cityloom_editor/src/lib.rs` (the `tests` module)

**Interfaces:**
- Consumes: `REGISTRY`, the order of `PLUGINS`.
- Produces: in `cityloom_registry`:
  - `pub const PLUGINS: &[&dyn cityloom_plugin::Plugin]`
  - `pub const MAPS: &[&dyn cityloom_map_plugin::MapPlugin]`
  - `pub const STANDARDS: &[&cityloom_standards::standards::shipped::Shipped]`
- Produces: `PLUGIN_PLACES` in `slices.bzl`: `street`, `transit`, `cycling` to `["map"]`; the two standards to `["standard"]`.
- Produces: `cityloom_library(..., srcs = None)` and `cityloom_library_variant(..., srcs = None)`: when given, used in place of the glob.

- [ ] **Step 1: Spike the risk first (throwaway, not committed).** Add a `#[wasm_bindgen] pub fn registry_probe() {}` to a new module of `cityloom_cycling`, reachable from the module only through `cycling::PLUGIN`, with no `pub use` of it in the editor. Generate the registry, then run `bazel build //crates/editor/cityloom_editor:bindgen && grep -c registry_probe bazel-bin/crates/editor/cityloom_editor/cityloom_editor.js`. Expected: 1 or more. If 0, stop and report: stages 4 and 5 rest on this. Remove the probe.
- [ ] **Step 2: Write the failing test** in the editor's `tests` module:

```rust
#[test]
fn the_registry_lists_what_the_crate_rules_do() {
    use cityloom_registry as registry;
    let ids = |held: &[&dyn Plugin]| held.iter().map(|p| p.id()).collect::<Vec<_>>();
    assert_eq!(ids(registry::PLUGINS), ids(PLUGINS));
    assert_eq!(registry::MAPS.iter().map(|p| p.id()).collect::<Vec<_>>(), ["street", "transit", "cycling"]);
    assert_eq!(registry::STANDARDS, STANDARDS);
}
```

- [ ] **Step 3:** Run `just test-host editor/cityloom_editor`. Expected: FAIL, no crate `cityloom_registry`.
- [ ] **Step 4:** Write `bazel/registry.bzl`: a rule that writes `lib.rs` from `PLUGINS` and `PLUGIN_PLACES` with `ctx.actions.write`, one `&cityloom_<name>::<name>::PLUGIN` (or `::STANDARD`) to an entry, and a macro that declares `lib`, `web` and `testing` over it with each plugin's label (grouped folders from `GROUPED_CRATES`). Add the registry to the editor's `deps`, and `lib` to `testing` in its test's `replaced`.
- [ ] **Step 5:** Run `just test-host editor/cityloom_editor` and `just test-wasm`. Expected: PASS.
- [ ] **Step 6:** Commit: `build: a plugin registry written from slices.bzl`.

### Task 3: The editor reads the registry

**Files:**
- Modify: `crates/editor/cityloom_editor/src/lib.rs` (delete `PLUGINS`, `MAPS`, `STANDARDS`), `src/across/category_pages.rs`, `src/guard_sources.rs` (its plugin test reads `cityloom_registry::PLUGINS`), `CLAUDE.md`, `Documentation/site/docs/software/architecture/index.md` and its fr-CA page

**Interfaces:**
- Consumes: `cityloom_registry::{PLUGINS, MAPS, STANDARDS}`.

- [ ] **Step 1: Write the failing test** in `across/category_pages.rs`:

```rust
#[test]
fn the_editor_keeps_no_list_of_its_own() {
    let src = include_str!("../lib.rs");
    for list in ["const PLUGINS", "const MAPS", "const STANDARDS"] {
        assert!(!src.contains(list), "{list}");
    }
}
```

- [ ] **Step 2:** Run `just test-host editor/cityloom_editor`. Expected: FAIL on `const PLUGINS`.
- [ ] **Step 3:** Delete the three lists; `plugins()`, `map_page`'s caller and `start` use the registry's. Delete Task 2's test (its lists are now the same ones) and update the docs.
- [ ] **Step 4:** Run `just test-host`, `just test-wasm`, `just verify`. Expected: PASS.
- [ ] **Step 5:** Commit: `refactor: the editor takes its plugin lists from the registry`.

### Task 4: The guards leave the editor

**Files:**
- Create: `crates/editor/guards/BUILD.bazel`, `crates/editor/guards/src/lib.rs`
- Move: `guard_sources.rs`, `dependency_guard.rs`, `i18n_guard.rs`, `ui_guard.rs`, `layout_guard.rs`, `figures_guard.rs` from the editor's `src/` to the new crate's
- Modify: `crates/editor/cityloom_editor/BUILD.bazel` (the guards' `data` leaves it), `bazel/crate.bzl` (`:guard_inputs` and `:sources` visibility), `bazel/BUILD.bazel` (`slices.bzl` visibility), `src/across/category_pages.rs` (it reads sources itself), `CLAUDE.md`, the testing pages of `Documentation/site/` in both languages

**Interfaces:**
- Produces: the test target `//crates/editor/guards:unit`. `CRATES` and `ORDER` live there.

- [ ] **Step 1:** Record what runs today: `bazel test --config=erase //crates/editor/cityloom_editor:unit --test_arg=_guard --test_output=all | grep "test result"`. Keep the count.
- [ ] **Step 2:** Create the crate, move the files with `git mv`, move their `data` and `ROOT`/`EDITOR_ROOT` paths. The plugin-kind test of `guard_sources.rs` stays in the editor's tests (it reads the registry).
- [ ] **Step 3:** Run `bazel test --config=erase //crates/editor/guards:unit --test_output=all`. Expected: PASS, with the count of Step 1 less the one test that stayed.
- [ ] **Step 4: Prove a moved guard still bites.** Add `const X: &str = "Hello there";` to `crates/streets/cityloom_street/src/street/mod.rs` and run it again. Expected: FAIL in the i18n guard. Remove the line.
- [ ] **Step 5:** `just test-host`, `just check-format`, `just docs-build`. Commit: `test: the guards in a crate of their own`.

---

## Stage 2: records, Share items, map page parts

- Contract libraries, each ranked just above what it names (a `CONTRACTS` table in `slices.bzl`, since a contract that names an editor crate is refused today): map page part (above `map`), Share item (above `shell`), records (above `sync`).
- `shell::ShellPorts.share_item: ShareItem` becomes `share_items: Vec<ShareItem>` (`crates/cityloom_shell`).
- `reporting` gives its Share item and a map page part that takes `map::MapPage`; `mount_report` and `REPORT_ITEM` leave `lib.rs`.
- `presentation` gives the presentation and photo sources of `sync::source::Sources`, and the travelling document (at most one; two is a build error).
- Done when `lib.rs` names neither `reporting` nor `presentation::records`.

## Stage 3: map panels and typed extensions

- Contract: a map panel (above `map`), which `presentation` implements over today's `map::PresentationPanel`. The map stays as it is.
- `presentation` declares the trait its extensions implement (step kind, format); `PLUGIN_PLACES` gains `extension` so the registry hands the host its extensions.
- `Plan` moves to `presentation_screen` (a new `DEPENDS` pair on `map`).
- Done when `presentation_panel`, `step_kinds` and `PanelOnMap` are gone from `lib.rs`.

## Stage 4: pages

- Contracts: page (file, open from a page context), comparison of a place. The page context holds the ports, root ports, words, shell ports and version.
- `web/page.js` replaces `app.js`, `junction.js` and `present.js`; `PROJECT_PAGES` is registered at start from the plugins' files.
- Present page first: it has no shell and one plugin.
- Done when the editor has one export that opens a plugin's page.

## Stage 5: bridges

- A kind `bridge:<plugin>,…` in `slices.bzl`: it depends on what it names and the core; only the registry depends on it.
- `street_page` and `junction_page` take the opening code, their page files and the comparison halves.
- `transit_streets`, `transit_junctions`, `transit_map` take the `TransitOn…` code and give the facts a page is built with.
- Then the naming guard, in `crates/editor/guards/`: it fails when the editor's shipped sources or its library's `deps` name a plugin of `PLUGINS`. Test code is not read.
- Done when that guard passes.
