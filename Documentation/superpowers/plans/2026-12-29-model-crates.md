# Model Crates (server-side reports, pull request 1 of 3) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Everything the design review report is made from builds without a browser, so that a server program can open a city from stored documents and build the same `ReportData` as the map.

**Architecture:** Each crate the report needs is split in two: `cityloom_<slice>_model` (model, words, pure drawing; no browser) and `cityloom_<slice>` (views, view-models, browser code), which re-exports the model under the same paths. No behaviour changes.

**Tech Stack:** Rust 2024, Bazel (`bazel/slices.bzl`, `bazel/crate.bzl`), `reactive_graph`, Fluent.

**Spec:** `Documentation/superpowers/specs/2026-12-29-server-side-reports-design.md`

## Global Constraints

- No behaviour change: same report, same pages, same stored documents, same message ids. No browser spec changes.
- A `_model` crate and everything under it names no `leptos`, `web-sys`, `js-sys`, `wasm-bindgen`, `wasm-bindgen-futures`, `any_spawner`, `design_system_cityloom` or `gloo`.
- Existing paths keep working: a slice crate re-exports what moved (`crate::street::model::…` is unchanged for its users).
- Move files with `git mv`, so history follows them. Change a moved file only as the compiler or a guard requires.
- A test moves with the code it tests. A test that needs a view-model or view stays in the slice crate. No test is deleted or weakened.
- Both languages, `typography`, and every existing guard still hold.
- VERSION is not raised; the pull request says `Release: patch`.
- Commits end `Co-Authored-By: Claude Sonnet 5.6 <noreply@anthropic.com>`.

## Review Focus

- A word missing on a page: a moved `i18n/` folder that `lib.rs::i18n_for` or a slice's test registry no longer reads. Every page must show words, in both languages.
- The standards profile: it is per thread. A native build of the report must follow the profile in the documents, and a second report without one must not keep the first's.
- Damaged or newer-version documents in the native path: an error or the laid-out city exactly as the browser does, never a panic.
- A guard that silently stops seeing moved files (`guard_sources`, `i18n_guard`, `dependency_guard`, `layout_guard`): each must fail on a planted break in a model crate.
- The sync after the hub inversion: a mark still wakes the sync, and Account's enable, disable and stop still reach it.

## The shape of every split task (tasks 3 to 10)

1. Create `crates/cityloom_X_model/` with `BUILD.bazel` (targets `lib`, `web`, `server`, `testing`, `unit`; copy the form of `cityloom_city/BUILD.bazel`) and `src/lib.rs` (`pub mod X;`).
2. Run `bazel build //crates/cityloom_X_model:server`. Expected: FAIL, the moved module is not there yet.
3. `git mv` the listed files into `src/X/`; make the slice's `mod.rs` re-export them (`pub use cityloom_X_model::X::model;`, at the visibility it had).
4. Fix what no longer compiles: `pub(crate)` items used across the new boundary become `pub` (or `#[cfg(any(test, feature = "testing"))] pub` where only tests use them); an inherent `impl` in the slice crate on a moved type becomes an extension trait or moves with the type.
5. Add the crate to `EDITOR_CRATES` and `DEPENDS` (with a reason) in `bazel/slices.bzl`, to `guard_sources::CRATES`, to the `guard_inputs`/`sources` visibilities, and repoint the paths in `i18n_guard`'s lists.
6. Run `bazel build //crates/cityloom_X_model:server` (PASS), then `just test-host` and `just test-wasm` (all PASS; needs `just db`).
7. Commit: `refactor: split cityloom_X_model from cityloom_X`.

---

### Task 1: The crate rules know model crates

**Files:**
- Modify: `bazel/slices.bzl`, `bazel/slices_test.bzl`, `crates/cityloom_editor/src/guard_sources.rs`

**Interfaces:**
- Produces: a crate named `cityloom_<slice>_model` (slice in `ORDER`, or `shared`) is legal. It ranks below every slice crate, and among model crates by `ORDER` with `shared_model` lowest. It depends only on model crates. A slice crate may depend on any model crate at or below its own slice, listed in `DEPENDS`; its own model needs no entry. `target_faults` refuses a browser crate (the list under Global Constraints) in a model crate's `crates`, and a `server` hub target that is not named `server`.

- [ ] Step 1: In `slices_test.bzl`, add failing cases: `cityloom_street_model` on `cityloom_shared_model` (no fault); on `cityloom_street` (fault: a model crate depends only on model crates); `cityloom_street_model` on `cityloom_junction_model` (fault: not below); `cityloom_street` on `cityloom_street_model` with no `DEPENDS` entry (no fault); a model crate with `leptos` in its crates (fault); a `crates_server` library not named `server` (fault).
- [ ] Step 2: Run `bazel test //bazel/...`. Expected: FAIL on the new cases.
- [ ] Step 3: In `guard_sources`' tests, plant a break in a `_model` crate of a test tree (wording in a migrated file, a use of a higher slice, a stray file at a layered slice's root) and check that each guard finds it. Then implement in `slices.bzl`, and teach `guard_sources` that `_model` crates are editor crates and that two crates may hold one slice's folder.
- [ ] Step 4: Run `bazel test //bazel/...` and `just test-host cityloom_editor`. Expected: PASS.
- [ ] Step 5: Commit `build: crate rules for browser-free model crates`.

