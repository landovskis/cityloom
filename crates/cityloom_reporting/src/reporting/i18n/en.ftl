## The Share menu's item (lib.rs)
report-menu = Download report (PDF)

## The design review report (reporting/vm/report.rs)
report-title = Design review: { $area }
report-cover-title = Design review report
report-when = { $date } { $hours }:{ $minutes }
report-exported = Exported: { $when } UTC
report-version = CityLoom version { $version }
report-scope = Scope: Whole city
report-study-notice = This report comes from a design study. It is not an engineering document and does not replace the review of a qualified professional.
report-placeholder-notice = The rules, rates and thresholds behind the checks are placeholders and have not been verified.
report-summary = Summary
report-summary-caption = Summary of the city and its checks
report-col-measure = Measure
report-col-figure = Figure
report-col-result = Result
report-row-city = Streets and junctions in the city
report-row-edited = Places changed from the imported layout
report-row-failing = Places whose design checks fail
report-row-problems = Network problems
report-row-notices = Network notices
report-figure-city = { $streets ->
    [one] 1 street
   *[other] { $streets } streets
}, { $junctions ->
    [one] 1 junction
   *[other] { $junctions } junctions
}
report-pass = Pass
report-fail = Fail
report-notice = Notice
report-none-found = No network problems and no notices were found: { $result }.
report-nothing = There is nothing to report: this city has no streets or junctions.
report-failed = The report could not be made. Try again.
report-dismiss = Dismiss

# The pages of the changed places in the report
report-place-before = Before
report-place-after = After
report-place-alt = { $which }: { $what }
report-claim-checked = { $claim } ({ $figures })
report-claim-source = { $claim } ({ $source })
report-claim-note = { $claim } — { $note }
report-place-omitted = Some small marks are not drawn in this figure.
report-place-zones = This street has { $zones } zones. The figures show it drawn at its first zone.
report-place-street-missing = This street could not be read, so there is nothing more to show here.
report-place-width = Width: { $before } before, { $after } after.
report-place-class = Class: { $before } before, { $after } after.
report-place-speed = Speed limit: { $before } before, { $after } after.
report-place-pieces = Pieces: { $added ->
    [one] 1 added
   *[other] { $added } added
}, { $removed ->
    [one] 1 removed
   *[other] { $removed } removed
}.
report-place-other = The change is to details this page does not summarise, such as zones, curbside uses or stops. The figures and the checks show the result.
report-place-width-caption = Width by mode, before and after
report-place-col-mode = Mode
report-place-share = { $length } ({ $pct } %)
report-place-checks-intro = Before is the layout as imported from OpenStreetMap; After is the layout as changed.
report-place-na = n/a
report-place-checks-caption = Design checks that fail before or after the change
report-place-col-check = Check
report-place-col-detail = Detail
report-place-all-pass = { $n ->
    [one] The only check passes
   *[other] All { $n } checks pass
}: { $result }.
report-place-more = { $n ->
    [one] 1 more failing check
   *[other] { $n } more failing checks
}
report-place-control = Control: { $before } before, { $after } after.
report-place-control-same = Control: { $after } (unchanged).
report-place-junction-undrawn = This junction could not be drawn, before or after the change, so this page has no figures.
report-place-junction-failing = Checks that fail: { $failing }.
report-place-left-out = The report shows the first { $shown } changed places. { $left ->
    [one] 1 more changed place is not shown.
   *[other] { $left } more changed places are not shown.
}
report-sources = Sources
report-sources-intro = These are the rules that name a source. Naming a source records where a formula was taken from; each rule says whether its figures have been verified against it, with the section and the date of each.
report-feeds = Transit data
report-feed = { $agency }, schedule of { $date }. Licence: { $licence } { $url }
report-feed-unlisted = { $feed }, schedule of { $date }. Its licence is not in this version’s list of feeds.
report-licence-own = the agency’s own terms
report-licence-non-commercial = CC BY 4.0, non-commercial use only
report-sources-placeholders = Every other rule and recommendation in CityLoom is a placeholder of its own, with no source, until an authoritative one replaces it.
report-sources-continued = Sources (continued)
report-source-line = { $status }. { $applies }

## The report's review pages and appendix (reporting/vm/review.rs)
report-network = Network effects
report-network-caption = The network checks and their results
report-col-check = Check
report-col-findings = Findings
report-col-severity = Severity
report-col-finding = Finding
report-col-places = Places
report-places-and-more = { $names } { $n ->
    [one] and 1 more place
   *[other] and { $n } more places
}
report-areas = Area rules
report-areas-none = No area rules have been declared for this city.
report-areas-intro = An area rule is a traffic rule drawn over part of the city. Each street inside an area is checked against its rule.
report-areas-caption = Area rules and the streets inside them
report-col-area = Area
report-col-rule = Rule
report-col-inside = Streets inside
report-col-conflicts = In conflict
report-areas-streets-caption = Streets that do not keep their area's rule
report-col-street = Street
report-col-why = Why
report-areas-more = { $n ->
    [one] 1 more street is not listed.
   *[other] { $n } more streets are not listed.
}
report-appendix = Appendix
report-appendix-thresholds = Thresholds and their status
report-appendix-thresholds-status = No threshold in this report has been checked against the standard of any city or country. A Pass or a Fail says how the design stands against a stand-in figure, not whether it complies with anything.
report-appendix-glossary = Glossary
report-appendix-glossary-caption = The words this report uses
report-col-term = Term
report-col-meaning = Meaning
report-term-before-after = Before and After
report-term-network = Network check
report-term-area = Area rule
report-term-placeholder = Placeholder
report-def-pass = The design meets the check.
report-def-fail = The design does not meet the check.
report-def-problem = The network breaks a rule that looks across many streets.
report-def-notice = Worth a look: the rule may be met some other way, or there is too little data to say.
report-def-before-after = Before is the layout as imported from OpenStreetMap; After is the layout as changed.
report-def-network = A check that looks across the whole network of streets and junctions, not at one place.
report-def-area = A traffic rule drawn over part of the city, such as car-free or a speed limit.
report-def-placeholder = A figure that stands in for a real one until an authoritative source replaces it.
report-appendix-credits = Credits
report-credits-osm = The streets, lanes and junctions come from OpenStreetMap, © OpenStreetMap contributors, available under the Open Database Licence (opendatacommons.org/licenses/odbl). How CityLoom turns the map data into streets and junctions was first osm2streets' (Apache License 2.0), and its lines are laid out with osm2streets' geometry library, geom (Apache License 2.0).
report-credits-atlas = The transit priority measures follow the toolbox of the Transit Priority Atlas, published by the Marron Institute. CityLoom is not affiliated with or endorsed by the Atlas or the Marron Institute.
report-credits-software = This report is written with krilla (MIT and Apache 2.0 licences) and set in Noto Sans, © The Noto Project Authors, under the SIL Open Font License 1.1. The full credits are on the application's Credits page.

report-routes-caption = Transit lanes along each route
report-col-route = Route
report-col-length = Length in the area
report-col-lane-before = With a transit lane, Before
report-col-lane-after = With a transit lane, After
report-stops-caption = Stops along each route
report-stops-of = Stops of route { $route }
report-col-stops = Stops
report-col-shelterless = Without a shelter
report-col-size = Unusable, short or narrow
report-col-unmatched = No CityLoom stop
