# Presentation and Reporting Plugins Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Presentation mode and the design-review report become two "output" editor plugins that the core reaches only through ports.

**Architecture:** `cityloom_plugin` gains a plugin kind; `bazel/slices.bzl` forbids any crate but `cityloom_editor` to depend on an output plugin. The report moves to a new crate `cityloom_reporting`, fed by a snapshot the map hands out. Project, archive, share and account reach the presentation through a `TravellingDocument` trait declared in `project::model`.

**Tech Stack:** Rust, Leptos 0.8 (CSR), Bazel (`bazel/crate.bzl` macros), Fluent, Playwright.

**Spec:** `Documentation/superpowers/specs/2026-12-28-presentation-reporting-plugins-design.md`

## Global Constraints

- No behaviour a person can see changes. Archive and share formats, storage keys, sync records and the server stay as they are.
- `cityloom_editor` must not link `cityloom_report_pdf`.
- No core crate depends on `cityloom_presentation` or `cityloom_reporting`, in shipped code or tests. No pair is added to `CORE_STILL_USES`.
- Slices depend only downwards in `ORDER`, never on another slice's `vm` or views.
- `VERSION` in `version.bzl` is not raised. The PR description has the line `Release: patch`.
- Every `.ftl` message is in `en.ftl` and `fr.ftl` with the same id and variables.
- Test first. Before each commit: `just test-host <crate>` for each crate touched, `just test-wasm <crate>` for those with `cfg(wasm32)` code, `just format`, and `/verify` (not for docs-only or test-only commits). `just test-host` needs `DATABASE_URL` (`just db`).
- Commit messages end with `Co-Authored-By: Claude Sonnet 5.6 <noreply@anthropic.com>`.

## Review Focus

1. An archive or share link made before the change, with a presentation and photos: imports and opens the same (Task 6).
2. A presentation written by a newer build: export, share and import still refuse with the same message (Task 6).
3. Deleting or forking a project with photos: the photos are marked and removed as before (Task 5).
4. Download report pressed on each of `map.html`, `transit.html`, `cycling.html`, where the button is made after the listener: one download each (Task 3).
5. Language switched after the page opened: the report, its menu item and failure notice use the new language (Task 3).

---

## Stage 1: reporting

### Task 1: Plugin kinds and their rules

**Files:**
- Modify: `crates/cityloom_plugin/src/lib.rs`, `bazel/slices.bzl`, `bazel/slices_test.bzl`
- Modify: the `PLUGIN` constants in `{street,junction,transit,cycling}/mod.rs`
- Modify: `crates/cityloom_editor/src/lib.rs` (`map_page`, plugin tests), `guard_sources.rs:194`, `across/category_pages.rs`, `shell` users of `Category` if the compiler names them

**Interfaces:**
- Produces: `pub enum PluginKind { Travel(Category), Output }` with `pub const fn id(self) -> &'static str` (`"streets" | "transit" | "cycling" | "output"`); `Plugin { id, kind: PluginKind, words, page: Option<Page> }`.

- [ ] **Step 1: Failing tests.** In `cityloom_plugin`:

```rust
#[test]
fn a_kind_is_named_as_the_build_names_it() {
    let ids = [PluginKind::Travel(Category::Streets), PluginKind::Output].map(PluginKind::id);
    assert_eq!(ids, ["streets", "output"]);
}
```

In `slices_test.bzl` `_plugins_impl`, with `plugins = {"street": "streets", "junction": "streets", "city": "transit", "share": "output", "map": "output"}` in a second local helper, assert:
  - `of("account", [_lib("share")])` (account core) → `["cityloom_account: depends on cityloom_share, an output plugin"]`, also as `dev_deps`, even when `core_uses` lists it;
  - `of("account", ...)` for a travel plugin depending on `share` → the same message;
  - `of("map", [_lib("share")])` (output on output) → `["cityloom_map: depends on cityloom_share, an output plugin"]`;
  - `of("map", [_lib("street")])` (output on travel) → `[]`.
  In `_tables_impl`, assert no `on` of `CORE_STILL_USES` has kind `"output"`.
