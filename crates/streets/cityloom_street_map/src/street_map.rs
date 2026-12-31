//! The streets map page and its network checks.

use std::collections::BTreeMap;

use cityloom_city_model::city::model::StreetRead;
use cityloom_map_plugin::network::{Check, Ctx, NetworkFinding, NetworkReport, Place, PlaceKind, Severity, name, root};
use cityloom_map_plugin::{MapPlugin, MapTools};
use cityloom_standards_model::standards::model::{Field, access_lane_mm, figure_count, figure_mm};
use cityloom_transitmodel::routes::RouteRead;
use cityloom_util_text_model::said::{Arg, Said};

pub struct StreetMap;
pub const MAP: StreetMap = StreetMap;

impl MapPlugin for StreetMap {
    fn map_file(&self) -> &'static str {
        "map.html"
    }

    fn tools(&self) -> MapTools {
        MapTools { goals: &["through-traffic", "school-route"], checks: &["access", "crossings", "lanes", "walking"], title: "map-page-title", verdicts: true }
    }

    fn check(&self, ctx: &Ctx, _routes: &[RouteRead], report: &mut NetworkReport) {
        report.findings.extend(access(ctx));
        let (crossing_findings, unreadable) = crossings(ctx);
        report.findings.extend(crossing_findings);
        report.unreadable = unreadable;
        report.findings.extend(lanes(ctx));
        report.findings.extend(walking(ctx));
    }
}

fn count(key: &'static str, n: usize) -> Arg {
    Arg::Said(Box::new(Said::new(key).with("n", Arg::Num(n as i64))))
}

/// Pedestrian streets that have no unbroken sidewalk run for emergency access. The rule is absolute: a street is
/// judged as it stands, not against how it was first laid out (the places' own checks do that), so an imported street
/// that was never wide enough stays a notice until it is changed.
fn access(ctx: &Ctx) -> Vec<NetworkFinding> {
    ctx.read
        .streets
        .iter()
        .enumerate()
        .filter(|(_, s)| s.pedestrian && !s.walkway_ok)
        .map(|(i, _)| NetworkFinding {
            rule: Check::Access,
            severity: Severity::Notice,
            said: Said::new("net-access-broken").with("need", Arg::Length(access_lane_mm())),
            places: vec![ctx.street_place(i)],
        })
        .collect()
}

/// Arms of a junction that take traffic and have no crossing, or one too wide; and how many junctions could not be
/// looked at.
fn crossings(ctx: &Ctx) -> (Vec<NetworkFinding>, usize) {
    let widest = figure_mm(Field::CrossingWidth);
    let mut found = Vec::new();
    let mut unreadable = 0;
    for node in ctx.read.nodes.iter().filter(|n| n.junction) {
        let mut unknown = node.unreadable;
        for arm in &node.arms {
            let Some(&i) = ctx.street_by_uid.get(&arm.street) else {
                unknown = true;
                continue;
            };
            let s = &ctx.read.streets[i];
            if s.pedestrian || s.freeway {
                continue;
            }
            let (severity, said) = match arm.crossing_mm {
                None => (Severity::Problem, Said::new("net-crossing-missing")),
                Some(w) if w > widest => (Severity::Notice, Said::new("net-crossing-wide").with("width", Arg::Length(w)).with("max", Arg::Length(widest))),
                Some(_) => continue,
            };
            found.push(NetworkFinding {
                rule: Check::Crossings,
                severity,
                said,
                places: vec![ctx.street_place(i), Place { kind: PlaceKind::Junction, uid: node.uid, name: node.name.clone() }],
            });
        }
        unreadable += usize::from(unknown);
    }
    (found, unreadable)
}

