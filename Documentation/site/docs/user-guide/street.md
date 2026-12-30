---
title: The street editor
slug: /street
---

# The street editor

Edit one street, drawn in 2.5D: arrange its pieces, read the checks.

## Details and notes

The Details panel shows what was chosen last (the street, a zone, a piece, or a stretch along the street) under the path
to it, Street › Zone 1 › Driving lane, whose steps go back up. The details are on the right; the Notes are a tray under
the drawing, closed at first to its handle (the status line and the tabs), which a tab or the ] key opens. Its Impact
tab opens with a Last change card: after each edit, undo, redo or start over (a grouped operation such as Make
pedestrian is one change) it lists the width each use gained or lost, then the checks that now pass and the ones that
now fail, and says whether the checks improved, regressed or both; it is a polite live region, updated a moment after
the edits settle. The width table is under it.

## Transform and templates

The Transform dialog, which previews each change (the street now and after, and what changes) before you Apply it, also
offers five street templates (Commercial main street, School street, Neighbourhood greenway, Bus corridor, Industrial
access street): each lays ordinary pieces out in the selected zone, fitted to the street's width, as one change you can
undo and keep editing; one that does not suit the street (a freeway, or a width outside what the template can use) stays
listed, disabled, with its reason. The School street also makes a school zone, as far as each part fits: a stretch of
the street (or the selected zone as a whole when it is too short to set one apart) with a speed limit of 30 km/h and a
raised table at its middle; it says which parts it applied and which it skipped, and why, and one Undo takes it all
back.

## Eye level

The Eye level button shows the street as a person standing on its sidewalk sees it, before and after your changes side
by side from the same place; a slider walks that person along the street, a switch puts them on the other sidewalk, and
the text under each picture says what it shows.

## Zones and what lies along the street

A zone has a speed limit of its own, set at the street level of the Details panel, or follows the street's. Along the
street you can put curbside uses, transit stops, trees and planting (tree pits, beds, rain gardens, bioswales). A Raised
tables, crossings, chicanes and modal filters row under the stops lets you add, move, resize and remove raised tables
(speed tables), raised crossings, chicanes (build-outs from alternate curbs that make the road bend; you pick the side
the first one is on) and modal filters (a barrier across the roadway that stops motor traffic and leaves a way through
for people on foot and on bikes) along the street, with refusals that say why and checks for their length, the speed
limit (lower for a chicane), bus and bike lanes (a chicane cannot cross one; a modal filter cannot cross a bus lane and
needs a sidewalk or a bike lane beside it), transit stops and junctions; the 2.5D draws tables with their ramps,
chicanes as blocks reaching into the roadway and a modal filter as one block across the motor lanes.

## Transit

Where CityLoom knows the buses of the area, the street level of the Details panel has a Transit section: the routes of
each direction with their buses per hour in each period, the scheduled time to travel the street, and the timetable's
stops, each said to be on your street or not, with an Add stop button for one that is missing. Without a timetable, the
routes OpenStreetMap maps are listed with no frequency.