- [ ] **Step 2:** `just test-host cityloom_plugin` and `bazel test //bazel/...`. Expected: FAIL.
- [ ] **Step 3:** Implement. In `editor_faults`, after `if on not in plugins: continue`, an `on` of kind `"output"` is a fault whoever `of` is; otherwise an `of` of kind `"output"` passes; otherwise the existing two branches. Update the module docstring. `map_page` picks a rail item by `p.kind == PluginKind::Travel(category) && p.page.and_then(|page| page.map).is_some()`.
- [ ] **Step 4:** `bazel test //bazel/...`, `just test-host cityloom_plugin`, `just test-host cityloom_editor`. Expected: PASS.
- [ ] **Step 5:** Commit `refactor(plugin): a plugin is a travel mode's or an output`.

### Task 2: The map hands out a snapshot

**Files:**
- Create: `crates/cityloom_map/src/map/model/report_input.rs`
- Modify: `map/vm/mod.rs` (`report_data`, `AreaStreet`, `stop_line`), `map/model/network` (receives `stop_line`), `map/mod.rs`
- Test: `map/vm/mod.rs` tests

**Interfaces:**
- Produces, in `map::model::report_input`:

```rust
pub struct ReportInput<'a> {
    pub city: &'a City,
    pub view: Rc<CityView>,
    pub network: Rc<NetworkReport>,
    pub areas: Vec<(Restriction, Vec<AreaStreet>)>,
    pub region: usize,
    pub units: Units,
}
```

`AreaStreet` moves here unchanged; `stop_line` moves to `map::model::network` as `pub fn` with its signature unchanged.
- `MapVm::with_report_input<R>(&self, f: impl FnOnce(&ReportInput) -> R) -> R`
- `map::ReportInputs` (public, `Clone`) with `with<R>(&self, f) -> R` of the same shape, from `MapPage::report_inputs(&self) -> ReportInputs`.

- [ ] **Step 1: Failing test** `the_report_input_holds_what_the_map_worked_out`: on the module's existing city with one declared area, `with_report_input` gives `input.areas.len() == 1`, `input.view` `Rc::ptr_eq` to `vm.view()`, and `input.network.findings.len() == vm.network_count()`.
- [ ] **Step 2:** `just test-host cityloom_map`. Expected: FAIL, no method.
- [ ] **Step 3:** Implement; compute view, network and areas before borrowing the city through `core.read` (`findings_in` borrows it too). `report_data` now builds from `with_report_input`.
- [ ] **Step 4:** `just test-host cityloom_map`. Expected: PASS, existing report tests unchanged.
- [ ] **Step 5:** Commit `refactor(map): hand out what the report is made from`.

### Task 3: `cityloom_reporting`

**Files:**
- Create: `crates/cityloom_reporting/{BUILD.bazel,src/lib.rs}`, `src/reporting/{mod.rs,view.rs,tests.rs,i18n/en.ftl,i18n/fr.ftl}`, `src/reporting/vm/{mod.rs,report.rs,review.rs}`
- Move: `map/vm/report.rs` → `reporting/vm/report.rs`; `map/vm/report_review.rs` → `reporting/vm/review.rs`; `ReportNotice` → `reporting/view.rs`; the report tests of `map/view/tests.rs` (about lines 1080–1400 and later) → `reporting/tests.rs`
- Modify: `map/vm/mod.rs` and `map/mod.rs` (remove `report_data`, `download_report`, `report_failed`, `dismiss_report_notice`, `bind_report`; the three tests calling `report_data` compare `with_report_input` results), `shell/{ports.rs,share_view.rs,view.rs,tests.rs}`, `cityloom_editor/src/lib.rs`, `cityloom_editor/BUILD.bazel`, `web/{map,transit,cycling}.html`, `web/map.js`
- Modify: `bazel/slices.bzl` (`ORDER`, `EDITOR_CRATES`, `DEPENDS`, `PLUGINS`), `dependency_guard.rs` (`SLICES`, `ORDER`, `ALLOWED`), `guard_sources.rs` (`CRATES`), `i18n_guard.rs` (`MIGRATED` and its list of translated slices)

**Interfaces:**
- Consumes: Task 1 `PluginKind::Output`; Task 2 `ReportInput`, `ReportInputs`.
- Produces:
  - `pub const PLUGIN: Plugin` = `{ id: "reporting", kind: Output, words: RESOURCES, page: None }`
  - `pub type Inputs = Box<dyn Fn(&mut dyn FnMut(&ReportInput))>`
  - `ReportVm::new(ports: Ports, i18n: Rc<I18n>, version: &'static str, inputs: Inputs) -> Rc<ReportVm>` with `report_data() -> ReportData`, `download_report()`, `report_failed() -> bool`, `dismiss_report_notice()`
  - `pub fn mount_report(vm: Rc<ReportVm>)`: draws the notice into `#report-slot`; a `click` listener on the document calls `download_report` for targets inside `#report`
  - `shell::ShareItem { pub id: &'static str, pub label: &'static str, pub icon: &'static str }`, `ShellPorts.share_item: ShareItem`; `ShareMenu(i18n, item: Option<ShareItem>)`, `Some` where the slot says `data-share="output"`

