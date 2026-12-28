//! The unit as the aggregation sees it: the box its roads lie in, which of its roads and junctions it owns, and where
//! things are in its metres.
use std::collections::BTreeMap;
use std::sync::Arc;

use cityloom_streetsmodel::catalogue::Side;
use cityloom_streetsmodel::{Frame, Junction, NodeId, Point, Road, RoadId};
use cityloom_transitmodel::{BusRoutes, ServicePattern, Stop};

use super::Unit;
use crate::matching::MATCH_THRESHOLD_M;

/// How far apart, at most, the points of a run given to the matcher are.
const RUN_STEP_M: f64 = 10.0;

/// Metres east and north of the frame's south-west corner.
pub(super) type Xy = (f64, f64);

/// A longitude or latitude to five decimals, about a metre.
pub(super) fn five_decimals(degrees: f64) -> f64 {
    (degrees * 1e5).round() / 1e5
}

/// The feed's stop of this id; `stops` is sorted by id.
pub(super) fn stop<'a>(stops: &'a [Stop], id: &str) -> Option<&'a Stop> {
    stops.binary_search_by(|s| s.id.as_str().cmp(id)).ok().map(|i| &stops[i])
}

/// The unit's roads, junctions and frame, looked up as the aggregation needs them.
pub(super) struct Ground<'a> {
    pub bus_routes: &'a BusRoutes,
    frame: Frame,
    core: Option<Frame>,
    roads: BTreeMap<RoadId, &'a Road>,
    /// The roads facts are kept of: those with an OpenStreetMap way whose length has its middle in the core.
    kept: BTreeMap<RoadId, &'a Road>,
    junctions: BTreeMap<NodeId, &'a Junction>,
    /// The box outside which nothing is near a road: south, west, north, east, in degrees.
    cut: Option<[f64; 4]>,
}

impl<'a> Ground<'a> {
    pub fn new(unit: &Unit<'a>) -> Ground<'a> {
        // wider than the roads by the matching threshold: a shape runs beside the outermost road, not on it
        let points = unit.network.roads.iter().flat_map(|r| &r.points);
        let bounds = points.fold(None, |bounds: Option<[f64; 4]>, p| {
            let [s, w, n, e] = bounds.unwrap_or([p.y_m(), p.x_m(), p.y_m(), p.x_m()]);
            Some([s.min(p.y_m()), w.min(p.x_m()), n.max(p.y_m()), e.max(p.x_m())])
        });
        let cut = bounds.map(|[s, w, n, e]| {
            let [west, south] = unit.frame.lon_lat(w - MATCH_THRESHOLD_M, s - MATCH_THRESHOLD_M);
            let [east, north] = unit.frame.lon_lat(e + MATCH_THRESHOLD_M, n + MATCH_THRESHOLD_M);
            [south, west, north, east]
        });
        let mut ground = Ground {
            bus_routes: unit.bus_routes,
            frame: unit.frame,
            core: unit.core,
            roads: unit.network.roads.iter().map(|r| (r.edge.id, r)).collect(),
            kept: BTreeMap::new(),
            junctions: unit.network.junctions.iter().map(|j| (j.id, j)).collect(),
            cut,
        };
        let keeps = |road: &Road| road.provenance.ways().next().is_some() && middle(road).is_some_and(|at| ground.owns(at));
        ground.kept = ground.roads.iter().filter(|&(_, &road)| keeps(road)).map(|(&id, &road)| (id, road)).collect();
        ground
    }

    pub fn local(&self, (lat, lon): (f64, f64)) -> Xy {
        self.frame.local(lon, lat).into()
    }

    fn lon_lat(&self, p: &Point) -> [f64; 2] {
        self.frame.lon_lat(p.x_m(), p.y_m())
    }

    /// Whether the unit's core holds the place: its west and south edges do, its east and north edges do not.
    fn owns(&self, (x, y): Xy) -> bool {
        let [lon, lat] = self.frame.lon_lat(x, y);
        self.core.is_none_or(|core| (core.west..core.east).contains(&lon) && (core.south..core.north).contains(&lat))
    }

    /// The first and last point of a road's centre line.
    pub fn ends(&self, id: RoadId) -> Option<(Xy, Xy)> {
        let points = &self.roads.get(&id)?.points;
        let (first, last) = (points.first()?, points.last()?);
        Some(((first.x_m(), first.y_m()), (last.x_m(), last.y_m())))
    }

    /// The road, if facts are kept of it.
    pub fn street(&self, id: RoadId) -> Option<&'a Road> {
        self.kept.get(&id).copied()
    }

    /// The roads facts are kept of.
    pub fn streets(&self) -> impl Iterator<Item = &'a Road> + '_ {
        self.kept.values().copied()
    }

    /// The junction's OpenStreetMap node, the lowest if it stands for several, if facts are kept of it.
    pub fn junction(&self, id: NodeId) -> Option<i64> {
        let junction = self.junctions.get(&id)?;
        let node = junction.provenance.nodes().map(|n| n.id).min()?;
        self.owns((junction.position.x_m(), junction.position.y_m())).then_some(node)
    }

