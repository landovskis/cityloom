//! The report's review pages, after the pages of the changed places: the network effects, the area rules and the
//! appendix. Pure: each takes what the checks found and words it in the interface language. A page may run past one
//! sheet; the writer continues it on the next.

use crate::map::model::network::StopTally;
use cityloom_report::Block;

use crate::map::model::network::{Check, NetworkFinding, NetworkReport, Place, RouteCoverage, RouteStops, Severity};
use crate::map::vm::{AreaStreet, stop_line};
use crate::restriction::model::Restriction;
use crate::shared::i18n::{Args, I18n};
use crate::shared::said::say_now;
use crate::shared::units::Units;

/// The most findings listed for one check; the rest are counted.
pub const MAX_ROWS: usize = 10;
/// The most places named for one finding; the rest are counted.
pub const MAX_PLACE_NAMES: usize = 2;
/// The most routes tabled; the rest are counted.
pub const MAX_ROUTE_ROWS: usize = 20;
/// The most streets listed as breaking an area's rule; the rest are counted.
pub const MAX_AREA_STREETS: usize = 20;

fn say(i18n: &I18n, key: &str) -> String {
    i18n.tr_now(key, &Args::new())
}

fn count(i18n: &I18n, key: &str, n: usize) -> String {
    i18n.tr_now(key, &Args::new().num("n", n as i64))
}

/// "none", "1 finding" or "N findings", by the messages the Network checks tab uses.
fn findings_count(i18n: &I18n, n: usize) -> String {
    match n {
        0 => say(i18n, "net-count-none"),
        1 => say(i18n, "net-count-one"),
        _ => count(i18n, "net-count", n),
    }
}

/// The names of the first `MAX_PLACE_NAMES` places, then how many more there were.
fn place_names(places: &[Place], i18n: &I18n, units: Units) -> String {
    let names: Vec<String> = places.iter().take(MAX_PLACE_NAMES).map(|p| say_now(i18n, units, &p.name)).collect();
    let more = places.len().saturating_sub(MAX_PLACE_NAMES);
    let names = names.join(", ");
    if more == 0 { names } else { i18n.tr_now("map-report-places-and-more", &Args::new().str("names", names).num("n", more as i64)) }
}

/// The network checks: a table of the checks with Pass, Notice or Fail, then, for each that found something,
/// its findings.
pub fn network_page(report: &NetworkReport, i18n: &I18n, units: Units) -> Vec<Block> {
    let (pass, fail, notice) = (say(i18n, "map-report-pass"), say(i18n, "map-report-fail"), say(i18n, "map-report-notice"));
    let mut page = vec![Block::Heading { level: 2, text: say(i18n, "map-report-network") }];
    let n = report.findings.len();
    page.push(Block::Paragraph { text: if n == 0 { say(i18n, "net-lead-none") } else { count(i18n, "net-lead", n) } });
    if report.unreadable > 0 {
        page.push(Block::Paragraph { text: count(i18n, "net-unreadable", report.unreadable) });
    }
    page.push(Block::Paragraph { text: say(i18n, "net-note") });
    let of = |rule: Check| report.findings.iter().filter(move |f| f.rule == rule);
    let rows = Check::ALL
        .iter()
        .filter(|&&rule| report.judged(rule))
        .map(|&rule| {
            let result = if of(rule).any(|f| f.severity == Severity::Problem) {
                fail.clone()
            } else if of(rule).next().is_some() {
                notice.clone()
            } else {
                pass.clone()
            };
            vec![say(i18n, &format!("net-rule-{}", rule.id())), findings_count(i18n, of(rule).count()), result]
        })
        .collect();
    page.push(Block::Table {
        caption: say(i18n, "map-report-network-caption"),
        head: vec![say(i18n, "map-report-col-check"), say(i18n, "map-report-col-findings"), say(i18n, "map-report-col-result")],
        rows,
    });
    for rule in Check::ALL {
        let found: Vec<&NetworkFinding> = of(rule).collect();
        if found.is_empty() {
            continue;
        }
        let row = |f: &&NetworkFinding| {
            let severity = match f.severity {
                Severity::Problem => "net-severity-problem",
                Severity::Notice => "net-severity-notice",
            };
            vec![say(i18n, severity), say_now(i18n, units, &f.said), place_names(&f.places, i18n, units)]
        };
        page.push(Block::Table {
            caption: say(i18n, &format!("net-rule-{}", rule.id())),
            head: vec![say(i18n, "map-report-col-severity"), say(i18n, "map-report-col-finding"), say(i18n, "map-report-col-places")],
            rows: found.iter().take(MAX_ROWS).map(row).collect(),
        });
        if found.len() > MAX_ROWS {
            page.push(Block::Paragraph { text: count(i18n, "net-more-findings", found.len() - MAX_ROWS) });
        }
    }
    if report.judged(Check::Routes) {
        page.push(route_table(&report.routes, i18n, units));
        if report.routes.len() > MAX_ROUTE_ROWS {
            page.push(Block::Paragraph { text: count(i18n, "net-more-routes", report.routes.len() - MAX_ROUTE_ROWS) });
        }
    }
    if report.judged(Check::RouteStops) {
        page.push(stops_table(&report.route_stops, i18n));
        if report.route_stops.len() > MAX_ROUTE_ROWS {
            page.push(Block::Paragraph { text: count(i18n, "net-more-routes", report.route_stops.len() - MAX_ROUTE_ROWS) });
        }
        page.extend(report.route_stops.iter().take(MAX_ROUTE_ROWS).filter(|r| !r.stops.is_empty()).flat_map(|r| stops_list(r, i18n, units)));
    }
    page
}

