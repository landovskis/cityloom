# What the street page says: the markup of street.html.
st-page-description = Rearrange a street's fixed width: add, move and resize its pieces and see at once whether it fits.
st-details = Details
st-details-toggle-title = Show or hide the details ( [ )
st-key-select = select
st-key-reorder = reorder
st-key-resize = resize
st-key-bigger = bigger
st-key-edit-width = edit width
st-key-remove = remove
st-key-details-notes = details, notes
st-key-undo = undo
st-key-view = section, 2.5D
st-street-2-5d = Street in 2.5D
st-focus-hint = Arrows select. Shift+arrows reorder. + and − resize, with Shift for bigger steps. Enter edits the width.
st-focus-hint-read-only = Arrows select.
st-space-heading = Where the width goes
st-people-moved = People moved
st-sample-numbers = sample numbers
st-does-it-work = Does it work?
st-sample-limits = sample limits
st-your-changes = Your changes
st-transit-heading = Transit priority
st-about-street = About this street

# The catalogue: kinds of piece, modes and the groups of the add menu (crates/util/cityloom_util_text_model/src/catalogue.rs).
kind-sidewalk = Sidewalk
kind-planting = Planting strip
kind-bike = Bike lane
kind-travel = Driving lane
kind-bus = Transit lane
kind-parking = Parking
kind-median = Planted median
kind-loading = Loading zone
kind-shoulder = Shoulder
kind-bikerack = Bike rack
kind-bikeshare = Bikeshare station
kind-pole = Utility pole
kind-busshelter = Bus shelter
kind-busstation = Bus station
kind-bench = Bench
kind-terrace = Café terrace
kind-streetlamp = Street lamp
kind-buffer = Buffer
mode-foot = Walking
mode-bike = Biking
mode-transit = Transit
mode-vehicle = Cars and trucks
mode-green = Greenery
mode-neutral = Buffer
group-walking = Walking
group-greenery = Greenery
group-cycling = Cycling
group-transit = Transit
group-roadway = Roadway
group-furniture = Furniture
group-utilities = Utilities
group-calming = Traffic calming

# How the pieces stand against the street's width, and what is said after an edit.
fit-used = Every metre of the street is used
fit-left = { $amount } left to use
fit-over = { $amount } too wide. Make a piece narrower or remove one
status-used = { fit-used }.
status-unused = { $amount } of the street is still unused.
status-over = { fit-over }.
edit-done = { $label }. { $fit }.
edit-undone = Undone. { $fit }.
edit-redone = Redone. { $fit }.
selection-position = { $kind }, { $width }, { $index } of { $total }
started-over = Started over from the street as it is today. Undo brings your changes back.
measure-refused = That measure does not suit this street.
transform-refused = This change does not suit this street.

# The notes beside the section.
units-metres = metres
units-feet = feet
space-caption = Width by use, in { $units }
col-use = Use
col-measure = Measure
col-today = Today
col-design = Your design
col-change = Change
rev-step = Step { $n }
street-today = Street today
capacity-caption = People per hour, placeholder rates
capacity-row = People per hour
capacity-figure = { $n } per hour
capacity-from = { $change } from { $today } today
capacity-same = As today
check-fits-full = Every metre is used
check-fits-over = { $amount } too wide. Narrow or remove a piece.
check-access-ok = A lane of { $amount } or more
check-access-bad = No lane of { $amount } or more
check-passes = : passes
check-fails = : fails
failing =
    { $n ->
        [one] 1 check fails
       *[other] { $n } checks fail
    }

# The page around the section: heading, window title, title block, history, add menu, clock and welcome (street/view/page.rs).
header-between = between
header-and = and
header-steps = Along the street
header-prev = Previous street
header-next = Next street
header-toward = toward { $place }
header-step-none = No street carries on from this end.
ends-and = { $a } and { $b }
title-between = { $street } between { $ends } · CityLoom
title-street-editor = CityLoom street editor
block-street = Street
block-width = Width
block-changes = Changes made
block-osm = OpenStreetMap
block-data = Data
block-edited = Edited
block-imported = As imported
history-tools = Sheet tools
history-undo = Undo
history-redo = Redo
history-reset-title = Back to the street as it is today. Undo brings your changes back.
history-reset = Start over
add-button = Add a piece
add-hint = Goes after the selected piece.
add-hint-green = Goes at the first free place along the street.
add-hint-stretch = Goes into the chosen free stretch of its row.
add-matches = { $count ->
    [0] No matches
    [one] One match
   *[other] { $count } matches
}
add-search-label = Search what to add
add-topics-label = Topics
add-no-match = Nothing matches “{ $query }”.
clock-time-of-day = Time of day
clock-except = { $kind } except { $others }
clock-window = { $kind } { $from }–{ $to }
clock-window-days = { $kind } { $days } { $from }–{ $to }
clock-numbers-for = Numbers are for { $time }.
day-mo = Mo
day-tu = Tu
day-we = We
day-th = Th
day-fr = Fr
day-sa = Sa
day-su = Su
welcome-text = Add a piece, then drag to arrange. The width is fixed; a piece that does not fit turns orange.
welcome-dismiss = Got it

# The drawing of the section (street/view/mod.rs).
view-iso-label = Street editor, 2.5D view
# The view of the drawing, the section or the street in 2.5D (street/vm/mod.rs, street/view/page.rs).

# The Transit Priority Atlas measures, by lowercase code (crates/util/cityloom_util_text_model/src/atlas.rs).
atlas-a1-name = Transit Streets
atlas-a2-name = Transit Ways
atlas-a3-name = Transit and Direct Access Streets
atlas-b1-name = Center-Running Transit Lanes
atlas-b2-name = Center-Running Transit Lanes on Freeway Medians
atlas-b3-name = Static Alternate-Direction Center-Running Transit Lanes
atlas-b4-name = Dynamic Alternate-Direction Center-Running Transit Lanes
atlas-c1-name = Edge-Running Bidirectional Transit Lanes
atlas-d1-name = Offset Transit Lanes
atlas-e1-name = Curb-Adjacent Transit Lanes
atlas-e2-name = Curb-Adjacent Reversible Parking and Transit Lanes
atlas-e3-name = Transit Lanes on Freeway Shoulders
atlas-f1-name = Contraflow Transit Lanes
atlas-f2-name = Offset Contraflow Transit Lanes
atlas-g1-name = Offset Queue-Jump Lanes
atlas-g2-name = Curbside Queue-Jump Lanes
atlas-g3-name = Virtual Queue-Jump Lane
atlas-h1-name = Signal-Controlled Bus Gates
atlas-h2-name = Yield-Controlled Bus Gates
atlas-l1-name = Indirect Left Turn via Alternative Itinerary
atlas-l2-name = Indirect Left Turn within the Intersection
atlas-l3-name = Right-In/Right-Out
atlas-l4-name = Dead-Ending of Lateral Streets
atlas-m1-name = Bus Bulbs
atlas-m2-name = Signal-Protected On-Street Platforms
atlas-n1-name = Transit Modal Filter
atlas-tsp-name = Transit Signal Priority
atlas-tsp-note = The Atlas lists it as under development, and CityLoom has no signal timing to prioritise.
atlas-z1-name = Limited Traffic Areas
atlas-z1-note = An area of many streets, and CityLoom edits one street or one junction.
atlas-w-d-name = Dynamic Congestion Pricing
atlas-w-d-note = The Atlas lists it as in development, and a price needs a city and demand to act on.
atlas-w-f-name = Fixed-Fee Road Pricing
atlas-w-f-note = The Atlas lists it as in development, and a price needs a city and demand to act on.

# What a recognised measure is missing (street/model/measures.rs).
problem-narrow-lane = A bus lane is { $width } mm wide, and a transit lane wants { $min } mm
problem-no-platform = Center-running lanes need a median or platform beside them for stops

# The materials, curbs and directions of the catalogue (crates/util/cityloom_util_text_model/src/catalogue.rs).
material-asphalt = Asphalt
material-concrete = Concrete
material-permeable = Permeable paving
material-brick = Brick pavers
material-grass = Grass
material-planted = Planted bed
material-gravel = Gravel
material-trees = Street trees
material-rain_garden = Rain garden
curb-granite = Granite
curb-concrete = Concrete
curb-asphalt = Asphalt
curb-planted = Planted
curb-kassel = Bus-friendly curb
curb-bikefriendly = Bike-friendly curb
curb-island = Bus boarding island
direction-away = Away from you
direction-toward = Toward you

# The panel of the selected piece (street/view/inspector.rs).
inspector-sub = { $width } wide · { $at } of { $total } from the left
inspector-sub-timed = { $width } wide · { $at } of { $total } from the left · { $time }
inspector-width = Width
inspector-move-left = Move left
inspector-move-right = Move right
inspector-remove = Remove
inspector-step-wider = Wider by { $step } { $unit }
inspector-step-narrower = Narrower by { $step } { $unit }
inspector-allowed = Allowed { $min } to { $max } { $unit }
inspector-surface = Surface
inspector-surface-note = What it is paved with.
inspector-planting = Planting
inspector-planting-note = What is planted in it.
inspector-vehicle = Vehicle
inspector-bus = Bus
inspector-tram = Tram
inspector-times = Other times
inspector-times-base = { $kind } the rest of the day.
inspector-times-add = Add other times
inspector-variant-type = Type { $n }
inspector-variant-direction = Direction { $n }
inspector-variant-remove = Remove { $kind } at { $from } to { $to }
inspector-from = From
inspector-to = To
inspector-until = to
inspector-direction = Direction
inspector-direction-note = Which way traffic goes.
inspector-two-way = Two-way
inspector-curb = Curb
inspector-curb-note = The raised edge, if it has one.
inspector-curb-none = None (flush)

# The marks of the kinds, shown where a name does not fit (crates/util/cityloom_util_text_model/src/catalogue.rs).

# The drawing of the section (street/draw/iso/mod.rs).
svg-too-wide = { $length } too wide
svg-iso-label = { $name } in 2.5D, along a { $length } stretch. { $count ->
        [one] { $count } segment
       *[other] { $count } segments
    }.
svg-iso-label-stretch = { $name } in 2.5D, { $stretch }, along a { $length } stretch. { $count ->
        [one] { $count } segment
       *[other] { $count } segments
    }.
svg-iso-label-joint = { $name } in 2.5D, along a { $length } stretch centred on { $at }, where the section changes abruptly: the stretch { $near } is in front and the one { $far } beyond. The stretch { $stretch } has { $count ->
        [one] { $count } segment
       *[other] { $count } segments
    }.

# What the model says it did, put into words by `text::say` (street/model/mod.rs): the list of changes and what is announced after an edit.
rev-earlier = Earlier changes
rev-reset = Reset to existing
rev-add = Add { $kind }
rev-remove = Remove { $kind }
rev-move = Move { $kind }
rev-resize = Resize { $kind }
rev-resize-pair = Resize { $a } and { $b }
rev-surface = { $kind } surface: { $material }
rev-curb = { $kind } curb: { $curb }
rev-vehicle = { $kind } vehicle: { $vehicle }
rev-direction = { $kind } direction: { $direction }
rev-window = { $base } is { $kind } { $from }-{ $to }
rev-variant-direction = { $base } { $kind } direction: { $direction }
rev-variant-remove = Remove other times from { $kind }
rev-measure = { $code } { $name }
rev-word-none = none
rev-word-two-way = two-way
rev-word-tram = tram
rev-word-bus = bus
side-keeps-right = Traffic keeps right
side-keeps-left = Traffic keeps left
check-label-fits = Fits the street width
check-label-edges = Sidewalk on both sides
check-label-access = Room for emergency vehicles
check-detail-no-sidewalks = A freeway has no sidewalks
check-detail-both-sides = Both sides
check-detail-one-side = One side has no sidewalk
check-detail-side-ok = Lanes run the way this region drives
check-detail-side-bad = A lane runs against traffic that keeps { $side }
side-word-right = right
side-word-left = left

# A pedestrian street (street/model/mod.rs, street/view/page.rs, street/vm/mod.rs).
make-pedestrian-button = Make pedestrian
make-pedestrian-hint = Every driving, parking, loading, bus and shoulder piece becomes the kind you pick.
transform-button = Transform
transform-transit-hint = Arrange the street as one of these transit measures. Each one rebuilds the roadway as one change you can undo.
# The Transform dialog (street/view/transform.rs): its title, buttons, preview and the Atlas families of the transit measures.
transform-dialog-title = Transform this street
transform-close = Close
transform-cancel = Cancel
transform-apply = Apply
transform-preview-empty = Choose a change to see what it does to the street.
transform-now = Now
transform-after = After
transform-what-changes = What changes
transform-templates-fit = { $fit } of { $all }
transform-measure-title = { $code } · { $name }
transform-family-a = Transit streets
transform-family-b = Centre-running lanes
transform-family-c = Edge-running lanes
transform-family-d = Offset lanes
transform-family-e = Curb-adjacent lanes
transform-family-f = Contraflow lanes
rev-made-pedestrian = Made pedestrian
rev-speed = Speed limit { $kmh } km/h
rev-speed-not-set = Speed limit not set
rev-stretch-speed = Speed limit { $kmh } km/h { $stretch }
rev-stretch-speed-not-set = Speed limit not set { $stretch }
rev-stretch-speed-street = Speed limit back to the street's { $stretch }
street-now-pedestrian = { $street } is now a pedestrian street.
street-traffic-again = { $street } carries traffic again.
check-access-ped-ok = Sidewalks give an unbroken { $amount } or more
check-access-ped-bad = No unbroken sidewalk of { $amount } or more
check-detail-no-edges-pedestrian = No roadway, so no sidewalk is asked for

# Where the street changes along its length (street/model/zones.rs): a boundary moved, and why one cannot be.
# `to` counts from the plan's left end.
rev-boundary-move = Move a change along the street to { $to }
boundary-refused-elsewhere = The changes along this street were drawn on a road of another length or from its other end, so they cannot be moved here.
zone-refused-dragging = Finish the drag before changing the street.
# A stretch named in the middle of a sentence, its ends from the plan's left end ("Room for the transition from 49 m to 82 m").
stretch-mid = from { $from } to { $to }
pick-refused-no-anchor = Both ends of this street are cut by the edge of the map, so it can only be changed along its whole length.
pick-refused-too-short = A stretch must be at least { $min } long.
pick-refused-outside = That position is outside the street.
pick-refused-dragging = Finish the drag before picking another stretch.
pick-refused-no-boundary = No stretch boundary at either end of the pick.
# What is said of the stretch picked on the plan (street/vm/text.rs, picked_said); positions from the plan's left end.
stretch-picked = From { $from } to { $to }, { $length } long.
stretch-picked-differs = From { $from } to { $to }, { $length } long: { $what }.
stretch-whole = The whole street, { $length } long.
# What sets a picked stretch apart from the one beside it, listed in $what above.
stretch-what-added = { $kind } added on the { $side }
stretch-what-dropped = no { $kind } on the { $side }
stretch-what-width = { $kind } on the { $side } { $width } wide
stretch-what-speed = a speed limit of { $kmh } km/h
stretch-what-no-speed = no speed limit
stretch-what-pair = { $a } and { $b }
stretch-what-more = { $a }, { $b }
# Said after an edit that changed the picked stretch except where it lacked the piece changed.
edit-missed = Not changed from { $from } to { $to }: that stretch has no { $kind }.
# The plan's name for a screen reader, and the line under it naming the picked stretch.
st-plan-label = The street from its first end to its last, { $length } long
st-stretch = From { $from } to { $to } · { $length } long
# Where the plan's keyboard point is, said while it moves on its own (street/vm/text.rs, point_said).
st-point = At { $at }
# The name of the plan's keyboard point, a slider (street/view/plan/component.rs).
st-plan-point-label = Point along the street
stretches-elsewhere = The changes along this street were drawn when it was { $drawn } long; here it is { $loaded }.
check-curb-in = { $check }: { $instance }
check-stop-in = { $check }: { $instance }
check-stretch-in = { $check } { $stretch }
# The plan (street/view/plan/): the mark on an end of the street cut by the edge of the area.
plan-cut = Cut by the edge of the map

# The piece list (street/view/piece_list.rs).
st-pieces-heading = Pieces of the street
st-pieces-label = Pieces, left to right

# A length typed in a tool of the details panel that is not a number.
zone-bad-number = That is not a number.
st-street-sub =
    { $class ->
        [motorway] Motorway
        [arterial] Arterial street
        [collector] Collector street
        [pedestrian] Pedestrian street
       *[local] Local street
    } · { $width } wide · { $length } long
st-street-sub-free =
    { $class ->
        [motorway] Motorway
        [arterial] Arterial street
        [collector] Collector street
        [pedestrian] Pedestrian street
       *[local] Local street
    } · { $width } wide
st-speed-stretch-hint = For the stretch from { $from } to { $to }.
# Under a figure that differs between the runs of the pick: the one shown is the shown run's.
st-varies = Varies along the stretch
st-path-label = What the details are of
st-path-street = Street
st-path-gap = Free stretch
# `name` is a kind of piece, or a stop's own name.
st-path-step = { $name }
st-path-hint = Choose a piece, or pick a stretch on the plan, to change it.
st-speed-label = Speed limit
st-speed-not-set = Not set
st-speed-kmh = { $kmh } km/h
st-speed-street = Same as the street: { $kmh } km/h
st-speed-street-not-set = Same as the street: not set
svg-iso-transition = A transition of { $length } leads into the stretch { $stretch }.
svg-iso-curb = { $count ->
        [one] One curbside use is shown.
       *[other] { $count } curbside uses are shown.
    }
svg-iso-calming = { $count ->
        [one] One raised table is shown.
       *[other] { $count } raised tables are shown.
    }
svg-iso-chicane = { $count ->
        [one] One chicane is shown.
       *[other] { $count } chicanes are shown.
    }
svg-iso-filter = { $count ->
        [one] One modal filter is shown.
       *[other] { $count } modal filters are shown.
    }
svg-iso-green = Trees and plantings shown: { $count }.
svg-iso-stops = { $count ->
        [one] One transit stop is shown ({ $kinds }).
       *[other] { $count } transit stops are shown ({ $kinds }).
    }
check-boundary = where the street changes at { $at }
check-label-transition-room = Room for the transition
check-label-lane-drop = Lane drops
check-detail-transition-room = The transition needs { $need } but the stretch { $stretch } is { $room } long.
check-detail-transition-room-ok = Every transition fits in its stretch.
check-detail-lane-drop = A lane ends with no lane beside it to merge into.
check-detail-lane-drop-ok = Every lane that ends can merge.

# Curbside programmes (street/model/curb.rs): the uses along a street's curbside lane, what the model says it did to them, and why it refused.
curb-use-parking = Parking
curb-use-loading = Loading
curb-use-tree = Street tree
curb-use-planting = Planting
curb-use-rain-garden = Rain garden
curb-use-patio = Patio
curb-use-bike-parking = Bike parking
curb-use-platform = Transit platform
rev-curb-add = Add { $use } at { $at }
rev-curb-use = Change the use at { $at } to { $use }
rev-curb-resize = Resize the { $use } at { $at }
rev-curb-move = Move the { $use } to { $at }
rev-curb-remove = Remove the { $use } at { $at }
curb-refused-no-anchor = Both ends of this street are cut by the edge of the map, so curbside uses cannot be placed along it.
curb-refused-elsewhere = The uses of this curbside were drawn on a road of another length or from its other end, so they cannot be rearranged here.
curb-refused-overlap = That would overlap another use on the same side.
curb-refused-too-long = That would run past the end of the street.
curb-refused-time-windows = This lane changes with the time of day, so it cannot be divided into uses.
curb-refused-dragging = Finish the drag before changing the curbside.

# The checks of the curbside uses (street/model/curb.rs).
curb-instance = { $use } at { $at }, { $side }
check-label-curb-length = Curbside uses are long enough
check-label-curb-lane = Curbside uses have a lane
check-label-curb-crossing = Parking clear of crossings
check-label-curb-bike = Curbside uses clear of bike lanes
check-label-curb-sidewalk = Patios leave room on the sidewalk
check-detail-curb-length = { $use } is { $length } long, under the { $min } it needs.
check-detail-curb-length-ok = Every use is as long as it needs.
check-detail-curb-lane = There is no parking or loading lane here.
check-detail-curb-lane-ok = Every use lies on a parking or loading lane.
check-detail-curb-crossing = Parking and loading must stay { $amount } from a pedestrian crossing.
check-detail-curb-crossing-ok = Parking and loading keep clear of pedestrian crossings.
check-detail-curb-bike-door = Doors would open into the bike lane beside the parking. A buffer of { $amount } or more is needed.
check-detail-curb-bike-platform = Passengers cross the bike lane to board. The crossing is not drawn, so check it.
check-detail-curb-bike-ok = No use opens onto a bike lane.
check-detail-curb-sidewalk = The patio leaves { $have } of sidewalk; { $need } or more is needed.
check-detail-curb-sidewalk-ok = Every patio leaves room on the sidewalk.

# The curbside strips and their commands (street/view/curb_strip.rs, street/view/curb_tools.rs).
curb-gap = Free
curb-cell = { $name }, { $from } to { $to }, { $length } long, { $n } of { $total }
curb-cell-failing = Fails a check. See the checks.
curb-choose-gap = Choose a free stretch of the curbside first.
curb-choose-use = Choose a use on the curbside first.
st-curb-heading = Curbside uses along the street
st-curb-caption = Curbside, { $side }
st-curb-strip-label = Curbside uses, { $side }
st-curb-tools = Curbside commands
st-curb-use = Use
st-curb-length = Length ({ $unit })
st-curb-add = Add use
st-curb-remove = Remove use

# Transit stops (street/model/stop.rs).
stop-kind-curb = Curb stop
stop-kind-bulb = Curb extension
stop-kind-island = Boarding island
stop-word-sheltered = with a shelter
stop-word-unsheltered = without a shelter
rev-stop-add = Add { $kind } at { $at }
rev-stop-kind = Change the stop at { $at } to { $kind }
rev-stop-shelter = Stop at { $at }: { $state }
rev-stop-name = Name the { $kind } at { $at }
rev-stop-resize = Resize the { $kind } at { $at }
rev-stop-move = Move the { $kind } to { $at }
rev-stop-remove = Remove the { $kind } at { $at }

# The checks of the transit stops (street/model/stop.rs).
stop-instance = { $kind } at { $at }, { $side }
stop-instance-named = { $name } ({ $kind }, { $at })
check-label-stop-lane = Stops have a lane for the bus
check-label-stop-kind = Stops are built as their kind needs
check-label-stop-length = Stops are long enough for a bus
check-label-stop-width = Stops have room to board
check-label-stop-bike = Stops clear of bike lanes
check-label-stop-shelter = Shelters have room
check-detail-stop-lane = There is no bus or driving lane here for buses going the way traffic goes on this side.
check-detail-stop-lane-ok = Every stop has a lane for the bus.
check-detail-stop-kind-curb = A curb stop needs the bus's lane to run along the curb, with no parking or loading lane beside it.
check-detail-stop-kind-bulb = A curb extension needs a parking or loading lane beside the bus's lane.
check-detail-stop-kind-island = A boarding island needs a parking, loading or buffer piece beside the bus's lane, with a bike lane behind it.
check-detail-stop-kind-ok = Every stop is built as its kind needs.
check-detail-stop-length = The stop is { $length } long, under the { $min } a bus needs.
check-detail-stop-length-ok = Every stop is long enough for a bus.
check-detail-stop-width-curb = The sidewalk beside the stop is { $have } wide; { $need } or more is needed.
check-detail-stop-width-bulb = The curb extension and the sidewalk give { $have }; { $need } or more is needed.
check-detail-stop-width-island = The island is { $have } wide; { $need } or more is needed.
check-detail-stop-width-ok = Every stop has room to board.
check-detail-stop-bike-cross = Riders would cross the boarding area. The crossing is not drawn, so check it.
check-detail-stop-bike-narrow = The bike lane behind the island is { $have } wide; { $need } or more is needed.
check-detail-stop-bike-ok = No stop sends riders across the boarding area.
check-detail-stop-shelter-curb = The sidewalk beside the stop is { $have } wide; a shelter needs { $need } or more.
check-detail-stop-shelter-bulb = The curb extension and the sidewalk give { $have }; a shelter needs { $need } or more.
check-detail-stop-shelter-island = The island is { $have } wide; a shelter needs { $need } or more.
check-detail-stop-shelter-ok = Every shelter has room.
check-label-stop-junction = Stops clear of the junction
check-detail-stop-junction-crossing = A stopped bus would stand { $gap } from the pedestrian crossing; { $need } or more is needed.
check-detail-stop-junction-mouth = A stopped bus would stand { $gap } from where the junction begins; { $need } or more is needed.
check-detail-stop-junction-inside = The stop reaches into the junction.
check-detail-stop-junction-ok = Every stop stands clear of the junction.

# The stops rows and their commands (street/vm/row.rs, street/view/stop_tools.rs, street/model/stop.rs).
stop-label = { $kind }
stop-label-named = { $name } ({ $kind })
stop-label-sheltered = { $label }, with a shelter
stop-cell = { $name }, { $from } to { $to }, { $length } long, { $n } of { $total }
stop-choose-gap = Choose a free stretch of the street's edge first.
stop-choose-stop = Choose a stop first.
st-stop-heading = Stops along the street
st-curb-stop-heading = Curbside uses and stops along the street
st-stop-caption = Stops, { $side }
st-stop-strip-label = Stops, { $side }
st-stop-tools = Stop commands
st-stop-name = Name
st-stop-length = Length ({ $unit })
st-stop-remove = Remove stop
stop-refused-no-anchor = Both ends of this street are cut by the edge of the map, so stops cannot be placed along it.
stop-refused-elsewhere = The stops of this street were drawn on a road of another length or from its other end, so they cannot be rearranged here.
stop-refused-overlap = That would overlap another stop on the same side.
stop-refused-too-long = That would run past the end of the street.
stop-refused-time-windows = A stop cannot be placed on a lane that changes with the time of day.
stop-refused-dragging = Finish the drag before changing the stops.

green-kind-tree = Tree
green-kind-bed = Planting bed
green-kind-rain-garden = Rain garden
green-kind-bioswale = Bioswale
green-refused-elsewhere = The trees and planting of this street were drawn on a road of another length or from its other end, so they cannot be rearranged here.
green-refused-dragging = Finish the drag before changing the trees and planting.
green-refused-off-street = That would reach past the end of the street or the edge of its section.
green-refused-on-roadway = That cannot stand on the roadway.
green-refused-overlap = That would overlap another tree or planting.
rev-green-add = Add { $kind } at { $at }
rev-green-size = Change the size of the { $kind } at { $at }
rev-green-resize = Resize the { $kind } at { $at }
rev-green-move = Move the { $kind } to { $at }
rev-green-remove = Remove the { $kind } at { $at }
green-instance = { $kind } at { $at }, on { $across }
green-instance-off = { $kind } at { $at }
check-green-in = { $check }: { $instance }
check-label-green-host = Planting stands on a piece that can hold it
check-label-green-clear-path = Sidewalks keep a clear path
check-label-green-spacing = Trees spaced for their crowns
check-label-green-soil = Tree pits with enough soil
check-label-green-sightline = Planting clear of the corners at junctions
check-label-green-continuity = Bioswales unbroken
check-label-green-stop = Trees and planting clear of stop platforms
check-detail-green-host-roadway = Planting cannot stand on the roadway ({ $host }).
check-detail-green-host-wide = It is { $width } wide, wider than the piece under it ({ $host }, { $have }).
check-detail-green-host-overhang = It reaches { $over } past the piece under it ({ $host }).
check-detail-green-host-off = Its centre lies beyond the edge of the section here.
check-detail-green-host-ok = Every tree and planting stands on a piece that can hold it.
check-detail-green-clear-path = Only { $have } of sidewalk is left beside it; { $need } or more is needed.
check-detail-green-clear-path-ok = Every sidewalk keeps a clear path beside its trees and planting.
check-detail-green-spacing = { $tree } stands { $gap } from { $other }; the larger of their two crowns needs { $need } between their centres.
check-detail-green-spacing-ok = Every tree has the room its crown needs.
check-detail-green-soil = The pit is { $length } by { $width }, too small for { $tree }.
green-tree-s = a small tree
green-tree-m = a medium tree
green-tree-l = a large tree
check-detail-green-soil-ok = Every tree pit has enough soil.
check-detail-green-sightline = It stands { $gap } from a junction at the end of the street; { $need } or more is needed to keep the view clear.
check-detail-green-sightline-ok = No tree or bed blocks the view at a junction.
check-detail-green-continuity-short = The bioswale is { $length } long; { $min } or more is needed for it to carry water.
check-detail-green-continuity-host = The bioswale passes over a change of the piece under it, which breaks the channel.
check-detail-green-continuity-ok = Every bioswale runs unbroken.
check-detail-green-stop = It stands on the platform of this stop: { $stop }. Trees and planting keep clear of where people board.
check-detail-green-stop-ok = No tree or bed stands on the platform of a stop.

# The Green row, its commands and what the section says (street/view/green_strip.rs, street/view/green_tools.rs).
green-cell = { $name }, { $from } to { $to }, { $length } long, { $n } of { $total }
green-choose-element = Choose a tree or planting first.
green-host-choice = { $kind }, { $width }
green-size-s = Small
green-size-m = Medium
green-size-l = Large
rev-green-change = Change the { $kind } at { $at }
st-green-heading = Trees and planting along the street
st-green-caption = Trees and planting
st-green-strip-label = Trees and planting along the street. The arrow keys choose one; Alt with an arrow moves it 1 m along the street, with Shift 10 m.
st-green-tools = Tree and planting commands
st-green-kind = Kind
st-green-size = Size
st-green-at = Along the street, from the start ({ $unit })
st-green-host = Across, on
st-green-fine = Across, from the middle of that piece (cm)
st-green-length = Length ({ $unit })
st-green-width = Width ({ $unit })
st-green-change = Change
st-green-remove = Remove

# A raised table or crossing's names and refusals (street/model/calming.rs).
calming-kind-table = Raised table
calming-kind-crossing = Raised crossing
calming-kind-chicane = Chicane
calming-kind-modal-filter = Modal filter
calming-refused-no-anchor = Both ends of this street are cut by the edge of the map, so raised tables cannot be placed along it.
calming-refused-elsewhere = The raised tables of this street were drawn on a road of another length or from its other end, so they cannot be rearranged here.
calming-refused-dragging = Finish the drag before changing the raised tables.
calming-refused-outside = That would run past an end of the street.
calming-refused-overlap = That would overlap another raised table.
calming-refused-too-short = This element must be at least { $min } long.
calming-refused-freeway = A raised table cannot be placed on a freeway.
calming-refused-no-roadway = This street has no roadway to raise.
calming-refused-time-windows = A raised table cannot be placed where the roadway changes with the time of day.
rev-calming-add = Add a { $kind } at { $at }
rev-calming-kind = Change the raised element at { $at } to a { $kind }
rev-calming-resize = Resize the { $kind } at { $at }
rev-calming-move = Move the { $kind } to { $at }
rev-calming-remove = Remove the { $kind } at { $at }
rev-chicane-first = Change the side the { $kind } at { $at } starts on
# What the last change did to the street (street/vm/impact.rs and the Impact tab's card).
st-impact-heading = Last change
st-impact-empty = No change yet. Edit the street to see what it did to the space and the checks.
impact-no-effect = No effect on space or checks
impact-space-heading = Street space
impact-passing-heading = Newly passing
impact-failing-heading = Newly failing
impact-changed = The street changed
impact-started-over = Started over
impact-undone = Undone: { $what }
impact-redone = Redone: { $what }
impact-use-more = { $use }: { $before } → { $after } ({ $amount } more)
impact-use-less = { $use }: { $before } → { $after } ({ $amount } less)
impact-verdict-improved =
    { $passing ->
        [one] Improved: 1 check now passes.
       *[other] Improved: { $passing } checks now pass.
    }
impact-verdict-regressed =
    { $failing ->
        [one] Regressed: 1 check now fails.
       *[other] Regressed: { $failing } checks now fail.
    }
impact-verdict-mixed =
    Mixed: { $passing ->
        [one] 1 check now passes
       *[other] { $passing } checks now pass
    }, { $failing ->
        [one] 1 now fails
       *[other] { $failing } now fail
    }.
impact-verdict-unchanged = No change in the checks.

# Street templates (street/model/templates.rs, street/view/page.rs, street/vm/mod.rs).
rev-template = { $name } template
template-commercial = Commercial main street
template-school = School street
template-greenway = Neighbourhood greenway
template-bus-corridor = Bus corridor
template-industrial = Industrial access street
transform-templates-heading = Street templates
transform-templates-hint = Lay the street out as one of these templates. It replaces the pieces of the picked stretch with ordinary ones that you can edit and undo as one change.
template-school-applied-zone = The school zone runs from { $from } to { $to }.
template-school-skipped-zone = No separate school zone was made, so the picked stretch as a whole is the school zone. { $reason }
template-school-room = The stretch is shorter than a school zone of { $length } with { $min } to spare on each side.
template-school-applied-speed = The speed limit there is { $kmh } km/h.
template-school-skipped-speed = The speed limit stays at { $kmh } km/h: it is not above { $limit } km/h.
template-school-applied-table = A raised table is at { $at }.
template-school-skipped-table = No raised table was added. { $reason }
template-school-table-room = The school zone is shorter than a raised table of { $length }.
template-refused-freeway = { $name } cannot be applied to a freeway.
template-refused-narrow = { $name } needs a street at least { $min } wide. This street is { $row } wide.
template-refused-wide = { $name } cannot use a street wider than { $max }. This street is { $row } wide.

# The design checks of the raised elements (street/model/calming.rs).
calming-instance = { $kind } at { $at }
calming-instance-stretch = { $kind } at { $at }, in the stretch { $stretch }
check-calming-in = { $check }: { $instance }
check-label-calming-length = Raised elements long enough, on a roadway
check-detail-calming-length = A raised element of { $length } is too short: with ramps of { $ramp } it needs { $min } or more.
check-detail-calming-roadway = There is no roadway to raise here.
check-detail-calming-length-ok = Every raised element is long enough and stands on a roadway.
check-label-calming-speed = Speed limit suits raised elements
check-detail-calming-speed = The speed limit of { $kmh } km/h is above the { $max } km/h a raised element is meant for.
check-detail-calming-speed-ok = The speed limit of { $kmh } km/h suits raised elements.
check-detail-calming-speed-unknown = No speed limit is set, so it cannot be judged against the { $max } km/h a raised element is meant for.
check-label-calming-stop = Raised elements clear of transit stops
check-detail-calming-stop-overlap = The raised element overlaps the boarding area of a transit stop. Stop concerned: { $stop }.
check-detail-calming-stop-near = The raised element is { $gap } from the nearest transit stop; { $need } or more is needed. Stop concerned: { $stop }.
check-detail-calming-stop-ok = Every raised element stands clear of the transit stops.
check-label-calming-junction = Raised elements clear of the junction
check-detail-calming-junction-crossing = The raised element would stand { $gap } from the pedestrian crossing; { $need } or more is needed.
check-detail-calming-junction-mouth = The raised element would stand { $gap } from where the junction begins; { $need } or more is needed.
check-detail-calming-junction-inside = The raised element reaches into the junction.
check-detail-calming-junction-ok = Every raised element stands clear of the junction.
check-detail-chicane-length = A chicane of { $length } is too short: it needs two build-outs and the gap between them, { $min } or more.
check-label-calming-lane = Chicanes clear of bus and bike lanes
check-detail-calming-lane = A chicane narrows the roadway to one path, so a bus lane or a bike lane cannot go through it.
check-detail-calming-lane-ok = No chicane crosses a bus lane or a bike lane.
check-detail-filter-length = A modal filter of { $length } is too short: it needs { $min } or more.
check-label-calming-filter-bus = Modal filters clear of bus lanes
check-detail-filter-bus = A modal filter stops motor traffic, so a bus lane cannot go through it.
check-detail-filter-bus-ok = No modal filter crosses a bus lane.
check-label-calming-passage = Modal filters passable on foot and by bike
check-detail-filter-passage = A modal filter needs a sidewalk or a bike lane beside it so that people on foot or on bikes can get past it.
check-detail-filter-passage-ok = Every modal filter has a sidewalk or a bike lane to get past it.
# The raised elements' strip, tools and the words said on choosing one (street/view/calming_strip.rs, calming_tools.rs).
calming-gap = Free
calming-cell = { $name }, { $from } to { $to }, { $length } long, { $n } of { $total }
calming-cell-failing = Fails a check. See the checks.
calming-choose-gap = Choose a free stretch of the street first.
calming-choose-element = Choose a raised table, crossing, chicane or modal filter first.
st-calming-heading = Raised tables, crossings, chicanes and modal filters along the street
st-calming-caption = Raised tables, crossings, chicanes and modal filters
st-calming-strip-label = Raised tables, crossings, chicanes and modal filters along the street
st-calming-tools = Raised table commands
st-calming-kind = Kind
st-calming-length = Length ({ $unit })
st-calming-first = Starts on
st-calming-first-left = Left
st-calming-first-right = Right
st-calming-remove = Remove raised element

# The sources behind a rule (crates/util/cityloom_util_design_model/src/sources.rs, #78), shown under a check on the street and the junction pages and in the report.
src-summary = Source: { $status }
src-confidence-placeholder = placeholder, no source
src-confidence-unchecked = named, figures not checked
src-applies-placeholder = A placeholder of CityLoom's own. It stands in until an authoritative source replaces it.
src-applies-transition = Applies where a street's section changes along it: it sizes the taper between the two.
src-jurisdiction-ca = Canada
src-jurisdiction-qc = Québec
src-source = { $publisher }, { $title } ({ $jurisdiction })
src-open = Open reference
src-open-label = Open reference: { $title } (opens in a new tab)
src-applies-door-buffer = Parking beside a bike lane: the MTQ keeps 0.5 m between the lane and the parking marks, or widens the lane to 2 m, so that opening doors are less of a danger (§ 15.4.2.2). The Ville de Montréal's lane-width tool asks the same 0.5 m where doors are a concern, and CityLoom's buffer is that 0.5 m. The vélorue sheet's ideal 1 m beside a contra-flow lane is not modelled. Other uses beside a bike lane have no source.
src-applies-parking-setback = Parking and loading near an intersection: the last parking stall ends at least 5 m before the start of the corner's curb return (MTQ § 14.3.2.1, standard drawing 002). The Ville de Montréal's tool agrees: 5 m from the end of the corner radius, or from the crossing where one lies beyond it. CityLoom's 5 m clearance matches the figure but is measured from the crossing, not from the curb return.
src-applies-refuge = A median island that serves as a refuge for people on foot is at least 2 m wide (MTQ § 8.10.2, table 8.10–1). The Ville de Montréal's sheet asks at least 1.8 m wide (2.4 m targeted, as wide as the crosswalk bars) and 2.2 m deep, with a 150 mm kerb, and favours a refuge where the speed limit is over 30 km/h or there are two lanes or more each way. CityLoom suggests an island where a crossing is too long; its own figures are placeholders.
src-applies-sight-triangle = Obstacles are kept out of the visibility triangle at an intersection (MTQ § 7.11.1). The Ville de Montréal asks 5 m clear from the end of the corner radius, with the view kept open between 0.6 and 2.3 m high, and limits planting on a curb extension to 0.6 m (a driver 30 m away must see a pedestrian 1.5 m from the curb). CityLoom keeps trees and beds 5 m from a junction, as Montréal does; the view's height band and the planting limit are not modelled.
src-applies-stall-length = Parking stall length: the MTQ draws 6.7 to 7.5 m for a stall and 6 to 6.5 m for the first and last stall, for a vehicle 5 m long (standard drawing 001). CityLoom's own minimum for a parking use is lower and is a placeholder. For any other use the figure is a placeholder with no source.
src-summary-for = { $summary } ({ $check })
src-jurisdiction-mtl = Montréal
src-jurisdiction-none = No single jurisdiction
src-applies-diverter = A diverter on a vélorue leaves a 1.8 m passage for cyclists in both directions (Ville de Montréal's vélorue sheet). CityLoom's check asks only that a sidewalk or a bike lane lets people on foot or by bike get past; its own figures are placeholders.
src-applies-patio-sidewalk = Patio on the sidewalk: the Ville de Montréal's café-terrasse sheet keeps a walking corridor of at least 1.8 m on a local street and 2.1 m on a collector or arterial (2.5 m on a sidewalk over 5 m wide with heavy foot traffic). CityLoom keeps 1.8 m, the local-street figure; the other two are not modelled.
src-applies-stop-length = Bus stop length: the Ville de Montréal's bus-stop sheet asks a boarding platform at least 8 m long for a single-unit bus and 16 m for an articulated bus, to be checked with the STM. CityLoom's minimum is the 8 m of a single-unit bus; the 16 m is not modelled.
src-applies-stop-width = Boarding area: the Ville de Montréal's bus-stop sheet takes a clear boarding area at least 2.4 m deep (from the curb) and 1.5 m wide (CSA B651), and a platform recommended at least 2.2 m wide, 1.8 m at the least. CityLoom's 2.4 m matches the depth; its other widths are placeholders.
src-applies-stop-bike = Bike lane behind a boarding island: the Ville de Montréal's bus-stop sheet gives a raised one-way cycle track at a stop an absolute minimum of 1.5 m (at most 1.8 m for the raised part), and 2.3 m where the track stays at road level. CityLoom asks 1.5 m behind an island; the figure is a placeholder that matches the raised minimum.
src-applies-clear-path = Clear path beside planting: the Ville de Montréal's walking-corridor tool gives 1.8 m as its recommended minimum width (1.5 m is the provincial absolute minimum), and more where foot traffic is heavier. CityLoom's 1.8 m matches that minimum.
src-applies-pedestrian-access = Pedestrian street access: the Ville de Montréal's walking-corridor tool targets 2.0 to 2.3 m where foot traffic is low and 2.5 to 3.3 m where it is medium, never under 1.8 m. CityLoom asks an unbroken 3.0 m run; its figure is a placeholder within the medium-traffic range.
src-applies-raised-crossing = Raised crossing at a minor intersection: the Ville de Montréal's sheet makes the platform wider than 2.8 m along the street, typically 150 mm high, with vehicle ramps of 12.5 % (8 % at the least). CityLoom's raised elements follow it: a plateau of at least 3 m, 150 mm high, with 1.2 m ramps (12.5 %).
src-applies-atlas = Transit priority measures: the Transform dialog takes the codes and names of its measures from the Atlas toolbox. What each one does here (the lanes it needs, the widths it checks) is CityLoom's own placeholder, not the Atlas's guidance.
src-atlas-junction-label = Transit priority at junctions
src-applies-atlas-junction = Transit priority measures at a junction: the codes and names of the measures an approach can have (queue-jump lanes, bus gates and the like) come from the Atlas toolbox. What each one does here is CityLoom's own placeholder, not the Atlas's guidance.

# Guided design goals (crates/util/cityloom_util_design/src/goals.rs, crates/util/cityloom_util_design/src/goals_view.rs).
goal-heading = Guided goals
goal-legend = Planning goal
goal-none = No goal
goal-changes-nothing = A goal only points out checks and measures. It never changes the design.
goal-focus-note = The checks that bear on this goal are marked in the list.
goal-check-mark = Bears on your goal
goal-picks-summary = Measures to consider ({ $n })
goal-no-picks = This editor models no measure for this goal; the marked checks are the guide.
goal-measure = { $code }: { $name }
goal-conflict = Likely conflict with { $goal }: { $why }
goal-through-traffic-name = Reduce through traffic
goal-through-traffic-intro = Make the place a poor shortcut: slow or turn away vehicles that are only passing through, while keeping local access.
goal-school-route-name = Improve a school route
goal-school-route-intro = Make the way to school safe to walk and cycle: short crossings, clear sightlines, room on the sidewalk and slow traffic.
goal-buses-name = Prioritize buses
goal-buses-intro = Keep buses moving and easy to board: dedicated space, protected stops and no pinch points.
goal-fit-a1-through = A transit street leaves the roadway to buses and local access, so cars cannot use it as a shortcut.
goal-fit-a2-through = A transit way takes general traffic off the road altogether.
goal-fit-n1-through = A modal filter closes the street to cars at the junction, which ends the shortcut.
goal-fit-l3-through = Right-in, right-out stops cars turning across the street, which discourages cutting through.
goal-fit-l4-through = Dead-ending a lateral street removes a route through the neighbourhood.
goal-fit-a2-school = A transit way leaves the street without car traffic, which makes it calm to cross and walk beside.
goal-fit-n1-school = A filter at the junction keeps cars off the route children use.
goal-fit-m1-school = A bulb shortens the crossing and puts people where drivers can see them.
goal-fit-b1-buses = Center-running lanes keep buses clear of parking and turning cars.
goal-fit-c1-buses = Edge-running lanes in both directions give buses their own space at little cost.
goal-fit-e1-buses = A lane beside the curb is the simplest way to separate buses from traffic.
goal-fit-a1-buses = A transit street gives buses the roadway and limits what else uses it.
goal-fit-g1-buses = A queue-jump lane lets buses pass the queue and go first at the signal.
goal-fit-g2-buses = A curbside queue-jump lane lets buses pass the queue without extra width.
goal-fit-g3-buses = A virtual queue-jump lane gives buses a head start with no space taken.
goal-fit-h1-buses = A signal-controlled bus gate lets buses through where cars are stopped.
goal-fit-h2-buses = A yield-controlled bus gate lets buses through with little delay.
goal-fit-m1-buses = A bus bulb lets the bus stop in its lane and saves the time of pulling out.
goal-fit-m2-buses = A signal-protected platform lets people board without the bus leaving its lane.
goal-fit-n1-buses = A transit modal filter lets buses through where cars cannot go.
goal-conflict-a1-through-buses = the street stays open to buses, so check that the bus routes it needs are kept.
goal-conflict-n1-through-buses = a filter that stops buses as well delays them; keep the bus gap open.
goal-conflict-l3-through-school = cars forced to turn right may move onto the streets around the school.
goal-conflict-l4-through-school = diverted cars load the neighbouring streets, which may be the ones children use.
goal-conflict-n1-school-buses = a filter that stops buses cuts their route; keep a gap that lets them through.
goal-conflict-e1-buses-school = the curb lane is where parents stop to drop children off.
goal-conflict-h1-buses-through = a bus gate invites drivers to look for another way, which is the traffic this goal wants to reduce elsewhere.
goal-conflict-m1-buses-school = a bulb takes curb space that drop-off or a school crossing may need.


# A speed target a standards profile sets for the street's class (#79); the check exists only with such a profile.
check-label-speed-target = Speed limit within the target for its class
check-detail-speed-target-over = The highest speed limit, { $kmh } km/h, is over the { $target } km/h target for a { $class } street.
check-detail-speed-target-ok = The highest speed limit, { $kmh } km/h, is within the { $target } km/h target for a { $class } street.
check-detail-speed-target-none = No speed limit is set; the target for a { $class } street is { $target } km/h.

# Guided design goals on the map (cityloom_map/src/map/view/goal_view.rs).
goal-use = Review { $change }
goal-select-first = Select streets on the map to review this change.
goal-fit-greenway-through = A quiet neighbourhood greenway gives cyclists the street and leaves cars little reason to cut through.
goal-fit-pedestrian-through = Making the streets pedestrian takes cars off them altogether.
goal-fit-school-school = A school street is walking first, with a single shared lane between planting and the sidewalks.
goal-fit-bus-corridor-buses = A bus corridor gives buses a lane at each curb.
goal-conflict-greenway-through-buses = a greenway has no bus lane and is not built for a bus route.
goal-conflict-pedestrian-through-buses = a pedestrian street cuts the buses that use it.
goal-conflict-school-school-buses = the shared lane has no room for a bus lane.
goal-conflict-bus-corridor-buses-school = the bus lane at the curb is where parents stop to drop children off.

add-stops-no-lane = Stops need a lane a bus can stop in on this street.
add-green-no-host = Trees and planting need a piece off the roadway, such as a sidewalk.
add-calming-no-anchor = Both ends of this street are cut by the edge of the map, so traffic calming cannot be placed along it.
green-refused-no-anchor = Both ends of this street are cut by the edge of the map, so trees and planting cannot be placed along it.

# What differs between two designs of a street (street/model/compare.rs).
cmp-piece-added = Added: { $kind }, { $width }
cmp-piece-removed = Removed: { $kind }, { $width }
cmp-piece-kind = { $from } becomes { $to }
cmp-piece-width = { $kind }: { $a } → { $b }
cmp-lanes = { $direction }: { $a } → { $b }
cmp-stretches-differ = The stretches along the street are not the same in the two designs.
cmp-other-piece-details = piece details or order
# The name of the plan of a street with no length.
cmp-plan-label = Plan of the street
# Of a Verified rule, one line for a figure: its value, the document, where in it, and the day it was checked.
src-confidence-verified = named, figures verified
src-confidence-profile = set by the standards profile
src-applies-profile = The standards profile in force sets figures of this rule. CityLoom's built-in figures are placeholders with no source.
src-applies-profile-cited = The standards profile in force sets figures of this rule. What follows is about CityLoom's built-in figures, not the profile's. { $applies }
src-figures-profile = Figures the profile sets
src-figures-verified = Figures verified
src-figure-verified = { $figure }: { $value }, { $title }, { $place }; checked on { $date }
src-figure-profile = { $figure }: set by the profile in force
src-place-section = § { $number }
src-place-table = table { $number }
src-place-drawing = standard drawing { $number }
src-place-dimensions = the table of recommended dimensions
src-value-speed = { $kmh }{" "}km/h
src-value-pace = { $length }/s
src-value-seconds = { $seconds }{" "}s
src-value-angle = { $degrees }°
src-date = { $month ->
    [1] January
    [2] February
    [3] March
    [4] April
    [5] May
    [6] June
    [7] July
    [8] August
    [9] September
    [10] October
    [11] November
   *[12] December
} { $day }, { $year }
src-figure-taper-merge-slow = Merge taper under 70 km/h, divisor of W × S²
src-figure-taper-merge-fast = Merge taper from 70 km/h, hundredths of W × S
src-figure-taper-added-50 = Taper ratio of an added lane, up to 50 km/h
src-figure-taper-added-60 = Taper ratio of an added lane, up to 60 km/h
src-figure-taper-added-over = Taper ratio of an added lane, over 60 km/h
src-figure-taper-bike = Taper ratio of a bike lane
src-figure-refuge-road = Narrowest roadway that can have a refuge island
src-figure-junction-ramp = Ramp of a raised crossing at a junction
claim-bus-lane = Bus lane: { $count ->
    [one] route
   *[other] routes
} { $routes }, { $buses } { $buses ->
    [one] bus
   *[other] buses
} per hour ({ $period }). { $directions ->
    [one] Street length with a bus lane in the direction gaining one
   *[other] Street length with a bus lane, both directions together
}: { $before_pct } % before, { $after_pct } % after.
claim-bus-lane-no-timetable = Bus lane: { $count ->
    [one] route
   *[other] routes
} { $routes }. { $directions ->
    [one] Street length with a bus lane in the direction gaining one
   *[other] Street length with a bus lane, both directions together
}: { $before_pct } % before, { $after_pct } % after.
claim-bus-lane-hours = { $claim } The lane operates { $hours }.
claim-bus-lane-part-hours = { $claim } Part of the lane operates only { $hours }.
claim-bus-lane-differing = { $claim } Parts of the lane operate at different times.
claim-bus-stops = Stops with an extension, island or shelter: { $stops }.
claim-stop-bulb = { $shelter ->
    [1] Curb extension with a shelter
   *[other] Curb extension
} ({ $served }): the bus stops in its lane
claim-stop-island = { $shelter ->
    [1] Boarding island with a shelter
   *[other] Boarding island
} ({ $served }): the bus stops in its lane
claim-stop-shelter = Stop with a shelter ({ $served })
claim-stop-served = { $count ->
    [one] route
   *[other] routes
} { $routes }, { $buses } { $buses ->
    [one] bus
   *[other] buses
} per hour, { $period }
claim-stop-routes = { $count ->
    [one] route
   *[other] routes
} { $routes }
claim-hours-range = { $from }–{ $to }
claim-hours-all-day = all day
claim-hours-days = { $days } { $hours }
claim-hours-more = { $first }, { $rest }
claim-days-range = { $from }-{ $to }
claim-period-weekday-morning-peak = weekday morning peak
claim-period-weekday-midday = weekday midday
claim-period-weekday-evening-peak = weekday evening peak
claim-period-weekday-evening = weekday evening
claim-period-saturday = Saturday
claim-period-sunday = Sunday
claim-speed = Speed limit goes from { $before } to { $after }.
claim-no-limit = no limit
claim-raised = Raised elements: { $changes }.
claim-raised-kind = { $kind }: { $before } before, { $after } after
claim-space = { $mode }: { $before } ({ $before_pct } %) before, { $after } ({ $after_pct } %) after.
claim-mode-walking = Space for walking
claim-mode-cycling = Space for cycling
claim-mode-transit = Space for transit
claim-mode-driving = Space for driving
claim-mode-parking = Space for parking
claim-planting = Trees: { $before_trees } before, { $after_trees } after; planting: { $before } before, { $after } after.

# The piece panel's OpenStreetMap source: where the piece was read from. Tag keys and values are shown as OpenStreetMap has them.
inspector-osm = OpenStreetMap source
osm-as-read = Matches what was read from OpenStreetMap
osm-edited = Edited since it was read from OpenStreetMap
osm-added = Added here, not read from OpenStreetMap
osm-saved-before = Source not kept
osm-was = { $width } { $kind }
osm-edited-was = Edited; read as { $was }
osm-as-it-was-read = These tags describe the piece as it was read.
osm-added-note = This piece was added in CityLoom. It was not read from OpenStreetMap.
osm-saved-before-note = This street was saved before OpenStreetMap sources were kept, so nothing can be said of where this piece came from.
osm-saved-before-start-over = Start over reads the street again.
osm-width-tagged = Width read from { $key } = { $value }
osm-width-default = No width tag: the importer's default for this kind of piece
osm-width-fitted = Read as { $read }, fitted to { $width } for this kind of piece
osm-way = Way { $id } (v{ $version })
osm-way-unversioned = Way { $id }
osm-track = Track way { $id } (v{ $version })
osm-track-unversioned = Track way { $id }
osm-way-open = { $way } on OpenStreetMap (opens in a new tab)
osm-deciding-tags = Tags that decided this piece
osm-other-tags = Other tags
osm-tags-not-kept = Its tags were not kept with this area.
osm-rewrite-sidewalk-separate = { $key } is separate: the sidewalk is mapped as a way of its own; the importer still draws it beside the road.
osm-rewrite-cycleway-separate = { $key } is separate: the bike track is a way of its own, read as a track beside the road.
osm-rewrite-two-way-track = The track's way runs both ways (a cycleway's default), so the importer read { $key } as no.

# The eye-level view of the street (CLM-117): what a person on its sidewalk sees.
eye-street-title = The street from the sidewalk
eye-street-side = Side of the street
eye-street-left = Left
eye-street-right = Right
eye-street-along = Position along the street
eye-street-place = { $along } from the start
eye-street-label = { $design }, the street seen from its { $side ->
    [left] left
   *[right] right
} side, { $along } from its start.
eye-street-piece = { $kind }, { $width }
eye-street-pieces = From left to right: { $pieces }.
eye-street-pieces-ahead = { $ahead } ahead, from left to right: { $pieces }.
eye-street-thing = { $count ->
    [one] { $name }, { $nearest } ahead
   *[other] { $name } × { $count }, the nearest { $nearest } ahead
}
eye-street-things = Ahead: { $things }.

# The street's transit, from the timetable (CLM-143).
st-transit = Transit
st-transit-no-timetable = No timetable is available for this area.
st-transit-no-routes = No bus route is known on this street.
st-transit-toward = Buses per hour toward { $place }
st-transit-forward = Buses per hour toward the far end of the street
st-transit-backward = Buses per hour toward the start of the street
st-transit-route = Route
st-transit-no-number = Route with no number
st-transit-unknown = Frequency unknown
st-transit-weekday-am = Weekdays, 6 to 9 a.m.
st-transit-weekday-midday = Weekdays, 9 a.m. to 3 p.m.
st-transit-weekday-pm = Weekdays, 3 to 6 p.m.
st-transit-weekday-evening = Weekdays, 6 to 11 p.m.
st-transit-saturday = Saturday, 7 a.m. to 10 p.m.
st-transit-sunday = Sunday, 7 a.m. to 10 p.m.
st-transit-travel = Scheduled time to travel this street
st-transit-travel-note = Where this street is one piece of a longer street in the timetable, the time is for the whole of that longer street.
st-transit-direction = Direction
st-transit-way = Toward { $place }
st-transit-place-heading = { $place } ({ $heading })
st-transit-way-forward = Toward the far end
st-transit-way-backward = Toward the start
st-transit-duration = { $min } min { $s } s
st-transit-duration-seconds = { $s } s
st-transit-no-service = No service
st-transit-stops = Stops toward { $place }
st-transit-stops-forward = Stops toward the far end
st-transit-stops-backward = Stops toward the start
st-transit-stop-routes = { $count ->
    [one] Route { $routes }
   *[other] Routes { $routes }
}
st-transit-on-street = On your street
st-transit-missing = Not on your street
st-transit-beyond = Beyond this street
st-transit-add = Add stop
st-transit-source = { $agency }, data fetched on { $date }
st-transit-source-date = Data fetched on { $date }