- [ ] **Step 1: Failing tests.** Move the report tests to `reporting/tests.rs`, their helper building a `ReportVm` over a `MapVm` through `with_report_input`. Add `the_report_follows_a_switch_of_language` (`i18n.set_locale(Locale::FrCa)` after `ReportVm::new`; `report_data().lang == "fr-CA"`). In `shell/tests.rs`, render `ShareMenu` with `ShareItem { id: "report", label: "report-menu", icon: "M8 2.5v7M5 6.5l3 3 3-3M3.5 11.5v2h9v-2" }` and keep the assertions on `id="report"` and the two words. In the editor, extend `each_plugin_declares_its_page` with `("reporting", None)`.
- [ ] **Step 2:** `just test-host cityloom_shell`. Expected: FAIL.
- [ ] **Step 3:** Create the crate after `cityloom_map/BUILD.bazel` (`lib`, `web`, `testing`, `sources`, `unit`; `lopdf` and `cityloom_report_pdf` test deps move here from map). `DEPENDS["reporting"]`: city, junction, map, restriction, standards, street, each with a reason; `ORDER` ends `..., "map", "reporting"`; `PLUGINS["reporting"] = "output"`. `ALLOWED`: the `street::drawing`, `junction::figure` entry becomes `by: &["reporting"]`.
- [ ] **Step 4:** Rename every `map-report-*` message to `report-*` and `ui-report` to `report-menu`, moving both into reporting's `.ftl` files.
- [ ] **Step 5:** Wire `mount_map`: `let inputs = page.report_inputs();`, `ReportVm::new(ports, i18n, VERSION, Box::new(move |f| inputs.with(|input| f(input))))`, `mount_report`. `shell_ports_over` sets `share_item`. In the three pages add `<div id="report-slot" style="display: contents"></div>` after `#fit-slot` and set `data-share="output"`; drop `page.bind_report()` from `web/map.js`.
- [ ] **Step 6:** `just test-host` for `cityloom_reporting cityloom_map cityloom_shell cityloom_editor`, `bazel test //bazel/...`, `just test-wasm`, `just build`. Expected: PASS; `bazel query 'somepath(//crates/cityloom_editor:web, @crates_web//:krilla)'` prints nothing.
- [ ] **Step 7:** `just e2e tests/report.spec.ts`. If it does not already download on all three map pages, add a test `the report downloads from the transit and cycling pages`. Expected: PASS.
- [ ] **Step 8:** Commit `refactor(reporting): the report is a plugin of its own`.

## Stage 2: presentation

### Task 4: The port, and plan drawing turned round

**Files:**
- Modify: `project/model.rs`, `cityloom_shared/src/shared/ports.rs`, `presentation/present.rs`, `map/vm/plan.rs`, `map/mod.rs`, `cityloom_editor/src/lib.rs`, `dependency_guard.rs` (remove the `map/vm/plan.rs` entry)

**Interfaces:**
- Produces, in `project::model`:

```rust
pub trait TravellingDocument {
    fn key(&self) -> &'static str;     // "cityloom-presentation"
    fn record(&self) -> &'static str;  // "current"
    fn field(&self) -> &'static str;   // "presentation"
    fn is_usable(&self, storage: &Rc<dyn Storage>) -> bool;
    fn is_future(&self, storage: &Rc<dyn Storage>) -> bool;
    fn raw(&self, storage: &Rc<dyn Storage>) -> Option<Value>;
    fn can_keep(&self, value: &Value) -> bool;
    fn put_raw(&self, storage: &Rc<dyn Storage>, value: Value) -> bool;
    fn named_photos(&self, value: &Value) -> Vec<String>;
    fn keep_photos(&self, value: &mut Value, keep: &dyn Fn(&str) -> bool) -> usize;
    fn carried_photo(&self, photo: &Photo) -> Value;
    fn read_photos(&self, carried: Option<&Value>, value: &mut Value) -> BTreeMap<String, Photo>;
}
pub type Document = Rc<dyn TravellingDocument>;
```