### Task 2: The translation engine and the report data build for the server

**Files:**
- Modify: `crates/util/cityloom_i18n/{BUILD.bazel,src/lib.rs}`, `crates/cityloom_report/BUILD.bazel`, `crates/cityloom_plugin/BUILD.bazel`, `third_party/crates.MODULE.bazel` and its locks

**Interfaces:**
- Produces: `server` targets of `cityloom_i18n`, `cityloom_report`, `cityloom_plugin`. `I18n`'s API is unchanged; its signal comes from `reactive_graph` (same version as the one Leptos resolves, in all three hubs).

- [ ] Step 1: Run `bazel build //crates/util/cityloom_i18n:server`. Expected: FAIL, no such target.
- [ ] Step 2: Replace `leptos` by `reactive_graph` in `cityloom_i18n` (its locale test included), add the three `server` targets and the crates to the `crates_server` hub, `just repin`.
- [ ] Step 3: Run the three `server` builds, `just test-host cityloom_i18n`, `just test-wasm`. Expected: PASS. `bazel query 'deps(//crates/util/cityloom_i18n:server)' | grep -c leptos` prints `0`.
- [ ] Step 4: Commit `build: the translation engine without Leptos`.

### Task 3: `cityloom_shared_model`, the kernel

**Moves** from `cityloom_shared/src/shared/`: `area`, `atlas`, `catalogue`, `claims`, `diagram/`, `ends`, `flat`, `i18n`, `iso/`, `keys`, `place_facts`, `ports`, `project_id`, `provenance` (without `Sources`), `said`, `scoped`, `search`, `shortcut`, `sources`, `symbols`, `tiles`, `time`, `units`, and whatever else these need that is browser-free.
**Stays:** views, `core`, `live`, `platform`, `store`, `testing`, `contrast`, and the rest that names a browser crate.

- [ ] Step 1: The split shape. The `Sources` component goes to a new `shared/provenance_view.rs`, re-exported so that `shared::provenance::Sources` still resolves. The `testing` fake in `place_facts` uses `reactive_graph`.
- [ ] Step 2: `shared::testing` still reads every crate's words and `i18n_for` still passes its test.

### Task 4: `cityloom_sync_model`

**Moves:** `sync/{model,local,source,hub}`.

**Interfaces:**
- Produces: in `sync::hub`, `pub trait Syncs { fn enable(&self, user: &str, done: Box<dyn FnOnce(Report)>); fn disable(&self); fn stop(&self); }`, `pub fn install(sync: &Rc<dyn Syncs>)` (held weakly). `SyncVm` implements it. `current()` goes if nothing outside the hub uses it; otherwise it stays in the slice crate.

- [ ] Step 1: In `hub`'s tests, add `the_account_page_s_commands_reach_the_installed_sync` (a fake `Syncs`; enable, disable, stop each arrive once; with none installed, `enable` calls `done` with `Report::default()`). Run it. Expected: FAIL to compile, no `Syncs`.
- [ ] Step 2: Implement the trait, then the split shape. The hub's existing test that the sync hears of a mark moves with it and still passes, as do `SyncVm`'s.

### Task 5: `cityloom_standards_model`

**Moves:** `standards/{model,shipped,store,per_project,records,text}` and `i18n/`. **Stays:** `view`, `vm`, `mod.rs`'s mounts. Split shape.

### Task 6: `cityloom_street_model`

**Moves:** `street/model/` and `i18n/`; `view/iso/` to `street/draw/iso/`; `view/drawing.rs` to `street/draw/figure.rs`. `street::drawing::{alt, figures}` keeps its path.

**Interfaces:**
- Produces: a `draw/` layer: pure renderers and their words; uses `model` and `shared`, never `vm` or `view`.

- [ ] Step 1: In `layout_guard` and `dependency_guard`, add failing tests: `draw/` is an allowed folder of a layered slice; a `draw/` file using `vm` or `view`, or naming Leptos, is a fault. Run `just test-host cityloom_editor`. Expected: FAIL.
- [ ] Step 2: Implement, then the split shape.

### Task 7: `cityloom_junction_model`

**Moves:** `junction/model/` and `i18n/`; `view/iso/`, `view/frame.rs` to `junction/draw/`; `view/figure.rs` to `junction/draw/figure.rs`; `vm/text.rs` to `junction/draw/text.rs` (the drawing's and the report's words). `junction::figure::{alt, figures}` keeps its path. Split shape.

### Task 8: `cityloom_city_model`

**Moves:** all of `city/` but `binding.rs` and `mod.rs`'s use of it: `binding.rs` implements `StreetHome` and `JunctionHome`, ports of the street's and junction's view-models. Split shape.

