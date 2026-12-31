//! The transit map page and its network checks.

use std::collections::{BTreeMap, BTreeSet};

use cityloom_city_model::city::model::{StopRead, StreetRead};
use cityloom_map_plugin::network::{
    Check, Ctx, LineStop, NetworkFinding, NetworkReport, RouteCoverage, RouteStops, Severity, StopTally, ends_where_it_stops, name,
};
use cityloom_map_plugin::{MapPlugin, MapTools};
use cityloom_standards_model::standards::model::{Field, set_apart};
use cityloom_transitmodel::routes::RouteRead;
use cityloom_util_design_model::sources::{Confidence, citation};
use cityloom_util_text_model::said::{Arg, Said};

pub struct TransitMap;
pub const MAP: TransitMap = TransitMap;

impl MapPlugin for TransitMap {
    fn map_file(&self) -> &'static str {
        "transit.html"
    }

    fn tools(&self) -> MapTools {
        MapTools { goals: &["buses"], checks: &["transit", "routes", "route-stops"], title: "transit-page-title", verdicts: false }
    }

    fn check(&self, ctx: &Ctx, routes: &[RouteRead], report: &mut NetworkReport) {
        report.findings.extend(transit(ctx));
        let routes = merged(ctx, routes);
        report.findings.extend(route_breaks(ctx, &routes));
        report.route_stops = route_stops(ctx, &routes);
        report.findings.extend(stop_problems(ctx, &report.route_stops));
        report.routes = coverage(ctx, &routes);
    }
}

/// Transit lanes that stop at a node where no other street carries one on.
fn transit(ctx: &Ctx) -> Vec<NetworkFinding> {
    ends_where_it_stops(ctx, |e| e.bus, Check::Transit, "net-transit-break")
}

/// A route's runs on the streets of the network, as (index into `read.streets`, forward), by (agency, name): a line
/// given more than once (each way as a relation of its own) is one route, and each of its runs counts once.
type Lines<'a> = BTreeMap<(&'a str, &'a str), Line<'a>>;

#[derive(Default)]
struct Line<'a> {
    runs: BTreeSet<(usize, bool)>,
    /// Which run goes on to which, found within one read so that the other way's streets do not count.
    leads: BTreeSet<((usize, bool), (usize, bool))>,
    /// The timetable's stops, by (index into `read.streets`, forward, distance from the first node, name).
    stops: BTreeSet<(usize, bool, i32, &'a str)>,
}

fn merged<'a>(ctx: &Ctx, routes: &'a [RouteRead]) -> Lines<'a> {
    let mut lines = Lines::new();
    for route in routes {
        let runs: Vec<(usize, bool)> = route.runs.iter().filter_map(|r| ctx.street_by_uid.get(&r.street).map(|&i| (i, r.forward))).collect();
        if runs.is_empty() {
            continue;
        }
        let line = lines.entry((&route.agency, &route.name)).or_default();
        line.runs.extend(&runs);
        for &from in &runs {
            for &to in &runs {
                let turn = (ctx.read.streets[from.0].uid, ctx.read.streets[to.0].uid);
                if from.0 != to.0 && nodes(ctx, from).1 == nodes(ctx, to).0 && (route.turns.is_empty() || route.turns.contains(&turn)) {
                    line.leads.insert((from, to));
                }
            }
        }
        for stop in &route.stops {
            if let Some(&i) = ctx.street_by_uid.get(&stop.street)
                && let Some(line) = lines.get_mut(&(route.agency.as_str(), route.name.as_str()))
            {
                line.stops.insert((i, stop.forward, stop.at_mm, &stop.name));
            }
        }
    }
    lines
}

fn coverage(ctx: &Ctx, lines: &Lines) -> Vec<RouteCoverage> {
    let mut found: Vec<RouteCoverage> = lines
        .iter()
        .map(|(&(agency, name), Line { runs, .. })| {
            let total = |of: &dyn Fn(&StreetRead, bool) -> i32| runs.iter().map(|&(i, forward)| i64::from(of(&ctx.read.streets[i], forward))).sum::<i64>();
            RouteCoverage {
                name: name.into(),
                agency: agency.into(),
                length_mm: total(&|s, _| s.length_mm),
                lane_mm: total(&|s, forward| s.bus_mm.of(forward)),
                imported_mm: total(&|s, forward| s.bus_imported_mm.of(forward)),
            }
        })
        .collect();
    // by share, compared without dividing; the sort is stable, so equal shares stay by agency and name
    found.sort_by(|a, b| (i128::from(a.lane_mm) * i128::from(b.length_mm)).cmp(&(i128::from(b.lane_mm) * i128::from(a.length_mm))));
    found
}

