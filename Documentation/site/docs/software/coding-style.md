---
title: Coding style
slug: /coding-style
---

# Coding style

This page describes the style the code of CityLoom already has. A rule here is what most of the code does, so some
files differ from it. Where the code has no settled way, the page states no rule.

Each rule ends with what enforces it:

- **Tool**: a formatter, the compiler or a script checks it.
- **Guard**: a test about the code checks it (see [The guards](testing/levels.md#the-guards)); the rule names the test.
- **Review**: only the review of the pull request checks it.

How the code is organised (slices, layers, ports) is in [Architecture](architecture/index.md). How it is tested is in
[Testing](testing/index.md). The French terms and the spacing are in
[`Documentation/glossary-fr-ca.md`](https://github.com/alandovskis/cityloom/blob/main/Documentation/glossary-fr-ca.md). A path that starts
with a slice's folder (`street/…`) is in that slice's crate, `crates/…/cityloom_<slice>/src/<slice>/`; `sync/…` is in `crates/util/storage/src/sync/`; utility modules are in `crates/util/`; `lib.rs`, the guards and `across/` are in `crates/editor/cityloom_editor/src/`.

## What tools decide

- rustfmt lays out the Rust, and Prettier lays out `tests/e2e/`, `web/*.js` and `Documentation/site/`. `just format` runs both and
  `just check-format` only checks, as CI does (see [Tests and formatting](getting-started.md#tests-and-formatting));
  for `Documentation/site/` alone, the Documentation workflow runs the Prettier check. Example: `justfile` (`format`). **Tool**
- The code compiles with no warning: CI denies every compiler warning. Example: `.github/actions/bazel/action.yml`
  (`--config=ci`). **Tool**
- No formatter covers the rest, such as `web/*.css`, the HTML, `scripts/`, the SQL, the `.ftl` files, and the Markdown
  outside `Documentation/site/` and `tests/e2e/`: these are laid out by hand. Example: `web/app.css` (`:root`). **Review**

`just clippy`, which `just check` runs, fails on any finding. CI does not run it: there Clippy runs only for
[SonarCloud](testing/when-tests-run.md#sonarcloud), with its lints capped at warnings.

## Rust

### Names

- Types, functions and constants have the names Rust expects: the compiler warns about a name of another form.
  Example: `street/model/pick.rs` (`PickRefusal`, `said`). **Tool**
- The type of a view-model ends in `Vm`. Example:
  `project/vm.rs` (`ProjectsVm`). **Review**
- A trait that is used outside its file and adds the editor's rules to a type of `cityloom_streetsmodel` has the type's name
  followed by `Ext`. Example: `street/model/curb.rs` (`UseExt`). **Review**

### Modules and files

- In the editor, the server, `cityloom_streetmodel_builder` and the two report crates, a file of `src/` opens with a `//!`
  comment that says what the file holds. The crate roots of the server and of `cityloom_streetmodel_builder` (`lib.rs`,
  `main.rs`) have none, nor have some `tests.rs` of the editor. Example: `crates/util/cityloom_util_draw_model/src/iso/format.rs` (the file of `esc`).
  **Review**
- The imports at the top of almost every file are in up to three groups, with a blank line between them: the standard
  library, other crates, then this crate. Example: `project/vm.rs` (the imports above `ProjectsVm`). **Review**
- In `street/`, `junction/` and `map/`, each layer has its own folder (see [Layers inside a
  slice](architecture/index.md#layers-inside-a-slice)). Example: `layout_guard.rs`
  (`layered_slices_keep_their_files_in_model_vm_and_view`). **Guard** (`layout_guard.rs`)

### Errors and refusals

- There is no `unsafe`. Example: `crates/util/storage/src/store/crypto.rs` (`seal`) encrypts without it. **Review**
- The message of almost every `expect` states the fact that makes the failure impossible, in lower case apart from a
  name such as `HMAC`. Example: `crates/util/storage/src/store/crypto.rs` (`seal`: `"a key is 32 bytes"`). **Review**
- Outside the tests, almost every `unwrap()` is for a `write!` into a `String` or for the lock of a mutex. Input is
  never unwrapped. Examples: `map/view/svg.rs` (`map_svg`), `crates/util/storage/src/store/clock.rs` (`FixedClock`).
  **Review**
- A refusal of the model is usually an enum with one variant per reason. Example: `street/model/pick.rs`
  (`PickRefusal`). **Review**
- The words of such a refusal are a message, reached by its key, and the enum holds none (see
  [Translation](architecture/index.md#translation)). Example: `street/model/pick.rs` (`PickRefusal::said`). **Guard**
  (`i18n_guard.rs`) against wording in the files of its `MIGRATED` list, **Review** for the rest.

### Ownership and shared state

- The editor shares almost every value with `Rc`; the server and `cityloom_streetmodel_builder` share theirs with `Arc`.
  Examples: `street/vm/watch.rs` (`SheetWatch`), `crates/server/cityloom_api/src/app.rs` (`Account`). **Review**
- A value that is not `Send`, kept in a `StoredValue`, is put there with `new_local`. Example: `street/vm/watch.rs`
  (`SheetWatch::new`). **Tool** (the compiler)
- A Leptos component usually keeps its view-model in a `Copy` handle over an `Rc`. Examples: `junction/vm/watch.rs`
  (`Watch`), `street/vm/watch.rs` (`SheetWatch`), `crates/util/cityloom_util_view/src/bind.rs` (`Bound`). **Review**

### Constants and units

- Almost every constant of a model that holds one length, time or speed ends in its unit, such as `_MM`, `_S` or
  `_KMH`. Examples: `street/model/calming.rs` (`RAMP_MM`, `MAX_TABLE_SPEED_KMH`), `junction/model/mod.rs`
  (`GREEN_MIN_S`). **Review**
- A length that the street's and the junction's documents keep is a whole number of millimetres in an `i32`, in a
  field whose name ends in `_mm` (except `cycle`, the width of a roundabout's cycle track). The geometry computed from
  it is often in `f64`, in the models as in the drawing code. The imported network keeps a lane's width in metres, in
  an `f64` (`width_m` in `crates/streets/cityloom_streetsmodel/src/lane.rs`). Examples: `crates/streets/cityloom_streetsmodel/src/street/calming.rs`
  (`length_mm`), `junction/model/mod.rs` (`corner_mm`). **Review**
- A length is written for the person by `Units::*_in(…, locale)`, never by a `format!("{:.1}")` outside
  `crates/util/cityloom_util_text_model/src/units.rs`, and a number the person types is read by `parse_number`. Example: `crates/util/cityloom_util_text_model/src/units.rs` (`length_in`,
  `parse_number`). **Review**

## MVVM

Inside each slice, the code follows MVVM: a model, a view-model and a view, as the slice needs them. How these layers
are laid out in folders is in Architecture ([Layers inside a slice](architecture/index.md#layers-inside-a-slice)). A
rule here that says what a layer does not use is about the code outside tests.

### Model

- A model (`model.rs`, `model/`) names neither Leptos nor the browser (`web_sys`, `js_sys`, `gloo`, `wasm_bindgen`),
  and holds no signal. Example: `street/model/pick.rs` (`Pick`); `layer_guard.rs`
  (`a_model_that_names_leptos_or_the_browser_breaks_a_rule`). **Guard** (`layer_guard.rs`) for naming Leptos and
  the browser's crates, **Review** for a signal held through another type.
- The models of the street and the junction name no port and no store, so they read and keep nothing outside the
  page's memory. Of the other models, `archive/model.rs`, `share/model.rs` and `sync/model.rs` take the `Storage`
  port, and `map/model/corridor.rs` takes a `CityStore`. Example: `street/model/mod.rs` (`Editor`). **Review**
- A model has no words of its own for the person: it says a thing by a message key, alone or with its arguments
  (`Said`), and the thing is put into words outside the model, in the page's language. Only `Problem::say` in
  `street/model/measures.rs` asks for its words itself. Example: `street/model/calming.rs` (`calming_label`).
  **Guard** (`i18n_guard.rs`) against a literal that looks like words in the files of its `MIGRATED` list, **Review**
  for the rest.
- A model uses no view-model, view or `text.rs` of any slice. Example: `map/model/corridor.rs` (`plan`), which uses
  other models. **Guard** (`layer_guard.rs`) within `street/`, `junction/` and `map/`, **Review** elsewhere.

### View-model

- The state of a view-model is in private fields: a view reads it through methods, the getters, and changes it through
  methods, the commands. The exceptions are the goal (`GoalChoice`) and the fold of the passing checks (`PassFold`),
  neither of which is part of the design: a view-model hands out these objects, and the views change them by their own
  methods. The views only read the other objects handed out that hold signals and are not view-models, such as `I18n`.
  A getter that a view draws from usually tracks the signals it reads, so that the view is drawn again when they
  change. Only `version` of `StreetVm` and of `JunctionVm` hands out a bare signal, an `RwSignal`. Example:
  `project/vm.rs` (`rows`, `create`). **Review**
- A getter often gives what is ready to show, in the page's language. In the street and the junction, much of it comes
  as the `Said`s of the model's view (`View`, `JView`), which the Leptos views put into words. Example:
  `project/vm.rs` (`Row`, which `rows` gives). **Review**
- The files of the view-models (`vm.rs`, `vm/`) name no `web_sys`, `js_sys`, `gloo` or `wasm_bindgen`, nor Leptos's
  `document()` and `window()`: the browser is behind the ports (see [Ports](architecture/index.md#ports)). Example:
  `project/vm.rs` (`ProjectsVm`); `layer_guard.rs` (`a_view_model_that_names_the_browser_breaks_a_rule`).
  **Guard** (`layer_guard.rs`)
- A view-model uses no view. Example: `project/vm.rs` (`ProjectsVm`). **Guard** (`layer_guard.rs`) in
  `street/`, `junction/` and `map/`, **Review** elsewhere.
- A view-model that takes the ports is tested natively against their fakes, through `test_ports()`,
  `test_ports_with_time()` or another helper of `crates/util/cityloom_util_ports_model/src/ports.rs` (see [View-model
  tests](testing/levels.md#view-model-tests)). Example: `standards/tests.rs` (`setup`). **Review**

### View

- Almost every component takes its view-model (`vm: Rc<…Vm>`), shows what its getters give and calls its commands for
  what the person does. Example: `map/view/network_view.rs` (`NetworkChecks`, whose `row` calls `show_check`).
  **Review**
- A view changes the design only by a command of its view-model, and holds no `Editor`, `Junction` or `CityStore` of
  its own. In the street and the junction the command is often `edit`, which takes the model's edit as a closure.
  Example: `street/view/inspector.rs` (`commit_width`). **Review**
- A signal of a view's own holds only what its component needs while it is shown, such as what is typed or chosen
  there, what is open or pointed at, or a measured size. Only views of the street and the junction, and
  `crates/util/cityloom_util_design/src/scenarios_view.rs`, have such signals. Example: `street/view/green_tools.rs` (`Fields`). **Review**
- What a key does in the drawings of the street and the junction is mostly decided by a pure function with tests,
  whose answer the view carries out or hands to its view-model. The drawing of an area's outline on the map is a pure
  state machine with tests, which the view-model steps. Elsewhere, as for Enter in a field or the arrows in the map's
  search box, the view often tells the keys apart itself. Examples: `street/vm/keys.rs` (`on_section`),
  `junction/vm/keys.rs` (`on_drawing`), `restriction/draw.rs` (`Draw`). **Review**

## Leptos and SVG

- A component is named in `PascalCase`. Example: `map/view/network_view.rs` (`NetworkChecks`). **Review**
- The functions that return SVG as a string (see [Layers inside a slice](architecture/index.md#layers-inside-a-slice))
  use no Leptos, no signal and no DOM. Example: `street/view/plan/mod.rs` (`plan_svg`). **Review**
- Text put into SVG markup goes through `esc`. Example: `street/view/plan/mod.rs` (`thing`). **Review**
- A coordinate is almost always rounded before it is written into SVG markup, for example by `f1`. Example:
  `crates/util/cityloom_util_draw_model/src/iso/format.rs` (`f1`). **Review**

## Comments

- Almost every documentation comment begins with a capital and ends with a period. Example: `street/view/plan/mod.rs`
  (`plan_svg`). **Review**
- It usually says what the thing is, with a noun phrase (such as "The…" or "Whether…"), or what it does, with a verb
  in the third person (such as "Keeps…" or "Draws…"). Example: `crates/util/cityloom_util_draw_model/src/iso/format.rs` (`f1`). **Review**
- The Rust has only line comments, no block comments. Example: `crates/util/cityloom_util_draw_model/src/iso/format.rs` (`esc`). **Review**
- No `TODO` or `FIXME` is left in the Rust. Example: `crates/util/cityloom_util_draw_model/src/iso/format.rs` (`f1`). **Review**

## Tests

Where a new test goes is in [Testing](testing/index.md#where-a-new-test-goes).

- The name of almost every Rust test is a sentence that states the behaviour; none has a `test_` prefix. Example:
  `crates/util/storage/src/store/crypto.rs` (`two_seals_of_one_value_differ`). **Review**
- The unit tests kept in the file they test are almost always in a `mod tests` at its end, with `use super::*`.
  Example: `crates/util/cityloom_util_draw_model/src/iso/format.rs` (`tests`). **Review**
- A fake of a port is named for what it does in place of the port, such as `RecordingAnnouncer`, `MemoryStorage` or
  `FixedClock`. Examples: `crates/util/cityloom_util_ports_model/src/ports.rs` (`RecordingAnnouncer`), `crates/util/storage/src/store/clock.rs`
  (`FixedClock`). **Review**

## Other languages

### JavaScript

What belongs in JavaScript is in [Architecture](architecture/index.md#javascript).

- A `.js` file of `web/` opens with a comment that says what it does. Example: `web/mapcanvas.js` (the comment above
  `createMapCanvas`). **Review**
- The `.js` files of `web/` are ES modules, except `boot.js`, which is a classic script, and `sw.js`, a classic
  worker script. Example: `web/mapcanvas.js`
  (`createMapCanvas`). **Review**
- The `.js` files of `web/` declare with `const` and `let`, never `var`, and compare with `===`, never `==`. Example:
  `web/mapcanvas.js` (`here`, `themeNow`). **Review**

### TypeScript

- A spec takes `test` and `expect` from `./fixtures`. Example: `tests/e2e/tests/shell.spec.ts` (`expect`, `test`).
  **Review**
- The title of a spec's test is a sentence that states the behaviour. It begins in lower case, unless its first word
  is a name such as a key, a control or a language, and has no final period. Example: `tests/e2e/tests/street.spec.ts`
  (`a piece is selected with the arrow keys, announced, and shown in the details`). **Review**

### Python

- A Python file of `scripts/` has a docstring at its top and `from __future__ import annotations`, and imports only
  the standard library and the repository's own modules. Example: `scripts/ci/ci_changes.py` (`CI_CONFIGURATION`).
  **Review**

### Shell

- A script is POSIX `sh`, with a comment at its top that says what it does, and `set -eu`. Example:
  `scripts/check-version.sh` (`version_of`). **Review**

### CSS

- A stylesheet opens with a comment. Example: `web/app.css` (above `:root`). **Review**
- A colour is a custom property, used with `var(--…)`, apart from a few written in place, such as the `#000` of a
  mask. Example: `web/app.css` (`--accent`). **Review**
- A new colour pair for text or a control is measured in `crates/util/cityloom_util_draw_model/src/contrast.rs`. Example: `crates/util/cityloom_util_draw_model/src/contrast.rs`
  (`contrast`). **Guard** (`crates/util/cityloom_util_draw_model/src/contrast.rs`) for the pairs it lists, **Review** for adding a new one.
- A class is named in kebab case; a class made from a catalogue id keeps its spelling (`mat-rain_garden`). Example:
  `web/editor.css` (`insp-meter`). **Review**

### SQL migrations

- A migration is named `000N_name.sql` and opens with a comment. Its SQL is in lower case and its names are in snake
  case. Example: `crates/util/storage/migrations/0005_shares.sql` (`shares_user`). **Review**
- A merged migration is not changed: a new one is added. Example:
  `crates/util/storage/migrations/0003_work_project_kind.sql` drops and replaces `work_kind_check`, which
  `0002_work.sql` made. No check of the pull request looks for a change; when the server starts, its migrator
  (`migrate` in `crates/util/storage/src/store/db.rs`) refuses an applied migration whose checksum differs. **Review**

### Fluent messages

- A `.ftl` file opens with a comment that says what it words. Example: `project/i18n/en.ftl` (the comment at its top).
  **Review**
- The id of a message is in kebab case and a variable is in snake case; an id made from a catalogue id keeps its
  spelling (`material-rain_garden`). Example: `junction/i18n/en.ftl` (`jn-calls-said`, `$not_served`). **Review**
- A sentence is one whole message, with named placeables for what varies, and is not put together from pieces in the
  code. A placeable may be a word that is itself a message (`$kind` of `clock-except` in `street/i18n/en.ftl`), and
  whole messages may be joined, as sentences or as a list. A plural is a selector (`[one]` / `*[other]`). Example:
  `project/i18n/en.ftl` (`project-delete-confirm-links`). **Review**
- A kebab-case id written in a file of the guard's `MIGRATED` list exists in both languages. Example: `i18n_guard.rs`
  (`every_message_id_used_in_a_migrated_file_exists_in_both_languages`). **Guard** (`i18n_guard.rs`)
- Both languages have the same ids, with the same variables. Example: `crates/util/cityloom_util_view/src/testing.rs`
  (`parity_problems`). **Guard** (the parity test of the slice, see
  [Translation](testing/quality-attributes.md#translation)).

## Commits and pull requests

- The title of a pull request is one line that says what the change does. It begins with a capital and has no final
  period and no type prefix such as `feat:`. Example:
  `Keep a junction's folded options reachable by heading`. **Review**
- After what the change does, the title gives the issue's key, and no version. Example:
  `Keep a junction's folded options reachable by heading (CLM-50)`. The integration pull request is the exception: its
  title is `Release <version>: CLM-<a>, CLM-<b>`, or `Release: CLM-<a>` when there is no new version. **Review**
- A pull request does what its issue asks and nothing else: no refactor, rename or fix elsewhere. Example:
  `.claude/agents/merge.md` (What may change). **Review**
- Each change is a commit of its own, made once its tests pass. Example: `CLAUDE.md` (Conventions and gotchas).
  **Review**
- A pull request, apart from the integration pull request, does not raise the version in
  `version.bzl`. Its description asks for a release on a line of its own: `Release: major` for a
  breaking change, `Release: minor` for a feature, `Release: patch` for a
  fix, or `Release: none` for only documentation and CI configuration. Dependabot and Renovate write no such line: a person adds
  it before the pull request goes in a batch. The integrate agent merges pull requests as a
  batch, and raises the version once for it, on the integration pull request, where presubmit
  requires the higher version (see
  [What must pass before a merge](testing/when-tests-run.md#what-must-pass-before-a-merge)). Example:
  `scripts/batch.py` (`next_version`). **Tool** (presubmit's Version bump job) for leaving the version of a
  pull request with that line as it is, **Review** for the choice of level.