### Task 9: `cityloom_restriction_model`

**Moves:** `restriction/{model,store,records,fixtures}` and `i18n/`. **Stays:** `draw.rs`, `on_street.rs`. Split shape.

### Task 10: `cityloom_map_model`, with the report's input

**Moves:** `map/model/` and `i18n/`.

**Interfaces:**
- Produces, in `map::model::report_input`:
  `pub fn area_streets(city: &City, view: &CityView, projection: &Projection, rule: &Restriction, region: usize, link: &dyn Fn(u32) -> String) -> Vec<AreaStreet>` and
  `pub fn gather(city: &City, view: &CityView, projection: Option<&Projection>, rules: &[Restriction], region: usize, routes: &[RouteRead], link: &dyn Fn(u32) -> String) -> (NetworkReport, Vec<(Restriction, Vec<AreaStreet>)>)`.
  They hold what `MapVm::{findings_in, with_report_input}` compute today. `MapVm` keeps its network cache and builds its own `findings_in` and report input on them, so there is one implementation.

- [ ] Step 1: In `report_input`'s tests, add `gather_finds_what_the_map_lends` over a fixture city with one area rule that a street breaks and one that none does: the first's list holds that street with its conflict, the second's is empty, and `network` equals `network::check` of the city with the same routes. Add `gather_without_a_projection_or_rules` (no streets listed for any rule; no rules give an empty list). Run. Expected: FAIL, no `gather`.
- [ ] Step 2: Implement, then the split shape. `just test-host cityloom_map` passes unchanged.

### Task 11: `cityloom_reporting_model`, and the report built outside the browser

**Files:**
- Create: `crates/cityloom_reporting_model/`, `src/reporting/{report,review,from_documents}.rs`, `tests/from_documents.rs`
- Test: `crates/cityloom_editor/src/across/report_parity.rs`

**Moves:** `reporting/vm/{report,review}.rs` to `reporting/`, and `i18n/`. `ReportVm` stays in `cityloom_reporting`.

**Interfaces:**
- Produces:
  `pub struct Documents { pub area: Area, pub records: BTreeMap<String, String>, pub locale: Locale, pub units: Units, pub region: usize, pub routes: Vec<RouteRead> }` (`records`: storage key to text, as the browser keeps them);
  `pub fn build(documents: &Documents, version: &str, now_ms: u64) -> Result<(ReportData, String), BuildError>` (the data and the city's name);
  `pub enum BuildError { NoStreets, Unreadable }`.
  It opens the city over an in-memory `Storage` of its own, activates the documents' standards profile on the calling thread first (the built-in one where they hold none), and builds the words from the model crates' `RESOURCES`.

- [ ] Step 1: Write `tests/from_documents.rs` (server target): `a_report_is_built_from_stored_documents` (a small network and one edit; the data names the area, counts 1 edited place, and is French with `Locale::FrCa`); `no_network_is_an_error` (`Err(NoStreets)`); `damaged_edits_give_the_city_as_laid_out` (0 edited places, `Ok`); `a_profile_does_not_outlive_its_report` (on one thread, build with a profile, then without: the second's `standard` is the built-in's); `newer_or_damaged_documents_never_panic` (for each of network, edits, rules and profile, damaged and of a newer version: the same outcome the map has for that document, which is `Err(Unreadable)` or `Err(NoStreets)` where the map can show no city).
- [ ] Step 2: Write `across/report_parity.rs`: `the_map_and_the_documents_give_the_same_report`: over one in-memory storage holding network, edits, an area rule, a profile and routes, `ReportVm::report_data()` equals `from_documents::build(…).0`, in both languages and both unit systems.
- [ ] Step 3: Run both. Expected: FAIL to compile, no `from_documents`.
- [ ] Step 4: The split shape, then `from_documents`. The parity test must pass with no allowance for differences; a difference is a bug in `build`.
- [ ] Step 5: Commit `feat: build the report from stored documents, without a browser`.

### Task 12: Notes, documentation and the proof

**Files:** root and folder `CLAUDE.md`, `Documentation/site/docs/software/{architecture/,coding-style.md}` and their fr-CA pages, `scripts/ci/{features.json,spec-map.json}`, `sonar-project.properties`.

- [ ] Step 1: Say what is true now: the model crates, the `draw/` layer, the rules of Task 1.
- [ ] Step 2: `bazel query 'deps(//crates/cityloom_reporting_model:server)' | grep -E 'leptos|web-sys|wasm-bindgen'` prints nothing.
- [ ] Step 3: `just check`, `just docs-build`, `just test-host`, `just test-wasm`, `just verify`, then the `verify` skill's use of the change (download a report in the app, in both languages).
- [ ] Step 4: Commit `docs: the model crates`.

## After this plan

Pull request 2 (table, API, Temporal workflow, deploy) and pull request 3 (the browser switches over) get plans of their own once this has merged.
