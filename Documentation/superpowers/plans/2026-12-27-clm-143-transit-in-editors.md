# Transit in the Editors (CLM-143) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The street and junction pages say which buses use them and how often, a missing stop can be added, and signal priority starts from the timetable.

**Architecture:** The worker counts departures per junction passage (facts version 2). `street` and `junction` each declare a port with their own types, which `cityloom_editor/src/lib.rs` implements over `transit::TransitVm`; each slice draws and words its own section. Matching stops is pure street-model code.

**Tech Stack:** Rust, Leptos 0.8, Postgres (sqlx), Bazel, Playwright.

**Spec:** `Documentation/superpowers/specs/2026-12-27-transit-on-map-and-editors-design.md` (read it, the root `CLAUDE.md` and `website/docs/architecture/transit-facts.md`).

## Global Constraints

- Start after CLM-142 (`2026-12-27-clm-142-transit-map-layer.md`) is merged; it provides `city::ids::{place_ids, PlaceIds}` and `TransitVm::timetable()`. Line-level names are from CLM-139 at `e69313c9`: check them first.
- English and fr-CA for every string, in the slice's `.ftl` files; fr-CA follows the OQLF. WCAG 2.2 AA.
- Test-first; one commit per task. Before each commit: `just test-host <crate>` for each crate touched (`just db` first), `just test-wasm <crate>` where there is `cfg(wasm32)` code; `just format`.
- PR description carries `Release: minor`; `version.bzl` is not edited.
- `FACTS_VERSION` becomes 2. Periods are `Period::ALL` order, index 0 the weekday morning peak.
- Stop matching distance 20 m. Signal priority default 12, cap `MAX_BUSES_PER_HOUR` (60).
- OpenStreetMap-only routes never show a frequency or travel time.

## Review Focus

- Kept version 1 facts in a browser after deploy: page shows routes and turns with frequency unknown, no error (Task 3).
- A bus going straight through both ways on one way: each arm shows its own direction only (Tasks 1, 3).
- A stop beyond a cut street's end: listed, no Add (Tasks 5, 6).
- Add pressed twice, or facts refreshed after an Add: the stop shows matched, no second stop (Task 6).
- Facts arriving after priority was turned on: the stored figure does not change; the difference is shown (Task 9).

---

### Task 1: Departures per passage

**Files:**
- Modify: `crates/transit/cityloom_transitmodel/src/facts.rs`, `crates/transit/cityloom_transitmodel_builder/src/aggregate.rs`
- Test: `aggregate/tests.rs`, `facts.rs`

**Interfaces — Produces:**
```rust
pub const FACTS_VERSION: u32 = 2;
pub struct Passage { /* as now, plus, all #[serde(default)] */ pub from_forward: bool, pub to_forward: bool, pub departures: Vec<[u32; 6]> } // per season
```
`from_forward` / `to_forward` are `steps[0].forward` / `steps[1].forward`, relative to the worker's road, and are part of the passage key. A pattern adds its `departures` once to each distinct key it makes.

- [ ] Write `a_passage_counts_the_departures_of_every_pattern_through_it` (two patterns of 4 and 2 morning departures, same turn → one passage, `departures[0][0] == 6`); `a_pattern_passing_twice_counts_once`; `straight_through_each_way_is_two_passages` (same ways, `from_forward` true and false, each with its own count); `a_passage_of_version_1_reads_with_no_departures` (JSON without the new keys).
- [ ] Run `just test-host transit/cityloom_transitmodel_builder`; expect failure.
- [ ] Implement: collect the pattern's keys into a set, then add. `PassageKey` gains the two bools; its value becomes the departures.
- [ ] Run both transit crates; expect pass. Commit `feat: count the departures of each turn (CLM-143)`.

### Task 2: Recompute old facts when the worker starts

**Files:**
- Create: `crates/cityloom_store/migrations/0013_transit_facts_version.sql` (`alter table transit_facts add column version integer not null default 1;`)
- Modify: `cityloom_store/src/facts.rs`, `db/facts.rs`, `cityloom_worker/src/facts.rs`
- Test: `cityloom_store/tests/transit_facts_db.rs`, `cityloom_worker/tests/facts.rs`

**Interfaces — Produces:** `KeptFacts.version: u32`; `FactsRepo::has_older(&self, version: u32) -> Result<bool, RepoError>`.

