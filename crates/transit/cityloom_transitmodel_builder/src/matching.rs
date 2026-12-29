//! A service pattern matched to the streets it runs along, and its stops to the street and side they are on. No I/O.
//!
//! A pattern is matched as a whole (a Viterbi search): each point of its shape may lie on any street within
//! `MATCH_THRESHOLD_M` whose traffic runs the way the shape does there, and the path chosen is the one that stays
//! close to the points and is about as long, through the network, as the shape is between them. So a street is only
//! changed where the shape can be driven that way, and a parallel street is not jumped to for one stray point.
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};
use std::sync::Arc;

use cityloom_streetsmodel::catalogue::Side;
use cityloom_streetsmodel::{Frame, Network, NodeId, RoadId, street};

use cityloom_transitmodel::{MIN_HEADING_M, SAME_CROSSING_M, ServicePattern, Stop};

/// A stop or a shape point farther than this from every road is left unmatched.
pub const MATCH_THRESHOLD_M: f64 = 30.0;

/// How far apart, at most, the points of a shape are matched: a straight run of a shape may give only its two ends.
const SAMPLE_M: f64 = 10.0;
/// How far back along a street a point may fall behind the one before it and still be on the same run of it.
const JITTER_M: f64 = 10.0;
/// What each change of street costs, in metres, so that a point at a junction does not add the street beside it.
const SWITCH_M: f64 = 1.0;
/// What a gap costs, in metres. A way through the network that is longer than the shape by more than this is not taken.
const SHAPE_BREAK_M: f64 = 100.0;
/// The same from stops alone, where the way between two stops may well wind.
const STOPS_BREAK_M: f64 = 10_000.0;
/// What turning round in the middle of a street costs, in metres: near its end, turning at the node is cheaper.
const TURNAROUND_M: f64 = 30.0;
/// How far before and after a point of a shape it is looked at for the way the shape runs there.
const SHAPE_HEADING_M: f64 = 15.0;
/// The cosine of the widest angle, 120 degrees, between the shape and the traffic of a street it can be on.
const AGAINST_COS: f64 = -0.5;
/// The length of street that gives its heading at a junction.
const HEADING_M: f64 = 10.0;
/// How far from a CityLoom stop's span a feed's stop may lie and still be that stop.
const STREET_STOP_M: f64 = 20.0;
/// What being across the street from the curb costs a stop, in metres: enough to choose between the two directions of
/// a street, and no more.
const FAR_CURB_M: f64 = 0.5;
/// What a stop costs that lies on an earlier part of the path than the stop before it.
const BACKWARDS_M: f64 = 1_000.0;
/// A street reached or left at its node, and travelled no further than this, is not one the pattern runs along.
const TRAVELLED_M: f64 = 1.0;
/// The most places one shape is matched at: 2 000 km of it. A longer shape is not a route of this network.
const MAX_SAMPLES: usize = 200_000;
/// The most runs a path has: 100 km of 50 m blocks. One with more goes back and forth and is no route, and placing
/// stops along it would cost the square of its runs.
const MAX_RUNS: usize = 2_000;
/// Points of a shape nearer together than this are one.
const SAME_POINT_M: f64 = 0.1;
/// From stops alone a way is looked for out to this many times the distance between the stops and this much more, but
/// never past `STOPS_BREAK_M`.
const STOPS_REACH: (f64, f64) = (4.0, 2_000.0);
/// The size of the squares the streets are looked up by.
const CELL_M: f64 = 100.0;

/// The turn taken at a junction, as the geometry has it, whichever side traffic keeps to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Turn {
    /// Under 30 degrees from the heading.
    Straight,
    Left,
    Right,
    /// Over 150 degrees from the heading.
    UTurn,
}

/// One road the pattern runs along.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub road: RoadId,
    /// Whether the pattern runs from the road's `edge.from` to its `edge.to`.
    pub forward: bool,
    /// How far the pattern's points on the road are from its centre line, on average; `None` for a road it must have
    /// taken to get from one point to the next but that no point fell on.
    pub mean_distance_m: Option<f64>,
    /// The part of the road's centre line the pattern runs, as metres from its `edge.from` end: all of it but where
    /// the pattern starts, ends or turns round on the road, or its line leaves the streets there.
    pub span_m: (f64, f64),
    /// The junction the pattern came through to reach the road and the turn it took there; `None` for the first step,
    /// for the first step after a gap, and where the pattern turns round in the middle of a street.
    pub entered: Option<(NodeId, Turn)>,
}

/// A stop matched to a road of the pattern.
#[derive(Debug, Clone, PartialEq)]
pub struct StopMatch {
    pub stop_id: Arc<str>,
    pub road: RoadId,
    /// The side of the road the stop is on, facing the direction of travel.
    pub side: Side,
    /// CityLoom's stop there, by its position in the road's stops.
    pub street_stop: Option<usize>,
    /// From the road's centre line.
    pub distance_m: f64,
}

/// Why a stop of a pattern is unmatched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unmatched {
    /// The feed's stops do not hold its id.
    NotInFeed,
    /// No street is within the threshold of it.
    NoStreetNear,
    /// There are streets near it, but the pattern does not run along them.
    OffRoute,
}

/// A stop of a pattern that is matched to no street.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnmatchedStop {
    pub stop_id: Arc<str>,
    pub reason: Unmatched,
}

/// A service pattern as matched to a network.
#[derive(Debug, Clone, PartialEq)]
pub struct PatternMatch {
    pub pattern_id: String,
    /// False for a pattern that does not run in the network; it has no steps.
    pub matched: bool,
    /// Whether the pattern has no shape, so that it was matched from its stops.
    pub from_stops_only: bool,
    pub steps: Vec<Step>,
    pub stops: Vec<StopMatch>,
    pub unmatched_stops: Vec<UnmatchedStop>,
    /// How many points the shape has; 0 for none.
    pub shape_points: usize,
    /// The points of the shape with no street in reach that runs the way the shape does there; all of them for a shape
    /// too long to follow.
    pub unmatched_shape_points: usize,
}

/// What was matched and what was not, over several patterns. A stop counts once for each pattern that calls there.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MatchCounts {
    pub patterns: usize,
    pub unmatched_patterns: usize,
    pub stops: usize,
    pub unmatched_stops: usize,
}

/// The totals of `matches`.
pub fn match_counts(matches: &[PatternMatch]) -> MatchCounts {
    matches.iter().fold(MatchCounts::default(), |sum, m| MatchCounts {
        patterns: sum.patterns + 1,
        unmatched_patterns: sum.unmatched_patterns + usize::from(!m.matched),
        stops: sum.stops + m.stops.len() + m.unmatched_stops.len(),
        unmatched_stops: sum.unmatched_stops + m.unmatched_stops.len(),
    })
}

/// Metres east and north of the origin.
type Xy = (f64, f64);

fn distance(a: Xy, b: Xy) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// The nearest point to `p` of the segment from `a` to `b`, as the fraction of the way along it, and how far it is.
fn project(p: Xy, a: Xy, b: Xy) -> (f64, f64) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let square = dx * dx + dy * dy;
    let t = if square > 0.0 { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / square).clamp(0.0, 1.0) } else { 0.0 };
    (t, distance(p, (a.0 + t * dx, a.1 + t * dy)))
}

/// The direction of `v`, one metre long; none for a `v` of no length.
fn unit(v: Xy) -> Xy {
    let length = v.0.hypot(v.1);
    if length > 0.0 { (v.0 / length, v.1 / length) } else { (0.0, 0.0) }
}

/// A box in the network's metres.
#[derive(Clone, Copy)]
struct Bounds {
    min: Xy,
    max: Xy,
}

impl Bounds {
    /// The part of the segment from `a` to `b` inside the box, as fractions of the way along it.
    fn clip(self, a: Xy, b: Xy) -> Option<(f64, f64)> {
        // the box of a network with no streets
        if self.min.0 > self.max.0 {
            return None;
        }
        let (mut from, mut to) = (0.0_f64, 1.0_f64);
        for (start, step, min, max) in [(a.0, b.0 - a.0, self.min.0, self.max.0), (a.1, b.1 - a.1, self.min.1, self.max.1)] {
            if step == 0.0 {
                if start < min || start > max {
                    return None;
                }
            } else {
                let (one, other) = ((min - start) / step, (max - start) / step);
                (from, to) = (from.max(one.min(other)), to.min(one.max(other)));
            }
        }
        (from <= to).then_some((from, to))
    }
}

/// A place a shape is matched at.
struct Sample {
    at: Xy,
    /// How many points of the shape it stands for.
    points: usize,
}

/// The places a shape is matched at: its points and, along the lines joining them, places `SAMPLE_M` apart at most.
/// Only what lies in `bounds` is filled in, so a stray point far away costs nothing. `None` for a shape that would need
/// more than `MAX_SAMPLES`.
fn samples(shape: &[Xy], bounds: Bounds) -> Option<Vec<Sample>> {
    let mut samples: Vec<Sample> = Vec::new();
    let mut add = |at: Xy, points: usize| {
        match samples.last_mut() {
            Some(last) if distance(last.at, at) < SAME_POINT_M => last.points += points,
            _ => samples.push(Sample { at, points }),
        }
        samples.len() <= MAX_SAMPLES
    };
    let mut room = shape.first().is_none_or(|&first| add(first, 1));
    for w in shape.windows(2) {
        let (a, b) = (w[0], w[1]);
        let parts = (distance(a, b) / SAMPLE_M).ceil().max(1.0);
        if let Some((from, to)) = bounds.clip(a, b) {
            let mut k = (from * parts).floor().max(1.0);
            while room && k < parts && k <= (to * parts).ceil() {
                let t = k / parts;
                room = add((a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1)), 0);
                k += 1.0;
            }
        }
        room = room && add(b, 1);
        if !room {
            return None;
        }
    }
    room.then_some(samples)
}

/// Matches patterns to one network. Making one indexes the network's streets, so make one and match every pattern with
/// it.
pub struct Matcher {
    frame: Frame,
    streets: Streets,
    left_hand: bool,
    /// The box outside which no point can be near a street.
    bounds: Bounds,
}

impl Matcher {
    /// A matcher for `network`, whose metres `frame` places on the earth.
    pub fn new(network: &Network, frame: Frame) -> Matcher {
        let streets = Streets::new(network);
        let margin = MATCH_THRESHOLD_M + SHAPE_HEADING_M;
        let bounds = streets.tracks.iter().flat_map(|t| &t.points).fold(
            Bounds { min: (f64::INFINITY, f64::INFINITY), max: (f64::NEG_INFINITY, f64::NEG_INFINITY) },
            |b, p| Bounds { min: (b.min.0.min(p.0 - margin), b.min.1.min(p.1 - margin)), max: (b.max.0.max(p.0 + margin), b.max.1.max(p.1 + margin)) },
        );
        Matcher { frame, streets, left_hand: network.left_hand, bounds }
    }

