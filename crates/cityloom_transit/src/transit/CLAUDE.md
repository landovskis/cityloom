# Transit slice (`cityloom_transit/src/transit/`)

Loaded when working in this folder; the root `CLAUDE.md` has the project-wide rules.

- `model.rs` (pure): `join` puts the worker's `cityloom_transitmodel::UnitFacts` on the editor's own network, giving `AreaTransit` by `RoadId` and `NodeId`. How the facts are made, and so what they mean (line direction, stops, passages), is `cityloom_transitmodel_builder`'s `aggregate.rs`.
- A road takes one stored street: of those sharing a way id, the one nearest its midpoint, within 5 m. So a cut piece finds its street, and each piece lists the stored street's stops, those beyond its cut ends included; one stop can be on two roads.
- Forward is `edge.from` to `edge.to`; a road that runs against the stored line has its directions, travel and stops swapped.
- A street with a feed's routes is `Provider::Feed`; else OpenStreetMap's routes, with no frequencies, travel or stops. A street with neither is left out.
- Each source's figures are of one season: the one holding today, else the next, else the last.
- A passage names ways, not roads, and two arms of a junction often share a way: `from` and `to` are picked by the route's direction on the arms and the turn's geometry (the matcher's 10 m, 30° and 150°). A passage that fits two pairs gives a `JunctionRoute` for each, so one route can be listed more than once at a junction.
