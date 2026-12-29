# Presentation and reporting become plugins

## Intent

Presentation mode and the design-review report become editor plugins, each on its own, and the core reaches neither
except through a port that `cityloom_editor` fills. The requester chose full separation over listed exceptions and over
a declaration-only registration. This is a refactor: nothing a person using CityLoom sees changes.

## Goals

- `presentation` and `reporting` are listed in `PLUGINS` of `bazel/slices.bzl` and of `cityloom_editor`.
- The report has its own crate, `cityloom_reporting` (slice `reporting`).
- No core crate depends on either crate, in shipped code or in tests, and no pair is added to `CORE_STILL_USES`. Its
  `presentation` entry goes.
- The build's rules and the dependency guard refuse a break.

## Non-goals

- No switch to turn a plugin off, and no runtime or dynamic loading.
- Core pages still name the features: the map's "Add to presentation" and its presentation level, the share page's
  second link to the presentation, the archive's `presentation` field and its errors, the `Presentation` sync record
  kind. Only code dependencies go.
- No change to the report's content, the archive or share formats, storage keys, synced records or the server.
- `map` keeps its use of the street and junction plugins.
- `cityloom_report` (the data) and `cityloom_report_pdf` (the writer) stay as they are.

Anti-goals: a behaviour change; a reporting crate that holds only words while the report stays in the map.

## Constraints

- `cityloom_editor` must not link `cityloom_report_pdf`.
- Archives and share links made before the change read the same after it.
- Slices depend only downwards in `ORDER`, and never on another slice's `vm` or views.

## Approaches

1. **Full separation (chosen).** A second kind of plugin, a reporting crate, ports from the core. Most work, no new
   exception.
2. **Listed exceptions.** The same kinds and crate, with the core still using presentation directly. Smaller, but
   `CORE_STILL_USES` grows, and it is meant only to shrink.
3. **Declaration only.** Register both, leave the report in the map. Quick, and the reporting plugin is a name only.

Filing both under the streets category was ruled out: the report covers transit routes too.

## Design

### Plugin kinds (`cityloom_plugin`)

`Plugin.category: Category` becomes `Plugin.kind: Kind`, `Travel(Category)` or `Output`. `Plugin.page` becomes
`Option<Page>`: reporting has none, presentation's is `present.html` (not a map page). `bazel/slices.bzl` names the
kind `output` in `PLUGINS`. The rail and `map_page` consider travel plugins only.

Rules:

| Who | May depend on an output plugin | May depend on a travel plugin |
| --- | --- | --- |
| core | no | only what `CORE_STILL_USES` lists |
| travel plugin | no | its own category (unchanged) |
| output plugin | no (not on each other either) | yes |
| `cityloom_editor` | yes | yes |

`ORDER` moves `presentation` and adds `reporting` after `map`, so an output plugin may use any core slice's model.

### Reporting

Moves from `cityloom_map` to `cityloom_reporting/src/reporting/` (model, vm, view, `i18n/`):

- `map/vm/report.rs` and `report_review.rs` and their tests;
- the download command, its running and failed state, `ReportNotice`, and the `map-report-*` messages (renamed
  `report-*`; a few reused `net-*` and `claim-*` keys are worded by key);
- the Share menu's item: the shell draws the item it is handed (id and message key) instead of knowing a report.
  `ui-report` moves with it.

The map stays core and hands out a snapshot: a `ReportInput` in `map::model` with the area's name, the city view, the
network report, each declared area with its streets (`AreaStreet` moves to `map::model`, as does the wording helper
`stop_line` needs), the region, the units and read access to the city for the place pages (a trait or callback that
`MapVm` answers, since `City` is not `Clone` and stays inside it). `MapPage` returns it on request, worked out with no rule run again, as today. `lib.rs` gives it to reporting when the item is pressed.
The map declares nothing named for the report.

Reporting uses `street::model`, `street::drawing`, `junction::model` and `junction::figure`. Those `ALLOWED` entries
move from `map/vm/report.rs` to it. `ReportNotice` gets its own slot in the three map pages.

### Presentation

The crate stays; what reaches into it from below is turned round.

