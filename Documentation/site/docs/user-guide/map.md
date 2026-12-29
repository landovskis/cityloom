---
title: The map
slug: /map
---

# The map

The city's streets and junctions on a map, beside one details panel of levels under a path from the city. The map is the
Streets page of a rail of categories, Streets, Transit and Cycling, which leads to the [Transit](#transit) and
[Cycling](#cycling) pages.

## The details panel

The city's level says whether the city works, then the guided goal, a row for each network check with its count, and
rows to the area rules, the selected streets and the changes, each a level of its own: the area rules are where an area
is drawn on the map and given a rule, and the selected streets are where a change is tried on all of them and applied. A
press on a place shows it in the details, with the checks it fails; a second press on it, or Open, opens its editor.

## Network checks

The map's Network checks look across the whole city: pedestrian streets without an unbroken sidewalk, arms without a
crossing or with too wide a one, lanes that jump in number where two streets join, and walking routes (a sidewalk that
stops, a part of the city people cannot walk to from the rest, and a block longer than 250 m). They are counted apart
from each place's own checks, and a check's row shows its findings, each naming the places it concerns.

## Streets on the map

The curbside uses of a street are drawn beside it from zoom 16 and its transit stops from zoom 15, and pressing one
shows the street. Where there is a timetable, the Transit layer draws the streets by
[buses per hour](../software/architecture/transit-facts.md#how-the-map-shows-them).

## Presentations

A presentation of the project is made here too: a place is added to it from its level in the details, and the
Presentation level words, orders and removes the places.

## Transit

The map again, under Transit on the rail, with the guided goal for buses and one network check: transit lanes that stop
at a junction. It has no "Does it work?" section; its status line says whether every street and junction passes its own
checks, and Streets lists those that do not. Where the area has a timetable or bus routes mapped in OpenStreetMap, two
more checks follow each route: how much of it has a transit lane and where the lane stops, and its stops, with those
that have no CityLoom stop, no shelter, or an unusable, short or narrow boarding area.

## Cycling

The map again, under Cycling on the rail, with one network check: cycling links cut off from the rest, and bike lanes
that stop at a junction. It has no guided goal and no "Does it work?" section; its status line is as on Transit.
