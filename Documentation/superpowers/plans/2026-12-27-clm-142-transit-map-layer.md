# Transit Map Layer (CLM-142) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Transit layer on the map that colours streets by buses per hour for a chosen period.

**Architecture:** The `map` slice keeps a port (`MapTransit`, replacing `TransitNotice`) that `cityloom_editor/src/lib.rs` implements over `transit::TransitVm`. Banding is pure model code; the layer is a GeoJSON source of its own sent through `Mapper`. The city slice says which road each street uid is.

**Tech Stack:** Rust, Leptos 0.8, MapLibre (`web/mapcanvas.js`), Bazel, Playwright.

**Spec:** `Documentation/superpowers/specs/2026-12-27-transit-on-map-and-editors-design.md` (read it and the root `CLAUDE.md`).

## Global Constraints

- Start only after CLM-139 (PR 534) is merged; branch from that `main`. Names below are from its head `e69313c9`: check them first.
- English and fr-CA for every string, in the slice's `.ftl` files; fr-CA follows the OQLF.
- WCAG 2.2 AA; colour is never the only way anything is told; colour pairs go in `shared/contrast.rs`.
- Test-first; one commit per task. Before each commit: `just test-host <crate>` for each crate touched (`just db` first for `DATABASE_URL`), and `just test-wasm <crate>` where there is `cfg(wasm32)` code; `just format`.
- PR description carries `Release: minor`; `version.bzl` is not edited.
- Periods, in `Period::ALL` order, index 0 first: weekday 06–09, 09–15, 15–18, 18–23, Saturday 07–22, Sunday 07–22.
- Bands, buses per hour: under 5; 5 to under 10; 10 to under 20; 20 and over.

## Review Focus

- Layer left on, facts arrive after the page is drawn: the layer appears without any press (Task 4).
- Stored preference on, area with no timetable: off and disabled with the reason, preference not overwritten (Task 4).
- Stored preference is garbage or names period 9: off, weekday morning peak (Task 4).
- Network with roads the city leaves out (no lanes, loop, unnamed): figures still land on the right streets (Task 1).
- Read-only project: switch and period work (Task 4).

---

### Task 1: Which road a street number is

**Files:**
- Create: `crates/cityloom_city/src/city/ids.rs` (public module)
- Modify: `crates/cityloom_city/src/city/import.rs` (`Layout::from_network`: extract its filtering of roads and junctions into a function both use), the city's `mod.rs`
- Test: in `ids.rs`

**Interfaces — Produces:**
```rust
pub struct PlaceIds { pub roads: Vec<RoadId>, pub nodes: Vec<NodeId> } // uid n is at index n - 1
pub fn place_ids(network: &Network) -> PlaceIds;
impl PlaceIds {
    pub fn road(&self, uid: u32) -> Option<RoadId>;
    pub fn node(&self, uid: u32) -> Option<NodeId>;
    pub fn street_uid(&self, road: RoadId) -> Option<u32>;
    pub fn node_uid(&self, node: NodeId) -> Option<u32>;
}
```

- [ ] Write `uids_skip_the_roads_the_layout_leaves_out`: a network of three roads whose first is a loop (`from == to`): `road(1)` is the second road's id, `road(3)` is `None`, `street_uid(loop_id)` is `None`, and `City` built from the same network has `street_shape(1)` equal to the second road's line.
- [ ] Write `uid_zero_is_no_place`: `road(0)`, `node(0)` are `None`.
- [ ] Run `just test-host cityloom_city`; expect failure (no `place_ids`).
- [ ] Implement, sharing the filter with `from_network` so the two cannot drift.
- [ ] Run again; expect pass. Commit `feat: say which road each street number is (CLM-142)`.

### Task 2: Bands (map model)

**Files:**
- Create: `crates/transit/cityloom_transitmodel/src/map.rs`

**Interfaces — Produces:**
```rust
pub struct MapRoute { pub id: String, pub reference: String, pub agency: String, pub fetched: Option<String>, pub buses_per_hour: Option<[f64; 6]> } // both directions summed
pub struct MapStreet { pub routes: Vec<MapRoute>, pub openstreetmap: bool }
pub enum Band { Under5, From5, From10, From20 }
pub enum Line { Band(Band), Unknown }
pub fn buses(street: &MapStreet, period: usize) -> f64;
pub fn line(street: &MapStreet, period: usize) -> Option<Line>;
```