    /// Matches `pattern` to the network.
    ///
    /// `stops` is the feed's stops, sorted by id. `street_stops` is each road's CityLoom stops, with `from_mm` measured
    /// from the road's `edge.from` end and `side` facing from `edge.from` to `edge.to`: a caller whose `Street`
    /// measures from the other end converts them first.
    ///
    /// A stop is only matched to a street the pattern runs along. A pattern that is unmatched has no steps, but still
    /// gives the stops of the part of it that lies in the network.
    pub fn match_pattern(&self, pattern: &ServicePattern, stops: &[Stop], street_stops: &BTreeMap<RoadId, Vec<street::Stop>>) -> PatternMatch {
        debug_assert!(stops.is_sorted_by(|a, b| a.id < b.id), "the stops are not sorted by id");
        let local = |lat, lon| Xy::from(self.frame.local(lon, lat));
        let called: Vec<(&Arc<str>, Option<Xy>)> = pattern
            .stops
            .iter()
            .map(|id| {
                let stop = stops.binary_search_by(|s| s.id.as_str().cmp(id)).ok().map(|i| &stops[i]);
                (id, stop.map(|s| local(s.lat, s.lon)))
            })
            .collect();

        let from_stops_only = pattern.shape.is_empty();
        let (observations, points, outside) = if from_stops_only {
            let seen: Vec<Observation> = called
                .iter()
                .filter_map(|&(_, at)| at)
                .filter_map(|at| {
                    let states = self.streets.states(at, None);
                    (!states.is_empty()).then_some(Observation { at, states, after_gap: false })
                })
                .collect();
            let outside = called.len() - seen.len();
            (seen, called.len(), outside)
        } else {
            let shape: Vec<Xy> = pattern.shape.iter().map(|&(lat, lon)| local(lat, lon)).collect();
            let (seen, outside) = match samples(&shape, self.bounds) {
                Some(samples) => self.streets.observe(&samples),
                None => (Vec::new(), shape.len()),
            };
            (seen, shape.len(), outside)
        };

        let mut runs = self.streets.path(&observations, !from_stops_only);
        if runs.len() > MAX_RUNS {
            runs.clear();
        }
        let (matches, unmatched_stops) = self.streets.match_stops(&called, &runs, self.left_hand, street_stops);
        let matched = !runs.is_empty() && 2 * outside <= points;
        if !matched {
            runs.clear();
        }
        PatternMatch {
            pattern_id: pattern.id.clone(),
            matched,
            from_stops_only,
            steps: self.streets.steps(runs),
            stops: matches,
            unmatched_stops,
            shape_points: pattern.shape.len(),
            unmatched_shape_points: if from_stops_only { 0 } else { outside },
        }
    }
}

/// Matches `pattern` to `network`, as a `Matcher` made for this one pattern would.
pub fn match_pattern(
    pattern: &ServicePattern,
    stops: &[Stop],
    network: &Network,
    street_stops: &BTreeMap<RoadId, Vec<street::Stop>>,
    frame: Frame,
) -> PatternMatch {
    Matcher::new(network, frame).match_pattern(pattern, stops, street_stops)
}

/// A road that cars or buses run on.
struct Track {
    id: RoadId,
    from: NodeId,
    to: NodeId,
    /// The centre line, carried on to the junctions at its ends: an imported road stops short of them.
    points: Vec<Xy>,
    /// How far along the line each point is.
    along: Vec<f64>,
    /// How much of the line lies before the road's own start, and how much after its end.
    lead: f64,
    trail: f64,
    forward: bool,
    backward: bool,
}

impl Track {
    fn length(&self) -> f64 {
        self.along[self.along.len() - 1]
    }

    /// Where the road's own centre line starts and ends along the way, travelled that way.
    fn own(&self, forward: bool) -> (f64, f64) {
        let (before, after) = if forward { (self.lead, self.trail) } else { (self.trail, self.lead) };
        (before, self.length() - after)
    }

    /// The point `s` metres from the `from` end, and the direction of the road there, towards its `to` end.
    fn at(&self, s: f64) -> (Xy, Xy) {
        let i = self.along.partition_point(|&a| a < s).clamp(1, self.along.len() - 1);
        let (a, b) = (self.points[i - 1], self.points[i]);
        let span = self.along[i] - self.along[i - 1];
        let t = if span > 0.0 { ((s - self.along[i - 1]) / span).clamp(0.0, 1.0) } else { 0.0 };
        ((a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1)), (b.0 - a.0, b.1 - a.1))
    }
}

/// A road travelled one way: its position among the tracks, and whether from its `from` end.
type Way = (usize, bool);

/// Where a point lies on a track.
#[derive(Clone, Copy)]
struct Hit {
    track: usize,
    /// Along the track's line from its `from` end.
    s: f64,
    distance: f64,
}

/// A point of the pattern and the streets it may be on.
struct Observation {
    at: Xy,
    /// Where it may be, in track order.
    states: Vec<State>,
    /// Whether the shape was outside the network since the observation before.
    after_gap: bool,
}

/// An observation placed on a street travelled one way.
#[derive(Clone, Copy)]
struct State {
    way: Way,
    s: f64,
    distance: f64,
}

/// How the path gets from one observation's state to the next's.
#[derive(Clone, Copy, PartialEq)]
enum Link {
    /// Further along the same run of the same street.
    Stay,
    /// Through the node at the end of the street, and along what streets lie between.
    Route,
    /// Round, in the middle of the street.
    Turnaround,
    /// Not at all: the path starts again.
    Break,
}

/// A step of the path while it is put together.
struct Run {
    way: Way,
    distances: f64,
    count: u32,
    /// The least and the most progress along the way that an observation on the run had.
    least: f64,
    most: f64,
    /// The junction the run was come to through.
    entered: Option<NodeId>,
}

impl Run {
    /// The step the run makes; `goes_on` when the path goes on from it through a junction.
    fn step(self, streets: &Streets, turn: Option<Turn>, goes_on: bool) -> Step {
        let (track, forward) = self.way;
        let t = &streets.tracks[track];
        let from = if self.entered.is_some() { 0.0 } else { self.least };
        let to = if goes_on { t.length() } else { self.most };
        let (from, to) = if forward { (from, to) } else { (t.length() - to, t.length() - from) };
        let (start, end) = t.own(true);
        // not `clamp`: of a road with no line, the two ends may be a rounding error the wrong way round
        let on_road = |s: f64| (s.max(start).min(end) - start).max(0.0);
        Step {
            road: t.id,
            forward,
            mean_distance_m: (self.count > 0).then(|| self.distances / f64::from(self.count)),
            span_m: (on_road(from), on_road(to)),
            entered: self.entered.zip(turn),
        }
    }
}

/// The way the shape runs at sample `i`, from a little before it to a little after; none where it turns back on
/// itself there, or is a single point.
fn heading(samples: &[Sample], i: usize) -> Option<Xy> {
    let far = |mut others: Box<dyn Iterator<Item = &Sample> + '_>| {
        let (mut at, mut walked) = (samples[i].at, 0.0);
        while walked < SHAPE_HEADING_M
            && let Some(next) = others.next()
        {
            walked += distance(at, next.at);
            at = next.at;
        }
        at
    };
    let (from, to) = (far(Box::new(samples[..i].iter().rev())), far(Box::new(samples[i + 1..].iter())));
    (distance(from, to) >= 1.0).then(|| unit((to.0 - from.0, to.1 - from.1)))
}

/// How a path is searched.
#[derive(Clone, Copy)]
struct Search {
    /// What a gap costs.
    break_m: f64,
    has_shape: bool,
}

/// The shortest way from a node to each node it reaches: the length in millimetres, and the way it arrives by.
type Reach = BTreeMap<NodeId, (u64, Option<Way>)>;

/// What has been searched from each node, and how far.
type Reaches = BTreeMap<NodeId, (f64, Reach)>;

/// The network as it is searched.
struct Streets {
    /// Sorted by road id, so that what is equally good goes to the lowest id.
    tracks: Vec<Track>,
    /// The segments of the tracks that come into each square: the track, and the segment's first point.
    cells: BTreeMap<(i32, i32), Vec<(usize, usize)>>,
    /// The ways that leave each node.
    exits: BTreeMap<NodeId, Vec<Way>>,
}

fn cell(v: f64) -> i32 {
    (v / CELL_M).floor() as i32
}

impl Streets {
    fn new(network: &Network) -> Streets {
        let junctions: BTreeMap<NodeId, Xy> = network.junctions.iter().map(|j| (j.id, (j.position.x_m(), j.position.y_m()))).collect();
        let mut tracks: Vec<Track> = network
            .roads
            .iter()
            .filter_map(|road| {
                let mut points: Vec<Xy> = road.points.iter().map(|p| (p.x_m(), p.y_m())).collect();
                let (forward, backward) = (road.arrives_at(false), road.arrives_at(true));
                if points.len() < 2 || !(forward || backward) {
                    return None;
                }
                let (mut lead, mut trail) = (0.0, 0.0);
                if let Some(&node) = junctions.get(&road.edge.from) {
                    lead = distance(node, points[0]);
                    if lead > 0.0 {
                        points.insert(0, node);
                    }
                }
                if let Some(&node) = junctions.get(&road.edge.to) {
                    trail = distance(points[points.len() - 1], node);
                    if trail > 0.0 {
                        points.push(node);
                    }
                }
                let along = std::iter::once(0.0)
                    .chain(points.windows(2).scan(0.0, |sum, w| {
                        *sum += distance(w[0], w[1]);
                        Some(*sum)
                    }))
                    .collect();
                Some(Track { id: road.edge.id, from: road.edge.from, to: road.edge.to, points, along, lead, trail, forward, backward })
            })
            .collect();
        tracks.sort_by_key(|t| t.id);

        let mut cells: BTreeMap<(i32, i32), Vec<(usize, usize)>> = BTreeMap::new();
        let mut exits: BTreeMap<NodeId, Vec<Way>> = BTreeMap::new();
        for (i, track) in tracks.iter().enumerate() {
            for (segment, w) in track.points.windows(2).enumerate() {
                for x in cell(w[0].0.min(w[1].0))..=cell(w[0].0.max(w[1].0)) {
                    for y in cell(w[0].1.min(w[1].1))..=cell(w[0].1.max(w[1].1)) {
                        cells.entry((x, y)).or_default().push((i, segment));
                    }
                }
            }
            if track.forward {
                exits.entry(track.from).or_default().push((i, true));
            }
            if track.backward {
                exits.entry(track.to).or_default().push((i, false));
            }
        }
        Streets { tracks, cells, exits }
    }

    /// The nearest place to `p` on each track within the threshold, in track order.
    fn near(&self, p: Xy) -> Vec<Hit> {
        let reach = |v: f64| cell(v - MATCH_THRESHOLD_M)..=cell(v + MATCH_THRESHOLD_M);
        let mut hits: BTreeMap<usize, Hit> = BTreeMap::new();
        for x in reach(p.0) {
            for y in reach(p.1) {
                for &(track, segment) in self.cells.get(&(x, y)).into_iter().flatten() {
                    if let Some(hit) = self.hit(p, track, segment)
                        && hits.get(&track).is_none_or(|best| hit.distance < best.distance)
                    {
                        hits.insert(track, hit);
                    }
                }
            }
        }
        hits.into_values().collect()
    }

