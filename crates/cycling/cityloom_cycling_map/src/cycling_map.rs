//! The cycling map page and its network checks.

use std::collections::BTreeMap;

use cityloom_map_plugin::network::{Check, Ctx, NetworkFinding, NetworkReport, Severity, ends_where_it_stops, root};
use cityloom_map_plugin::{MapPlugin, MapTools};
use cityloom_transitmodel::routes::RouteRead;
use cityloom_util_text_model::said::{Arg, Said};

pub struct CyclingMap;
pub const MAP: CyclingMap = CyclingMap;

impl MapPlugin for CyclingMap {
    fn map_file(&self) -> &'static str {
        "cycling.html"
    }

    fn tools(&self) -> MapTools {
        MapTools { goals: &[], checks: &["cycling"], title: "cycling-page-title", verdicts: false }
    }

    fn check(&self, ctx: &Ctx, _routes: &[RouteRead], report: &mut NetworkReport) {
        report.findings.extend(cycling(ctx));
    }
}

/// Cycling links cut off from the rest of the bike network, and bike lanes that stop at a node.
fn cycling(ctx: &Ctx) -> Vec<NetworkFinding> {
    let streets = &ctx.read.streets;
    let has_bike = |i: usize| streets[i].bike || streets[i].ends.iter().any(|e| e.bike);
    // the streets with a bike lane, joined where both have one at the node they share (so the link and the ends agree)
    let mut parent: Vec<usize> = (0..streets.len()).collect();
    for ends in ctx.at.values() {
        let mut bikes = ends.iter().filter(|&&e| ctx.end(e).bike).map(|&(i, _)| i);
        if let Some(first) = bikes.next() {
            for i in bikes {
                let (a, b) = (root(&mut parent, first), root(&mut parent, i));
                parent[b] = a;
            }
        }
    }
    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for i in (0..streets.len()).filter(|&i| has_bike(i)) {
        let r = root(&mut parent, i);
        groups.entry(r).or_default().push(i);
    }
    let groups: Vec<Vec<usize>> = groups.into_values().collect();
    // the biggest link is the network; the others are cut off from it (the first, on a tie)
    let main = (0..groups.len()).max_by_key(|&g| (groups[g].len(), std::cmp::Reverse(groups[g][0])));
    let mut found: Vec<NetworkFinding> = (0..groups.len())
        .filter(|&g| Some(g) != main)
        .map(|g| NetworkFinding {
            rule: Check::Cycling,
            severity: Severity::Problem,
            said: Said::new("net-cycling-island").with("n", Arg::Num(groups[g].len() as i64)),
            places: groups[g].iter().map(|&i| ctx.street_place(i)).collect(),
        })
        .collect();
    found.extend(ends_where_it_stops(ctx, |e| e.bike, Check::Cycling, "net-cycling-ends"));
    found
}