fn route_name(name: &str, agency: &str) -> String {
    if agency.is_empty() { name.to_owned() } else { format!("{name} ({agency})") }
}

fn stops_table(routes: &[RouteStops], i18n: &I18n) -> Block {
    let change = |before: String, after: String| i18n.tr_now("net-stops-change", &Args::new().str("before", before).str("after", after));
    let judged = |tally: &StopTally, v: usize| if tally.judged() { v.to_string() } else { i18n.tr_now("net-stops-unjudged", &Args::new()) };
    let row = |r: &RouteStops| {
        vec![
            route_name(&r.name, &r.agency),
            r.after.stops.to_string(),
            change(judged(&r.before, r.before.no_shelter), judged(&r.after, r.after.no_shelter)),
            change(judged(&r.before, r.before.short_or_narrow), judged(&r.after, r.after.short_or_narrow)),
            change(r.before.unmatched.to_string(), r.after.unmatched.to_string()),
        ]
    };
    Block::Table {
        caption: say(i18n, "map-report-stops-caption"),
        head: ["map-report-col-route", "map-report-col-stops", "map-report-col-shelterless", "map-report-col-size", "map-report-col-unmatched"]
            .iter()
            .map(|k| say(i18n, k))
            .collect(),
        rows: routes.iter().take(MAX_ROUTE_ROWS).map(row).collect(),
    }
}

/// A route's stops in the order it passes them, as the network check lists them.
fn stops_list(route: &RouteStops, i18n: &I18n, units: Units) -> [Block; 2] {
    let heading = i18n.tr_now("map-report-stops-of", &Args::new().str("route", route_name(&route.name, &route.agency)));
    let line = |s| stop_line(s, &|k, a| i18n.tr_now(k, a), &|d| say_now(i18n, units, d));
    [Block::Heading { level: 3, text: heading }, Block::List { items: route.stops.iter().map(line).collect() }]
}

fn route_table(routes: &[RouteCoverage], i18n: &I18n, units: Units) -> Block {
    let percent = |n: i64| i18n.tr_now("net-routes-percent", &Args::new().num("n", n));
    let row = |r: &RouteCoverage| {
        vec![
            route_name(&r.name, &r.agency),
            units.length_whole_in(r.length_clamped_mm(), i18n.locale()),
            percent(r.percent(r.imported_mm)),
            percent(r.percent(r.lane_mm)),
        ]
    };
    Block::Table {
        caption: say(i18n, "map-report-routes-caption"),
        head: ["map-report-col-route", "map-report-col-length", "map-report-col-lane-before", "map-report-col-lane-after"]
            .iter()
            .map(|k| say(i18n, k))
            .collect(),
        rows: routes.iter().take(MAX_ROUTE_ROWS).map(row).collect(),
    }
}