    /// Where `p` lies on one segment of a track, if within the threshold.
    fn hit(&self, p: Xy, track: usize, segment: usize) -> Option<Hit> {
        let t = &self.tracks[track];
        let (fraction, distance) = project(p, t.points[segment], t.points[segment + 1]);
        let s = t.along[segment] + fraction * (t.along[segment + 1] - t.along[segment]);
        // to the millimetre, so that streets equally near are equal and the lowest id wins
        let millimetres = |v: f64| (v * 1_000.0).round() / 1_000.0;
        (distance <= MATCH_THRESHOLD_M).then_some(Hit { track, s: millimetres(s), distance: millimetres(distance) })
    }

    /// Where `p` may be: each street near it, travelled each way its traffic runs, but not against `heading`.
    fn states(&self, p: Xy, heading: Option<Xy>) -> Vec<State> {
        let mut states = Vec::new();
        for hit in self.near(p) {
            let track = &self.tracks[hit.track];
            let along = unit(track.at(hit.s).1);
            for (forward, open) in [(true, track.forward), (false, track.backward)] {
                let sign = if forward { 1.0 } else { -1.0 };
                let against = heading.is_some_and(|h| sign * (along.0 * h.0 + along.1 * h.1) < AGAINST_COS);
                if open && !against {
                    states.push(State { way: (hit.track, forward), s: hit.s, distance: hit.distance });
                }
            }
        }
        states
    }

    /// The observations of a shape's samples, and how many of its points are on no street.
    fn observe(&self, samples: &[Sample]) -> (Vec<Observation>, usize) {
        let mut seen = Vec::new();
        let mut after_gap = false;
        let mut outside = 0;
        for (i, sample) in samples.iter().enumerate() {
            let states = self.states(sample.at, heading(samples, i));
            if states.is_empty() {
                after_gap = true;
                outside += sample.points;
            } else {
                seen.push(Observation { at: sample.at, states, after_gap });
                after_gap = false;
            }
        }
        (seen, outside)
    }

    fn start(&self, (track, forward): Way) -> NodeId {
        let t = &self.tracks[track];
        if forward { t.from } else { t.to }
    }

    fn end(&self, (track, forward): Way) -> NodeId {
        self.start((track, !forward))
    }

    fn progress(&self, state: &State) -> f64 {
        if state.way.1 { state.s } else { self.tracks[state.way.0].length() - state.s }
    }

    /// The shortest ways from `source`, out to `limit` metres.
    fn reach(&self, source: NodeId, limit: f64) -> Reach {
        let limit = (limit * 1_000.0) as u64;
        let mut reach: Reach = BTreeMap::from([(source, (0, None))]);
        let mut queue = BinaryHeap::from([Reverse((0, source))]);
        while let Some(Reverse((so_far, node))) = queue.pop() {
            if reach[&node].0 < so_far {
                continue;
            }
            for &way in self.exits.get(&node).into_iter().flatten() {
                let length = so_far + (self.tracks[way.0].length() * 1_000.0).round() as u64;
                let next = self.end(way);
                if length <= limit && reach.get(&next).is_none_or(|&(best, _)| length < best) {
                    reach.insert(next, (length, Some(way)));
                    queue.push(Reverse((length, next)));
                }
            }
        }
        reach
    }

    /// The path through the network that best follows the observations, as runs along its streets.
    fn path(&self, observations: &[Observation], has_shape: bool) -> Vec<Run> {
        let break_m = if has_shape { SHAPE_BREAK_M } else { STOPS_BREAK_M };
        let mut reaches = Reaches::new();
        // for each observation its states, each with the best state before it and the link from that one
        let mut rows: Vec<Vec<(State, usize, Link)>> = Vec::new();
        let mut costs: Vec<f64> = Vec::new();
        for (i, observation) in observations.iter().enumerate() {
            let mut row = Vec::new();
            let mut next_costs = Vec::new();
            for &state in &observation.states {
                let mut best = (0.0, 0, Link::Break);
                if let Some(previous) = rows.last() {
                    let chord = (observations[i - 1].at, observation.at);
                    best.0 = f64::INFINITY;
                    for (j, &(before, ..)) in previous.iter().enumerate() {
                        let (cost, link) = if observation.after_gap {
                            (break_m, Link::Break)
                        } else {
                            let reaches = &mut reaches;
                            self.link(&before, &state, chord, Search { break_m, has_shape }, reaches)
                        };
                        if costs[j] + cost < best.0 {
                            best = (costs[j] + cost, j, link);
                        }
                    }
                }
                next_costs.push(best.0 + state.distance);
                row.push((state, best.1, best.2));
            }
            rows.push(row);
            costs = next_costs;
        }

        let mut chosen = Vec::new();
        let mut at = (0..costs.len()).min_by(|&a, &b| costs[a].total_cmp(&costs[b])).unwrap_or(0);
        for row in rows.iter().rev() {
            let (state, before, link) = row[at];
            chosen.push((state, link));
            at = before;
        }
        chosen.reverse();
        self.runs(&chosen, &reaches)
    }

    /// What it costs to go from one state to the next, whose points `chord` joins, and how.
    fn link(&self, before: &State, after: &State, chord: (Xy, Xy), search: Search, reaches: &mut Reaches) -> (f64, Link) {
        let straight = distance(chord.0, chord.1);
        let mut best = (search.break_m, Link::Break);
        if before.way == after.way {
            let along = self.progress(after) - self.progress(before);
            if along >= -JITTER_M {
                return ((along - straight).abs(), Link::Stay);
            }
        } else if before.way.0 == after.way.0 {
            let cost = ((after.s - before.s).abs() - straight).abs() + TURNAROUND_M;
            if cost < best.0 {
                best = (cost, Link::Turnaround);
            }
        }
        let node = self.end(before.way);
        let limit = if search.has_shape { straight + search.break_m } else { search.break_m.min(STOPS_REACH.0 * straight + STOPS_REACH.1) };
        // a search that went far enough before is kept; a further one finds the same ways, and more
        let (searched, reach) = reaches.entry(node).or_insert_with(|| (limit, self.reach(node, limit)));
        if *searched < limit {
            (*searched, *reach) = (limit, self.reach(node, limit));
        }
        // a search kept from before may have gone further than this step may
        if let Some(&(between, _)) = reach.get(&self.start(after.way)).filter(|&&(between, _)| between as f64 <= limit * 1_000.0) {
            let length = self.tracks[before.way.0].length() - self.progress(before) + between as f64 / 1_000.0 + self.progress(after);
            let cost = (length - straight).abs() + SWITCH_M;
            // a shape says where the pattern runs: no street it does not pass by is taken to join two of its points
            let passed = || self.between(reach, node, after.way).iter().all(|&way| project(self.middle(way), chord.0, chord.1).1 <= MATCH_THRESHOLD_M);
            if cost < best.0 && (!search.has_shape || passed()) {
                best = (cost, Link::Route);
            }
        }
        best
    }

    /// The ways from `source` to the start of `to`, in order.
    fn between(&self, reach: &Reach, source: NodeId, to: Way) -> Vec<Way> {
        let mut between = Vec::new();
        let mut node = self.start(to);
        while node != source
            && let Some(&(_, Some(way))) = reach.get(&node)
        {
            between.push(way);
            node = self.start(way);
        }
        between.reverse();
        between
    }

    fn middle(&self, (track, _): Way) -> Xy {
        let t = &self.tracks[track];
        t.at(t.length() / 2.0).0
    }

    /// The runs the chosen states make, with the streets between them that no observation fell on.
    fn runs(&self, chosen: &[(State, Link)], reaches: &Reaches) -> Vec<Run> {
        let mut runs: Vec<Run> = Vec::new();
        for (i, &(state, link)) in chosen.iter().enumerate() {
            let progress = self.progress(&state);
            // a short way out of the network and back onto the same place of a street is still the same run of it
            let near = |run: &Run| (-JITTER_M..=2.0 * MATCH_THRESHOLD_M).contains(&(progress - run.most));
            let same_run = runs.last().is_some_and(|run| run.way == state.way && (link == Link::Stay || (link == Link::Break && near(run))));
            if same_run && let Some(run) = runs.last_mut() {
                run.least = run.least.min(progress);
                run.most = run.most.max(progress);
                run.distances += state.distance;
                run.count += 1;
                continue;
            }
            if link == Link::Route {
                let source = self.end(chosen[i - 1].0.way);
                for way in self.between(&reaches[&source].1, source, state.way) {
                    self.push(&mut runs, way, None, (0.0, self.tracks[way.0].length()), true);
                }
            }
            self.push(&mut runs, state.way, Some(state.distance), (progress, progress), link == Link::Route);
        }
        self.travelled(runs)
    }

    /// The runs but those at either end of an unbroken stretch that only touch it at a node.
    fn travelled(&self, runs: Vec<Run>) -> Vec<Run> {
        let joined: Vec<bool> = runs.iter().map(|run| run.entered.is_some()).chain([false]).collect();
        let mut kept: Vec<Run> = Vec::new();
        let mut start_dropped = false;
        for (i, mut run) in runs.into_iter().enumerate() {
            let (first, last) = (!joined[i], !joined[i + 1]);
            let (own_start, own_end) = self.tracks[run.way.0].own(run.way.1);
            if first && !last && run.least > own_end - TRAVELLED_M {
                start_dropped = true;
                continue;
            }
            if last && !first && run.most < own_start + TRAVELLED_M {
                continue;
            }
            if std::mem::take(&mut start_dropped) {
                run.entered = None;
            }
            kept.push(run);
        }
        kept
    }

    /// Adds a run; `joined` when it carries on from the last one through a junction.
    fn push(&self, runs: &mut Vec<Run>, way: Way, distance: Option<f64>, (least, most): (f64, f64), joined: bool) {
        let entered = runs.last().filter(|_| joined).map(|_| self.start(way));
        runs.push(Run { way, distances: distance.unwrap_or(0.0), count: u32::from(distance.is_some()), least, most, entered });
    }

    /// The steps the runs make, each with the turn taken onto it.
    fn steps(&self, runs: Vec<Run>) -> Vec<Step> {
        let ways: Vec<(Way, bool)> = runs.iter().map(|run| (run.way, run.entered.is_some())).collect();
        let turns: Vec<Option<Turn>> =
            (0..ways.len()).map(|i| ways[i].1.then(|| turn(self.direction(&ways, i - 1, false), self.direction(&ways, i, true)))).collect();
        let goes_on = (0..ways.len()).map(|i| ways.get(i + 1).is_some_and(|next| next.1));
        runs.into_iter().zip(turns).zip(goes_on).map(|((run, turn), goes_on)| run.step(self, turn, goes_on)).collect()
    }

    /// The direction the path travels run `i` at the junction it leaves it by, or, `leaving`, at the one it came to it
    /// through. A run whose road is too short to say, between two junctions of one crossing, takes that of the next run
    /// that does, so a turn across it is told where the path comes onto it, or failing that of the one before: a turn
    /// onto such a road that ends the path reads as going straight. `ways` is each run's way, and whether it is joined
    /// to the one before.
    fn direction(&self, ways: &[(Way, bool)], i: usize, leaving: bool) -> Xy {
        let after = || (i + 1..ways.len()).take_while(|&j| ways[j].1).find_map(|j| self.shown(ways, j, true));
        let before = || (0..i).rev().take_while(|&j| ways[j + 1].1).find_map(|j| self.shown(ways, j, false));
        self.shown(ways, i, leaving).or_else(after).or_else(before).unwrap_or_else(|| self.heading(ways[i].0, leaving))
    }