- [ ] Write `facts_kept_before_the_version_column_are_older` (store) and `old_facts_are_all_computed_again_at_start_up` / `current_facts_are_left_alone_at_start_up` / `with_no_schedule_old_facts_are_left_alone` (worker, with no Transitland key).
- [ ] Run `just test-host cityloom_store` and `cityloom_worker`; expect failure.
- [ ] Implement: `spawn_new_areas`, before its first round, runs `after_refresh` when `has_older(FACTS_VERSION)`.
- [ ] Run; expect pass. Update the column table of `data-model-server.md` (both languages). Commit `feat: recompute old transit facts at start-up (CLM-143)`.

### Task 3: Join frequencies to junction routes

**Files:** Modify `crates/transit/cityloom_transit/src/transit/model.rs`; test `model/tests.rs`

**Interfaces — Produces:** `JunctionRoute.buses_per_hour: Option<[f64; 6]>` (replace `Eq` derives with `PartialEq`).

Rules: season by the source's `season`; `None` when `departures` is empty. When departures are present, a candidate arm must travel the passage's way: the arm's direction of travel (arriving: `edge.to == node` is forward; leaving: `edge.from == node` is forward), flipped where the road `runs_against` its stored street, equals `from_forward` / `to_forward`; an arm that took no stored street is not filtered. Routes with equal (source, id, turn, from, to) are summed within one stored node and the largest is taken across nodes. Version 1 passages keep today's behaviour.

- [ ] Write `each_arm_of_a_straight_through_gets_its_own_direction_s_buses`; `a_road_drawn_against_the_stored_line_still_takes_the_right_direction`; `version_1_passages_have_no_frequency`; `two_nodes_of_one_junction_do_not_double_the_buses`; `two_passages_of_one_node_on_one_pair_add_up`.
- [ ] Run `just test-host cityloom_transit`; expect failure. Implement (`streets()` also hands on which roads run against their line). Run; expect pass.
- [ ] Commit `feat: buses per hour of each turn (CLM-143)`.

### Task 4: Where a position falls along a street

**Files:** Modify `crates/cityloom_city/src/city/model.rs`; test there

**Interfaces — Produces:** `City::along_street_mm(&self, edge: u32, x_m: f64, y_m: f64) -> Option<i64>`: millimetres from node `a` along `street_shape`, `x_m`, `y_m` in the network's frame (`origin_m` gives the layout's origin; layout y runs south). Not clamped: beyond an end it is negative or over the length, measured along the end segment's line.

- [ ] Write `a_point_beside_the_middle_is_half_way`, `a_point_past_the_first_end_is_negative`, `a_point_past_the_last_end_is_over_the_length`, `the_sample_city_on_no_network_has_no_answer`.
- [ ] Run `just test-host cityloom_city`; expect failure. Implement; run; expect pass. Commit `feat: place a position along a street (CLM-143)`.

### Task 5: Matching timetable stops (street model)