- `MapData`, `CityDrawn`, `CityMaps` move to `shared::ports`, fields unchanged. `map::MapPlan` has inherent `draw` and `paint` with `PlanMap`'s signatures.
- In `lib.rs` for now: `struct PresentationDocument` implementing the trait over `PresentationStore` and `presentation::model`, and `struct Plan(map::MapPlan)` implementing `PlanMap`.

- [ ] **Step 1: Failing test** in `lib.rs`: `the_presentation_travels_as_its_store_keeps_it`: `key()/record()/field()` are `"cityloom-presentation"`, `"current"`, `"presentation"`; after `put_raw` of `{"version":1,"title":"T","language":"fr-CA","steps":[]}`, `raw()` equals what `PresentationStore::raw()` gives.
- [ ] **Step 2:** `just test-host cityloom_editor`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** `just test-host` for `cityloom_editor cityloom_map cityloom_presentation cityloom_project`. Expected: PASS.
- [ ] **Step 5:** Commit `refactor(presentation): declare the ports the core will reach it by`.

### Task 5: Project uses the port

**Files:**
- Modify: `project/{store.rs,copies.rs,records.rs,in_shell.rs,vm.rs,mod.rs}`, `cityloom_editor/src/lib.rs` and the `across/` callers, `dependency_guard.rs`
- Create: `FakeDocument` in `project/model.rs` under `#[cfg(any(test, feature = "testing"))]`
- Create: `cityloom_editor/src/across/presentation_travels.rs` for the tests that need the real presentation

**Interfaces:**
- Consumes: `Document`, `PresentationDocument`.
- Produces: `ProjectStore::delete(&self, id: &str, document: &dyn TravellingDocument) -> bool`; `store::records(storage, project, document)`; `copies::fork(storage, photos, document: &Document, id, done)`; `copies::forked_keys(document) -> [&'static str; 4]` in place of `FORKED_KEYS`; `ProjectRecords(pub Document)`; `ShellProjects::new(storage, document)`; `ProjectsVm::new_with(ports, i18n, links, document)`; `project::mount_list(ports, i18n, links, document)`.

`FakeDocument` keeps the three strings above, reads `{"version":1,"steps":[{"photos":[..]}]}`, and no wording.

- [ ] **Step 1: Failing tests** in `across/presentation_travels.rs`: `deleting_a_project_marks_its_presentation_and_photos` (a presentation naming `p-1`, `p-2`; after `delete`, the sync entries include `Kind::Presentation` `current` and `Kind::Photo` `p-1`, `p-2`, and the photo store keeps none once `remove_photos` has run) and `a_fork_names_the_photos_it_received` (copy naming two photos, one stored: `photos_lost == 1`).
- [ ] **Step 2:** `just test-host cityloom_editor`. Expected: FAIL to compile (new signatures).
- [ ] **Step 3:** Implement; move the project tests that use `PresentationStore` there and give the rest `FakeDocument`.
- [ ] **Step 4:** `just test-host` for `cityloom_project cityloom_editor`, `just test-wasm cityloom_project`. Expected: PASS.
- [ ] **Step 5:** Commit `refactor(project): reach the presentation through its port`.

### Task 6: Archive, share and account use the port

**Files:**
- Modify: `archive/{model.rs,vm.rs,tests.rs}`, `share/{model.rs,vm.rs,mod.rs,tests.rs}`, `account/mod.rs`, `cityloom_editor/src/lib.rs`, `across/`, `dependency_guard.rs`, `bazel/slices.bzl` (`DEPENDS["account"]["project"]`)

**Interfaces:**
- Consumes: `Document`, `FakeDocument`.
- Produces: `&dyn TravellingDocument` as the last parameter of `archive::model::{export, parse_and_validate, plan_import, apply}`, `Archive::{named_photos, received}`, `share::model::{compose, parse_and_validate}`, `Shared::{drop_photos, documents}`; `Document` as the last parameter of `ArchiveVm::{new, for_page}`, `ShareVm::new`, `OpenVm::new`, `share::{mount_share, mount_open}`, `account::draw_page`.