/// Each place a route arrives in a transit lane and goes on without one: no street it can leave the node by starts
/// with a lane its way.
fn route_breaks(ctx: &Ctx, lines: &Lines) -> Vec<NetworkFinding> {
    let mut found = Vec::new();
    for (&(_, route), Line { runs, leads, .. }) in lines {
        // the finding names no way, so a street whose lane stops partway both ways is said once
        let mut partway = BTreeSet::new();
        for &(i, forward) in runs {
            let street = &ctx.read.streets[i];
            let (node, end) = if forward { (street.b, 1) } else { (street.a, 0) };
            let lane_at = |end: usize| street.ends[end].bus_ways.of(forward);
            let said = |key| Said::new(key).with("route", Arg::Text(route.into())).with("street", name(&street.called));
            let mut find = |said, places| found.push(NetworkFinding { rule: Check::Routes, severity: Severity::Notice, said, places });
            let lane_mm = street.bus_mm.of(forward);
            // a lane that only begins partway has not stopped
            let only_begins = !lane_at(1 - end) && lane_at(end);
            if lane_mm > 0 && lane_mm < street.length_mm && !only_begins && partway.insert(i) {
                find(said("net-routes-partway"), vec![ctx.street_place(i)]);
            }
            if !lane_at(end) {
                continue;
            }
            let onward: Vec<(usize, bool)> = leads.iter().filter(|(from, _)| *from == (i, forward)).map(|&(_, to)| to).collect();
            let lane_goes_on = |&(j, f): &(usize, bool)| ctx.read.streets[j].ends[usize::from(!f)].bus_ways.of(f);
            let Some(&(next, _)) = onward.first().filter(|_| !onward.iter().any(lane_goes_on)) else { continue };
            let at = ctx.node(node).map_or(&street.called, |n| &n.name);
            let mut places = vec![ctx.street_place(i)];
            places.extend(onward.iter().map(|&(j, _)| ctx.street_place(j)));
            places.extend(ctx.junction_place(node));
            find(said("net-routes-break").with("at", name(at)).with("next", name(&ctx.read.streets[next].called)), places);
        }
    }
    found
}

/// How far a feed's point may lie from a CityLoom stop's range and still be that stop.
const STOP_MATCH_MM: i32 = 25_000;

/// The nodes a run starts and ends at.
fn nodes(ctx: &Ctx, (i, forward): (usize, bool)) -> (u32, u32) {
    let s = &ctx.read.streets[i];
    if forward { (s.a, s.b) } else { (s.b, s.a) }
}

/// The runs in the order the route takes them: from a run nothing leads to, on to the run it leads to, and again from
/// the next such start. Runs on a loop with no start follow by street.
fn in_order(line: &Line) -> Vec<(usize, bool)> {
    let starts = line.runs.iter().filter(|r| !line.leads.iter().any(|(_, to)| to == *r));
    let mut ordered = Vec::new();
    let mut seen = BTreeSet::new();
    for &start in starts.chain(line.runs.iter()) {
        let mut next = Some(start);
        while let Some(run) = next.filter(|r| seen.insert(*r)) {
            ordered.push(run);
            next = line.leads.iter().filter(|(from, _)| *from == run).map(|&(_, to)| to).find(|to| !seen.contains(to));
        }
    }
    ordered
}

/// The CityLoom stop of `stops` serving `forward` that is nearest `at_mm`, if near enough.
fn stop_at(stops: &[StopRead], forward: bool, at_mm: i32) -> Option<&StopRead> {
    let away = |s: &StopRead| (s.from_mm - at_mm).max(at_mm - s.to_mm).max(0);
    stops.iter().filter(|s| s.forward == forward && away(s) <= STOP_MATCH_MM).min_by_key(|s| away(s))
}

fn line_stop(street: u32, name: &str, matched: Option<&StopRead>) -> LineStop {
    LineStop {
        street,
        name: name.into(),
        cityloom: matched.map(|s| s.name.clone().unwrap_or_default()),
        shelter: matched.map(|s| s.shelter),
        short: matched.and_then(|s| s.short.clone()),
        narrow: matched.and_then(|s| s.narrow.clone()),
        no_area: matched.and_then(|s| s.no_area.clone()),
    }
}