    /// The direction run `i` shows by itself: that of its road's own line; where that is too short and its junctions
    /// are far apart, from where the last road before it with a line ends to where the next one starts, or its own
    /// junction where the path has none. None for a short road within one crossing.
    fn shown(&self, ways: &[(Way, bool)], i: usize, leaving: bool) -> Option<Xy> {
        let way = ways[i].0;
        if self.has_line(way) {
            return Some(self.heading(way, leaving));
        }
        let t = &self.tracks[way.0];
        if distance(t.points[0], t.points[t.points.len() - 1]) <= SAME_CROSSING_M {
            return None;
        }
        // where a way's own line starts and ends, travelled that way
        let own = |(track, forward): Way| {
            let t = &self.tracks[track];
            let (start, end) = t.own(true);
            let (first, last) = (t.at(start).0, t.at(end).0);
            if forward { (first, last) } else { (last, first) }
        };
        let before = (0..i).rev().take_while(|&j| ways[j + 1].1).find(|&j| self.has_line(ways[j].0));
        let after = (i + 1..ways.len()).take_while(|&j| ways[j].1).find(|&j| self.has_line(ways[j].0));
        let (first, last) = if way.1 { (t.at(0.0).0, t.at(t.length()).0) } else { (t.at(t.length()).0, t.at(0.0).0) };
        let from = before.map_or(first, |j| own(ways[j].0).1);
        let to = after.map_or(last, |j| own(ways[j].0).0);
        (distance(from, to) > 0.0).then_some((to.0 - from.0, to.1 - from.1))
    }

    /// Whether the road's own line is long enough to say which way it runs.
    fn has_line(&self, (track, _): Way) -> bool {
        let (start, end) = self.tracks[track].own(true);
        end - start >= MIN_HEADING_M
    }

    /// The direction travelled over the `HEADING_M` of the road's own line at its start, `leaving` the junction there,
    /// or at its end. The piece carried on to the junction is left out: a junction that stands for several nodes may be
    /// well to one side of the roads' ends, and that piece then points nowhere near the way the road runs.
    fn heading(&self, (track, forward): Way, leaving: bool) -> Xy {
        let t = &self.tracks[track];
        let (start, end) = t.own(true);
        let step = HEADING_M.min(end - start);
        let (a, b) = if forward == leaving { (start, start + step) } else { (end, end - step) };
        let (near, far) = (t.at(a).0, t.at(b).0);
        if leaving { (far.0 - near.0, far.1 - near.1) } else { (near.0 - far.0, near.1 - far.1) }
    }

    /// Each stop on a run of the path, the runs taken in the order the stops are called at; and the stops left over.
    fn match_stops(
        &self,
        called: &[(&Arc<str>, Option<Xy>)],
        runs: &[Run],
        left_hand: bool,
        street_stops: &BTreeMap<RoadId, Vec<street::Stop>>,
    ) -> (Vec<StopMatch>, Vec<UnmatchedStop>) {
        let curb = if left_hand { Side::Left } else { Side::Right };
        // for each stop, the runs it may be on: the run, the place and the side
        let places: Vec<Vec<(usize, Hit, Side)>> = called
            .iter()
            .map(|&(_, at)| {
                let Some(at) = at else { return Vec::new() };
                let near = self.near(at);
                runs.iter()
                    .enumerate()
                    .filter_map(|(k, run)| {
                        let (track, forward) = run.way;
                        let hit = *near.iter().find(|hit| hit.track == track)?;
                        // at a bend, both of its arms say which side the stop is on
                        let (t, on) = (&self.tracks[track], self.tracks[track].at(hit.s).0);
                        let (before, after) = (unit(t.at(hit.s - 0.01).1), unit(t.at(hit.s + 0.01).1));
                        let (dx, dy) = (before.0 + after.0, before.1 + after.1);
                        let left = dx * (at.1 - on.1) - dy * (at.0 - on.0) > 0.0;
                        Some((k, hit, if left == forward { Side::Left } else { Side::Right }))
                    })
                    .collect()
            })
            .collect();

        let chosen = in_order(&places, curb);
        let mut matches = Vec::new();
        let mut unmatched = Vec::new();
        for ((&(id, at), places), chosen) in called.iter().zip(&places).zip(chosen) {
            let Some(choice) = chosen else {
                let reason = match at {
                    None => Unmatched::NotInFeed,
                    Some(at) if self.near(at).is_empty() => Unmatched::NoStreetNear,
                    Some(_) => Unmatched::OffRoute,
                };
                unmatched.push(UnmatchedStop { stop_id: id.clone(), reason });
                continue;
            };
            let (k, hit, side) = places[choice];
            let (track, forward) = runs[k].way;
            let road = self.tracks[track].id;
            let of_road = if forward { side } else { opposite(side) };
            let street_stop = street_stops.get(&road).and_then(|theirs| stop_at(theirs, of_road, hit.s - self.tracks[track].lead));
            matches.push(StopMatch { stop_id: id.clone(), road, side, street_stop, distance_m: hit.distance });
        }
        (matches, unmatched)
    }
}

fn opposite(side: Side) -> Side {
    match side {
        Side::Left => Side::Right,
        Side::Right => Side::Left,
    }
}

/// The turn from travelling in the direction `a` to travelling in `b`.
fn turn(a: Xy, b: Xy) -> Turn {
    let degrees = (a.0 * b.1 - a.1 * b.0).atan2(a.0 * b.0 + a.1 * b.1).to_degrees();
    match degrees {
        d if d.abs() < 30.0 => Turn::Straight,
        d if d.abs() > 150.0 => Turn::UTurn,
        d if d > 0.0 => Turn::Left,
        _ => Turn::Right,
    }
}

/// For each stop, which of its places it takes: those that are nearest in all, while the runs they are on only move
/// forward from one stop to the next. `None` for a stop with no place.
fn in_order(places: &[Vec<(usize, Hit, Side)>], curb: Side) -> Vec<Option<usize>> {
    let cost = |&(_, hit, side): &(usize, Hit, Side)| hit.distance + if side == curb { 0.0 } else { FAR_CURB_M };
    // for each stop with places: its position, and for each place the least cost to it and the place before
    let mut rows: Vec<(usize, Vec<(f64, usize)>)> = Vec::new();
    for (i, here) in places.iter().enumerate().filter(|(_, p)| !p.is_empty()) {
        let row = here
            .iter()
            .map(|place| {
                let before = rows.last().and_then(|(previous, row)| {
                    row.iter()
                        .enumerate()
                        .map(|(j, &(so_far, _))| (so_far + if places[*previous][j].0 > place.0 { BACKWARDS_M } else { 0.0 }, j))
                        .min_by(|a, b| a.0.total_cmp(&b.0))
                });
                let (so_far, j) = before.unwrap_or((0.0, 0));
                (so_far + cost(place), j)
            })
            .collect();
        rows.push((i, row));
    }

    let mut chosen = vec![None; places.len()];
    let mut at = rows.last().and_then(|(_, row)| (0..row.len()).min_by(|&a, &b| row[a].0.total_cmp(&row[b].0))).unwrap_or(0);
    for (i, row) in rows.iter().rev() {
        chosen[*i] = Some(at);
        at = row[at].1;
    }
    chosen
}