/// The area rules the person drew, each with the streets inside it and how many keep to its rule.
pub fn area_page(areas: &[(Restriction, Vec<AreaStreet>)], i18n: &I18n, units: Units) -> Vec<Block> {
    let mut page = vec![Block::Heading { level: 2, text: say(i18n, "map-report-areas") }];
    if areas.is_empty() {
        page.push(Block::Paragraph { text: say(i18n, "map-report-areas-none") });
        return page;
    }
    let (pass, fail, notice) = (say(i18n, "map-report-pass"), say(i18n, "map-report-fail"), say(i18n, "map-report-notice"));
    page.push(Block::Paragraph { text: say(i18n, "map-report-areas-intro") });
    let rows = areas
        .iter()
        .map(|(r, streets)| {
            let conflicts = streets.iter().filter(|s| !s.conflicts.is_empty()).count();
            let result = if conflicts > 0 {
                fail.clone()
            } else if streets.iter().any(|s| s.speed_unknown) {
                notice.clone()
            } else {
                pass.clone()
            };
            vec![say_now(i18n, units, &r.title()), say_now(i18n, units, &r.rule.said()), streets.len().to_string(), conflicts.to_string(), result]
        })
        .collect();
    page.push(Block::Table {
        caption: say(i18n, "map-report-areas-caption"),
        head: ["map-report-col-area", "map-report-col-rule", "map-report-col-inside", "map-report-col-conflicts", "map-report-col-result"]
            .iter()
            .map(|k| say(i18n, k))
            .collect(),
        rows,
    });
    let breaking: Vec<Vec<String>> = areas
        .iter()
        .flat_map(|(r, streets)| {
            streets.iter().filter(|s| !s.conflicts.is_empty()).map(move |s| {
                let why = s.conflicts.iter().map(|c| say_now(i18n, units, &c.said(s.rule))).collect::<Vec<_>>().join(" ");
                vec![say_now(i18n, units, &s.name), say_now(i18n, units, &r.title()), why]
            })
        })
        .collect();
    if !breaking.is_empty() {
        let more = breaking.len().saturating_sub(MAX_AREA_STREETS);
        page.push(Block::Table {
            caption: say(i18n, "map-report-areas-streets-caption"),
            head: ["map-report-col-street", "map-report-col-area", "map-report-col-why"].iter().map(|k| say(i18n, k)).collect(),
            rows: breaking.into_iter().take(MAX_AREA_STREETS).collect(),
        });
        if more > 0 {
            page.push(Block::Paragraph { text: count(i18n, "map-report-areas-more", more) });
        }
    }
    page
}

