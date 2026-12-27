# Transit slice (`cityloom_transit/src/transit/`)

Loaded when working in this folder; the root `CLAUDE.md` has the project-wide rules.

- `vm.rs` (`TransitVm`, a `Copy` handle): the facts of one area joined to the roads `CityStore` keeps for it. Kept facts show at once; `refresh` asks `TransitApi` with their stamp (`have`), by the metro's id and the area's tiles (`x_y`, four at most), or by position and date for a dated area (in the body only, never logged). An ask may never be answered, so none is waited for; a later ask's answer wins over an earlier one's. `notice` says there is no timetable: facts with no `sources`, or nothing kept and the last answer was none or did not come.
- `store.rs`: `cityloom-transit:<area key>` (`{stamp, facts}`, the key's base in `shared::keys`), the person's cache: never synced, exported or archived; `project::store` blanks it with a dated area's streets.
- `model.rs` (pure): `join` puts the worker's `cityloom_transitmodel::UnitFacts` on the editor's own network, giving `AreaTransit` by `RoadId` and `NodeId`. How the facts are made, and so what they mean (line direction, stops, passages), is `cityloom_transitmodel_builder`'s `aggregate.rs`.
- A road takes one stored street: of those sharing a way id, within 5 m of its midpoint and run along by it (its ends apart along the line by half the shorter of the two, so a short road past the line's end does not borrow it; any road along a closed line), the nearest. So a cut piece finds its street.
- Each stop of a stored street goes to the one road nearest it among those that took the street, so the pieces of a cut street count it once; a single piece has them all, those beyond its cut ends included. A stop can still be on two roads, one for each stored street that lists it.
- A cut piece carries the whole stored street's travel time: accepted, nothing is scaled.
- Forward is `edge.from` to `edge.to`; a road that runs against the stored line has its directions, travel and stops swapped.
- A street with OpenStreetMap's routes and no feed's is `Provider::OpenStreetMap`: those routes, with no frequencies or travel, and the feed's stops. Any other is `Provider::Feed`, one with only stops included (no routes, so it says nothing of which way a route runs). A street with no routes and no stops is left out.
- Each source's figures are of one season: the one holding today, else the next, else the last.
- A passage names ways, not roads, and two arms of a junction often share a way: `from` and `to` are picked by the route's direction on the arms and the turn's geometry (the matcher's 10 m, 30° and 150°). A passage that fits two pairs gives a `JunctionRoute` for each, so one route can be listed more than once at a junction.
