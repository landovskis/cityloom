# Transit on the map and in the editors (CLM-141: CLM-142, CLM-143)

Written against CLM-139's branch (`alex/clm-139-transit-data-the-editor-receives-the-transit`, at `8705ba7c`), which
is not merged and was still changing as this was written (among other things, how the worker judges a turn on a very
short road). Plan against what merges. Paths under `crates/` are that branch's. Read `website/docs/architecture/transit-facts.md` and
`crates/transit/cityloom_transit/src/transit/CLAUDE.md` there first. CLM-139 must merge before either issue is built.

Where a paragraph says **(call)**, the writer decided it and it has not been confirmed.

## Intent

An advocate sees at a glance where the buses run and how often, and on each street and junction which routes use it,
from the agencies' published timetables. CityLoom 3.0 makes the case for bus priority with these facts.

## Goals

- CLM-142: a Transit layer on the map colouring streets by buses per hour for a chosen period.
- CLM-143: the street page lists a street's routes, frequencies, travel times and stops; a missing stop can be added.
- CLM-143: the junction page lists the routes through each arm, with each turn and its buses per hour.
- One figure for one thing: signal priority's bus rate starts from the timetable.

## Non-goals

Drawing or editing routes, live positions, ridership, estimates of time saved or any prediction. The report, the
presentation and the compare page do not change.

## Anti-goals

- Colour as the only way to tell anything.
- A frequency or travel time shown, or implied, where only OpenStreetMap knows a route.
- Two unrelated bus figures for one street of a junction.

## Constraints

CityLoom's `CLAUDE.md`: English and fr-CA, WCAG 2.2 AA, model / view-model / view, the slice dependency guard,
test-first, documentation in both languages, `scripts/ci/features.json`.

## Approaches

**Where the panels are built.** The `street` and `junction` slices are below `transit` in `ORDER`, so neither may use
it.

- A. The transit slice draws the street and junction sections and `lib.rs` places them in slots, as the presentation
  panel is placed on the map. Words and formatting live once; adding a stop goes back through a port.
- **B (chosen). Each page draws its own**, reading transit facts through a port its slice declares. The sections fit
  each page's levels and adding a stop is direct; wording and formatting appear in three slices.

The recommendation was A. B was chosen.

**Buses per hour of a turn.** **Count departures per passage in the worker (chosen)**, against showing the arriving
street's figure per arm, which overstates a turn where a route splits.

**Signal priority's rate.** **Timetable fills it, a typed value overrides (chosen)**, against the timetable replacing
the field, and against leaving the two apart.

## Design

### Ports

Each of `street`, `junction` and `map` declares a port with its own plain types. `street` and `junction` may not name
the transit slice's; `map` could, but keeps a port as its `TransitNotice` does. `cityloom_editor/src/lib.rs` implements them over `transit::TransitVm`, as `TransitOnMap` does for the
notice, and hands each to its page. The street and junction pages make a `TransitVm` as the map page does
(`transit_notice`: kept facts first, then an ask). Facts can arrive after the page is drawn, or never: the port is
handed over late, its reads are tracked, and nothing waits for it. Each slice words its own section in its own `.ftl`
files. The `cityloom_transitmodel` crate is data, not a slice; its `Period` may be used where the build rules allow.

Nothing transit says is drawn until facts exist. With facts but no feed among their sources, each surface says there is
no timetable, and still lists OpenStreetMap's routes where it has a list.

### Periods

The six of `Period::ALL`: weekday 06:00–09:00, 09:00–15:00, 15:00–18:00, 18:00–23:00, then Saturday and Sunday
07:00–22:00. The season shown is the one `join` already picks.

### Map layer (CLM-142)

- A Transit switch with the period chooser beside it (a `cityloom_ui` control). Both are a preference of the page: kept
  in browser storage under their own `cityloom-map-*` key, not in the project, never synced, usable read-only. Off and
  the weekday morning peak at first **(call)**.
- A street's figure is the sum of all routes, both directions, in the chosen period **(call)**.
- Bands, in buses per hour **(call)**: under 5, 5 to under 10, 10 to under 20, 20 and over. A street with a timetable
  and no bus in the period is not banded; its details say none.
- The band is a line along each side of the street, outside it (from zoom 17, outside its coloured edge too), above the
  pieces at close zoom and under junction marks **(call)**. Each band differs in width as well as colour. Status
  colouring, highlight and selection stay clear between the two lines, which a line down the street's centre would
  have covered **(call)**.
- A street with OpenStreetMap routes only is a dashed line of its own, named in the legend as routes of unknown
  frequency. A street with stops and no routes is not drawn.
- With no timetable among the area's sources, the switch is disabled and says why, even if OpenStreetMap has routes
  there.
- Pressing a street shows, in its details, its routes and the buses per hour of the chosen period, the agency and the
  day each feed was fetched.
- A legend names the bands. In text, the city level of the details lists the layer's streets by band while it is on,
  each a button that shows the street, capped as the network checks' findings are, with a count of the rest.
- Colour pairs go in `shared/contrast.rs`, both themes. Layers are built in `map/vm/overlay.rs` and `style.rs`, sent
  through `Mapper`.