/// The stops of one line as `of` gives each street's CityLoom stops: the timetable's where it has some, else the
/// CityLoom stops the route passes.
fn stops_of(ctx: &Ctx, line: &Line, of: impl Fn(&StreetRead) -> &[StopRead]) -> Vec<LineStop> {
    let mut found = Vec::new();
    // and after them the ways a stop is served that no run goes, so that no timetable stop is left out
    let unrun: BTreeSet<(usize, bool)> = line.stops.iter().map(|s| (s.0, s.1)).filter(|way| !line.runs.contains(way)).collect();
    for (i, forward) in in_order(line).into_iter().chain(unrun) {
        let street = &ctx.read.streets[i];
        let mut here: Vec<(i32, LineStop)> = if line.stops.is_empty() {
            of(street)
                .iter()
                .filter(|s| s.forward == forward)
                .map(|s| (s.from_mm, line_stop(street.uid, s.name.as_deref().unwrap_or_default(), Some(s))))
                .collect()
        } else {
            line.stops
                .iter()
                .filter(|s| (s.0, s.1) == (i, forward))
                .map(|&(_, _, at, name)| (at, line_stop(street.uid, name, stop_at(of(street), forward, at))))
                .collect()
        };
        here.sort_by_key(|&(at, _)| if forward { at } else { -at });
        found.extend(here.into_iter().map(|(_, stop)| stop));
    }
    found
}

fn tally(stops: &[LineStop]) -> StopTally {
    let count = |is: fn(&LineStop) -> bool| stops.iter().filter(|s| is(s)).count();
    StopTally {
        stops: stops.len(),
        unmatched: count(|s| s.cityloom.is_none()),
        no_shelter: count(|s| s.shelter == Some(false)),
        short_or_narrow: count(|s| s.short.is_some() || s.narrow.is_some() || s.no_area.is_some()),
    }
}

fn route_stops(ctx: &Ctx, lines: &Lines) -> Vec<RouteStops> {
    lines
        .iter()
        .filter_map(|(&(agency, name), line)| {
            let stops = stops_of(ctx, line, |s| &s.stops);
            let imported = stops_of(ctx, line, |s| &s.imported_stops);
            (!stops.is_empty() || !imported.is_empty()).then(|| RouteStops {
                name: name.into(),
                agency: agency.into(),
                before: tally(&imported),
                after: tally(&stops),
                stops,
            })
        })
        .collect()
}

/// The document a rule's figures were checked against, only when the rule is Verified and the profile in force does
/// not set its figure.
fn standard_of(rule: &'static str, field: Field) -> Option<&'static str> {
    let cited = citation(rule);
    let builtin = cited.confidence == Confidence::Verified && set_apart(&[field]).is_empty();
    builtin.then(|| cited.sources.first().map(|s| s.title)).flatten()
}

/// A finding that gives a stop's measurement, naming the standard only where there is one to name.
fn measure_said(said: Said, key: &'static str, detail: &Said, standard: Option<&'static str>) -> Said {
    let said = Said { key: if standard.is_some() { "net-stops-measure-standard" } else { key }, ..said }.with("what", name(detail));
    match standard {
        Some(title) => said.with("standard", Arg::Text(title.into())),
        None => said,
    }
}

/// What the stops of each route lack as they stand: each a finding of its own, on its street.
fn stop_problems(ctx: &Ctx, routes: &[RouteStops]) -> Vec<NetworkFinding> {
    let mut found = Vec::new();
    for route in routes {
        for stop in &route.stops {
            let Some(&i) = ctx.street_by_uid.get(&stop.street) else { continue };
            let said = |key| {
                Said::new(key)
                    .with("route", Arg::Text(route.name.clone()))
                    .with("stop", if stop.name.is_empty() { name(&Said::new("net-stops-noname")) } else { Arg::Text(stop.name.clone()) })
                    .with("street", name(&ctx.read.streets[i].called))
            };
            let mut find = |said| found.push(NetworkFinding { rule: Check::RouteStops, severity: Severity::Notice, said, places: vec![ctx.street_place(i)] });
            if stop.cityloom.is_none() {
                find(said("net-stops-unmatched"));
            }
            if stop.shelter == Some(false) {
                find(said("net-stops-no-shelter"));
            }
            if let Some(detail) = &stop.no_area {
                find(measure_said(said("net-stops-measure"), "net-stops-measure", detail, None));
            }
            for (rule, field, detail) in [("stop-length", Field::StopMin, &stop.short), ("stop-width", Field::Boarding, &stop.narrow)] {
                if let Some(detail) = detail {
                    find(measure_said(said("net-stops-measure"), "net-stops-measure", detail, standard_of(rule, field)));
                }
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_boarding_area_finding_names_the_standard_only_when_there_is_one() {
        let detail = Said::new("check-detail-stop-width-curb");
        let plain = measure_said(Said::new("x"), "net-stops-measure", &detail, None);
        assert_eq!(plain.key, "net-stops-measure");
        let named = measure_said(Said::new("x"), "net-stops-measure", &detail, Some("Guide"));
        assert_eq!(named.key, "net-stops-measure-standard");
        assert!(named.args.iter().any(|(k, v)| *k == "standard" && *v == Arg::Text("Guide".into())), "{named:?}");
    }
}
