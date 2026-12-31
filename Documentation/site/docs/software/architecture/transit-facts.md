---
title: Transit facts
sidebar_label: Transit facts
slug: /architecture/transit-facts
---

# Transit facts

This page follows what CityLoom knows of the buses on a street or junction, the transit facts, from the schedules to the
page. The worker computes them ahead of time, the server serves them and the page joins them to its own roads. Where the
schedules come from and how they are loaded is under [Transit feeds](./data-model-server.md#transit-feeds), the table
that keeps the facts under [Transit facts](./data-model-server.md#transit-facts). Paths below are relative to `crates/`.

The map page shows the routes and frequencies of the streets ([How the map shows them](#how-the-map-shows-them)). The
street and junction pages show those of one street or junction, and the street page also the travel times and the stops
([How the editors show them](#how-the-editors-show-them)).

```mermaid
flowchart LR
  feeds[("Loaded schedules<br/>Postgres")]
  site["The site<br/>metro tiles"]
  areas[("areas<br/>Postgres")]
  worker["cityloom_worker<br/>FactsJob"]
  facts[("transit_facts<br/>Postgres")]
  api["cityloom_api<br/>POST /api/transit"]
  page["Page<br/>TransitVm"]

  feeds --> worker
  site -- "SITE_URL" --> worker
  areas --> worker
  worker --> facts
  facts --> api
  api --> page
```

## Units

Facts are computed one unit at a time (`server/cityloom_worker/src/facts.rs`):

- a **tile** of one of the metro areas `montreal`, `quebec`, `sherbrooke`, `trois-rivieres`, `saguenay`,
  `drummondville`, `ottawa-gatineau`, `toronto` and `vancouver` (`CITIES`), fetched from the site. It owns the streets whose midpoint, and the junctions whose
  position, lie in the tile's square, so that the margin a tile shares with its neighbours is not counted twice;
- a **kept area** of the `areas` table, a place the server imported on request. It owns all of its streets and
  junctions.

## How they are computed

`unit_facts` (`transit/cityloom_transitmodel_builder/src/aggregate.rs`) takes the unit's streets, its OpenStreetMap bus
routes and every loaded schedule.

- **Matching.** The part of each route pattern's shape inside the unit (or, without a shape, its stops there) is matched
  to the streets (`matching.rs`); a shape point or stop more than 30 m from every road is left unmatched. Only streets
  with an OpenStreetMap way get facts.
- **Routes.** Each street a route runs along gets, for each direction and each of the feed's seasons, the departures of
  its patterns in six periods: the weekday morning peak (06:00 to 09:00), midday (09:00 to 15:00), evening peak (15:00
  to 18:00) and evening (18:00 to 23:00), then Saturday and Sunday (07:00 to 22:00). They are counted from the pattern's
  first stop, on the season's sampled Wednesday, Saturday and Sunday. A street's figure is what passes a point of it:
  where one pattern ends on the street and another starts, as at a terminus, each period takes the busier point, not the
  sum of the two. Parts that share 10 m or less only meet.
- **Travel times.** For each direction, season and period, the median time the departures take to cross the street, read
  from their stop times and interpolated between stops (`aggregate/travel.rs`). A street that a pattern's line does not
  cross from end to end has no time from it.
- **Stops.** Each stop goes on the street it is matched to, with the direction and the routes that serve it.
- **Junctions.** Each route through a junction gives the ways it comes from and goes to, and whether it goes straight,
  turns left, turns right or makes a U-turn, with the departures of its patterns in each season and period. The turn is read from the lines of the two streets themselves, over the
  10 m of each nearest the junction, not from the junction's position, which may be to one side of them. A street with less than 5 m of line, a remnant of cutting back
  from its junctions, gives no direction of its own. Where its two junctions are within 15 m, one crossing split in two,
  it takes the direction of the next street the route runs, so a turn across it is told at the first of them. Where they
  are farther apart, its direction is that from where the last street with a line before it ends to where the next one
  starts. When the editor joins the facts to its roads and no pair of arms makes the turn, it likewise does not let the turn rule out an arm under 5 m.
- **OpenStreetMap.** A street or junction with no route from a feed gets the bus routes OpenStreetMap maps there, with
  no frequency and no travel time.

The facts (`UnitFacts`, `transit/cityloom_transitmodel/src/facts.rs`) list their sources: the feed, the version read,
the day it was fetched, its agencies and its seasons. A feed that says nothing of the unit is not listed.

## When they are computed and how they are kept

- After each weekly refresh of the feeds, on Monday, every tile and then every kept area. The refresh runs only with a
  `TRANSITLAND_API_KEY`, and there is none at start-up: after a deploy, a tile with no facts waits for the next one,
  unless the pass below runs.
- As the worker starts, if any kept facts are of an older `FACTS_VERSION` and a schedule is loaded, every tile and then
  every kept area, with or without the key. With no schedule loaded, they are left as they are.
- Every hour, the kept areas that have no facts, with or without the key.

The worker reads the tiles from the site at `SITE_URL`, which has to be set on the worker. Without it the tiles are
skipped with a warning, and the areas are still computed. With a `TRANSITLAND_API_KEY` and no `SITE_URL`, the worker
also warns of it as it starts. With no schedule loaded at all, the tiles are left as they
are.

Each row of `transit_facts` holds the gzipped JSON and a `stamp`: a hash of the format's version (`FACTS_VERSION`), the
version of each feed and the unit's own data. A unit whose stamp would be the same is not computed again, so a change to
the computation alone takes effect only once `FACTS_VERSION` is raised.

## How they are served

`POST /api/transit` (`server/cityloom_api/src/api/transit.rs`) answers anyone. The body names either a metro area and one to
four of its tiles, `{"area", "tiles"}`, or a kept area by position and data date, `{"lat", "lon", "data"}`. Either may
carry `have`, the stamp of what the asker holds. The answer is one of:

- `{"stamp", "facts"}`: the facts of the units asked, joined over one list of sources;
- `{"unchanged": true}`: the stamp is the asker's;
- `{"available": false}`: none of the units has facts.

The route has the Origin check, its own rate limit per address, a 1 KiB limit on the body and a 32 MiB limit on the
facts unpacked for one answer. It builds two answers at a time; a request that waits 5 seconds for its turn is answered 503. A position is sent in the body only and is never logged.

## How the page joins them

The map, street and junction pages ask once their roads are ready (`editor/cityloom_editor/src/lib.rs`, `transit_facts`).
For an area with no date they ask for every tile within 500 m of the area's box, the tiles' own margin: a road belongs to the tile holding its
midpoint, which for a road entering the area may be past a tile seam. The transit slice
(`transit/cityloom_transit/src/transit/`) cuts the answer to the area plus 100 m, keeps it in the browser under
`cityloom-transit:<area key>` and shows the kept facts first on the next visit. It keeps the `FACTS_VERSION` of its
build with them, and offers their stamp as held only when that is its own: a tab still on an older build drops the
fields it does not know.

The page's roads are not the worker's: a street may be cut at the area's edge or merged. `join` (`model.rs`) gives a
road the stored street that shares an OpenStreetMap way with it, lies within 5 m of its midpoint and runs along it, the
nearest if several do. It swaps the directions where the road runs the other way, gives each stop to one of the roads
that took its street, and finds the roads a route enters and leaves a junction by. Of each source it shows one season:
the one that holds today, else the next one, else the last. A way through a junction has buses per hour only when both
of the roads it takes have a stored street, since nothing else says which way a passage runs along them.

The map says **No timetable is available** when the facts have no feed among their sources, or when nothing is kept and
the server has no facts or did not answer.

## How the map shows them

The map's **Transit** layer (`map/cityloom_map/src/map/vm/transit.rs`) draws the streets by buses per hour. The map does not
use the transit slice: it declares a port, `MapTransit`, that `editor/cityloom_editor/src/lib.rs` implements over `TransitVm`.
The facts are handed over late, and the layer appears when they come. It is the same on the three map pages, Streets
(`map.html`), Transit (`transit.html`) and Cycling (`cycling.html`): the switch and the period go from one to another.

- **Controls.** The switch **Show buses on the map** and the **Time period** beside it are at the city's level of the
  details. The layer is off, and on the weekday morning peak, at first. Both are kept in the browser under
  [`cityloom-map-transit`](./data-model-projects.md), for every project, and work on a read-only map. Without a
  timetable both are disabled, and the line **No timetable is available** says why, even where OpenStreetMap has routes.
- **Figure.** A street's figure is the sum of all its routes, both directions, in the period chosen. The bands are under
  5, 5 to under 10, 10 to under 20, and 20 and over (`transit/cityloom_transitmodel/src/map.rs`). A street with a timetable and no bus in the
  period is not drawn.
- **Drawing.** A band is a line along each side of the street, outside it, so it leaves clear the colour, highlight and
  selection of its own street, not always those of the streets near it ([Known limits](#known-limits)). The more buses, the wider the line and the further its colour from the ground. Routes that only
  OpenStreetMap knows are a dashed grey line, **Frequency unknown**. The lines are over the streets' pieces and traffic
  calming, and under the curbside uses, the stops and the junction marks. A press on a line goes to its street; where
  a street, stop or curbside use is there too, the press goes to that first.
- **In words.** While the layer is on, a legend names the bands and a list gives the streets of each, the busiest band
  first: eight of them, then how many more there are. Pressing one shows the street.
- **A street's details** list its routes, on or off the layer, each with its buses per hour in the period, its agency
  and the day its feed was fetched. Routes that only OpenStreetMap knows are listed once for each number (or name, where
  there is none) and agency, though OpenStreetMap often maps each direction and variant apart. Before the routes,
  **All routes** gives the street's total in the period, the sum that sets its band, or **No bus in this period**. No
  total is given where no route has a timetable, nor where those that do run no bus and another's frequency is unknown. A total that
  is given does not count the routes of unknown frequency.

## How the editors show them

Neither the street slice nor the junction slice uses the transit slice: each declares a port, `StreetTransitSource` and
`JunctionTransitSource`, that `editor/cityloom_editor/src/lib.rs` implements over the page's `TransitVm`. Nothing is drawn
until facts are held. Both pages name the agency and the day each feed was fetched; the street page also names them on
each travel time where a direction has more than one, and on each stop where there is more than one feed. A route that only OpenStreetMap
knows has no frequency and no travel time.

- **The street page**, at the Street level of the details, lists the routes of each direction with their buses per hour
  in the six periods, the scheduled time to travel the street, and the timetable's stops. Each direction is named for the
  end it heads for, with the point of the compass where both ends read the same, and for the street's two ends where it
  is a loop. A stop of the timetable is
  **On your street** when the street has one spanning its position or within 20 m (`STREET_STOP_M`) on the side traffic
  keeps to in its direction (either side where the street's motor lanes there all go one way, with no driving or bus lane both ways), **Not on your street**
  otherwise, or **Beyond this street** when it falls past an end. **Add stop** puts one of the standards profile's
  minimum length there, named as the timetable names it, as one step that Undo takes back. It is not offered on a
  read-only page.
- **The junction page** lists the ways the routes take through the junction, by the street they arrive by: route, turn,
  street left by and buses per hour. A street's level lists its own. The list shows the routes as they run today,
  whatever the design changes.
- **Signal priority** on a street starts at the timetable's buses per hour, arriving by it on a weekday morning, held to
  60; with no figure it starts at 12. The stored rate does not change when facts arrive later. Where it differs from the
  timetable's figure, the page says so, and a button takes the figure. The figure is worked out from the facts of the
  street, so it can differ from the sum of the turns listed as arriving by it: a bus that ends at the junction counts.

## Known limits

- **Areas made on request have no OpenStreetMap bus routes in production.** The road cuts the server imports them from
  hold ways only. Where no feed covers such an area, it has no bus information at all.
- **Only Montreal, Toronto and Vancouver have tile facts.** Of the metro areas listed under [Units](#units), they are
  the only ones whose tiles are built ahead of time and deployed. In the others, facts exist only for areas made on
  request.
- **Toronto and Vancouver have no timetable.** The feeds are Quebec's, so their facts hold only the bus routes
  OpenStreetMap maps.
- **Matching has not been tried on real data.** The aggregation is tested on small made-up networks and schedules. It
  has not been checked against a real feed and real streets.
- A piece of a cut street shows the travel time of the whole stored street.
- At zoom 14, a busy street's lines can cover neighbouring streets (wholly where they are short), hiding their status
  colour.
- Lines run across the cross street at junctions.