### Street page (CLM-143)

At the Street level of the details, a transit section:

- Routes by direction (named as the page names the street's ends), each with its agency and its buses per hour for
  each of the six periods, in a scrolling table. OpenStreetMap routes have their reference, name and operator, and say
  the frequency is unknown.
- The scheduled time to travel the street, by direction and period. A street that is one piece of a longer stored
  street shows the whole stored street's time (a known limit of CLM-139), and the section says so wherever it cannot
  tell that the time is the street's own **(call: a standing note under the times is enough)**.
- The timetable's stops by direction, with the routes serving each, and whether each has a CityLoom stop.
- Under each feed's facts, the agency and the day fetched.

**Matching stops (call).** A timetable stop is on the right of its direction of travel (either side on a one-way
street). It is matched when a CityLoom stop on that side spans, or is within 20 m of, its position projected on the
street: the rule and figure of the worker's matcher (`STREET_STOP_M`, `matching.rs`), moved to where both can use it. Positions are converted to the anchored end that the street's stops are measured from. One CityLoom stop may
match several timetable stops. A timetable stop that projects beyond either end of the street (a cut street's piece
is given them) is listed as beyond this street, is not matched and has no Add button.

**Adding a stop.** An unmatched stop has an Add button, not drawn read-only. It adds, as one revision that Undo takes
back, a stop of the minimum length (`MIN_STOP_MM`), centred on the projected position and kept inside the street, on
that side, of `default_stop_kind`, named as the timetable names it (`Editor::add_stop_named`) **(call)**. Where the
editor refuses (overlap, too short, no anchored end), the button says why, with the existing refusals. It is offered
where Add a piece offers a stop (the street has a stops row). A side with no bus lane is not refused: the stop is added
and its `stop-lane` check says so, as for a stop added by hand.

### Junction page (CLM-143)

At the Junction level, routes grouped by the arm they arrive by; a street's level lists its own arm's. Each row: the
route, its turn, the arm it leaves by where known, and buses per hour for the six periods. Routes whose arriving arm is
not known, and OpenStreetMap routes (no turn, no frequency), are listed apart for the whole junction. The facts
describe today's service: a design that removes a street or forbids a turn does not change the list. Agency and day
fetched as on the street page.

### Departures per passage (CLM-143)

- `Passage` gains its departures per season, in `Period::ALL` order, and `FACTS_VERSION` becomes 2, so every unit is
  computed again. The page treats version 1 facts, or a passage without departures, as frequency unknown.
- Recomputing must not wait for the weekly refresh, which also needs `TRANSITLAND_API_KEY`: as the worker starts, if any
  kept facts are of an older version and schedules are loaded, it computes every unit once **(call)**.
- A pattern's departures count once for each distinct passage it makes, however often it repeats it (as streets do).
- A passage must be told apart by direction. Today two passages that name the same ways and turn (straight through,
  each way, along one way) are one, and `join` then gives it to each pair of roads that fits: with a count on it, each
  would show both directions' buses. The key and the facts gain the direction of travel on the way in and on the way
  out, and `join` uses them.
- `join` puts buses per hour on `JunctionRoute`. Where a junction stands for several OpenStreetMap nodes and a route is
  recorded at more than one for the same arms in and out, take the largest, not the sum **(call)**.

### Signal priority

Priority's `buses` per hour is one typed number per street, 12 by default, and the signal hour is computed from it on
several pages, not only the junction's.

- When priority is turned on, the figure stored is the timetable's: the weekday morning peak, the buses per hour of the
  arm's street's routes in the direction towards the junction, summed, rounded to a whole number and held to
  `MAX_BUSES_PER_HOUR` (60). It is read from the street's facts, not the passages, so a bus that ends there counts and
  an unplaced or doubled passage does not matter **(call)**.
- There is a timetable figure only where the arm's street has a feed's routes. Zero means it has them and none arrives
  in that peak. A street with no facts, only stops or only OpenStreetMap routes has no figure (it cannot be told from a
  street that did not match), and 12 is stored, as today.
- The field stays editable. Beside it the page says whether the number is the timetable's, and where it differs shows
  the timetable's and a button to use it (one revision).
- The stored number is what every page computes with. A new timetable never changes a design by itself **(call)**: it
  shows as a difference. Records already saved are untouched, and no record format changes.
- Where the sum was held to 60, the page says so.

## Delivery

Two pull requests, after CLM-139 merges. CLM-142 first; it needs no change to the facts. Then CLM-143. Each asks for a
minor release. Each updates `transit-facts.md` in both languages, which today says no view draws the facts.

## Testing

View-models against port fakes (facts late, never, OpenStreetMap only, no timetable, read-only); pure tests for bands,
stop matching, the default rate and per-passage counting, including the two-directions case above; component tests in
both languages; contrast for the new colours; one browser test per surface with stubbed facts.

## Left to the builder

Port and type names, layout inside each section, wording, the band colours and widths within the rules above, how road
and junction ids are translated in `lib.rs`, and the order of work inside each pull request.