/// Two streets that join at a plain connection with lane counts that differ by more than the figure in force allows. A
/// freeway or a pedestrian street is not compared: its lanes are not a choice of the street it joins.
fn lanes(ctx: &Ctx) -> Vec<NetworkFinding> {
    let step = figure_count(Field::LaneStep) as usize;
    let mut found = Vec::new();
    for (&node, ends) in &ctx.at {
        if ctx.node(node).is_some_and(|n| n.junction) {
            continue;
        }
        let [x, y] = ends.as_slice() else { continue };
        let (sx, sy) = (&ctx.read.streets[x.0], &ctx.read.streets[y.0]);
        if x.0 == y.0 || sx.pedestrian || sy.pedestrian || sx.freeway || sy.freeway {
            continue;
        }
        let (from, to) = (ctx.end(*x).lanes, ctx.end(*y).lanes);
        if from.abs_diff(to) > step {
            found.push(NetworkFinding {
                rule: Check::Lanes,
                severity: Severity::Problem,
                said: Said::new("net-lanes-change")
                    .with("a", name(&sx.called))
                    .with("from", count("net-lanes", from))
                    .with("b", name(&sy.called))
                    .with("to", count("net-lanes", to))
                    .with("step", count("net-lanes", step)),
                places: vec![ctx.street_place(x.0), ctx.street_place(y.0)],
            });
        }
    }
    found
}

/// Walking routes, read as routes across the network and not as single crossings or sections: a sidewalk that stops
/// where the next street has none, a part of the network people cannot walk to from the rest, and a block too long
/// to walk round. Accessible curb transitions are not modelled (the editors hold no curb ramps), so they are covered
/// only as far as sidewalk continuity and the crossings go: a sidewalk that stops at a node is a break in the route,
/// and an arm with no crossing does not join the walking network (the Crossings check names it too).
fn walking(ctx: &Ctx) -> Vec<NetworkFinding> {
    let mut found = walking_ends(ctx);
    found.extend(walking_islands(ctx));
    found.extend(long_blocks(ctx));
    found
}

/// Sidewalks that stop at a node where another street goes on without one. Where the only other streets are
/// freeways the walkway is cut by a barrier, which the islands report.
fn walking_ends(ctx: &Ctx) -> Vec<NetworkFinding> {
    let mut found = Vec::new();
    for (&node, ends) in &ctx.at {
        for &here in ends {
            if !ctx.end(here).sidewalk {
                continue;
            }
            let others: Vec<(usize, usize)> = ends.iter().copied().filter(|o| o.0 != here.0).collect();
            let goes_on = others.iter().any(|&o| !ctx.read.streets[o.0].freeway);
            if !goes_on || others.iter().any(|&o| ctx.end(o).sidewalk) {
                continue;
            }
            let street = &ctx.read.streets[here.0].called;
            let at = ctx.node(node).map_or(street, |n| &n.name);
            let mut places = vec![ctx.street_place(here.0)];
            places.extend(ctx.junction_place(node));
            found.push(NetworkFinding {
                rule: Check::Walking,
                severity: Severity::Notice,
                said: Said::new("net-walking-ends").with("street", name(street)).with("at", name(at)),
                places,
            });
        }
    }
    found
}

/// Streets people can walk, joined into routes: at a plain connection every walkable street end joins; at a junction
/// only the arms that can be crossed (a pedestrian street, or an arm with a pedestrian crossing) do. A junction that
/// could not be read, or an arm of no known street, is given the benefit of the doubt. A route that is not the biggest
/// is cut off from the rest, by a freeway, a street with no sidewalk or an arm with no crossing.
fn walking_islands(ctx: &Ctx) -> Vec<NetworkFinding> {
    let (groups, cut_at) = walking_routes(ctx);
    let main = (0..groups.len()).max_by_key(|&g| (groups[g].len(), std::cmp::Reverse(groups[g][0])));
    (0..groups.len()).filter(|&g| Some(g) != main).filter_map(|g| island(ctx, &groups[g], &cut_at)).collect()
}