- [ ] **Step 1: Failing tests** in `across/presentation_travels.rs`:
  - `an_archive_made_before_reads_the_same`: import this literal, then `PresentationStore::load()` has title `"Rachel"`, one step on `w1` naming `p-1`, and the photo store holds `p-1` with alt `"A street"`. Take the envelope (`kind`, `version`) from `archive/model.rs`'s `export`; the body is `"presentation": {"version":1,"title":"Rachel","language":"fr-CA","steps":[{"place":"w1","photos":["p-1"]}]}, "photos": {"p-1":{"alt":"A street","mime":"image/jpeg","data":"/9j/"}}`.
  - `a_share_made_before_opens_the_same`: the same body in a share document.
  - `a_newer_presentation_is_refused`: with `"version":99` stored, `export` gives `ArchiveError::LocalPresentation { newer: true }` and `compose` the same `ShareError` it gives today.
- [ ] **Step 2:** `just test-host cityloom_editor`. Expected: FAIL to compile.
- [ ] **Step 3:** Implement; move tests that need the real presentation to `across/`. `ArchiveError::LocalPresentation` and its messages keep their names.
- [ ] **Step 4:** `just test-host` for `cityloom_archive cityloom_share cityloom_account cityloom_editor`, `just test-wasm`. Expected: PASS.
- [ ] **Step 5:** Commit `refactor(archive,share): reach the presentation through its port`.

Tasks 7 to 12 replace the plan's first Tasks 7 and 8, after the design's addendum of 2026-12-29 (presentation has
plugins of its own). Same constraints: no behaviour change, no browser spec changed, message ids unchanged.

### Task 7: The extension plugin kind

**Files:** `cityloom_plugin/src/lib.rs`, `bazel/slices.bzl`, `bazel/slices_test.bzl`, `cityloom_editor/src/guard_sources.rs`