- **Travelling document.** `project`, `archive` and `share` copy, delete, export and import the presentation and its
  photos by calling its store and model. They get a trait instead, declared in `project::model` (the lowest of the
  three): the document's storage key, record kind and field name; whether what is kept is usable; its raw value;
  whether a value can be kept; the photos it names; reading, carrying and dropping photos. Presentation implements it,
  and `lib.rs` hands it to the three, as it hands the sync its record sources. `account` builds its own `ArchiveVm`,
  so `mount_account` takes it too.
- **Plan drawing.** `MapData`, `CityDrawn` and `CityMaps` move to `shared`. `map` keeps `MapPlan` with plain methods,
  and `lib.rs` adapts it to presentation's `PlanMap`.
- **Panel.** `map::PresentationPanel` and `map::MakePanel` already are a port; they stay.
- Core tests that need a real presentation move to `cityloom_editor/src/across/`; core tests of the port use a fake.

## Delivery

Two stages, each green on its own: first the plugin kind, its rules and reporting; then presentation. Tests first: the
rule tests of `bazel/slices_test.bzl`, then the guards, then the moves. The `report`, `present`, `presentation`,
`offline`, `share` and `archive` browser specs must pass unchanged.

Also updated: the root and slice `CLAUDE.md` files, the Architecture pages (English and fr-CA),
`scripts/ci/features.json`, `scripts/ci/spec-map.json`, the guards' lists.

## Left to the builder

Names of traits and types, how `lib.rs` wires the Share menu's item, the order of the moves, and which tests move.

## Addendum, 2026-12-29: presentation has plugins of its own

Status: proposed, not yet approved. Where it differs from the sections above (presentation's page), it wins.

### Intent

The requester asked for both: plugins for what a step shows, and plugins for how a presentation is delivered. As
before, this is a refactor. Full screen stays the only way to deliver a presentation; a new format, such as a PDF
handout, is a later change of its own.

### Approaches

1. **A crate per plugin (proposed).** The build refuses a break, as it does for reporting. Three new crates.
2. **Traits and modules inside `cityloom_presentation`.** Much less moved and no new build rule, but nothing stops one
   plugin reaching into another or presentation reaching into street and junction.

### Crates

| Crate | Holds |
| --- | --- |
| `cityloom_presentation` | the document, its store, records and photos; the panel; the *talk* (below); the two ports |
| `cityloom_presentation_street` | a street step: its two maps' words (`Seen`, `presentation-map-*`) and its figures |
| `cityloom_presentation_junction` | a junction step: its two figures and their alt words |
| `cityloom_presentation_screen` | full screen: `present.html`'s view-model and view, keys, maps, figure labels, offline |

`cityloom_presentation` no longer depends on `street` or `junction`.

### Plugin kind

`cityloom_plugin` gains a kind for a plugin of a plugin, naming its host. All three are `Extension` of `presentation`.

| Who | May depend on an extension | What an extension may depend on |
| --- | --- | --- |
| core, travel, any other output | no | |
| its host | no | |
| another extension | no | |
| `cityloom_editor` | yes | |
| (an extension) | | the core, travel plugins and its host |

### The two ports

Both are declared in `cityloom_presentation` and filled by `cityloom_editor`'s `lib.rs`.

- **Step.** Given the city and a place's key: is this place mine; its drawing for the chosen scenario, which is either
  *in plan* (the maps' words, with figures to fall back on) or *two figures*; whether After has the scenario. A plugin
  never touches a canvas.
- **Format.** Given the project: the panel's link (label and address) and what else it shows on the panel, which for
  full screen is the offline line and its Make ready button.

The **talk** is what a format is given: the steps as they resolve in the city, each with its title, line, photos,
After label and drawing. It is `PresentVm` without the navigation, the screen and the canvases.

`presentation`'s `PLUGIN` has no page. `present.html` is the screen plugin's.

### Unchanged

The stored document, the archive and share formats, place keys, storage keys, message ids, and the `present`,
`presentation`, `offline`, `share` and `archive` browser specs.

### Not covered

A new kind of place (a transit route, a cycling network) still needs the document and the panel to take it. The step
port makes its drawing a plugin; it does not add it to the list of places a person can choose.