/// The position in `theirs` of the stop on `side` whose span is nearest to `s` metres along the road, if one is near.
fn stop_at(theirs: &[street::Stop], side: Side, s: f64) -> Option<usize> {
    let gap = |stop: &street::Stop| {
        let (from, to) = (f64::from(stop.from_mm) / 1_000.0, f64::from(stop.to_mm()) / 1_000.0);
        (from - s).max(s - to).max(0.0)
    };
    theirs.iter().enumerate().filter(|(_, stop)| stop.side == side && gap(stop) <= STREET_STOP_M).min_by(|a, b| gap(a.1).total_cmp(&gap(b.1))).map(|(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cityloom_streetsmodel::street::{Stop as StreetStop, StopKind};
    use cityloom_streetsmodel::{Control, Direction, Edge, Junction, Lane, LaneKind, Point, Provenance, Road, RoadType, Zone};

    const FRAME: Frame = Frame { south: 45.5, west: -73.6, north: 45.52, east: -73.57 };

    fn lat_lon((x, y): (f64, f64)) -> (f64, f64) {
        let [lon, lat] = FRAME.lon_lat(x, y);
        (lat, lon)
    }

    /// Each road is its id, its end nodes, its points and the direction of its one driving lane.
    type RoadSpec<'a> = (u32, u32, u32, &'a [(f64, f64)], Direction);

    fn network(specs: &[RoadSpec]) -> Network {
        let mut nodes = BTreeMap::new();
        let roads = specs
            .iter()
            .map(|&(id, from, to, points, direction)| {
                nodes.insert(from, points[0]);
                nodes.insert(to, points[points.len() - 1]);
                let lane =
                    Lane { kind: LaneKind::Driving, direction, width_m: 3.0, buffer_type: None, windows: vec![], ways: vec![], tracks: vec![], shape: vec![] };
                Road {
                    edge: Edge { id: RoadId(id), from: NodeId(from), to: NodeId(to) },
                    provenance: Provenance::default(),
                    against: Vec::new(),
                    name: format!("Rue {id}"),
                    road_type: RoadType::Local,
                    zones: vec![Zone::whole(vec![lane])],
                    points: points.iter().map(|&(x, y)| Point::new(x, y)).collect(),
                }
            })
            .collect();
        let junctions = nodes
            .into_iter()
            .map(|(id, (x, y))| Junction {
                id: NodeId(id),
                provenance: Provenance::default(),
                position: Point::new(x, y),
                junction: false,
                control: Control::None,
            })
            .collect();
        Network { junctions, roads, ..Network::default() }
    }

    fn two_way(id: u32, from: u32, to: u32, points: &[(f64, f64)]) -> RoadSpec<'_> {
        (id, from, to, points, Direction::Both)
    }

    fn stop(id: &str, at: (f64, f64)) -> Stop {
        let (lat, lon) = lat_lon(at);
        Stop { id: id.into(), name: id.to_string(), lat, lon }
    }

    fn pattern(shape: &[(f64, f64)], stop_ids: &[&str]) -> ServicePattern {
        ServicePattern {
            id: "r:0:0".into(),
            direction: 0,
            stops: stop_ids.iter().map(|&id| id.into()).collect(),
            shape: shape.iter().map(|&p| lat_lon(p)).collect(),
            departures: Vec::new(),
            timings: Vec::new(),
            service_days: Vec::new(),
        }
    }

    /// Matches a pattern along `shape` calling at `stops`, each an id and a place.
    fn matched(net: &Network, shape: &[(f64, f64)], stops: &[(&str, (f64, f64))]) -> PatternMatch {
        let mut feed: Vec<Stop> = stops.iter().map(|&(id, at)| stop(id, at)).collect();
        feed.sort_by(|a, b| a.id.cmp(&b.id));
        let ids: Vec<&str> = stops.iter().map(|&(id, _)| id).collect();
        match_pattern(&pattern(shape, &ids), &feed, net, &BTreeMap::new(), FRAME)
    }

    fn path(m: &PatternMatch) -> Vec<(u32, bool)> {
        m.steps.iter().map(|s| (s.road.0, s.forward)).collect()
    }

    fn turns(m: &PatternMatch) -> Vec<Option<(u32, Turn)>> {
        m.steps.iter().map(|s| s.entered.map(|(node, turn)| (node.0, turn))).collect()
    }

    fn sides(m: &PatternMatch) -> Vec<(&str, u32, Side)> {
        m.stops.iter().map(|s| (&*s.stop_id, s.road.0, s.side)).collect()
    }

    fn left_out(m: &PatternMatch) -> Vec<(&str, Unmatched)> {
        m.unmatched_stops.iter().map(|s| (&*s.stop_id, s.reason)).collect()
    }

    fn straight() -> Network {
        network(&[two_way(1, 1, 2, &[(0.0, 100.0), (300.0, 100.0)])])
    }

    #[test]
    fn a_straight_street_is_one_step_with_a_small_distance() {
        let m = matched(&straight(), &[(10.0, 101.0), (290.0, 101.0)], &[]);
        assert!(m.matched);
        assert!(!m.from_stops_only);
        assert_eq!(path(&m), [(1, true)]);
        assert!((m.steps[0].mean_distance_m.unwrap() - 1.0).abs() < 0.1, "{:?}", m.steps[0].mean_distance_m);
        assert_eq!(m.steps[0].entered, None);
        assert_eq!(m.unmatched_shape_points, 0);
    }

    #[test]
    fn stops_on_a_straight_street_get_the_side_of_travel() {
        let stops = [("a", (50.0, 108.0)), ("b", (200.0, 92.0))];
        let east = matched(&straight(), &[(0.0, 100.0), (300.0, 100.0)], &stops);
        assert_eq!(sides(&east), [("a", 1, Side::Left), ("b", 1, Side::Right)]);
        for s in &east.stops {
            assert!((s.distance_m - 8.0).abs() < 0.1, "{}", s.distance_m);
        }
        let west = matched(&straight(), &[(300.0, 100.0), (0.0, 100.0)], &[("b", (200.0, 92.0)), ("a", (50.0, 108.0))]);
        assert_eq!(sides(&west), [("b", 1, Side::Left), ("a", 1, Side::Right)]);
    }

    #[test]
    fn a_stop_is_matched_to_the_street_stop_there_when_there_is_one() {
        let street_stop = |side, from_mm| StreetStop { side, from_mm, length_mm: 12_000, kind: StopKind::Curb, shelter: false, name: None };
        let theirs = BTreeMap::from([(RoadId(1), vec![street_stop(Side::Left, 46_000), street_stop(Side::Right, 46_000), street_stop(Side::Right, 190_000)])]);
        let places = [("near", (55.0, 92.0)), ("none", (130.0, 92.0)), ("opposite", (195.0, 108.0))];
        let feed: Vec<Stop> = places.iter().map(|&(id, at)| stop(id, at)).collect();
        let found = |shape: &[(f64, f64)], ids: &[&str]| {
            let m = match_pattern(&pattern(shape, ids), &feed, &straight(), &theirs, FRAME);
            m.stops.iter().map(|s| s.street_stop).collect::<Vec<_>>()
        };
        assert_eq!(found(&[(0.0, 100.0), (300.0, 100.0)], &["near", "none", "opposite"]), [Some(1), None, None]);
        // travelling the other way, the same curbs are on the other hand but are still the same stops
        assert_eq!(found(&[(300.0, 100.0), (0.0, 100.0)], &["opposite", "none", "near"]), [None, None, Some(1)]);
    }

    /// Road 1 runs east to node 2, where 2 runs north, 3 south, 4 on east.
    fn crossroads() -> Network {
        network(&[
            two_way(1, 1, 2, &[(0.0, 200.0), (200.0, 200.0)]),
            two_way(2, 2, 3, &[(200.0, 200.0), (200.0, 400.0)]),
            two_way(3, 2, 4, &[(200.0, 200.0), (200.0, 0.0)]),
            two_way(4, 2, 5, &[(200.0, 200.0), (400.0, 200.0)]),
        ])
    }

    #[test]
    fn a_turn_at_a_junction_is_recorded() {
        let turned = |end: (f64, f64)| {
            let m = matched(&crossroads(), &[(20.0, 200.0), (200.0, 200.0), end], &[]);
            (path(&m), turns(&m))
        };
        assert_eq!(turned((200.0, 380.0)), (vec![(1, true), (2, true)], vec![None, Some((2, Turn::Left))]));
        assert_eq!(turned((200.0, 20.0)), (vec![(1, true), (3, true)], vec![None, Some((2, Turn::Right))]));
        assert_eq!(turned((380.0, 200.0)), (vec![(1, true), (4, true)], vec![None, Some((2, Turn::Straight))]));
    }

    #[test]
    fn a_shape_that_doubles_back_is_a_u_turn() {
        let m = matched(&straight(), &[(20.0, 100.0), (300.0, 100.0), (20.0, 100.0)], &[]);
        assert_eq!(path(&m), [(1, true), (1, false)]);
        assert_eq!(turns(&m), [None, Some((2, Turn::UTurn))]);
    }

    #[test]
    fn a_street_shorter_than_the_sampling_is_still_a_step() {
        let net = network(&[
            two_way(1, 1, 2, &[(0.0, 100.0), (100.0, 100.0)]),
            two_way(2, 2, 3, &[(100.0, 100.0), (104.0, 100.0)]),
            two_way(3, 3, 4, &[(104.0, 100.0), (200.0, 100.0)]),
        ]);
        let m = matched(&net, &[(3.0, 100.0), (197.0, 100.0)], &[]);
        assert_eq!(path(&m), [(1, true), (2, true), (3, true)]);
    }

    /// Two parallel two-way streets 12 m apart, joined at both ends.
    fn parallels() -> Network {
        network(&[
            two_way(1, 1, 2, &[(0.0, 100.0), (400.0, 100.0)]),
            two_way(2, 3, 4, &[(0.0, 112.0), (400.0, 112.0)]),
            two_way(3, 1, 3, &[(0.0, 100.0), (0.0, 112.0)]),
            two_way(4, 2, 4, &[(400.0, 100.0), (400.0, 112.0)]),
        ])
    }

    #[test]
    fn of_two_close_parallel_streets_the_shape_picks_the_one_it_follows() {
        let m = matched(&parallels(), &[(50.0, 101.0), (190.0, 101.0), (200.0, 109.0), (210.0, 101.0), (350.0, 101.0)], &[]);
        assert_eq!(path(&m), [(1, true)]);
    }

    #[test]
    fn a_stop_between_parallel_streets_picks_the_nearer_one() {
        let net = network(&[
            two_way(1, 1, 2, &[(0.0, 100.0), (200.0, 100.0)]),
            two_way(2, 2, 3, &[(200.0, 100.0), (200.0, 112.0)]),
            two_way(3, 3, 4, &[(200.0, 112.0), (0.0, 112.0)]),
        ]);
        let m = matched(&net, &[(20.0, 100.0), (200.0, 100.0), (200.0, 112.0), (20.0, 112.0)], &[("a", (60.0, 104.0)), ("b", (60.0, 109.0))]);
        assert_eq!(sides(&m).iter().map(|&(id, road, _)| (id, road)).collect::<Vec<_>>(), [("a", 1), ("b", 3)]);
    }

    #[test]
    fn a_stop_by_a_corner_stays_on_the_street_the_route_runs_on() {
        // 4 m from the cross street, which the route does not take, and 8 m from its own
        let m = matched(&crossroads(), &[(20.0, 200.0), (380.0, 200.0)], &[("a", (196.0, 192.0))]);
        assert_eq!(sides(&m), [("a", 1, Side::Right)]);
    }

    #[test]
    fn a_route_out_and_back_gives_each_stop_the_side_it_stands_on() {
        let stops = [("out", (150.0, 92.0)), ("back", (150.0, 108.0))];
        let m = matched(&straight(), &[(20.0, 100.0), (300.0, 100.0), (20.0, 100.0)], &stops);
        assert_eq!(sides(&m), [("out", 1, Side::Right), ("back", 1, Side::Right)]);
    }

    /// A one-way pair 20 m apart: road 1 runs east, road 2 (drawn eastward) runs west.
    fn pair() -> Network {
        network(&[(1, 1, 2, &[(0.0, 100.0), (300.0, 100.0)], Direction::Forward), (2, 3, 4, &[(0.0, 120.0), (300.0, 120.0)], Direction::Backward)])
    }

    #[test]
    fn a_one_way_pair_is_matched_by_direction() {
        // the shape runs midway, nearer neither
        let east = matched(&pair(), &[(20.0, 110.0), (280.0, 110.0)], &[]);
        assert_eq!(path(&east), [(1, true)]);
        let west = matched(&pair(), &[(280.0, 110.0), (20.0, 110.0)], &[]);
        assert_eq!(path(&west), [(2, false)]);
        // nearer the street that runs the wrong way, it is still not taken
        let against = matched(&pair(), &[(280.0, 108.0), (20.0, 108.0)], &[]);
        assert_eq!(path(&against), [(2, false)]);
    }

    #[test]
    fn a_shape_that_leaves_the_area_leaves_its_outside_points_out_and_counts_them() {
        let m = matched(&straight(), &[(20.0, 100.0), (150.0, 100.0), (280.0, 100.0), (280.0, 300.0)], &[("out", (280.0, 300.0))]);
        assert!(m.matched);
        assert_eq!(path(&m), [(1, true)]);
        assert_eq!(m.unmatched_shape_points, 1);
        assert_eq!(left_out(&m), [("out", Unmatched::NoStreetNear)]);
    }

    #[test]
    fn a_shape_that_comes_back_is_not_joined_through_streets_it_did_not_take() {
        // out past the end of road 1 and back in on road 3, which road 2 would join
        let net = network(&[
            two_way(1, 1, 2, &[(0.0, 100.0), (100.0, 100.0)]),
            two_way(2, 2, 3, &[(100.0, 100.0), (200.0, 100.0)]),
            two_way(3, 3, 4, &[(200.0, 100.0), (300.0, 100.0)]),
        ]);
        let shape = [(10.0, 100.0), (90.0, 100.0), (90.0, 200.0), (210.0, 200.0), (210.0, 100.0), (290.0, 100.0)];
        let m = matched(&net, &shape, &[]);
        assert_eq!(path(&m), [(1, true), (3, true)]);
        assert_eq!(turns(&m), [None, None]);
    }

    #[test]
    fn a_shape_wholly_outside_leaves_the_pattern_unmatched() {
        let m = matched(&straight(), &[(20.0, 500.0), (280.0, 500.0)], &[]);
        assert!(!m.matched);
        assert!(m.steps.is_empty());
        assert_eq!(m.unmatched_shape_points, 2);
        assert_eq!(match_counts(&[m]).unmatched_patterns, 1);
    }

    #[test]
    fn a_shape_mostly_outside_is_unmatched_but_keeps_the_stops_it_passes() {
        let m = matched(&straight(), &[(200.0, 100.0), (290.0, 100.0), (290.0, 400.0), (290.0, 500.0), (290.0, 600.0)], &[("in", (250.0, 92.0))]);
        assert!(!m.matched);
        assert!(m.steps.is_empty());
        assert_eq!(sides(&m), [("in", 1, Side::Right)]);
    }

    #[test]
    fn a_stop_beyond_the_threshold_is_left_unmatched_and_counted() {
        let stops = [("near", (50.0, 90.0)), ("far", (150.0, 100.0 - MATCH_THRESHOLD_M - 10.0))];
        let m = matched(&straight(), &[(20.0, 100.0), (280.0, 100.0)], &stops);
        assert_eq!(sides(&m), [("near", 1, Side::Right)]);
        assert_eq!(left_out(&m), [("far", Unmatched::NoStreetNear)]);
        assert_eq!(match_counts(&[m]), MatchCounts { patterns: 1, unmatched_patterns: 0, stops: 2, unmatched_stops: 1 });
    }

    #[test]
    fn a_pattern_without_a_shape_is_matched_from_its_stops_alone() {
        let m = matched(&crossroads(), &[], &[("a", (50.0, 192.0)), ("b", (208.0, 350.0))]);
        assert!(m.matched);
        assert!(m.from_stops_only);
        assert_eq!(path(&m), [(1, true), (2, true)]);
        assert_eq!(turns(&m), [None, Some((2, Turn::Left))]);
        assert_eq!(sides(&m), [("a", 1, Side::Right), ("b", 2, Side::Right)]);
        assert!((m.steps[0].mean_distance_m.unwrap() - 8.0).abs() < 0.1, "{:?}", m.steps[0].mean_distance_m);
    }

    #[test]
    fn from_stops_alone_the_way_goes_past_a_stop_that_is_left_out() {
        let m = matched(&crossroads(), &[], &[("a", (50.0, 192.0)), ("far", (100.0, 300.0)), ("b", (350.0, 192.0))]);
        assert_eq!(path(&m), [(1, true), (4, true)]);
        assert_eq!(left_out(&m), [("far", Unmatched::NoStreetNear)]);
    }

    #[test]
    fn from_stops_alone_the_way_between_stops_respects_one_way_roads() {
        // two ways from road 1 to road 4: road 2 is shorter but runs the wrong way, road 3 goes round
        let net = network(&[
            two_way(1, 1, 2, &[(0.0, 100.0), (100.0, 100.0)]),
            (2, 3, 2, &[(300.0, 100.0), (100.0, 100.0)], Direction::Forward),
            (3, 2, 3, &[(100.0, 100.0), (100.0, 250.0), (300.0, 250.0), (300.0, 100.0)], Direction::Forward),
            two_way(4, 3, 4, &[(300.0, 100.0), (400.0, 100.0)]),
        ]);
        let m = matched(&net, &[], &[("a", (50.0, 92.0)), ("b", (350.0, 92.0))]);
        assert_eq!(path(&m), [(1, true), (3, true), (4, true)]);
    }

    #[test]
    fn a_pattern_with_no_shape_and_no_stop_in_the_area_is_unmatched() {
        let m = matched(&straight(), &[], &[("a", (50.0, 500.0)), ("b", (250.0, 500.0))]);
        assert!(!m.matched);
        assert!(m.from_stops_only);
        assert!(m.steps.is_empty() && m.stops.is_empty());
        assert_eq!(m.unmatched_stops.len(), 2);
    }

    #[test]
    fn the_same_input_gives_the_same_match() {
        let net = network(&[two_way(9, 3, 4, &[(0.0, 110.0), (300.0, 110.0)]), two_way(2, 1, 2, &[(0.0, 90.0), (300.0, 90.0)])]);
        let run = || matched(&net, &[(20.0, 100.0), (280.0, 100.0)], &[("a", (100.0, 100.0))]);
        let first = run();
        assert_eq!(first, run());
        assert_eq!(path(&first), [(2, true)], "equally near: the lower road id");
        assert_eq!(first.stops[0].road, RoadId(2));
    }

    #[test]
    fn a_stop_id_the_feed_does_not_hold_is_unmatched() {
        let m = match_pattern(&pattern(&[(20.0, 100.0), (280.0, 100.0)], &["ghost"]), &[], &straight(), &BTreeMap::new(), FRAME);
        assert!(m.stops.is_empty());
        assert_eq!(left_out(&m), [("ghost", Unmatched::NotInFeed)]);
    }

    #[test]
    fn where_traffic_keeps_left_a_route_out_and_back_has_its_stops_on_the_left() {
        let mut net = straight();
        net.left_hand = true;
        let stops = [("out", (150.0, 108.0)), ("back", (150.0, 92.0))];
        let m = matched(&net, &[(20.0, 100.0), (300.0, 100.0), (20.0, 100.0)], &stops);
        assert_eq!(sides(&m), [("out", 1, Side::Left), ("back", 1, Side::Left)]);
    }

    #[test]
    fn a_street_no_car_or_bus_runs_on_is_passed_over() {
        let mut net = network(&[two_way(1, 1, 2, &[(0.0, 100.0), (300.0, 100.0)]), two_way(2, 3, 4, &[(0.0, 110.0), (300.0, 110.0)])]);
        net.roads[1].zones[0].lanes[0].kind = LaneKind::Bike;
        let m = matched(&net, &[(20.0, 109.0), (280.0, 109.0)], &[]);
        assert_eq!(path(&m), [(1, true)]);
        net.roads[1].zones[0].lanes[0].kind = LaneKind::Bus;
        assert_eq!(path(&matched(&net, &[(20.0, 109.0), (280.0, 109.0)], &[])), [(2, true)]);
    }

    #[test]
    fn a_street_only_touched_at_its_node_is_no_step_at_either_end() {
        let shape = [(20.0, 200.0), (200.0, 200.0), (200.0, 380.0)];
        // the shape ends on the corner, and starts on it
        assert_eq!(path(&matched(&crossroads(), &shape[..2], &[])), [(1, true)]);
        let after = matched(&crossroads(), &shape[1..], &[]);
        assert_eq!((path(&after), turns(&after)), (vec![(2, true)], vec![None]));
    }

    #[test]
    fn a_pattern_with_half_its_points_outside_is_still_matched() {
        let m = matched(&straight(), &[(20.0, 100.0), (280.0, 100.0), (280.0, 400.0), (280.0, 500.0)], &[]);
        assert!(m.matched);
        assert_eq!(m.unmatched_shape_points, 2);
    }

    #[test]
    fn streets_with_no_way_between_them_are_steps_with_no_junction() {
        let net = network(&[two_way(1, 1, 2, &[(0.0, 100.0), (100.0, 100.0)]), two_way(2, 3, 4, &[(101.0, 100.0), (200.0, 100.0)])]);
        let m = matched(&net, &[(10.0, 100.0), (190.0, 100.0)], &[]);
        assert_eq!(path(&m), [(1, true), (2, true)]);
        assert_eq!(turns(&m), [None, None]);
    }

    #[test]
    fn a_network_with_no_streets_or_a_shape_of_one_point_does_not_panic() {
        let empty = matched(&Network::default(), &[(20.0, 100.0)], &[("a", (20.0, 100.0))]);
        assert!(!empty.matched && empty.stops.is_empty());
        let one = matched(&straight(), &[(20.0, 100.0)], &[("a", (20.0, 92.0))]);
        assert!(one.matched);
        assert_eq!(one.steps.len(), 1);
    }

    /// Moves the ends of a straight road back from its junctions, as the importer does.
    fn cut_back(net: &mut Network, id: u32, at_from: f64, at_to: f64) {
        let road = net.roads.iter_mut().find(|r| r.edge.id == RoadId(id)).unwrap();
        let (a, b) = (road.points[0], road.points[1]);
        let (length, dx, dy) = (a.distance(b), b.x_m() - a.x_m(), b.y_m() - a.y_m());
        let along = |s: f64| Point::new(a.x_m() + dx * s / length, a.y_m() + dy * s / length);
        road.points = vec![along(at_from), along(length - at_to)];
    }

    /// Road 1 east to node 9, road 2 on from it, road 3 up to it from the south.
    fn t_junction(cut: f64) -> Network {
        let mut net = network(&[
            two_way(1, 1, 9, &[(0.0, 100.0), (200.0, 100.0)]),
            two_way(2, 9, 2, &[(200.0, 100.0), (400.0, 100.0)]),
            two_way(3, 3, 9, &[(200.0, 0.0), (200.0, 100.0)]),
        ]);
        cut_back(&mut net, 1, 0.0, cut);
        cut_back(&mut net, 2, cut, 0.0);
        cut_back(&mut net, 3, 0.0, 5.0);
        net
    }

    #[test]
    fn roads_cut_back_from_their_junction_still_meet_there() {
        for cut in [12.0, 35.0] {
            let m = matched(&t_junction(cut), &[(20.0, 100.0), (380.0, 100.0)], &[]);
            assert_eq!(path(&m), [(1, true), (2, true)], "cut {cut}");
            assert_eq!(turns(&m), [None, Some((9, Turn::Straight))], "cut {cut}");
            let turned = matched(&t_junction(cut), &[(20.0, 100.0), (200.0, 100.0), (200.0, 20.0)], &[]);
            assert_eq!(path(&turned), [(1, true), (3, false)], "cut {cut}");
            assert_eq!(turns(&turned), [None, Some((9, Turn::Right))], "cut {cut}");
        }
    }

    /// `specs` cut back from a merged junction, node 9, which stands at `at`, to one side of where the roads end.
    fn merged_off_centre(specs: &[RoadSpec], at: (f64, f64)) -> Network {
        let mut net = network(specs);
        net.junctions.iter_mut().find(|j| j.id == NodeId(9)).unwrap().position = Point::new(at.0, at.1);
        net
    }

    /// The turn of a pattern along `shape`, which runs from one road to another through node 9.
    fn turn_at_9(net: &Network, shape: &[(f64, f64)]) -> Turn {
        let m = matched(net, shape, &[]);
        match turns(&m)[..] {
            [None, Some((9, turn))] => turn,
            ref other => panic!("{other:?} along {:?}", path(&m)),
        }
    }

    fn reversed(shape: &[(f64, f64)]) -> Vec<(f64, f64)> {
        shape.iter().rev().copied().collect()
    }

    #[test]
    fn a_merged_junction_to_one_side_of_the_road_ends_does_not_bend_a_straight_run() {
        // boulevard Saint-Joseph at rue Saint-Denis: the junction is 11 m on, and off the line of what leaves it
        let joseph = merged_off_centre(
            &[
                two_way(1, 1, 9, &[(32.0, 56.0), (54.0, 92.0)]),
                two_way(2, 9, 2, &[(59.0, 110.0), (88.0, 157.0)]),
                two_way(3, 9, 3, &[(44.0, 109.0), (20.0, 125.0)]),
                two_way(4, 4, 9, &[(90.0, 79.0), (64.0, 96.0)]),
            ],
            (54.0, 103.0),
        );
        // boulevard Rosemont at rue Saint-Hubert: the junction is 15 m to the east, merged with that of a short arm
        let rosemont = merged_off_centre(
            &[
                two_way(1, 1, 9, &[(57.0, 46.0), (71.0, 68.0)]),
                two_way(2, 9, 2, &[(75.0, 75.0), (94.0, 105.0)]),
                two_way(3, 3, 9, &[(69.0, 60.0), (81.0, 62.0)]),
                two_way(4, 9, 4, &[(99.0, 51.0), (154.0, 10.0)]),
            ],
            (85.0, 62.0),
        );
        for (net, shape) in
            [(&joseph, &[(34.0, 59.0), (54.0, 92.0), (59.0, 110.0), (86.0, 154.0)]), (&rosemont, &[(59.0, 49.0), (71.0, 68.0), (75.0, 75.0), (92.0, 102.0)])]
        {
            assert_eq!(turn_at_9(net, shape), Turn::Straight);
            assert_eq!(turn_at_9(net, &reversed(shape)), Turn::Straight);
        }
        // and the turns there are still turns
        let to_the_west = [(34.0, 59.0), (54.0, 92.0), (44.0, 109.0), (22.0, 124.0)];
        assert_eq!(turn_at_9(&joseph, &to_the_west), Turn::Left);
        assert_eq!(turn_at_9(&joseph, &reversed(&to_the_west)), Turn::Right);
        let to_the_east = [(34.0, 59.0), (54.0, 92.0), (64.0, 96.0), (87.0, 81.0)];
        assert_eq!(turn_at_9(&joseph, &to_the_east), Turn::Right);
        assert_eq!(turn_at_9(&joseph, &reversed(&to_the_east)), Turn::Left);
    }

    #[test]
    fn a_u_turn_between_the_carriageways_of_a_divided_road_at_an_off_centre_junction_is_a_u_turn() {
        let net = merged_off_centre(
            &[(1, 1, 9, &[(0.0, 100.0), (188.0, 100.0)], Direction::Forward), (2, 9, 2, &[(188.0, 114.0), (0.0, 114.0)], Direction::Forward)],
            (205.0, 116.0),
        );
        assert_eq!(turn_at_9(&net, &[(20.0, 100.0), (188.0, 100.0), (196.0, 107.0), (188.0, 114.0), (20.0, 114.0)]), Turn::UTurn);
    }

    /// Road 1 east to node 9, then a remnant of 2 m to node 8 whose line runs across the way of travel, as cutting back
    /// from two junctions close together leaves it, and road 2 on from there to `end`.
    fn remnant(end: (f64, f64)) -> Network {
        let mut net = network(&[
            two_way(1, 1, 9, &[(0.0, 100.0), (188.0, 100.0)]),
            two_way(5, 9, 8, &[(199.0, 101.0), (199.0, 99.0)]),
            two_way(2, 8, 2, &[(204.0, 100.0), end]),
        ]);
        for (id, x) in [(9, 196.0), (8, 204.0)] {
            net.junctions.iter_mut().find(|j| j.id == NodeId(id)).unwrap().position = Point::new(x, 100.0);
        }
        net
    }

    #[test]
    fn a_road_too_short_to_give_a_direction_takes_that_of_the_road_after_it() {
        let straight_on = matched(&remnant((400.0, 100.0)), &[(20.0, 100.0), (380.0, 100.0)], &[]);
        assert_eq!(path(&straight_on), [(1, true), (5, true), (2, true)]);
        assert_eq!(turns(&straight_on), [None, Some((9, Turn::Straight)), Some((8, Turn::Straight))]);
        // a turn across it is told once, where the pattern comes onto it
        let shape = [(20.0, 100.0), (196.0, 100.0), (204.0, 100.0), (204.0, 20.0)];
        let turned = matched(&remnant((204.0, 0.0)), &shape, &[]);
        assert_eq!(turns(&turned), [None, Some((9, Turn::Right)), Some((8, Turn::Straight))]);
        let back = matched(&remnant((204.0, 0.0)), &reversed(&shape), &[]);
        assert_eq!(turns(&back), [None, Some((8, Turn::Left)), Some((9, Turn::Straight))]);
        // with no road after it, it takes the direction of the one before
        let ends_on_it = matched(&remnant((400.0, 100.0)), &[(20.0, 100.0), (202.0, 100.0)], &[]);
        assert_eq!(path(&ends_on_it), [(1, true), (5, true)]);
        assert_eq!(turns(&ends_on_it), [None, Some((9, Turn::Straight))]);
        // so a turn onto a short road that ends the path reads as going straight
        let turns_onto_it = matched(&remnant((204.0, 0.0)), &[(20.0, 100.0), (196.0, 100.0), (202.0, 100.0)], &[]);
        assert_eq!(turns(&turns_onto_it), [None, Some((9, Turn::Straight))]);
    }

    /// Road 1 east to node 9, then road 5 to node 8, 40 m on, of whose line only 2 m across the way of travel is left,
    /// and road 2 from there south. Road 5 ends a path that goes no further.
    fn long_remnant() -> Network {
        let mut net = network(&[
            two_way(1, 1, 9, &[(0.0, 100.0), (180.0, 100.0)]),
            two_way(5, 9, 8, &[(209.0, 101.0), (209.0, 99.0)]),
            two_way(2, 8, 2, &[(228.0, 92.0), (228.0, 0.0)]),
        ]);
        for (id, x) in [(9, 188.0), (8, 228.0)] {
            net.junctions.iter_mut().find(|j| j.id == NodeId(id)).unwrap().position = Point::new(x, 100.0);
        }
        net
    }

    #[test]
    fn a_short_road_between_far_junctions_runs_as_the_travel_around_it_does() {
        // the turn is at the far junction, so the near one is not told it
        let shape = [(20.0, 100.0), (228.0, 100.0), (228.0, 20.0)];
        let m = matched(&long_remnant(), &shape, &[]);
        assert_eq!(path(&m), [(1, true), (5, true), (2, true)]);
        assert_eq!(turns(&m), [None, Some((9, Turn::Straight)), Some((8, Turn::Right))]);
        let back = matched(&long_remnant(), &reversed(&shape), &[]);
        assert_eq!(turns(&back), [None, Some((8, Turn::Left)), Some((9, Turn::Straight))]);
    }

    /// Two one-way carriageways and a link of 2 m of line across the median between nodes 9 and 8, 14 m apart.
    fn median_link() -> Network {
        let mut net = network(&[
            (1, 1, 9, &[(0.0, 100.0), (188.0, 100.0)], Direction::Forward),
            (5, 9, 8, &[(195.0, 106.0), (195.0, 108.0)], Direction::Both),
            (2, 8, 2, &[(188.0, 114.0), (0.0, 114.0)], Direction::Forward),
        ]);
        for (id, y) in [(9, 100.0), (8, 114.0)] {
            net.junctions.iter_mut().find(|j| j.id == NodeId(id)).unwrap().position = Point::new(195.0, y);
        }
        net
    }

    #[test]
    fn a_u_turn_across_a_short_median_link_is_told_once() {
        let m = matched(&median_link(), &[(20.0, 100.0), (195.0, 100.0), (195.0, 114.0), (20.0, 114.0)], &[]);
        assert_eq!(path(&m), [(1, true), (5, true), (2, true)]);
        assert_eq!(turns(&m), [None, Some((9, Turn::UTurn)), Some((8, Turn::Straight))]);
    }

    /// Road 1 east, two remnants of 2 m across the way of travel, and road 2 south from node 7.
    fn two_remnants() -> Network {
        let mut net = network(&[
            two_way(1, 1, 9, &[(0.0, 100.0), (188.0, 100.0)]),
            two_way(5, 9, 8, &[(196.0, 101.0), (196.0, 99.0)]),
            two_way(6, 8, 7, &[(202.0, 101.0), (202.0, 99.0)]),
            two_way(2, 7, 2, &[(208.0, 94.0), (208.0, 0.0)]),
        ]);
        for (id, x) in [(9, 192.0), (8, 200.0), (7, 208.0)] {
            net.junctions.iter_mut().find(|j| j.id == NodeId(id)).unwrap().position = Point::new(x, 100.0);
        }
        net
    }

    #[test]
    fn short_roads_in_a_row_take_the_direction_of_the_road_after_them() {
        let m = matched(&two_remnants(), &[(20.0, 100.0), (208.0, 100.0), (208.0, 20.0)], &[]);
        assert_eq!(path(&m), [(1, true), (5, true), (6, true), (2, true)]);
        assert_eq!(turns(&m), [None, Some((9, Turn::Right)), Some((8, Turn::Straight)), Some((7, Turn::Straight))]);
    }

    #[test]
    fn a_short_road_between_far_junctions_looks_past_a_remnant_beside_it() {
        // as `long_remnant`, with a second remnant, across the way of travel, at the far junction
        let mut net = network(&[
            two_way(1, 1, 9, &[(0.0, 100.0), (180.0, 100.0)]),
            two_way(5, 9, 8, &[(209.0, 101.0), (209.0, 99.0)]),
            two_way(6, 8, 7, &[(229.0, 99.0), (229.0, 101.0)]),
            two_way(2, 7, 2, &[(240.0, 100.0), (400.0, 100.0)]),
        ]);
        for (id, x) in [(9, 188.0), (8, 228.0), (7, 232.0)] {
            net.junctions.iter_mut().find(|j| j.id == NodeId(id)).unwrap().position = Point::new(x, 100.0);
        }
        let m = matched(&net, &[(20.0, 100.0), (380.0, 100.0)], &[]);
        assert_eq!(path(&m), [(1, true), (5, true), (6, true), (2, true)]);
        assert_eq!(turns(&m), [None, Some((9, Turn::Straight)), Some((8, Turn::Straight)), Some((7, Turn::Straight))]);
    }

    #[test]
    fn a_short_road_takes_no_direction_from_beyond_a_gap() {
        let mut net = network(&[
            two_way(1, 1, 9, &[(0.0, 100.0), (188.0, 100.0)]),
            two_way(5, 9, 8, &[(199.0, 101.0), (199.0, 99.0)]),
            // runs north, and meets neither
            two_way(2, 6, 2, &[(206.0, 100.0), (206.0, 300.0)]),
        ]);
        for (id, x) in [(9, 196.0), (8, 202.0)] {
            net.junctions.iter_mut().find(|j| j.id == NodeId(id)).unwrap().position = Point::new(x, 100.0);
        }
        let m = matched(&net, &[(20.0, 100.0), (202.0, 100.0), (206.0, 120.0), (206.0, 280.0)], &[]);
        assert_eq!(path(&m), [(1, true), (5, true), (2, true)]);
        assert_eq!(turns(&m), [None, Some((9, Turn::Straight)), None]);
    }

    #[test]
    fn a_road_with_no_line_does_not_panic() {
        for k in 0..200 {
            let x = 100.0 + f64::from(k) * 0.137;
            let mut net = network(&[two_way(1, 1, 9, &[(0.0, 100.0), (90.0, 100.0)]), two_way(5, 9, 8, &[(x, 101.3), (x, 101.3)])]);
            net.junctions.iter_mut().find(|j| j.id == NodeId(9)).unwrap().position = Point::new(x - 7.0 / 3.0, 100.0);
            net.junctions.iter_mut().find(|j| j.id == NodeId(8)).unwrap().position = Point::new(x + 11.0 / 7.0, 100.1);
            assert!(matched(&net, &[(20.0, 100.0), (x + 1.0, 100.0)], &[]).matched, "{x}");
        }
    }

    #[test]
    fn a_street_stop_is_measured_from_the_end_of_the_road_not_of_the_junction() {
        let theirs = BTreeMap::from([(
            RoadId(2),
            vec![StreetStop { side: Side::Right, from_mm: 60_000, length_mm: 12_000, kind: StopKind::Curb, shelter: false, name: None }],
        )]);
        // the road starts 35 m from the junction at x = 200: 60 m along it is x = 295, and x = 260 is 25 m along
        let feed = [stop("here", (300.0, 92.0)), stop("short", (262.0, 92.0))];
        let m = match_pattern(&pattern(&[(20.0, 100.0), (380.0, 100.0)], &["short", "here"]), &feed, &t_junction(35.0), &theirs, FRAME);
        assert_eq!(m.stops.iter().map(|s| s.street_stop).collect::<Vec<_>>(), [None, Some(0)]);
    }

    #[test]
    fn a_shape_against_a_one_way_street_is_unmatched() {
        let net = network(&[(1, 1, 2, &[(0.0, 100.0), (600.0, 100.0)], Direction::Forward)]);
        let m = matched(&net, &[(580.0, 100.0), (20.0, 100.0)], &[("a", (300.0, 108.0))]);
        assert!(!m.matched, "{:?}", path(&m));
        assert!(m.stops.is_empty());
        assert_eq!(m.unmatched_shape_points, 2);
    }

    #[test]
    fn a_route_that_turns_round_in_the_middle_of_a_block_goes_both_ways_along_it() {
        for far in [100.0, 140.0] {
            let stops = [("out", (60.0, 92.0)), ("back", (60.0, 108.0))];
            let m = matched(&straight(), &[(10.0, 100.0), (far, 100.0), (10.0, 100.0)], &stops);
            assert_eq!(path(&m), [(1, true), (1, false)], "{far}");
            assert_eq!(turns(&m), [None, None], "no junction there: {far}");
            assert_eq!(sides(&m), [("out", 1, Side::Right), ("back", 1, Side::Right)], "{far}");
        }
    }

    #[test]
    fn a_long_way_round_is_not_taken_to_fill_a_missing_link() {
        let net = network(&[
            two_way(1, 1, 2, &[(0.0, 100.0), (200.0, 100.0)]),
            two_way(2, 3, 4, &[(210.0, 100.0), (400.0, 100.0)]),
            two_way(3, 2, 5, &[(200.0, 100.0), (200.0, 500.0)]),
            two_way(4, 5, 3, &[(200.0, 500.0), (210.0, 100.0)]),
        ]);
        let m = matched(&net, &[(20.0, 100.0), (380.0, 100.0)], &[]);
        assert_eq!(path(&m), [(1, true), (2, true)]);
        assert_eq!(turns(&m), [None, None]);
    }

    #[test]
    fn a_stop_outside_a_sharp_bend_is_on_the_outside() {
        let net = network(&[two_way(1, 1, 2, &[(0.0, 100.0), (100.0, 100.0), (13.0, 150.0)])]);
        let m = matched(&net, &[(0.0, 100.0), (100.0, 100.0), (13.0, 150.0)], &[("a", (110.0, 102.0))]);
        assert_eq!(sides(&m), [("a", 1, Side::Right)]);
    }

    #[test]
    fn a_shape_that_ends_or_starts_at_a_cut_back_junction_takes_no_step_beyond_it() {
        assert_eq!(path(&matched(&t_junction(12.0), &[(20.0, 100.0), (200.0, 100.0)], &[])), [(1, true)]);
        assert_eq!(path(&matched(&t_junction(12.0), &[(200.0, 100.0), (380.0, 100.0)], &[])), [(2, true)]);
    }

    #[test]
    fn near_the_end_of_a_street_a_route_turns_round_at_the_node() {
        let m = matched(&straight(), &[(200.0, 100.0), (295.0, 100.0), (200.0, 100.0)], &[]);
        assert_eq!(path(&m), [(1, true), (1, false)]);
        assert_eq!(turns(&m), [None, Some((2, Turn::UTurn))]);
    }

    #[test]
    fn a_stop_by_a_street_the_pattern_does_not_run_along_is_off_the_route() {
        let m = matched(&crossroads(), &[(20.0, 200.0), (380.0, 200.0)], &[("a", (208.0, 300.0))]);
        assert_eq!(left_out(&m), [("a", Unmatched::OffRoute)]);
    }

    #[test]
    fn a_match_says_how_many_points_its_shape_has() {
        let m = matched(&straight(), &[(20.0, 100.0), (280.0, 100.0), (280.0, 500.0)], &[]);
        assert_eq!((m.unmatched_shape_points, m.shape_points), (1, 3));
    }

    #[test]
    fn one_matcher_serves_several_patterns() {
        let net = straight();
        let matcher = Matcher::new(&net, FRAME);
        for shape in [[(20.0, 100.0), (280.0, 100.0)], [(280.0, 100.0), (20.0, 100.0)]] {
            let p = pattern(&shape, &[]);
            assert_eq!(matcher.match_pattern(&p, &[], &BTreeMap::new()), match_pattern(&p, &[], &net, &BTreeMap::new(), FRAME));
        }
    }

    #[test]
    fn a_stray_point_far_away_is_not_sampled_all_the_way_to() {
        let shape = [(20.0, 100.0), (-6_000_000.0, -5_000_000.0), (280.0, 100.0)];
        let samples = samples(&shape, Bounds { min: (-50.0, 50.0), max: (350.0, 150.0) }).unwrap();
        assert!(samples.len() < 100, "{}", samples.len());
        assert_eq!(samples.iter().map(|s| s.points).sum::<usize>(), 3);
        let m = matched(&straight(), &[(20.0, 100.0), (150.0, 100.0), (-6_000_000.0, -5_000_000.0), (200.0, 100.0), (280.0, 100.0)], &[]);
        assert!(m.matched);
        assert_eq!(m.unmatched_shape_points, 1);
    }

    #[test]
    fn repeated_points_are_sampled_once_and_all_counted() {
        let shape = vec![(20.0, 100.0); 10_000];
        let samples = samples(&shape, Bounds { min: (0.0, 0.0), max: (300.0, 200.0) }).unwrap();
        assert_eq!((samples.len(), samples[0].points), (1, 10_000));
    }

    #[test]
    fn a_shape_too_long_to_follow_is_unmatched() {
        let shape: Vec<(f64, f64)> = (0..10_000).map(|i| (if i % 2 == 0 { 0.0 } else { 300.0 }, 100.0)).collect();
        let m = matched(&straight(), &shape, &[]);
        assert!(!m.matched);
        assert_eq!(m.unmatched_shape_points, 10_000);
    }

    #[test]
    fn from_stops_alone_a_very_long_way_round_is_not_taken() {
        // the only way from road 1 to road 2, 20 m apart, goes `north` metres up and back
        let joined = |north: f64| {
            let top = 100.0 + north;
            let up = [(100.0, 100.0), (100.0, top), (120.0, top), (120.0, 100.0)];
            let net = network(&[
                (1, 1, 2, &[(0.0, 100.0), (100.0, 100.0)], Direction::Forward),
                (2, 3, 4, &[(120.0, 100.0), (220.0, 100.0)], Direction::Forward),
                (3, 2, 3, &up, Direction::Forward),
            ]);
            path(&matched(&net, &[], &[("a", (50.0, 92.0)), ("b", (170.0, 92.0))]))
        };
        assert_eq!(joined(500.0), [(1, true), (3, true), (2, true)]);
        assert_eq!(joined(1_500.0), [(1, true), (2, true)]);
    }

    #[test]
    fn a_street_no_point_fell_on_has_no_distance() {
        // road 3 is the only way from road 1 to road 4, and no stop is on it
        let net = network(&[
            two_way(1, 1, 2, &[(0.0, 100.0), (100.0, 100.0)]),
            two_way(3, 2, 3, &[(100.0, 100.0), (100.0, 250.0), (300.0, 250.0), (300.0, 100.0)]),
            two_way(4, 3, 4, &[(300.0, 100.0), (400.0, 100.0)]),
        ]);
        let m = matched(&net, &[], &[("a", (50.0, 92.0)), ("b", (350.0, 92.0))]);
        assert_eq!(path(&m), [(1, true), (3, true), (4, true)]);
        assert_eq!(m.steps.iter().map(|s| s.mean_distance_m.is_some()).collect::<Vec<_>>(), [true, false, true]);
    }

    #[test]
    fn the_limit_from_stops_alone_holds_whatever_was_searched_before() {
        let up = [(100.0, 100.0), (100.0, 1_600.0), (120.0, 1_600.0), (120.0, 100.0)];
        let net = network(&[
            (1, 1, 2, &[(0.0, 100.0), (100.0, 100.0)], Direction::Forward),
            (2, 3, 4, &[(120.0, 100.0), (220.0, 100.0)], Direction::Forward),
            (3, 2, 3, &up, Direction::Forward),
            two_way(9, 5, 6, &[(900.0, 100.0), (1_000.0, 100.0)]),
        ]);
        // the leg to the far stop searches widely from node 2 before the short leg is looked at
        let stops = [("a", (50.0, 92.0)), ("far", (950.0, 92.0)), ("c", (60.0, 92.0)), ("d", (170.0, 92.0))];
        let m = matched(&net, &[], &stops);
        assert!(!path(&m).contains(&(3, true)), "{:?}", path(&m));
    }

    #[test]
    fn a_network_with_no_streets_fills_in_no_shape() {
        let empty = Bounds { min: (f64::INFINITY, f64::INFINITY), max: (f64::NEG_INFINITY, f64::NEG_INFINITY) };
        assert_eq!(samples(&[(0.0, 0.0), (5_000.0, 5_000.0)], empty).unwrap().len(), 2);
    }

    #[test]
    fn a_path_that_keeps_turning_back_is_not_a_route() {
        let shape: Vec<(f64, f64)> = (0..2_200).map(|i| (if i % 2 == 0 { 100.0 } else { 200.0 }, 100.0)).collect();
        let m = matched(&straight(), &shape, &[("a", (150.0, 92.0))]);
        assert!(!m.matched);
        assert!(m.stops.is_empty() && m.steps.is_empty());
    }

    #[test]
    fn counts_add_up_over_several_matches() {
        let net = straight();
        let all = [
            matched(&net, &[(20.0, 100.0), (280.0, 100.0)], &[("a", (50.0, 92.0))]),
            matched(&net, &[(20.0, 500.0), (280.0, 500.0)], &[("b", (50.0, 500.0))]),
            matched(&net, &[(20.0, 100.0), (280.0, 100.0)], &[("c", (50.0, 92.0)), ("d", (50.0, 500.0))]),
        ];
        assert_eq!(match_counts(&all), MatchCounts { patterns: 3, unmatched_patterns: 1, stops: 4, unmatched_stops: 2 });
    }
}
