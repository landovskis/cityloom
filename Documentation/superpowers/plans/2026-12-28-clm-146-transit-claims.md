# CLM-146 Implementation Plan

> Executed natively in one session (superpowers:executing-plans), then one fresh reviewer over the branch.

**Goal:** presentation place steps show their claims with a transit claim's source; the report's Sources pages list
the feeds and licences behind printed transit claims.

**Spec:** `Documentation/superpowers/specs/2026-12-28-clm-146-design.md`

## Global Constraints

- English and fr-CA, same ids and variables; the presentation's language on slides.
- Views decide nothing; logic in the view-model, tested natively, failing test first.
- The presentation and the report only read the design.

## Review Focus

- A place with no claim (unchanged design): no claims list, maps keep their size.
- After names a scenario the place lacks: the baseline's claims, like its drawing.
- Three long claims with notes and photos on a 1280×720 stage: nothing overlaps or is cut.
- A kept feed no longer in the committed list: the report still names it.
- One feed behind many places: listed once.

### Task 1: claims on a place step

**Files:** `cityloom_presentation/src/presentation/{present.rs,present_view.rs,CLAUDE.md}`, `web/present.css`;
tests in `cityloom_editor/src/across/presentation_pages.rs`.

**Interface:** `PresentVm::claims(&self) -> Vec<Told>` (tracked; empty off a place step), `Told { text: String,
source: Option<String>, note: String }`, at most `DEFAULT_CHOSEN` (3), from `shared::claims::shown` over
`street|junction::model::claims::claims` of the design shown as After, with that design's `Choice`.

- [ ] Tests: the step tells the chosen claims in order; no more than three; a note is told; a scenario's own choice;
      none on the title; a transit claim has its source; the view draws `ul.present-claims` only when there are some.
- [ ] See them fail, implement, see them pass, commit.

### Task 2: licences on the Sources pages

**Files:** move `transit_feeds.json` and `feeds()` to `transit/cityloom_transitmodel` (the builder re-exports);
`shared/place_facts.rs` re-exports `Feed`, `feeds`; `map/vm/report.rs`, `map/i18n/{en,fr}.ftl`; the paths in
`scripts/ci/features.json` and the two docs pages (English and fr-CA).

**Interface:** `place_pages_up_to` also gives the `BTreeSet<(String, String)>` (feed id, date) of the places whose
printed claims include one with a `source`; `Facts::feeds` carries it to `sources`, which adds one group, "Transit
data": agency, schedule date, licence, licence address and the agency's fixed wording if it has one.

- [ ] Tests: a printed transit claim lists its feed once with agency, licence and address; no transit claim, no group;
      an unknown feed id is still named; fr-CA.
- [ ] See them fail, implement, see them pass, commit.

### Task 3: verify

- [ ] `just format`, `just test-host` and `just test-wasm` for the crates touched, `just verify`, and a look at a
      place step at 1280×720.