/// The walkable streets joined into routes, and at each junction the walkable streets that end there and cannot be
/// crossed to.
fn walking_routes(ctx: &Ctx) -> (Vec<Vec<usize>>, BTreeMap<u32, Vec<usize>>) {
    let streets = &ctx.read.streets;
    let mut parent: Vec<usize> = (0..streets.len()).collect();
    // junction uid -> the walkable streets that end there and cannot be crossed to
    let mut cut_at: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
    for (&node_uid, ends) in &ctx.at {
        let (joined, stranded): (Vec<usize>, Vec<usize>) =
            ends.iter().map(|&(i, _)| i).filter(|&i| streets[i].walkable).partition(|&i| passable(ctx, node_uid, &streets[i]));
        if !stranded.is_empty() {
            cut_at.entry(node_uid).or_default().extend(stranded);
        }
        if let Some((&first, rest)) = joined.split_first() {
            for &i in rest {
                let (a, b) = (root(&mut parent, first), root(&mut parent, i));
                parent[b] = a;
            }
        }
    }
    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for i in (0..streets.len()).filter(|&i| streets[i].walkable) {
        let r = root(&mut parent, i);
        groups.entry(r).or_default().push(i);
    }
    (groups.into_values().collect(), cut_at)
}

/// Whether people walking `street` can get past node `node_uid`.
fn passable(ctx: &Ctx, node_uid: u32, street: &StreetRead) -> bool {
    let Some(n) = ctx.node(node_uid).filter(|n| n.junction && !n.unreadable && !n.arms.is_empty()) else { return true };
    n.arms.iter().find(|a| a.street == street.uid).is_none_or(|arm| street.pedestrian || arm.crossing_mm.is_some())
}

/// The finding for the route `group`, unless nothing cuts it off.
fn island(ctx: &Ctx, group: &[usize], cut_at: &BTreeMap<u32, Vec<usize>>) -> Option<NetworkFinding> {
    let streets = &ctx.read.streets;
    let mut cut = false;
    let mut places: Vec<Place> = group.iter().map(|&i| ctx.street_place(i)).collect();
    // the junctions where the route ends against an arm with no crossing: its own, or a neighbour's
    // (or against a freeway or a street with no sidewalk)
    for (&node, ends) in &ctx.at {
        let cuts = cut_at.contains_key(&node) || ends.iter().any(|&(i, _)| !streets[i].walkable);
        if cuts && ends.iter().any(|(i, _)| group.contains(i)) {
            cut = true;
            places.extend(ctx.junction_place(node));
            // and the streets that walking stops at, since adding a sidewalk to one is a way to join the route
            for &(i, _) in ends {
                let place = ctx.street_place(i);
                if !streets[i].walkable && !streets[i].freeway && !places.contains(&place) {
                    places.push(place);
                }
            }
        }
    }
    // a route that touches nothing that cuts it is a fragment of the area's box, not a gap
    cut.then(|| NetworkFinding {
        rule: Check::Walking,
        severity: Severity::Problem,
        said: Said::new("net-walking-island").with("n", Arg::Num(group.len() as i64)),
        places,
    })
}

/// Streets longer than a block should be, with the junctions at their ends. A freeway is not a block.
fn long_blocks(ctx: &Ctx) -> Vec<NetworkFinding> {
    let longest = figure_mm(Field::BlockLength);
    ctx.read
        .streets
        .iter()
        .enumerate()
        .filter(|(_, s)| !s.freeway && s.length_mm > longest)
        .map(|(i, s)| {
            let mut places = vec![ctx.street_place(i)];
            for node in [s.a, s.b] {
                places.extend(ctx.junction_place(node));
            }
            NetworkFinding {
                rule: Check::Walking,
                severity: Severity::Notice,
                said: Said::new("net-walking-block").with("street", name(&s.called)).with("length", Arg::Length(s.length_mm)).with("max", Arg::Length(longest)),
                places,
            }
        })
        .collect()
}
