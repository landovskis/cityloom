# The names the app invents for the city's places and streets (city/model.rs).
city-name = { $name }
class-motorway = motorway
class-arterial = arterial
class-collector = collector
class-local = local
class-pedestrian = pedestrian
city-unnamed = Unnamed { $class } street
city-unnamed-motorway = Unnamed motorway
# An unnamed road named in a sentence, for a place on it that no named road reaches.
city-unnamed-in-sentence = an unnamed { $class } street
city-unnamed-motorway-in-sentence = an unnamed motorway
# The end of an unnamed road; `street` is one of the two above.
city-end-of-unnamed = End of { $street }
city-the-end-of-unnamed = the end of { $street }
city-junction-number = Junction { $n }
city-junction-of-one = { $a } junction
city-junction-of-two = { $a } and { $b }
city-junction-of-three = { $a }, { $b } and { $c }
city-junction-of-many = { $a }, { $b } and { $rest ->
    [one] 1 more
   *[other] { $rest } more
  }
city-end-of = End of { $street }
city-connection-on = Connection on { $street }
city-map-edge = Edge of the map
city-the-end-of = the end of { $street }
city-a-connection-on = a connection on { $street }
city-a-connection = a connection
city-the-edge-of-the-map = the edge of the map
city-edge-between = { $from } to { $to }
city-edge-through = through the city
city-edge-name = { $street } · { $ends }
city-cannot-draw = Cannot be drawn with the streets as they are
city-junction-today = Junction today
city-earlier = Earlier changes
scenario-heading = Scenarios
scenario-pick = Design shown
scenario-baseline = Baseline (what the map shows)
scenario-showing-baseline = Baseline: edits change the design the map shows.
scenario-showing = Scenario “{ $name }”: edits change this scenario only.
scenario-manage = Manage scenarios
scenario-name = Scenario name
scenario-new = New from baseline
scenario-duplicate = Duplicate
scenario-rename = Rename
scenario-delete = Delete
scenario-delete-confirm = Confirm delete
scenario-compare = Compare designs
scenario-created = Scenario “{ $name }” made from the baseline. Now editing it.
scenario-duplicated = Scenario “{ $from }” duplicated as “{ $name }”. Now editing the copy.
scenario-renamed = Scenario “{ $from }” renamed “{ $name }”.
scenario-deleted = Scenario “{ $name }” deleted. Now showing the baseline.
scenario-delete-ask = Delete scenario “{ $name }”? Press Confirm delete to delete it.
scenario-switched-baseline = Now showing the baseline.
scenario-switched = Now showing scenario “{ $name }”.
scenario-name-empty = Give the scenario a name.
scenario-name-too-long = A scenario name can be at most { $max } characters long.
scenario-name-taken = Another scenario is already called “{ $name }”.
scenario-full = A place keeps at most { $max } scenarios. Delete one to make another.
scenario-missing = That scenario is no longer here.
scenario-gone = That scenario is no longer here: it was deleted elsewhere. Now showing the baseline.
scenario-gone-edit = That scenario is no longer here: it was deleted elsewhere, so your last change to it was not kept. Now showing the baseline.
scenario-updated = Updated with a change made elsewhere.
scenario-other-kept = This place was also changed elsewhere. The other version is kept under Scenarios as “{ $name }”.
scenario-ours-kept = A later change made elsewhere replaced yours. Your version is kept under Scenarios as “{ $name }”.
scenario-others-kept = This place was also changed elsewhere. The other versions are kept under Scenarios: { $names }.
scenario-ours-kept-several = Later changes made elsewhere replaced yours. Your versions are kept under Scenarios: { $names }.
scenario-replaced-kept =
    { $n ->
        [one] This place was also changed elsewhere. The version replaced is kept under Scenarios: { $names }.
       *[other] This place was also changed elsewhere. The versions replaced are kept under Scenarios: { $names }.
    }
scenario-replaced-name =
    { $n ->
        [1] Replaced version
       *[other] Replaced version { $n }
    }
scenario-replaced-name-of =
    { $n ->
        [1] { $name } (replaced)
       *[other] { $name } (replaced { $n })
    }
claim-text = { $text }
claim-list-more = { $first }; { $rest }
claim-route-agency = { $reference } ({ $agency })
claim-meets = { $claim } Meets { $sources }.
claim-source-feed = { $agencies }, schedule of { $date }
claim-source-date = Schedule of { $date }
claim-source-osm = Routes from OpenStreetMap
claim-note-too-long = Your own words can be at most { $max } characters long.
claims-heading = Headline numbers
claims-chosen = Shown for this design
claims-offered = Also true of this design
claims-none-offered = Nothing here has changed yet, so there is nothing to claim.
claims-choose = Choose
claims-choose-named = Choose: { $claim }
claims-drop = Drop
claims-drop-named = Drop: { $claim }
claims-up = Up
claims-up-named = Up: { $claim }
claims-down = Down
claims-down-named = Down: { $claim }
claims-note-label = Your own words
claims-hidden = { $count ->
    [one] { $count } chosen claim no longer holds and is hidden until it does.
   *[other] { $count } chosen claims no longer hold and are hidden until they do.
}
claims-dropped = { $count ->
    [one] A chosen claim no longer holds and is hidden.
   *[other] { $count } chosen claims no longer hold and are hidden.
}
claims-back = { $count ->
    [one] A hidden claim holds again and is shown.
   *[other] { $count } hidden claims hold again and are shown.
}
claims-replaced-both = The schedule has been replaced. These figures use the schedule of { $old }; the current one is of { $new }.
claims-replaced-added = A schedule of { $new } has been added since these figures were kept.
claims-replaced-gone = The schedule has been replaced. The schedule of { $old }, which these figures use, is no longer current.
claims-replaced = The schedule has been replaced since these figures were kept.
claims-update = Update figures
claims-updated = The figures have been updated.
claims-told-chosen = Chosen: { $claim }
claims-told-dropped = Dropped: { $claim }
claims-moved = { $claim }: now { $position } of { $count }.
cmp-title = Compare designs · { $place }
cmp-pick-a = Design A
cmp-pick-b = Design B
cmp-baseline = Baseline
cmp-col-a = A: { $name }
cmp-col-b = B: { $name }
cmp-eye-h = At eye level
cmp-summary-h = What differs in B
cmp-same = { $b } and { $a } are the same.
cmp-differs =
    { $n ->
        [one] { $b } differs from { $a } in { $n } way.
       *[other] { $b } differs from { $a } in { $n } ways.
    }
cmp-also = Also differs in: { $list }
# a refused pick, then the headline of what differs, in the live region
cmp-refused-headline = { $why } { $headline }
cmp-back-street = Back to the street
cmp-back-junction = Back to the junction
cmp-skip = Skip to the comparison
cmp-h-space = Space
cmp-h-lanes = Lanes
cmp-h-pieces = Pieces
cmp-h-checks = Checks
cmp-h-control = Control
cmp-h-arms = Streets
cmp-h-signal = Signal
cmp-only-passes = Passes only in B: { $check }
cmp-only-fails = Fails only in B: { $check }
cmp-other-speed = speed limits
cmp-other-stretches = stretches
cmp-other-curbside = curbside uses
cmp-other-stops = stops
cmp-other-calming = traffic calming
cmp-other-green = greenery
cmp-other-ring = the roundabout ring
cmp-other-raised = the raised table
cmp-other-bus = bus priority
cmp-other-corners = corners

# The eye-level view, on the street and junction pages: the design as it was found and as it is planned, seen by a person standing there.
eye-button = Eye level
eye-close = Close
eye-before = Before
eye-after = After
eye-design = The design