**Interfaces:**
- Produces: `PluginKind::Extension(&'static str)` (the host's id), `id()` = `"extension"`; `PluginKind::listed() -> String`: `id()`, or `"extension:<host>"`, which is the value in `PLUGINS` of `bazel/slices.bzl`.

- [ ] Failing tests: `a_kind_is_listed_with_its_host`; in `slices_test.bzl`, with fake plugins: an extension may depend on its host, a travel plugin and the core; not on another output or extension; nothing but the editor (its host included) may depend on an extension.
- [ ] `bazel test //bazel/... //crates/cityloom_plugin:unit`: FAIL, then implement, PASS. `just test-host cityloom_editor` PASS. Commit.

### Task 8: Presentation becomes an output plugin

**Files:** `presentation/mod.rs` (`PLUGIN`), `presentation/document.rs` (`pub struct PresentationDocument`, from `cityloom_editor/src/lib.rs`), `cityloom_presentation/BUILD.bazel`, `bazel/slices.bzl`, `dependency_guard.rs`, `i18n_guard.rs`, editor `lib.rs`

**Interfaces:**
- Produces: `presentation::PLUGIN` = `{ id: "presentation", kind: Output, words: RESOURCES, page: Some(present.html, map: None) }` (the page moves to the screen plugin in Task 11); `presentation::document::PresentationDocument`.

- [ ] Failing test: the editor's `PLUGINS` tests gain presentation; `RESOURCES` leaves `CORE_RESOURCES`.
- [ ] `ORDER` ends `..., "account", "map", "presentation", "reporting"`; `PLUGINS["presentation"] = "output"`; drop `"presentation"` from other slices' `DEPENDS`; `DEPENDS["presentation"]` gains `project`. `CORE_STILL_USES` loses its `presentation` entry (an output plugin needs none).
- [ ] `just test-host`, `just test-wasm`, `bazel test //bazel/...` PASS. Commit.

### Task 9: The step port and the talk

**Files:** create `presentation/talk.rs`, `presentation/step.rs`, `presentation/step_street.rs`, `presentation/step_junction.rs` (the last two move out in Task 10); modify `present.rs`, `model.rs`, editor `lib.rs`, `across/presentation_pages.rs`

**Interfaces:**
- Produces, in `step.rs`: `Picture { figure, alt }`, `Figures { before, after }`, `At<'a> { city: &'a City, region: usize, i18n: &'a I18n, after: Option<&'a str> }`, and
  `trait StepKind { fn find(&self, city, key) -> Option<u32>; fn plan_box(&self, uid) -> Option<String> (default None); fn alts(&self, at, uid) -> Option<[String; 2]> (default None); fn figures(&self, at, uid) -> Option<Figures>; fn has_scenario(&self, at, uid) -> bool (false where `at.after` is None) }`; `type StepKinds = Rc<[Box<dyn StepKind>]>`.
- `model::Place { kind: usize, uid: u32 }` (the index in `StepKinds`).
- `talk::Talk`: `new(ports, i18n, city, region, kinds) -> Rc<Talk>`; `unreadable`, `places_missing`, `screens`, `title_of`, `line_of`, `photos_of`, `after_label_of` (tracked where `PresentVm`'s are), `after`, `plan_box`, `alts`, `figures` (each by `Shown`), `city`, `region`, `word`, `say`, `i18n`.
- `present::Drawing { Plan(StepDrawing), Figures(Rc<Figures>) }`; `Surroundings` gains `kinds: StepKinds`.

- [ ] Failing test in `across/presentation_pages.rs`: with a fake `StepKind` in `Surroundings` that claims one key, the step's drawing is the fake's figures (core knows no street or junction).
- [ ] Implement; every existing presentation test passes unchanged in what it asserts.
- [ ] `just test-host cityloom_presentation`, `just test-host cityloom_editor`, `just test-wasm cityloom_presentation`; `just e2e tests/present.spec.ts tests/presentation.spec.ts` PASS. Commit.

### Task 10: Street and junction step crates

**Files:** create `crates/cityloom_presentation_street/{BUILD.bazel,src/lib.rs,src/presentation_street/{mod.rs,i18n/{en,fr}.ftl}}` and `crates/cityloom_presentation_junction/{BUILD.bazel,src/lib.rs,src/presentation_junction/mod.rs}`; move the `presentation-map-*` messages and `Seen` to the street crate; editor `BUILD.bazel` and `lib.rs`; `bazel/slices.bzl`; the guards; `cityloom_shared/BUILD.bazel` visibility

**Interfaces:**
- Produces: `presentation_street::{PLUGIN, StreetStep}`, `presentation_junction::{PLUGIN, JunctionStep}` (each `impl StepKind`, `StreetStep`'s `plan_box` is `s-<uid>`), `Words::NONE` for a plugin that says nothing.
- `cityloom_presentation` depends on neither `cityloom_street` nor `cityloom_junction`.

- [ ] Failing test: editor `PLUGINS` tests list both, `extension:presentation`, no page.
- [ ] Move; `bazel query 'somepath(//crates/cityloom_presentation:lib, //crates/cityloom_street:lib + //crates/cityloom_junction:lib)'`: empty, or only through a core crate already allowed.
- [ ] `just test-host`, `just test-wasm`, `bazel test //bazel/...`, the two specs of Task 9 PASS. Commit.

### Task 11: The full screen crate and the format port

**Files:** create `crates/cityloom_presentation_screen/` (`present.rs`, `present_view.rs`, `keys.rs`, `figure_svg.rs`, `offline.rs`, `offline_vm.rs`, `offline_view.rs`, `text.rs`'s `readiness_text`, `mount_present`, `mount_canvases`, their messages and tests); create `presentation/format.rs`; modify `presentation/{vm,view,mod}.rs`, editor `lib.rs`, `across/presentation_pages.rs`, guards, `slices.bzl`

**Interfaces:**
- Produces: `presentation::format::Format { fn href(&self, storage: &dyn Storage) -> String; fn register(&self); fn check(&self); fn control(&self) -> AnyView }`; `PanelVm::new(ports, i18n, source, format: Rc<dyn Format>, copied)`, `mount_panel(ports, i18n, store, copied, format)`; `presentation_screen::{PLUGIN (page present.html), ScreenFormat::new(ports, i18n, area), PresentVm, ...}`. `presentation::PLUGIN.page` = `None`.

- [ ] Failing test: a panel over a fake `Format` links to its address and registers and checks it.
- [ ] Move; `just test-host`, `just test-wasm`, `bazel test //bazel/...` PASS.
- [ ] `just e2e tests/present.spec.ts tests/presentation.spec.ts tests/offline.spec.ts tests/share.spec.ts tests/archive.spec.ts` PASS with no spec changed. Commit.

### Task 12: Documentation and CI maps

**Files:** `CLAUDE.md`, `map/CLAUDE.md`, `presentation/CLAUDE.md` (split into the three new slices' files), `cityloom_reporting/src/reporting/CLAUDE.md`, `shared/CLAUDE.md`, `project/CLAUDE.md`, `Documentation/site/docs/architecture/{index,project-layout,runtime}.md` and fr-CA, `scripts/ci/features.json`, `scripts/ci/spec-map.json`

- [ ] Make the edits. `just docs-build`, `just check` PASS. Commit.