/// The words the report uses and what its checks rest on: a glossary, the status of the thresholds, the credits.
pub fn appendix(i18n: &I18n) -> Vec<Block> {
    let terms: [(&str, &str); 8] = [
        ("map-report-pass", "map-report-def-pass"),
        ("map-report-fail", "map-report-def-fail"),
        ("net-severity-problem", "map-report-def-problem"),
        ("map-report-notice", "map-report-def-notice"),
        ("map-report-term-before-after", "map-report-def-before-after"),
        ("map-report-term-network", "map-report-def-network"),
        ("map-report-term-area", "map-report-def-area"),
        ("map-report-term-placeholder", "map-report-def-placeholder"),
    ];
    vec![
        Block::Heading { level: 2, text: say(i18n, "map-report-appendix") },
        Block::Heading { level: 3, text: say(i18n, "map-report-appendix-thresholds") },
        Block::Paragraph { text: say(i18n, "map-report-placeholder-notice") },
        Block::Paragraph { text: say(i18n, "map-report-appendix-thresholds-status") },
        Block::Heading { level: 3, text: say(i18n, "map-report-appendix-glossary") },
        Block::Table {
            caption: say(i18n, "map-report-appendix-glossary-caption"),
            head: vec![say(i18n, "map-report-col-term"), say(i18n, "map-report-col-meaning")],
            rows: terms.iter().map(|(term, meaning)| vec![say(i18n, term), say(i18n, meaning)]).collect(),
        },
        Block::Heading { level: 3, text: say(i18n, "map-report-appendix-credits") },
        Block::Paragraph { text: say(i18n, "map-report-credits-osm") },
        Block::Paragraph { text: say(i18n, "map-report-credits-atlas") },
        Block::Paragraph { text: say(i18n, "map-report-credits-software") },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::model::network::{Check, NetworkFinding, NetworkReport, Place, PlaceKind, RouteCoverage, RouteStops, Severity, StopTally};
    use crate::map::vm::{AreaStreet, stop_line};
    use crate::restriction::model::{Conflict, Restriction, Rule};
    use crate::shared::i18n::Locale;
    use crate::shared::said::Said;
    use crate::shared::units::Units;

    fn en() -> std::rc::Rc<I18n> {
        crate::shared::testing::i18n_for(Locale::En)
    }

    fn fr() -> std::rc::Rc<I18n> {
        crate::shared::testing::i18n_for(Locale::FrCa)
    }

    fn place(uid: u32) -> Place {
        Place { kind: PlaceKind::Street, uid, name: Said::new("city-unnamed") }
    }

    fn net(rule: Check, severity: Severity, places: usize) -> NetworkFinding {
        NetworkFinding { rule, severity, said: Said::new("net-crossing-missing"), places: (0..places as u32).map(place).collect() }
    }

    fn texts(blocks: &[Block]) -> Vec<String> {
        blocks
            .iter()
            .flat_map(|b| match b {
                Block::Heading { text, .. } | Block::Paragraph { text } => vec![text.clone()],
                Block::List { items } => items.clone(),
                Block::Table { caption, head, rows } => std::iter::once(caption.clone()).chain(head.clone()).chain(rows.concat()).collect(),
                Block::Figures { .. } => vec![],
            })
            .collect()
    }

    fn tables(blocks: &[Block]) -> Vec<(&String, &Vec<String>, &Vec<Vec<String>>)> {
        blocks.iter().filter_map(|b| if let Block::Table { caption, head, rows } = b { Some((caption, head, rows)) } else { None }).collect()
    }

    #[test]
    fn a_route_with_no_cityloom_stop_as_imported_has_no_before_for_its_shelters_and_boarding_areas() {
        use crate::map::model::network::RouteStops;
        let route = RouteStops {
            name: "12".into(),
            agency: "STM".into(),
            before: StopTally { stops: 1, unmatched: 1, ..StopTally::default() },
            after: StopTally { stops: 1, ..StopTally::default() },
            stops: Vec::new(),
        };
        let Block::Table { rows, .. } = stops_table(&[route], &en()) else { panic!("a table") };
        assert_eq!(rows[0][2..], ["Before not known, After 0", "Before not known, After 0", "Before 1, After 0"]);
    }

    #[test]
    fn a_route_whose_cityloom_stops_are_all_gone_has_no_after_and_one_with_no_stop_before_lacked_nothing() {
        use crate::map::model::network::RouteStops;
        let route = |before, after| RouteStops { name: "12".into(), agency: "STM".into(), before, after, stops: Vec::new() };
        let gone = route(StopTally { stops: 1, no_shelter: 1, ..StopTally::default() }, StopTally { stops: 1, unmatched: 1, ..StopTally::default() });
        let added = route(StopTally::default(), StopTally { stops: 1, ..StopTally::default() });
        let Block::Table { rows, .. } = stops_table(&[gone, added], &en()) else { panic!("a table") };
        assert_eq!(rows[0][2], "Before 1, After not known");
        assert_eq!(rows[1][2], "Before 0, After 0");
    }

    #[test]
    fn a_network_with_nothing_found_says_so_and_every_check_passes() {
        let page = network_page(&NetworkReport::default(), &en(), Units::Metres);
        let all = texts(&page).join("\n");
        assert!(all.contains("Network effects") && all.contains("found nothing"), "{all}");
        let (_, _, rows) = tables(&page)[0];
        assert_eq!(rows.len(), Check::ALL.len() - 2, "one row for each check of the network itself");
        assert!(rows.iter().all(|r| r[1] == "no findings" && r[2] == "Pass"), "{rows:?}");
        assert_eq!(tables(&page).len(), 1, "no findings table when nothing was found");
    }

    #[test]
    fn a_problem_fails_its_check_a_notice_only_flags_it_and_the_rest_pass() {
        let report = NetworkReport {
            findings: vec![net(Check::Crossings, Severity::Problem, 1), net(Check::Cycling, Severity::Notice, 2)],
            unreadable: 3,
            routes: vec![],
            route_stops: vec![],
        };
        let page = network_page(&report, &en(), Units::Metres);
        let (_, _, rows) = tables(&page)[0];
        let row = |label: &str| rows.iter().find(|r| r[0] == label).unwrap().clone();
        assert_eq!(row("Crossings")[2], "Fail");
        assert_eq!(row("Cycling links")[2], "Notice");
        assert_eq!(row("Walking routes")[2], "Pass");
        let all = texts(&page).join("\n");
        assert!(all.contains("3 junctions could not be read"), "{all}");
        // One findings table for each check that found something, naming the severity in words.
        let found: Vec<_> = tables(&page).into_iter().skip(1).collect();
        assert_eq!(found.len(), 2);
        assert!(found.iter().any(|(c, _, r)| c.as_str() == "Crossings" && r[0][0] == "Problem"));
        assert!(found.iter().any(|(c, _, r)| c.as_str() == "Cycling links" && r[0][0] == "Notice"));
    }

    #[test]
    fn findings_and_places_are_capped_and_the_rest_counted() {
        let report = NetworkReport {
            findings: (0..MAX_ROWS + 4).map(|_| net(Check::Crossings, Severity::Problem, MAX_PLACE_NAMES + 2)).collect(),
            unreadable: 0,
            routes: vec![],
            route_stops: vec![],
        };
        let page = network_page(&report, &en(), Units::Metres);
        let found = tables(&page)[1];
        assert_eq!(found.2.len(), MAX_ROWS);
        assert!(found.2[0][2].contains("and 2 more places"), "{:?}", found.2[0]);
        assert!(texts(&page).iter().any(|t| t == "4 more findings are not listed."));
    }

    fn covered(name: &str, agency: &str, lane_mm: i64) -> RouteCoverage {
        RouteCoverage { name: name.into(), agency: agency.into(), length_mm: 2_000_000, lane_mm, imported_mm: 0 }
    }

    #[test]
    fn the_route_check_is_listed_only_with_routes_and_tables_each_of_them() {
        let none = network_page(&NetworkReport::default(), &en(), Units::Metres);
        assert!(!texts(&none).join("\n").contains("Transit lanes along routes"), "no data is no pass");
        let report = NetworkReport { routes: vec![covered("12", "STM", 500_000), covered("5", "", 2_000_000)], ..NetworkReport::default() };
        let page = network_page(&report, &en(), Units::Metres);
        let found = tables(&page);
        assert_eq!(found[0].2.len(), Check::ALL.len() - 1);
        let (caption, _, rows) = found.last().unwrap();
        assert_eq!(caption.as_str(), "Transit lanes along each route");
        assert_eq!(rows[0], ["12 (STM)", "2000 m", "0 %", "25 %"]);
        assert_eq!(rows[1], ["5", "2000 m", "0 %", "100 %"]);
    }

    #[test]
    fn routes_past_the_table_s_length_are_counted() {
        let routes = (0..MAX_ROUTE_ROWS + 3).map(|i| covered(&i.to_string(), "STM", 0)).collect();
        let page = network_page(&NetworkReport { routes, ..NetworkReport::default() }, &en(), Units::Metres);
        assert_eq!(tables(&page).last().unwrap().2.len(), MAX_ROUTE_ROWS);
        assert!(texts(&page).join("\n").contains("3 more routes are not shown."));
    }

    #[test]
    fn the_report_tables_each_route_s_stops_before_and_after() {
        let tally = |no_shelter| StopTally { stops: 3, unmatched: 1, no_shelter, short_or_narrow: 0 };
        let line = RouteStops { name: "12".into(), agency: "STM".into(), stops: vec![], before: tally(2), after: tally(0) };
        let page = network_page(&NetworkReport { route_stops: vec![line], ..NetworkReport::default() }, &en(), Units::Metres);
        let found = tables(&page);
        let (caption, _, rows) = found.last().unwrap();
        assert_eq!(caption.as_str(), "Stops along each route");
        assert_eq!(rows[0], ["12 (STM)", "3", "Before 2, After 0", "Before 0, After 0", "Before 1, After 1"]);
    }

    #[test]
    fn the_report_lists_each_route_s_stops_in_order_with_the_stop_each_is_matched_to() {
        use crate::map::model::network::LineStop;
        let stop = |name: &str, cityloom: Option<&str>| LineStop {
            street: 1,
            name: name.into(),
            cityloom: cityloom.map(Into::into),
            shelter: cityloom.map(|_| false),
            short: cityloom.map(|_| Said::new("net-lead-none")),
            narrow: cityloom.map(|_| Said::new("net-lead-none")),
            no_area: None,
        };
        let stops = vec![stop("Laurier", None), stop("Fairmount", Some("King St."))];
        let line = RouteStops { name: "12".into(), agency: "STM".into(), stops, before: StopTally::default(), after: StopTally::default() };
        let page = network_page(&NetworkReport { route_stops: vec![line], ..NetworkReport::default() }, &en(), Units::Metres);
        let [.., Block::Heading { level: 3, text }, Block::List { items }] = page.as_slice() else { panic!("a list of stops: {page:?}") };
        assert_eq!(text, "Stops of route 12 (STM)");
        let sentence = say(&en(), "net-lead-none");
        assert_eq!(items[0], "Laurier: no CityLoom stop");
        assert_eq!(items[1], format!("Fairmount: CityLoom stop King St.; no shelter. {sentence} {sentence}"));
    }

    #[test]
    fn the_stop_lists_stop_at_the_table_s_routes_and_skip_one_with_no_stop() {
        use crate::map::model::network::LineStop;
        let stop = LineStop { street: 1, name: "Laurier".into(), cityloom: None, shelter: None, short: None, narrow: None, no_area: None };
        let line = |stops| RouteStops { name: "12".into(), agency: String::new(), stops, before: StopTally::default(), after: StopTally::default() };
        let mut route_stops = vec![line(Vec::new())];
        route_stops.extend((0..MAX_ROUTE_ROWS).map(|_| line(vec![stop.clone()])));
        let page = network_page(&NetworkReport { route_stops, ..NetworkReport::default() }, &en(), Units::Metres);
        let lists = page.iter().filter(|b| matches!(b, Block::List { .. })).count();
        assert_eq!(lists, MAX_ROUTE_ROWS - 1, "the first {MAX_ROUTE_ROWS} routes, one of which has no stop");
    }

    #[test]
    fn the_network_page_follows_the_language() {
        let report = NetworkReport { findings: vec![net(Check::Crossings, Severity::Problem, 1)], unreadable: 0, routes: vec![], route_stops: vec![] };
        let all = texts(&network_page(&report, &fr(), Units::Metres)).join("\n");
        assert!(all.contains("Effets sur le réseau") && all.contains("Échec") && !all.contains("Network effects"), "{all}");
    }

    fn area(id: &str, name: &str, rule: Rule) -> Restriction {
        Restriction { id: id.into(), name: name.into(), rule, ring: vec![] }
    }

    fn inside(area: &str, uid: u32, rule: Rule, conflicts: Vec<Conflict>, speed_unknown: bool) -> AreaStreet {
        AreaStreet { area: area.into(), uid, href: String::new(), name: Said::new("city-unnamed"), rule, conflicts, speed_unknown }
    }

    #[test]
    fn no_area_rules_is_said_in_one_line() {
        let all = texts(&area_page(&[], &en(), Units::Metres)).join("\n");
        assert!(all.contains("Area rules") && all.contains("No area rules"), "{all}");
    }

    #[test]
    fn each_area_gets_a_row_with_pass_notice_or_fail_and_its_conflicting_streets_are_listed() {
        let slow = Rule::SpeedLimit { kmh: 30 };
        let free = Rule::CarFree;
        let conflict = vec![Conflict::Pieces { kind: "travel", pieces: 2 }];
        let areas = vec![
            (area("r1", "Old town", free), vec![inside("r1", 1, free, conflict, false), inside("r1", 2, free, vec![], false)]),
            (area("r2", "", slow), vec![inside("r2", 3, slow, vec![], true)]),
            (area("r3", "Quiet", Rule::NoParkingOrLoading), vec![inside("r3", 4, Rule::NoParkingOrLoading, vec![], false)]),
        ];
        let page = area_page(&areas, &en(), Units::Metres);
        let (_, head, rows) = tables(&page)[0];
        assert_eq!(head.len(), 5);
        assert_eq!((rows[0][2].as_str(), rows[0][3].as_str(), rows[0][4].as_str()), ("2", "1", "Fail"));
        assert_eq!(rows[1][4], "Notice", "a street whose speed is unknown cannot be checked");
        assert_eq!(rows[2][4], "Pass");
        let (_, _, streets) = tables(&page)[1];
        assert_eq!(streets.len(), 1, "only the street that conflicts");
        assert!(streets[0][1].contains("Old town"), "{streets:?}");
    }

    #[test]
    fn the_appendix_defines_the_words_the_report_uses_and_credits_its_sources_in_both_languages() {
        for i18n in [en(), fr()] {
            let page = appendix(&i18n);
            let (_, head, rows) = tables(&page)[0];
            assert_eq!(head.len(), 2);
            let terms: Vec<&str> = rows.iter().map(|r| r[0].as_str()).collect();
            for word in [i18n.tr_now("map-report-pass", &Default::default()), i18n.tr_now("map-report-fail", &Default::default())] {
                assert!(terms.contains(&word.as_str()), "{terms:?}");
            }
            assert!(rows.iter().all(|r| !r[1].is_empty()));
            let all = texts(&page).join("\n");
            assert!(all.contains("OpenStreetMap") && all.contains("Noto Sans"), "{all}");
        }
    }
}