- [ ] Write tests: `bands_start_at_their_figure` (4.9→`Under5`, 5.0→`From5`, 10.0→`From10`, 20.0→`From20`); `a_street_sums_its_routes` (routes of 3.0 and 4.0 → `buses` 7.0, `From5`); `no_bus_in_the_period_is_no_line`; `openstreetmap_routes_are_unknown` (`openstreetmap: true` → `Some(Line::Unknown)`); `a_street_with_only_stops_is_no_line` (`routes: []`).
- [ ] Run `just test-host cityloom_map`; expect failure.
- [ ] Implement. Run; expect pass. Commit `feat: band a street's buses per hour (CLM-142)`.

### Task 3: The port and its adapter

**Files:**
- Modify: `crates/cityloom_map/src/map/vm/mod.rs` (`TransitNotice` → `MapTransit`), `map/mod.rs` (`transit_taker`), `crates/transit/cityloom_transit/src/transit/vm.rs`, `crates/cityloom_editor/src/lib.rs` (`TransitOnMap`, `transit_notice`)

**Interfaces — Consumes:** `place_ids`, `MapStreet`. **Produces:**
```rust
pub trait MapTransit { fn notice(&self) -> Option<String>; fn timetable(&self) -> bool; fn street(&self, uid: u32) -> Option<MapStreet>; }
impl TransitVm { pub fn timetable(&self) -> bool } // tracked; true when the facts held have a feed among their sources
```

- [ ] In `transit/tests.rs` write `there_is_a_timetable_once_facts_with_a_feed_come`: false before any answer, false for OpenStreetMap-only facts (no sources), true after facts with a source.
- [ ] In `cityloom_editor/src/lib.rs` tests write `the_map_is_given_each_street_s_buses_both_ways`: kept network of one two-way road, facts with one route of 6 forward and 3 backward in period 0 → `street(1).routes[0].buses_per_hour.unwrap()[0] == 9.0`, its `agency` and `fetched` set.
- [ ] Run both crates' tests; expect failure.
- [ ] Implement. The adapter builds `PlaceIds` once from `CityStore::network()`. `StreetRoute.buses_per_hour` `(f, b)` sums element by element.
- [ ] Run; expect pass. Commit `feat: hand the map each street's transit figures (CLM-142)`.

### Task 4: The layer's state (view-model and preference)

**Files:**
- Create: `crates/cityloom_map/src/map/vm/transit.rs`
- Modify: `map/vm/mod.rs`, `crates/cityloom_shared/src/shared/keys.rs` (`MAP_TRANSIT_KEY = "cityloom-map-transit"`, a preference: not in `SCOPED_KEYS` or `DESIGN_KEYS`)

**Interfaces — Produces (on `MapVm`):**
```rust
pub fn transit_available(&self) -> bool;         // facts have a timetable
pub fn transit_on(&self) -> bool;                // preference && available
pub fn set_transit_on(&self, on: bool);
pub fn transit_period(&self) -> usize;           // 0..6
pub fn set_transit_period(&self, period: usize); // out of range ignored
pub fn transit_lines(&self) -> Vec<(u32, Line)>; // empty when off
pub fn transit_list(&self) -> Vec<(Line, Vec<u32>)>; // lines grouped, busiest band first, Unknown last
```
The preference is stored as JSON `{"on": bool, "period": u8}`.

- [ ] Write one test each, against the port fakes and a fake `MapTransit`: the five Review Focus cases for this task (late facts: `transit_lines` empty, then non-empty after the taker is called with no other input; no timetable: `transit_on()` false, stored value unchanged; garbage and `{"on":true,"period":9}`: off/period 0 for garbage, period 0 for 9; read-only storage: `set_transit_on(true)` then `transit_on()` true), plus `the_choice_is_kept_for_the_next_visit`.
- [ ] Run `just test-host cityloom_map`; expect failure.
- [ ] Implement. Also run `just test-host cityloom_editor` (the storage-key and `i18n` guards).
- [ ] Commit `feat: remember the transit layer and its period (CLM-142)`.