**Files:**
- Create: `crates/cityloom_street/src/street/model/transit.rs`
- Modify: `crates/transit/cityloom_transitmodel/src/lib.rs` (`pub const STREET_STOP_M: f64 = 20.0`, moved from the builder's `matching.rs`), `bazel/slices.bzl` / `BUILD.bazel` only if the street crate needs the data crate

**Interfaces — Produces:**
```rust
pub struct TransitRoute { pub id: String, pub reference: String, pub name: String, pub agency: String, pub fetched: Option<String>, pub forward: bool, pub backward: bool, pub buses_per_hour: Option<([f64; 6], [f64; 6])> }
pub struct TransitTravel { pub forward: bool, pub seconds: [Option<u32>; 6], pub fetched: String }
pub struct TransitStop { pub id: String, pub name: String, pub forward: bool, pub from_a_mm: i64, pub routes: Vec<String>, pub agency: String, pub fetched: String } // routes: references
pub struct TransitStreet { pub routes: Vec<TransitRoute>, pub travel: Vec<TransitTravel>, pub stops: Vec<TransitStop> }
pub enum StopMatch { Matched, Missing { side: Side, at_mm: i32 }, Beyond }
pub fn match_stop(stops: &[Stop], frame: ZoneFrame, stop: &TransitStop, driving: Side, one_way: bool) -> StopMatch;
```
`at_mm` is measured from the frame's anchored end. `side` is the driving side of the direction of travel (right-hand traffic: forward → `Right`, backward → `Left`).

- [ ] Write: `a_stop_within_20_m_on_its_side_is_matched` (20 000 mm from a stop's end matches, 20 001 does not); `the_other_side_does_not_match_on_a_two_way_street`; `either_side_matches_on_a_one_way_street`; `a_street_anchored_at_its_last_end_measures_from_there`; `a_position_off_either_end_is_beyond`; `left_hand_traffic_stops_on_the_left`.
- [ ] Run `just test-host cityloom_street`; expect failure. Implement; also run the builder crate. Commit `feat: match timetable stops to a street's stops (CLM-143)`.

### Task 6: The street page's section and Add

**Files:**
- Create: `street/vm/transit.rs`, `street/view/transit_view.rs`
- Modify: `street/vm/mod.rs`, `street/mod.rs` (mount and `Sheet::transit_taker`), `web/street.html` (`<div id="street-transit-slot">` inside `#p-street`), `web/editor.css`, `street/i18n/{en,fr}.ftl`, `street/view/tests.rs`

**Interfaces — Consumes:** Task 5. **Produces:**
```rust
pub trait StreetTransitSource { fn timetable(&self) -> Option<bool>; fn street(&self) -> Option<TransitStreet>; } // None: no facts yet
impl StreetVm { pub fn set_transit(&self, source: Rc<dyn StreetTransitSource>); pub fn add_transit_stop(&self, id: &str, forward: bool) -> bool; }
impl Sheet { pub fn transit_taker(&self) -> impl FnOnce(Rc<dyn StreetTransitSource>) + 'static; }
```
Add: `Editor::add_stop_named(side, from_mm, MIN_STOP_MM, default_stop_kind(side, from_mm), false, Some(name))` with `from_mm = (at_mm - MIN_STOP_MM / 2)` clamped to `0..=length - MIN_STOP_MM`, through `core_edit` so it is one revision and picks the Stop level like `add_stop`. One way: every motor lane of the section runs the same direction.

Section: routes by direction (the street's end names) in a `DataTable` of the six periods; travel time by direction and period with the standing note that a piece of a longer street shows the whole stretch's time; stops with "on your street" / Add / "beyond this street"; agency and day fetched per feed; "no timetable" where `timetable() == Some(false)`, still listing OpenStreetMap routes as frequency unknown. Add is not drawn read-only, is offered only where the street has a stops row, and a refusal shows `CurbRefusal`'s words.

- [ ] Write vm tests: `adding_a_timetable_stop_is_one_step_that_undo_takes_back`; `an_added_stop_shows_matched_and_cannot_be_added_twice`; `a_stop_near_an_end_is_kept_inside_the_street`; `a_side_without_a_bus_lane_still_gets_the_stop_and_its_check_fails`; `nothing_is_added_read_only`.
- [ ] Write component tests, both languages: `no_section_before_facts`; `openstreetmap_routes_say_frequency_unknown`; `each_feed_says_agency_and_date`; `a_stop_beyond_has_no_add`.
- [ ] Run `just test-host cityloom_street`; expect failure. Implement; run; expect pass. Commit `feat: the street page lists its transit (CLM-143)`.

### Task 7: Street adapter

**Files:** Modify `crates/cityloom_editor/src/lib.rs`, `web/street.js` only if the mount order needs it

Generalize `transit_notice` to `fn transit_facts(ports, i18n, area, made: impl FnOnce(TransitVm))`, used by the map and both editors; `open_street` calls it with `sheet.transit_taker()`. The adapter maps the page's street uid by `place_ids`, stop positions by `City::along_street_mm` (through `Area::bounds().frame()`), route ids to references, and a stop's agency from the routes of the same feed.

- [ ] Write `the_street_page_is_given_its_routes_and_where_its_stops_fall` (kept network and facts; a stop half way → `from_a_mm` within 1000 of half the length) and `the_street_page_without_an_answer_is_left_as_it_is`.
- [ ] Run `just test-host cityloom_editor`; expect failure. Implement; run; expect pass. Commit `feat: give the street page its transit facts (CLM-143)`.

### Task 8: The junction page's list

**Files:**
- Create: `junction/model/transit_facts.rs` (`transit.rs` is priority)
- Modify: `junction/vm/mod.rs`, `junction/view/inspector.rs` (junction level and each street's level), `junction/mod.rs` (`Editor::transit_taker`), `junction/i18n/{en,fr}.ftl`, `junction/view/tests.rs`, `cityloom_editor/src/lib.rs`

**Interfaces — Produces:**
```rust
pub enum PassageTurn { Straight, Left, Right, UTurn }
pub struct TransitPassage { pub reference: String, pub agency: String, pub fetched: Option<String>, pub from: Option<u32>, pub to: Option<u32>, pub turn: Option<PassageTurn>, pub buses_per_hour: Option<[f64; 6]> } // from/to: street uids, as Arm.edge
pub trait JunctionTransitSource {
    fn timetable(&self) -> Option<bool>;
    fn passages(&self) -> Option<Vec<TransitPassage>>;
    fn arm_buses(&self, street: u32) -> Option<f64>; // Task 9
}
impl JunctionVm { pub fn set_transit(&self, source: Rc<dyn JunctionTransitSource>); }
```
`arm_buses`: the arm's `StreetTransit` with `Provider::Feed` and routes: sum, over routes, of period 0 in the direction towards the node (`edge.to == node` → forward, else backward). `Some(0.0)` when none arrives; `None` otherwise.

Lists: at the Junction level grouped by the arm arrived by, then "arriving street not known" and OpenStreetMap routes apart; a street's level lists its own arm's. Each row: route, turn, street left by, six periods; agency and day per feed. The list does not follow the design's removed streets or turn rules.

- [ ] Write tests: `routes_are_grouped_by_the_arm_they_arrive_by`; `a_route_with_no_known_arm_is_listed_apart`; `a_street_s_level_lists_only_its_own`; `the_arm_s_buses_are_those_coming_towards_the_junction` (8 towards, 3 away → `Some(8.0)`); `an_arm_with_only_stops_has_no_figure`; component tests in both languages for the table and "no timetable".
- [ ] Run `just test-host cityloom_junction` and `cityloom_editor`; expect failure. Implement; run; expect pass. Commit `feat: the junction page lists its transit (CLM-143)`.

### Task 9: Priority starts from the timetable

**Files:** Modify `junction/model/mod.rs` (`set_transit_priority_here`), `junction/model/transit.rs`, `junction/vm/mod.rs`, `junction/view/inspector.rs` (`priority_section`), `junction/i18n`

**Interfaces — Produces:**
```rust
pub fn timetable_rate(figure: Option<f64>) -> Option<(u32, bool)>; // (rounded, held to 60)
impl Junction { pub fn set_transit_priority_at(&mut self, uid: u32, mode: Option<Mode>, initial: u32) -> bool; } // set_transit_priority passes DEFAULT_BUSES_PER_HOUR
impl JunctionVm { pub fn use_timetable_buses(&self, uid: u32) -> bool; } // set_buses with the figure
```
A change of mode keeps the stored rate. No record format change.

- [ ] Write: `the_rate_is_rounded_and_held_to_60` (12.5→13, 75.0→(60, true), None→None); `priority_turned_on_stores_the_timetable_figure`; `a_zero_figure_is_stored_as_zero`; `without_a_figure_it_is_12`; `facts_arriving_later_do_not_change_the_stored_rate`; `using_the_timetable_figure_is_one_revision`; `the_rule_holds_in_a_named_plan`.
- [ ] Component test, both languages: the field says whether it is the timetable's; differing shows the figure and the button; held to 60 is said; no button read-only.
- [ ] Run `just test-host cityloom_junction`; expect failure. Implement; run; expect pass. Commit `feat: signal priority starts from the timetable (CLM-143)`.

### Task 10: Browser tests and documentation

**Files:** `tests/e2e/tests/street.spec.ts`, `junction.spec.ts`, `fixtures.ts`; `transit-facts.md`, the street and junction `CLAUDE.md`, `scripts/ci/features.json`, the test inventory; English and fr-CA

- [ ] UI-tier tests with a stubbed `/api/transit`: the street section lists a route and Add then Undo works; the junction lists a turn with its figure; both axe-clean.
- [ ] Run `just e2e tests/street.spec.ts tests/junction.spec.ts`, `just docs-build`, `just verify`; expect pass. Commit `docs: transit in the editors (CLM-143)`.