    /// The junctions facts are kept of, each with its OpenStreetMap node.
    pub fn junctions(&self) -> impl Iterator<Item = (NodeId, i64)> + '_ {
        self.junctions.keys().filter_map(|&id| Some((id, self.junction(id)?)))
    }

    /// The road's OpenStreetMap ways, each once, sorted.
    pub fn ways(&self, id: RoadId) -> Vec<i64> {
        let mut ways: Vec<i64> = self.roads.get(&id).into_iter().flat_map(|r| r.provenance.ways()).map(|w| w.id).collect();
        ways.sort_unstable();
        ways.dedup();
        ways
    }

    /// The road's line as `[lon, lat]` to five decimals, about a metre.
    pub fn line(&self, road: &Road) -> Vec<[f64; 2]> {
        let mut line: Vec<[f64; 2]> = road.points.iter().map(|p| self.lon_lat(p).map(five_decimals)).collect();
        line.dedup();
        line
    }

    /// Whether a stop on `side` of the way of travel is served running forward along the road, from where it stands.
    pub fn serves_forward(&self, road: &Road, stop: &Stop, side: Side) -> bool {
        let at = self.local((stop.lat, stop.lon));
        let segments = road.points.windows(2).map(|w| {
            let (a, b) = ((w[0].x_m(), w[0].y_m()), (w[1].x_m(), w[1].y_m()));
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let square = dx * dx + dy * dy;
            let t = if square > 0.0 { (((at.0 - a.0) * dx + (at.1 - a.1) * dy) / square).clamp(0.0, 1.0) } else { 0.0 };
            let (x, y) = (at.0 - a.0 - t * dx, at.1 - a.1 - t * dy);
            (x.hypot(y), dx * y - dy * x > 0.0)
        });
        let left = segments.min_by(|a, b| a.0.total_cmp(&b.0)).is_some_and(|(_, left)| left);
        left == (side == Side::Left)
    }

    /// The line with points added so that none is more than `RUN_STEP_M` from the next. The matcher takes a shape as
    /// being of the network by the share of its points that are on a street, so the points must stand for its length:
    /// the ends the box cuts may be far from any street.
    fn filled(&self, line: &[(f64, f64)]) -> Vec<(f64, f64)> {
        let mut filled: Vec<(f64, f64)> = line.first().copied().into_iter().collect();
        for w in line.windows(2) {
            let (a, b) = (w[0], w[1]);
            let (from, to) = (self.local(a), self.local(b));
            let parts = ((to.0 - from.0).hypot(to.1 - from.1) / RUN_STEP_M).ceil().max(1.0) as u32;
            filled.extend((1..parts).map(|k| f64::from(k) / f64::from(parts)).map(|t| (a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1))));
            filled.push(b);
        }
        filled
    }

    /// The parts of the pattern to match: one for each run of its shape inside the box, or, for a pattern without a
    /// shape, one with the stops inside it. Each carries only what matching reads.
    pub fn cut(&self, pattern: &ServicePattern, stops: &[Stop]) -> Vec<ServicePattern> {
        let Some(cut) = self.cut else { return Vec::new() };
        let part = |called: Vec<Arc<str>>, shape: Vec<(f64, f64)>| ServicePattern {
            id: pattern.id.clone(),
            direction: pattern.direction,
            stops: called,
            shape: shape.into(),
            departures: Vec::new(),
            timings: Vec::new(),
            service_days: Vec::new(),
        };
        if pattern.shape.is_empty() {
            let [south, west, north, east] = cut;
            let inside: Vec<Arc<str>> = pattern
                .stops
                .iter()
                .filter(|id| stop(stops, id).is_some_and(|s| (south..=north).contains(&s.lat) && (west..=east).contains(&s.lon)))
                .cloned()
                .collect();
            return if inside.is_empty() { Vec::new() } else { vec![part(inside, Vec::new())] };
        }
        runs(&pattern.shape, cut).into_iter().map(|run| part(pattern.stops.clone(), self.filled(&run))).collect()
    }
}

/// The point halfway along the road's centre line; none for a road with no points.
fn middle(road: &Road) -> Option<Xy> {
    let mut left = road.length_m() / 2.0;
    for w in road.points.windows(2) {
        let length = w[0].distance(w[1]);
        if length >= left && length > 0.0 {
            let t = left / length;
            return Some((w[0].x_m() + t * (w[1].x_m() - w[0].x_m()), w[0].y_m() + t * (w[1].y_m() - w[0].y_m())));
        }
        left -= length;
    }
    road.points.first().map(|p| (p.x_m(), p.y_m()))
}

/// The stretches of a `(lat, lon)` line that lie in the box, each ending where the line leaves it.
pub(super) fn runs(shape: &[(f64, f64)], [south, west, north, east]: [f64; 4]) -> Vec<Vec<(f64, f64)>> {
    let mut runs: Vec<Vec<(f64, f64)>> = Vec::new();
    // whether the last run reaches the end of the segment before, inside the box
    let mut open = false;
    for w in shape.windows(2) {
        let (a, b) = (w[0], w[1]);
        let (mut from, mut to) = (0.0_f64, 1.0_f64);
        for (start, step, min, max) in [(a.0, b.0 - a.0, south, north), (a.1, b.1 - a.1, west, east)] {
            if step == 0.0 {
                if start < min || start > max {
                    to = -1.0;
                }
            } else {
                let (one, other) = ((min - start) / step, (max - start) / step);
                (from, to) = (from.max(one.min(other)), to.min(one.max(other)));
            }
        }
        if from >= to {
            open = false;
            continue;
        }
        let along = |t: f64| (a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1));
        if !open || from > 0.0 {
            runs.push(vec![if from > 0.0 { along(from) } else { a }]);
        }
        open = to >= 1.0;
        if let Some(run) = runs.last_mut() {
            run.push(if open { b } else { along(to) });
        }
    }
    runs
}