### Task 5: Drawing the layer

**Files:**
- Modify: `map/vm/overlay.rs`, `map/vm/style.rs`, `map/vm/mod.rs`, `crates/cityloom_shared/src/shared/ports.rs` (`Mapper`, `NoMapper`, the fake), `shared/platform.rs` (`BrowserMapper`, `MapCanvas`), `shared/contrast.rs`, `web/mapcanvas.js`

**Interfaces — Produces:**
```rust
// overlay.rs: LineStrings along each street's shape, properties { hot: "s-<uid>", band: "under5"|"from5"|"from10"|"from20"|"unknown" }
pub fn transit(view: &CityView, projection: &Projection, lines: &[(u32, Line)]) -> String;
// style.rs
pub fn transit_layers() -> String; // source "transit"
// Mapper
fn set_transit(&self, layers: &str, data: &str);
```
Layer rules: a centred line, one width per band increasing with the band; `unknown` dashed; a casing; muted where not editable (`opacity()`), both themes by the `theme` global state. In `mapcanvas.js`, follow `setStops`, with the layers over `pieces` and `calming` and under `places-junction`; add `transit` to `idSources`; it is not in `hotAt`.

- [ ] Write `the_transit_lines_are_the_streets_shapes_with_their_band` (overlay); `each_band_is_wider_than_the_one_before_and_unknown_is_dashed` and `the_transit_lines_keep_3_to_1_on_the_ground_in_both_themes` (style/contrast, using the existing contrast helpers); `the_map_is_sent_an_empty_layer_when_transit_is_off` (vm, fake mapper).
- [ ] Run `just test-host cityloom_map`; expect failure.
- [ ] Implement; send from the same effect that sends places, again when facts, period or switch change.
- [ ] Run `just test-host cityloom_map`, `just test-host cityloom_shared`, `just test-wasm cityloom_shared`; expect pass. Commit `feat: draw streets by buses per hour (CLM-142)`.

### Task 6: Switch, period, legend, details and text list

**Files:**
- Modify: `map/view/details.rs` (beside `TransitLine` in `#map-transit-slot`; `PlacePane`), `map/i18n/{en,fr}.ftl`, `web/app.css`, `map/view/tests.rs`

Elements: `#map-transit-on` (checkbox), `#map-transit-period` (design system `Select`), `#map-transit-legend`, `#map-transit-list` (buttons showing the street, as `.net-link`, at most `NETWORK_PLACES` per band with the rest counted). A pressed street's details gain `#map-place-transit`: each route's reference and buses per hour in the period, its agency and the day fetched; "no bus in this period" or "frequency unknown" as fits.

- [ ] Write component tests, both languages: `without_a_timetable_the_switch_is_disabled_and_says_why`; `the_legend_names_all_four_bands_and_unknown`; `the_list_names_each_street_under_its_band`; `a_street_s_details_say_its_routes_agency_and_date`; `nothing_of_transit_is_drawn_before_facts`.
- [ ] Run; expect failure. Implement, the figures through `Units` number formatting in the page's locale.
- [ ] Run `just test-host cityloom_map` and `cityloom_editor`; expect pass. Commit `feat: the transit layer's switch, legend and list (CLM-142)`.

### Task 7: Browser test and documentation

**Files:**
- Modify: `tests/e2e/tests/map.spec.ts`, `tests/e2e/tests/fixtures.ts` (a stubbed `/api/transit` answer with one feed and one street), `website/docs/architecture/transit-facts.md` and its fr-CA copy, `website/docs/architecture/data-model-projects.md` and fr-CA (the key `cityloom-map-transit`), `map/CLAUDE.md`, `scripts/ci/features.json`, the test inventory in both languages

- [ ] Add a UI-tier test: turn the layer on, expect the source `transit` to hold one feature with its band, the legend visible, the choice kept after reload; axe-clean in both themes.
- [ ] Run `just e2e tests/map.spec.ts`; expect pass. Run `just docs-build` and `just verify`; expect pass.
- [ ] Commit `docs: the map's transit layer (CLM-142)`.
