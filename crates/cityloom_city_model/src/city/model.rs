//! The city: a network of junctions joined by streets, and what the street and
//! junction editors keep in it. Pure Rust like the other models.
//!
//! The network itself (where the junctions are and which street joins which)
//! is fixed. What a resident can change is each street's section and each
//! junction's plan, which the city holds as snapshots and hands to the editors.
//! A junction reads the streets it meets from the city, so an edit to a street
//! shows in the junctions at its ends. Everything here is a synthetic
//! placeholder: the layout, the names and the widths.

use std::cell::OnceCell;
use std::collections::BTreeMap;

use serde::Serialize;

#[cfg(any(test, feature = "testing"))]
mod fixtures;
mod neighbours;
mod network_read;
#[cfg(any(test, feature = "testing"))]
pub use fixtures::NAME;
pub use network_read::{ArmRead, BusWays, EndRead, NetworkRead, NodeRead, StopRead, StreetRead};

use super::edits::{ArmStreet, Edits, Ids, JunctionRecord, SAME_WAY_DEG, StreetRecord, assign, degrees_apart, is_stale_record};
use super::scenario::{Scenario, Scenarios};
use crate::junction::model::{self as junction, Arm, Junction, State};
use crate::junction::model::{ALL_WAY_STOP, PRIORITY, SIGNAL};
use crate::shared::catalogue::{DEFAULT_CURB, KINDS, REGIONS, Side, StreetClass};
use crate::shared::claims::Choice;
use crate::shared::ends::EndView;
use crate::shared::provenance::OsmRef;
use crate::shared::said::{Arg, Said};
#[cfg(any(test, feature = "testing"))]
use crate::street::model::SAMPLES;
use crate::street::model::StreetExt;
use crate::street::model::{
    Beyond, Editor, EndInfo, EndStop, EndUse, Host, LENGTH_TOLERANCE_MM, MapCalming, MapStop, MapUse, MapUses, Speed, Street, ZoneEnd, ZoneFrame, named_said,
    transition, unnamed_said,
};

pub(super) struct NodeDef {
    pub(super) x_mm: i32,
    pub(super) y_mm: i32,
    /// Where three to five streets meet. Otherwise the street runs off the map.
    pub(super) junction: bool,
    pub(super) control: usize,
    pub(super) corner_mm: i32,
    /// The OSM nodes it was made from.
    pub(super) source: Vec<OsmRef>,
}

#[cfg(any(test, feature = "testing"))]
const fn junction_at(x_m: i32, y_m: i32, control: usize, corner_mm: i32) -> NodeDef {
    NodeDef { x_mm: x_m * 1000, y_mm: y_m * 1000, junction: true, control, corner_mm, source: Vec::new() }
}

#[cfg(any(test, feature = "testing"))]
const fn gate_at(x_m: i32, y_m: i32) -> NodeDef {
    NodeDef { x_mm: x_m * 1000, y_mm: y_m * 1000, junction: false, control: 0, corner_mm: 0, source: Vec::new() }
}

pub(super) struct EdgeDef {
    /// Node indices. The street editor shows the street looking from `a` to `b`.
    pub(super) a: usize,
    pub(super) b: usize,
    /// What sort of street it is.
    pub(super) class: StreetClass,
    /// Its name, where the network gives it one.
    pub(super) name: Option<String>,
    /// The street as it first stands.
    pub(super) section: Street,
    /// The way the street leaves node `a` and node `b`, in degrees clockwise from north, where its real
    /// shape is known. Otherwise it leaves along the straight line to its other end.
    pub(super) headings: Option<(f64, f64)>,
    /// The street's centreline in layout millimetres, from node `a` to node `b`, where its real shape is
    /// known. Otherwise it runs along the straight line between them.
    pub(super) shape: Option<Vec<(i32, i32)>>,
    /// The widths the street was laid out at before, where they are not its own: a saved edit made then still finds
    /// it. They are importer version 4 or older (every buffer a 600 mm median, nothing merged) and a bike track that
    /// runs both ways as one that ran one way (the lane of a track mapped as ways of its own was read as one way
    /// before those ways were fetched), alone and together, and each of these with the painted buffer of a bike lane as
    /// importer version 15 read it, a median (`lanes_before_buffers`). Never saved; empty where none differs.
    pub(super) legacy_rows_mm: Vec<i32>,
}

/// A street of the hand-made test city: between two nodes, laid out like one of the sample streets.
#[cfg(any(test, feature = "testing"))]
struct TestEdge {
    a: usize,
    b: usize,
    fixture: usize,
}

#[cfg(any(test, feature = "testing"))]
const fn street(a: usize, b: usize, fixture: usize) -> TestEdge {
    TestEdge { a, b, fixture }
}

#[cfg(any(test, feature = "testing"))]
const STREET: usize = 0;
#[cfg(any(test, feature = "testing"))]
const AVENUE: usize = 1;
#[cfg(any(test, feature = "testing"))]
const LANE: usize = 2;
#[cfg(any(test, feature = "testing"))]
const FREEWAY: usize = 3;

#[cfg(any(test, feature = "testing"))]
#[rustfmt::skip]
const NODES: [NodeDef; 21] = [
    gate_at(20, 340),                           //  0 avenue, west
    junction_at(230, 340, SIGNAL, 6_000),       //  1
    junction_at(230, 160, PRIORITY, 3_000),     //  2
    gate_at(20, 160),                           //  3 lane, west
    junction_at(460, 160, ALL_WAY_STOP, 4_000), //  4
    gate_at(460, 20),                           //  5 street, north
    junction_at(460, 340, SIGNAL, 6_000),       //  6
    junction_at(700, 160, PRIORITY, 4_000),     //  7
    gate_at(900, 160),                          //  8 lane, east
    junction_at(700, 340, SIGNAL, 6_000),       //  9
    gate_at(900, 340),                          // 10 avenue, east
    junction_at(460, 500, ALL_WAY_STOP, 4_000), // 11
    gate_at(460, 580),                          // 12 street, south
    junction_at(700, 500, PRIORITY, 4_000),     // 13
    gate_at(900, 500),                          // 14 lane, east
    junction_at(230, 500, ALL_WAY_STOP, 2_000), // 15 five ways
    gate_at(20, 500),                           // 16 lane, west
    gate_at(180, 590),                          // 17 lane, south-west
    gate_at(280, 590),                          // 18 lane, south-east
    gate_at(20, 660),                           // 19 freeway, west
    gate_at(900, 660),                          // 20 freeway, east
];

#[cfg(any(test, feature = "testing"))]
#[rustfmt::skip]
const EDGES: [TestEdge; 23] = [
    street(0, 1, AVENUE),   //  1
    street(1, 6, AVENUE),   //  2
    street(6, 9, AVENUE),   //  3
    street(9, 10, AVENUE),  //  4
    street(2, 1, STREET),   //  5
    street(1, 15, STREET),  //  6
    street(3, 2, LANE),     //  7
    street(2, 4, LANE),     //  8
    street(5, 4, STREET),   //  9
    street(4, 6, STREET),   // 10
    street(4, 7, STREET),   // 11
    street(6, 11, STREET),  // 12
    street(7, 8, LANE),     // 13
    street(7, 9, STREET),   // 14
    street(9, 13, STREET),  // 15
    street(11, 12, STREET), // 16
    street(15, 11, LANE),   // 17
    street(11, 13, STREET), // 18
    street(13, 14, LANE),   // 19
    street(16, 15, LANE),   // 20
    street(15, 17, LANE),   // 21
    street(15, 18, LANE),   // 22
    street(19, 20, FREEWAY),// 23
];

/// How the notes name a street: what it is called and where it runs.
pub fn street_note(called: Said, ends: Said) -> Said {
    Said::new("map-note-street").with("street", Arg::Said(Box::new(called))).with("ends", Arg::Said(Box::new(ends)))
}

/// Node and street uids are their place in the tables above, counting from 1.
fn node_uid(i: usize) -> u32 {
    i as u32 + 1
}

/// Where the junctions and street ends are, and which street joins which. The
/// network is fixed for a city; what a resident edits is kept apart from it.
pub struct Layout {
    pub(super) name: String,
    /// The side traffic keeps to.
    pub(super) side: Side,
    pub(super) nodes: Vec<NodeDef>,
    pub(super) edges: Vec<EdgeDef>,
    /// Where the layout's origin lies in the network it was made from, in metres east and north of the
    /// network's own origin. The sample city is on no network, so has none.
    pub(super) origin_m: Option<(f64, f64)>,
}

/// The messages that name a place that is not a junction, as a title or in a sentence. The end of an unnamed
/// road has its own, because French says `d’une rue` where it says `de Rue Rachel`.
struct PlaceForms {
    end_of: &'static str,
    end_of_unnamed: &'static str,
    connection_on: &'static str,
    map_edge: &'static str,
}

const TITLE: PlaceForms =
    PlaceForms { end_of: "city-end-of", end_of_unnamed: "city-end-of-unnamed", connection_on: "city-connection-on", map_edge: "city-map-edge" };

const IN_SENTENCE: PlaceForms = PlaceForms {
    end_of: "city-the-end-of",
    end_of_unnamed: "city-the-end-of-unnamed",
    connection_on: "city-a-connection-on",
    map_edge: "city-the-edge-of-the-map",
};

/// The widest a gap between neighbouring arms can be made by moving them, in degrees: a bend with a
/// side street on its inside has a gap a little over 180, which is a junction; a fan is not one.
const MOST_CLOSED: i32 = 60;

/// Moves bearings (sorted, in degrees) to what the junction editor allows: apart where two are closer than
/// it allows, each by half of what is missing, and together where a gap is wider than a straight line (by up to
/// `MOST_CLOSED`), in the editor's steps. Bearings that cannot all be made to fit are left.
fn spread(b: &mut [i32]) {
    use crate::junction::model::BEARING_STEP;
    let n = b.len();
    let gap = |b: &[i32], i: usize| (b[(i + 1) % n] - b[i]).rem_euclid(360);
    if let Some(i) = (0..n).find(|&i| (181..=180 + MOST_CLOSED).contains(&gap(b, i))) {
        // the two arms either side of the wide gap each move into it by half the excess
        let take = (((gap(b, i) - 180) as f64 / 2.0 / BEARING_STEP as f64).ceil() as i32) * BEARING_STEP;
        b[i] = (b[i] + take).rem_euclid(360);
        b[(i + 1) % n] = (b[(i + 1) % n] - take).rem_euclid(360);
    }
    separate(b);
}

fn separate(b: &mut [i32]) {
    use crate::junction::model::{BEARING_STEP, MIN_SEPARATION};
    let n = b.len();
    for _ in 0..40 {
        let mut moved = false;
        for i in 0..n {
            let j = (i + 1) % n;
            let gap = (b[j] - b[i]).rem_euclid(360);
            if n > 1 && gap < MIN_SEPARATION {
                let give = (((MIN_SEPARATION - gap) as f64 / 2.0 / BEARING_STEP as f64).ceil() as i32) * BEARING_STEP;
                b[i] = (b[i] - give).rem_euclid(360);
                b[j] = (b[j] + give).rem_euclid(360);
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
}

impl Layout {
    /// The hand-made city the tests are written against. It is not part of the app.
    #[cfg(any(test, feature = "testing"))]
    pub fn sample() -> Layout {
        let edges = EDGES
            .iter()
            .enumerate()
            .map(|(i, e)| EdgeDef {
                a: e.a,
                b: e.b,
                class: SAMPLES[e.fixture].class,
                name: None,
                section: Street { source: vec![OsmRef { id: 2000 + i as i64, version: None }], ..Street::sample(e.fixture, Side::Right) },
                headings: None,
                shape: None,
                legacy_rows_mm: Vec::new(),
            })
            .collect();
        Layout {
            name: NAME.to_string(),
            side: Side::Right,
            nodes: NODES.into_iter().enumerate().map(|(i, n)| NodeDef { source: vec![OsmRef { id: 1000 + i as i64, version: None }], ..n }).collect(),
            edges,
            origin_m: None,
        }
    }
}

pub struct City {
    layout: Layout,
    streets: BTreeMap<u32, Street>,
    /// The junctions that are not as first laid out: an edit was taken or kept for them. The others read as
    /// `today_junctions`.
    edited_junctions: BTreeMap<u32, State>,
    today_streets: BTreeMap<u32, Street>,
    /// Each junction as first laid out, by uid, made when first asked for (it tunes the corners, which costs far
    /// more than everything else the city is built of; `view` asks for every one of them). A node that is no
    /// junction has none.
    today_junctions: BTreeMap<u32, OnceCell<State>>,
    /// The key of each street, by edge index; None where it has none or another street has the same one.
    street_keys: Vec<Option<String>>,
    /// The same for the junctions, by node index (None for a node that is not a junction).
    junction_keys: Vec<Option<String>>,
    /// The key of the record each street (by uid) took its edit from, where it took one.
    took_streets: BTreeMap<u32, String>,
    /// The same for the junctions.
    took_junctions: BTreeMap<u32, String>,
    /// The scenarios of each street (by uid) that took a record keeping some, as the record keeps them.
    street_scenarios: BTreeMap<u32, Scenarios<Street>>,
    /// The same for the junctions, each scenario's arms with `edge` 0 as in the record.
    junction_scenarios: BTreeMap<u32, Scenarios<State>>,
    /// The claims chosen for the baseline of each street (by uid) whose record keeps a choice.
    street_claims: BTreeMap<u32, Choice>,
    /// The same for the junctions.
    junction_claims: BTreeMap<u32, Choice>,
}

/// Keeps `claims` under `uid`, or takes away what was kept there for none; always true.
fn set_or_clear(kept: &mut BTreeMap<u32, Choice>, uid: u32, claims: Option<Choice>) -> bool {
    match claims {
        Some(c) => kept.insert(uid, c),
        None => kept.remove(&uid),
    };
    true
}

/// A street as a record keeps it: its speed left undecided where it is the road's (`today`'s), so that the record
/// follows the import, and marked where all a person changed is the curb of its painted bike lanes (`curb_chosen`). The
/// one rule for the baseline and its scenarios.
fn recorded_street(today: &Street, street: Street) -> Street {
    let curb_chosen = is_with_every_curb(today, &street);
    let speed = if street.speed == today.speed { Speed::Undecided } else { street.speed };
    Street { speed, curb_chosen, ..street }
}

/// Whether `street` is `today`'s as it was imported before the curb of a bike lane was read
/// (`cityloom_streetsmodel::street::bike_curbs`), when every bike lane had one; never where that is what `today` is.
fn is_with_every_curb(today: &Street, street: &Street) -> bool {
    let mut before = today.clone();
    let mut given = false;
    let own = before.zones.iter_mut().filter_map(|z| z.segments.as_mut()).flatten();
    for bare in before.segments.iter_mut().chain(own).filter(|s| s.curb.is_none() && KINDS[s.kind].has_curb) {
        bare.curb = Some(DEFAULT_CURB);
        given = true;
    }
    // settled: a zone that differed from the street's section only by the curb had none of its own
    given && street.same_layout(&before.settled())
}

/// A street a record keeps, read as the road `today` has it: where it came from and its name are the road's (not
/// something an edit changes), and an undecided speed the road's. A street only looked at was kept too, so one kept as it
/// was imported before the curb of a bike lane was read is no edit: it is `today`'s. The one rule for the baseline and
/// its scenarios.
fn read_street(today: &Street, kept: &Street) -> Street {
    let speed = if kept.speed.is_undecided() { today.speed } else { kept.speed };
    let street = Street { source: today.source.clone(), name: today.name.clone(), speed, curb_chosen: false, ..kept.clone() };
    if !kept.curb_chosen && is_with_every_curb(today, &street) { today.clone() } else { street }
}

/// The scenario called `name` (trimmed, ignoring case) among a place's.
fn named<'a, T: Clone>(scenarios: &'a Scenarios<T>, name: &str) -> Option<&'a Scenario<T>> {
    let name = name.trim().to_lowercase();
    scenarios.iter().find(|s| s.name.trim().to_lowercase() == name)
}

/// The keys, each kept only where no other place has it: a key two places share would bring back one place's
/// edit on the other, or on neither, so such a place is not keyed (its edits are refused, not lost).
fn alone(keys: Vec<Option<String>>) -> Vec<Option<String>> {
    let mut count: BTreeMap<String, usize> = BTreeMap::new();
    for k in keys.iter().flatten() {
        *count.entry(k.clone()).or_default() += 1;
    }
    keys.into_iter().map(|k| k.filter(|k| count[k] == 1)).collect()
}

/// How long a line through these points is, in millimetres.
fn path_mm(points: &[(i32, i32)]) -> f64 {
    points.windows(2).map(|w| ((w[1].0 - w[0].0) as f64).hypot((w[1].1 - w[0].1) as f64)).sum()
}

/// How far along the line through `points` the point of it nearest `at` is, in millimetres; on the first segment's line
/// before the start and the last's past the end. None where the line has no length.
fn along_mm(points: &[(i32, i32)], at: (f64, f64)) -> Option<i64> {
    let mut segments = points.windows(2).filter(|w| w[0] != w[1]).peekable();
    let (mut start, mut first) = (0.0, true);
    // the distance from `at` to the nearest point found so far, and how far along the line that point is
    let mut best: Option<(f64, f64)> = None;
    while let Some(w) = segments.next() {
        let (dx, dy) = ((w[1].0 - w[0].0) as f64, (w[1].1 - w[0].1) as f64);
        let (px, py) = (at.0 - w[0].0 as f64, at.1 - w[0].1 as f64);
        let length = dx.hypot(dy);
        // how far along the segment's line, as a share of the segment
        let t = (px * dx + py * dy) / (length * length);
        let on = t.clamp(0.0, 1.0);
        let off = (px - on * dx).hypot(py - on * dy);
        if best.is_none_or(|(nearest, _)| off < nearest) {
            let beyond_an_end = (first && t < 0.0) || (segments.peek().is_none() && t > 1.0);
            best = Some((off, start + if beyond_an_end { t } else { on } * length));
        }
        start += length;
        first = false;
    }
    best.map(|(_, along)| along.round() as i64)
}

impl Layout {
    /// The key of the junction at `node`, from the OpenStreetMap nodes it was made from.
    pub(super) fn node_key(&self, node: usize) -> Option<String> {
        super::keys::junction_key(&self.nodes[node].source)
    }

    /// The way street `edge` leaves `node`, in degrees clockwise from north: from the layout node to the first point
    /// at least a metre along its centreline (the last, where it is shorter). The centreline is the importer's trimmed
    /// one and the node is its junction's point, both of which move when the junction's cluster changes with the
    /// area's box: the same street measured in two areas has differed by up to 60 degrees (43 the worst among 5442
    /// pairs with the same key; 90 pairs 20 degrees or more). See `keys::HEADINGS` for what that risks.
    pub(super) fn leaving_deg(&self, edge: usize, node: usize) -> f64 {
        let mut shape = self.shape_of(edge);
        if self.edges[edge].a != node {
            shape.reverse();
        }
        let from = shape[0];
        let far = |p: &&(i32, i32)| ((p.0 - from.0) as f64).hypot((p.1 - from.1) as f64) >= 1_000.0;
        let to = shape.iter().skip(1).find(far).or(shape.last()).copied().unwrap_or(from);
        // layout millimetres run east and south
        ((to.0 - from.0) as f64).atan2(-(to.1 - from.1) as f64).to_degrees().rem_euclid(360.0)
    }

    /// The key of each street, from its ways, the nodes at its ends and, where an end is cut at the area's box or
    /// another street of the same way joins the same two ends, the way it leaves its first end (`keys::street_key`).
    pub(super) fn edge_keys(&self) -> Vec<Option<String>> {
        let key = |e: usize, twinned: bool| {
            let d = &self.edges[e];
            let end = |n: usize| super::keys::End { source: &self.nodes[n].source, leaving_deg: self.leaving_deg(e, n) };
            super::keys::street_key(&d.section.source, end(d.a), end(d.b), twinned)
        };
        let plain: Vec<Option<String>> = (0..self.edges.len()).map(|e| key(e, false)).collect();
        let mut count: BTreeMap<&str, usize> = BTreeMap::new();
        for k in plain.iter().flatten() {
            *count.entry(k).or_default() += 1;
        }
        let twinned: Vec<bool> = plain.iter().map(|k| k.as_deref().is_some_and(|k| count[k] > 1)).collect();
        (0..self.edges.len()).map(|e| if twinned[e] { key(e, true) } else { plain[e].clone() }).collect()
    }

    /// What identifies street `edge` when an edit is matched to it: its key, its ways, the nodes of both ends and
    /// the way it leaves each end that is an OpenStreetMap node.
    fn street_ids(&self, edge: usize, key: Option<String>) -> Ids {
        let e = &self.edges[edge];
        Ids {
            key,
            ways: super::keys::ids(&e.section.source),
            nodes: &super::keys::ids(&self.nodes[e.a].source) | &super::keys::ids(&self.nodes[e.b].source),
            leaving: [e.a, e.b]
                .into_iter()
                .filter_map(|n| Some((self.nodes[n].source.iter().map(|r| r.id).min()?, self.leaving_deg(edge, n).round() as i32 % 360)))
                .collect(),
        }
    }

    /// What identifies the junction at `node` when an edit is matched to it: its key and its nodes.
    fn junction_ids(&self, node: usize, key: Option<String>) -> Ids {
        Ids { key, nodes: super::keys::ids(&self.nodes[node].source), ..Ids::default() }
    }

    /// The street's centreline from node `a` to node `b`, in millimetres: its own shape, or the straight line.
    fn shape_of(&self, edge: usize) -> Vec<(i32, i32)> {
        let e = &self.edges[edge];
        e.shape.clone().unwrap_or_else(|| {
            let (a, b) = (&self.nodes[e.a], &self.nodes[e.b]);
            vec![(a.x_mm, a.y_mm), (b.x_mm, b.y_mm)]
        })
    }

    /// How long street `edge` is as laid out, in millimetres.
    pub(super) fn street_length_mm(&self, edge: usize) -> i32 {
        path_mm(&self.shape_of(edge)).round() as i32
    }

    /// Where street `edge` lies as loaded, for its zones: its length along the centreline and the end they are
    /// measured from, the first end when it is an OpenStreetMap node, else the second, else none (the road is cut by
    /// the area's box at both ends, so no end is a place to measure from).
    pub(super) fn zone_frame(&self, edge: usize) -> Option<ZoneFrame> {
        let e = self.edges.get(edge)?;
        let from_end = if !self.nodes[e.a].source.is_empty() {
            ZoneEnd::First
        } else if !self.nodes[e.b].source.is_empty() {
            ZoneEnd::Last
        } else {
            return None;
        };
        Some(ZoneFrame { length_mm: path_mm(&self.shape_of(edge)).round() as i32, from_end })
    }

    /// The bearing at which street `edge` leaves `node`, to the nearest step the junction editor uses.
    fn leaving(&self, edge: usize, node: usize) -> i32 {
        let e = &self.edges[edge];
        match e.headings {
            Some((a, b)) => {
                let deg = if e.a == node { a } else { b };
                ((deg / junction::BEARING_STEP as f64).round() as i32 * junction::BEARING_STEP).rem_euclid(360)
            }
            None => self.bearing(node, self.other_end(edge, node)),
        }
    }

    /// The bearing from node `from` toward node `to`, clockwise from north (up),
    /// to the nearest step the junction editor uses.
    fn bearing(&self, from: usize, to: usize) -> i32 {
        let dx = (self.nodes[to].x_mm - self.nodes[from].x_mm) as f64;
        let dy = (self.nodes[to].y_mm - self.nodes[from].y_mm) as f64;
        let deg = dx.atan2(-dy).to_degrees();
        ((deg / junction::BEARING_STEP as f64).round() as i32 * junction::BEARING_STEP).rem_euclid(360)
    }

    pub(super) fn edges_at(&self, node: usize) -> Vec<usize> {
        (0..self.edges.len()).filter(|&e| self.edges[e].a == node || self.edges[e].b == node).collect()
    }

    fn other_end(&self, edge: usize, node: usize) -> usize {
        if self.edges[edge].a == node { self.edges[edge].b } else { self.edges[edge].a }
    }

    /// Junctions are numbered in reading order, so the names run across the map.
    fn junction_number(&self, node: usize) -> usize {
        let mut order: Vec<usize> = (0..self.nodes.len()).filter(|&n| self.nodes[n].junction).collect();
        order.sort_by_key(|&n| (self.nodes[n].y_mm, self.nodes[n].x_mm));
        order.iter().position(|&n| n == node).map_or(0, |p| p + 1)
    }

    /// The distinct names of the streets meeting at `node`, in the order the edges are held, without `skip`.
    fn street_names_at(&self, node: usize, skip: Option<&str>) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for e in self.edges_at(node) {
            if let Some(n) = &self.edges[e].name
                && !names.contains(n)
                && skip != Some(n.as_str())
            {
                names.push(n.clone());
            }
        }
        names
    }

    /// A junction, by the streets that meet there ("Main Street and Side Road"), or by its number where
    /// none of them has a name.
    fn junction_title(&self, node: usize, skip: Option<&str>) -> Said {
        let names = self.street_names_at(node, skip);
        let name = |i: usize| Arg::Text(names[i].clone());
        match names.len() {
            0 => Said::new("city-junction-number").with("n", Arg::Num(self.junction_number(node) as i64)),
            1 => Said::new("city-junction-of-one").with("a", name(0)),
            2 => Said::new("city-junction-of-two").with("a", name(0)).with("b", name(1)),
            3 => Said::new("city-junction-of-three").with("a", name(0)).with("b", name(1)).with("c", name(2)),
            n => Said::new("city-junction-of-many").with("a", name(0)).with("b", name(1)).with("rest", Arg::Num(n as i64 - 2)),
        }
    }

    /// A road at `node` that has no name at all, said as one in a sentence ("an unnamed local street"); None
    /// where every road there has a name, of its own or in its section (the sample city's streets).
    fn unnamed_at(&self, node: usize) -> Option<Said> {
        let e = self.edges_at(node).into_iter().map(|e| &self.edges[e]).find(|e| e.name.is_none() && e.section.name.is_none())?;
        Some(unnamed_said(e.section.class, true))
    }

    /// A place that is not a junction, in the words of `forms`: the end of a street, a connection on one, or
    /// the edge of the map where no road there has any name to lend it. A name in `skip` is not repeated: the
    /// only street at a connection is then just a connection (the end of a street keeps its name).
    fn place_name(&self, node: usize, forms: &PlaceForms, skip: Option<&str>) -> Said {
        let dead_end = self.edges_at(node).len() == 1;
        let skip = skip.filter(|_| !dead_end);
        if let Some(street) = self.street_names_at(node, skip).first() {
            let key = if dead_end { forms.end_of } else { forms.connection_on };
            return Said::new(key).with("street", Arg::Text(street.clone()));
        }
        match self.unnamed_at(node) {
            Some(street) => {
                let key = if dead_end { forms.end_of_unnamed } else { forms.connection_on };
                Said::new(key).with("street", Arg::Said(Box::new(street)))
            }
            None if skip.is_some() && !self.street_names_at(node, None).is_empty() => Said::new("city-a-connection"),
            None => Said::new(forms.map_edge),
        }
    }

    /// A place as a title.
    pub(super) fn node_name(&self, node: usize) -> Said {
        if self.nodes[node].junction { self.junction_title(node, None) } else { self.place_name(node, &TITLE, None) }
    }

    /// A place in a sentence.
    pub(super) fn end_name(&self, node: usize) -> Said {
        self.end_name_skipping(node, None)
    }

    /// The two ends of street `edge`, first the one the street editor looks from.
    pub(super) fn end_views(&self, edge: usize) -> Vec<EndView> {
        let (a, b) = (self.edges[edge].a, self.edges[edge].b);
        [(a, b), (b, a)]
            .into_iter()
            .map(|(n, other)| EndView {
                uid: node_uid(n),
                name: self.end_name_beside(n, edge),
                title: self.end_name(n),
                junction: self.nodes[n].junction,
                heading: (a != b).then(|| junction::compass(self.bearing(other, n))),
            })
            .collect()
    }

    /// An end of street `edge` in a sentence, as the street itself says it: without its own name, which the
    /// reader already has.
    pub(super) fn end_name_beside(&self, node: usize, edge: usize) -> Said {
        self.end_name_skipping(node, self.edges[edge].name.as_deref())
    }

    fn end_name_skipping(&self, node: usize, skip: Option<&str>) -> Said {
        if self.nodes[node].junction { self.junction_title(node, skip) } else { self.place_name(node, &IN_SENTENCE, skip) }
    }

    /// What a street is called: the name the network gives it, or else the title of `street`, the street as it stands.
    pub(super) fn edge_title(&self, edge: usize, street: &Street) -> Said {
        self.edges[edge].name.as_ref().map_or_else(|| street.title(), |name| named_said(name))
    }

    /// Where a street runs: from one place to another, or through the city where neither end is a junction.
    pub(super) fn edge_ends(&self, edge: usize) -> Said {
        let e = &self.edges[edge];
        if !self.nodes[e.a].junction && !self.nodes[e.b].junction {
            Said::new("city-edge-through")
        } else {
            Said::new("city-edge-between").with("from", Arg::Said(Box::new(self.end_name(e.a)))).with("to", Arg::Said(Box::new(self.end_name(e.b))))
        }
    }

    /// The arms of the junction at `node` as the streets that meet there give them, corners as the node prefers them
    /// and each arm reading its street.
    fn arms_at(&self, node: usize, streets: &BTreeMap<u32, Street>) -> Vec<Arm> {
        let def = &self.nodes[node];
        let mut incident: Vec<(i32, usize)> = self.edges_at(node).into_iter().map(|e| (self.leaving(e, node), e)).collect();
        incident.sort_by_key(|(b, _)| *b);
        let mut bearings: Vec<i32> = incident.iter().map(|(b, _)| *b).collect();
        spread(&mut bearings);
        for (i, b) in bearings.into_iter().enumerate() {
            incident[i].0 = b;
        }
        incident.sort_by_key(|(b, _)| *b);
        let mut arms: Vec<Arm> = incident
            .iter()
            .enumerate()
            .map(|(i, &(b, e))| {
                let mut arm = Arm::new(i as u32 + 1, b, 0);
                arm.edge = e as u32 + 1;
                arm.corner_mm = def.corner_mm;
                arm.section = streets.get(&arm.edge).map(|s| seen_from(self, e, node, s));
                arm.beyond = streets.get(&arm.edge).and_then(|s| beyond_from(self, e, node, s));
                arm.stops = streets.get(&arm.edge).map_or_else(Vec::new, |s| stops_from(self, e, node, s, self.side));
                arm.curb_near = streets.get(&arm.edge).map_or_else(Vec::new, |s| curb_from(self, e, node, s));
                arm
            })
            .collect();
        junction::normalize(&mut arms, 0);
        arms
    }

    /// The state of a junction of `arms`, as first laid out.
    fn state_of(&self, node: usize, arms: Vec<Arm>) -> State {
        let def = &self.nodes[node];
        State {
            label: junction::today(),
            arms,
            control: def.control,
            ring_extra_mm: 0,
            bus: None,
            cycle: None,
            raised: false,
            turbo: None,
            signal_plan: None,
            plans: Vec::new(),
            schedule: Default::default(),
            source: def.source.clone(),
        }
    }

    /// Whether, where side streets stop, the junction at `node` stops exactly the streets that do: of `stops`, the
    /// streets traffic arrives by, each with whether it stops. The editor frees the two arms nearest a straight line,
    /// so it cannot say that a main street turns, or that one street alone goes free.
    pub(super) fn side_streets_stop(&self, node: usize, stops: &[(usize, bool)]) -> bool {
        let streets = self.edges_at(node).into_iter().map(|e| (e as u32 + 1, self.edges[e].section.clone())).collect();
        let state = State { control: PRIORITY, ..self.state_of(node, self.arms_at(node, &streets)) };
        stops.iter().all(|&(edge, stop)| {
            let arm = state.arms.iter().position(|a| a.edge == edge as u32 + 1);
            arm.is_some_and(|arm| stop == (junction::read_model::control_role(&state, arm) == "stop"))
        })
    }

    /// The junction at `node` as first laid out from `arms`, their corners tuned.
    fn tuned(&self, node: usize, mut arms: Vec<Arm>) -> State {
        tune_corners(&mut arms, self.nodes[node].control, self.nodes[node].corner_mm);
        self.state_of(node, arms)
    }

    /// Whether the junction editor can draw `state`.
    fn draws(state: &State, region: usize) -> bool {
        Junction::from_city(junction::unlabelled(), state, state, region).is_some()
    }

    /// A junction as first laid out, from the streets that meet there, its corners tuned.
    fn generate(&self, node: usize, streets: &BTreeMap<u32, Street>) -> State {
        let mut s = self.tuned(node, self.arms_at(node, streets));
        forget_streets(&mut s);
        s
    }

    /// The junction at `node` as a build before `SIGNS_READ_SINCE` first laid it out, an all-way stop; None where it is
    /// one now, or has signals.
    fn before_signs(&self, node: usize, streets: &BTreeMap<u32, Street>) -> Option<State> {
        let def = &self.nodes[node];
        if matches!(def.control, ALL_WAY_STOP | SIGNAL) {
            return None;
        }
        let mut arms = self.arms_at(node, streets);
        tune_corners(&mut arms, ALL_WAY_STOP, def.corner_mm);
        let mut state = State { control: ALL_WAY_STOP, ..self.state_of(node, arms) };
        forget_streets(&mut state);
        Some(state)
    }

    /// Whether a saved junction can stand for this node: the same streets, with
    /// every index and length inside what the editor allows.
    fn junction_fits(&self, s: &State, node: usize) -> bool {
        use crate::junction::model::turbo::{BLOCKS, LAYOUTS};
        use crate::junction::model::{
            APPROACH_MAX_MM, APPROACH_MIN_MM, APPROACHES, BEARING_STEP, CONTROLS, CYCLE_MAX_MM, CYCLE_MIN_MM, MAX_CORNER_MM, MAX_CROSSING_MM, MAX_RING_MM,
            MAX_SETBACK_MM, MIN_CORNER_MM, MIN_CROSSING_MM, MIN_SETBACK_MM, RULES, STOPS,
        };
        let mut want: Vec<u32> = self.edges_at(node).iter().map(|&e| e as u32 + 1).collect();
        let mut have: Vec<u32> = s.arms.iter().map(|a| a.edge).collect();
        want.sort_unstable();
        have.sort_unstable();
        let mut uids: Vec<u32> = s.arms.iter().map(|a| a.uid).collect();
        uids.sort_unstable();
        uids.dedup();
        want == have
            && uids.len() == s.arms.len()
            && uids.first().is_some_and(|&u| u != 0)
            && s.control < CONTROLS.len()
            && (0..=MAX_RING_MM).contains(&s.ring_extra_mm)
            && s.cycle.is_none_or(|c| (CYCLE_MIN_MM..=CYCLE_MAX_MM).contains(&c))
            && s.turbo.as_ref().is_none_or(|t| {
                t.layout < LAYOUTS.len() && t.size < BLOCKS.len() && t.main.len() == 2 && t.main[0] != t.main[1] && t.main.iter().all(|u| uids.contains(u))
            })
            && s.arms.iter().all(|a| {
                a.bearing % BEARING_STEP == 0
                    && (0..360).contains(&a.bearing)
                    && (MIN_CORNER_MM..=MAX_CORNER_MM).contains(&a.corner_mm)
                    && a.offset_mm.abs() <= 30_000
                    && a.approach < APPROACHES.len()
                    && (APPROACH_MIN_MM..=APPROACH_MAX_MM).contains(&a.approach_mm)
                    && a.stop < STOPS.len()
                    && a.rule < RULES.len()
                    && a.crossing
                        .is_none_or(|c| (MIN_SETBACK_MM..=MAX_SETBACK_MM).contains(&c.setback_mm) && (MIN_CROSSING_MM..=MAX_CROSSING_MM).contains(&c.width_mm))
            })
    }
}

#[cfg(test)]
thread_local! {
    /// How many junctions have had their corners tuned on this thread (tests only).
    static TUNED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Gives each corner the radius nearest `preferred` that leaves its sidewalk
/// and keeps its turn slow. Streets differ in the pavement they have beside
/// the curb, so one radius does not suit every corner of a junction. A corner
/// nothing suits keeps `preferred`.
fn tune_corners(arms: &mut [Arm], control: usize, preferred: i32) {
    #[cfg(test)]
    TUNED.with(|t| t.set(t.get() + 1));
    use crate::junction::model::{MAX_CORNER_MM, MIN_CORNER_MM, RING_STEP_MM};
    use crate::standards::model::with_built_in;
    let state = |arms: &[Arm]| State {
        label: junction::unlabelled(),
        arms: arms.to_vec(),
        control,
        ring_extra_mm: 0,
        bus: None,
        cycle: None,
        raised: false,
        turbo: None,
        signal_plan: None,
        plans: Vec::new(),
        schedule: Default::default(),
        source: Vec::new(),
    };
    // The map's junctions are laid out by the built-in figures, whatever the profile: else changing it would change what
    // was imported, and with it which designs count as edited.
    let suits = |s: &State, uid: u32| {
        with_built_in(|| {
            // `from_city` wants a name for the junction; `unlabelled()` is a throwaway here, nothing shows it.
            Junction::from_city(junction::unlabelled(), s, s, 0).is_some_and(|j| j.view().corners.iter().any(|c| c.uid == uid && c.ok && !c.fast))
        })
    };
    let mut radii: Vec<i32> = (MIN_CORNER_MM..=MAX_CORNER_MM).step_by(RING_STEP_MM as usize).collect();
    radii.sort_by_key(|r| ((r - preferred).abs(), *r));
    for i in 0..arms.len() {
        let uid = arms[i].uid;
        let found = radii.iter().any(|&r| {
            arms[i].corner_mm = r;
            suits(&state(arms), uid)
        });
        if !found {
            arms[i].corner_mm = preferred;
        }
    }
}

fn forget_streets(s: &mut State) {
    for a in &mut s.arms {
        a.section = None;
        a.beyond = None;
        a.stops.clear();
        a.curb_near.clear();
    }
}

/// The importer version since which a junction without signals has the control its stop signs say. Before it, every one
/// was an all-way stop.
const SIGNS_READ_SINCE: u32 = 17;

/// The importer version since which a junction lies in the middle of its streets' ends. A street runs between its
/// junctions' points, so nearly every one changed length a little then.
const POINTS_MOVED_SINCE: u32 = 18;

/// The most a street's length may have changed with those points and still be the same road. Of the streets of three
/// cities 1 in 4 changed by more than `LENGTH_TOLERANCE_MM`, and fewer than 1 in 100 by more than this.
const POINTS_MOVED_MM: i32 = 10_000;

/// Takes a street drawn before the junctions' points moved as drawn on the road as it lies now. What is on it stays as
/// far from the end it is measured from: how much of the change was at that end is not known.
fn follow_points(street: &mut Street, frame: ZoneFrame) {
    if let Some(drawn) = street.length_mm
        && street.from_end == frame.from_end
        && (drawn - frame.length_mm).abs() <= POINTS_MOVED_MM
    {
        street.length_mm = Some(frame.length_mm);
    }
}

fn same_junction(a: &State, b: &State) -> bool {
    State { label: junction::unlabelled(), ..a.clone() } == State { label: junction::unlabelled(), ..b.clone() }
}

/// The street an arm reads: the city's street as seen looking out from `node`, the zone at that end as its one
/// section (a street with no zones is read whole).
fn seen_from(layout: &Layout, edge: usize, node: usize, street: &Street) -> Street {
    let at_first = layout.edges[edge].a == node;
    let end = street.at_end(at_first);
    if at_first { end } else { end.reversed() }
}

/// What lies across the first boundary of the zone at the end of `edge` that meets `node`, for the arm that reads it.
fn beyond_from(layout: &Layout, edge: usize, node: usize, street: &Street) -> Option<Beyond> {
    street.beyond(layout.edges[edge].a == node, layout.zone_frame(edge))
}

/// The curbside uses in the end zone of `edge` that meets `node`, for the arm that reads them.
fn curb_from(layout: &Layout, edge: usize, node: usize, street: &Street) -> Vec<EndUse> {
    street.end_uses(layout.edges[edge].a == node, layout.zone_frame(edge))
}

/// The transit stops in the end zone of `edge` that meets `node`, for the arm that reads them.
/// The street is read under the side of the road of `driving`, as the junction reads it.
fn stops_from(layout: &Layout, edge: usize, node: usize, street: &Street, driving: Side) -> Vec<EndStop> {
    street.end_stops(layout.edges[edge].a == node, layout.zone_frame(edge), driving)
}

/// The arm of `street`'s end among a junction's `arms`. A street that leaves and returns to the same junction has one
/// arm there (`edges_at` lists it once), read at its first end: its last end has no arm, so no reach.
fn arm_at_end(arms: &[Arm], edge: u32, first_end: bool, loops: bool) -> Option<&Arm> {
    if loops && !first_end { None } else { arms.iter().find(|a| a.edge == edge) }
}

#[cfg(any(test, feature = "testing"))]
impl Default for City {
    fn default() -> Self {
        City::new()
    }
}

impl City {
    /// The hand-made city the tests are written against, as first laid out: every street a sample, every
    /// junction generated from the streets that meet there. It is not part of the app.
    #[cfg(any(test, feature = "testing"))]
    pub fn new() -> City {
        City::on(Layout::sample())
    }

    /// The same for any network.
    pub fn on(mut layout: Layout) -> City {
        let today_streets: BTreeMap<u32, Street> = layout.edges.iter().enumerate().map(|(i, e)| (i as u32 + 1, e.section.clone())).collect();
        let region = REGIONS.iter().position(|r| r.drive_side == layout.side).unwrap_or(0);
        let mut today_junctions: BTreeMap<u32, OnceCell<State>> = BTreeMap::new();
        for n in 0..layout.nodes.len() {
            if !layout.nodes[n].junction {
                continue;
            }
            // A meeting the junction editor cannot draw (every road leaving to one side, say) is left as
            // a plain connection of streets. Nearly every meeting can be drawn with its corners as the node
            // prefers them, and that is all it takes to know it is a junction; the corners are tuned when the
            // junction is first asked for. One that cannot is asked again with its corners tuned, since a radius that
            // fits can make it drawable, and is then kept tuned. (The other way round, a meeting drawn as the node
            // prefers but not once tuned, stays a junction the editor then cannot open, where the city once made it
            // a plain connection; no real extract has one, but none of them drives on the left.)
            let state = layout.state_of(n, layout.arms_at(n, &today_streets));
            if Layout::draws(&state, region) {
                today_junctions.insert(node_uid(n), OnceCell::new());
            } else {
                let mut state = layout.tuned(n, state.arms);
                if Layout::draws(&state, region) {
                    forget_streets(&mut state);
                    today_junctions.insert(node_uid(n), OnceCell::from(state));
                } else {
                    layout.nodes[n].junction = false;
                }
            }
        }
        let street_keys = alone(layout.edge_keys());
        let junction_keys = alone((0..layout.nodes.len()).map(|n| layout.nodes[n].junction.then(|| layout.node_key(n)).flatten()).collect());
        City {
            layout,
            streets: today_streets.clone(),
            edited_junctions: BTreeMap::new(),
            today_streets,
            today_junctions,
            street_keys,
            junction_keys,
            took_streets: BTreeMap::new(),
            took_junctions: BTreeMap::new(),
            street_scenarios: BTreeMap::new(),
            junction_scenarios: BTreeMap::new(),
            street_claims: BTreeMap::new(),
            junction_claims: BTreeMap::new(),
        }
    }

    /// The hand-made city with `edits` applied. It is not part of the app.
    #[cfg(test)]
    pub fn load(edits: &Edits) -> City {
        City::load_on(Layout::sample(), edits)
    }

    /// The city of any network with the resident's `edits` applied: each edit goes to the place with its key, or
    /// failing that the one made from the same OpenStreetMap ids, and what no place takes, or what a place no
    /// longer fits, is left as first laid out. Not an error: the records stay in the document.
    pub fn load_on(layout: Layout, edits: &Edits) -> City {
        let mut city = City::on(layout);
        city.apply_streets(edits);
        city.apply_junctions(edits);
        city
    }

    fn apply_streets(&mut self, edits: &Edits) {
        let places: Vec<Ids> = (0..self.layout.edges.len()).map(|e| self.layout.street_ids(e, self.street_keys[e].clone())).collect();
        let records: Vec<(&String, &StreetRecord)> = edits.streets.iter().filter(|(_, r)| !is_stale_record(*r)).collect();
        let ids: Vec<Ids> = records.iter().map(|(k, r)| Ids::from_street_record(k, r)).collect();
        for (e, taken) in assign(&places, &ids).into_iter().enumerate() {
            let Some(ri) = taken else { continue };
            let uid = e as u32 + 1;
            let (key, record) = records[ri];
            if self.takes_street(uid, &record.street) {
                let mut street = read_street(&self.today_streets[&uid], &record.street);
                let mut scenarios = record.scenarios.clone();
                // of another key it may be another piece of the road
                if record.import.is_some_and(|i| i < POINTS_MOVED_SINCE)
                    && self.street_keys[e].as_ref() == Some(key)
                    && let Some(frame) = self.layout.zone_frame(e)
                {
                    std::iter::once(&mut street).chain(scenarios.designs_mut()).for_each(|design| follow_points(design, frame));
                }
                self.streets.insert(uid, street);
                self.took_streets.insert(uid, key.clone());
                if !scenarios.is_empty() {
                    self.street_scenarios.insert(uid, scenarios);
                }
                if let Some(claims) = &record.claims {
                    self.street_claims.insert(uid, claims.clone());
                }
            }
        }
    }

    fn apply_junctions(&mut self, edits: &Edits) {
        let nodes: Vec<usize> = (0..self.layout.nodes.len()).filter(|&n| self.layout.nodes[n].junction).collect();
        let places: Vec<Ids> = nodes.iter().map(|&n| self.layout.junction_ids(n, self.junction_keys[n].clone())).collect();
        let records: Vec<(&String, &JunctionRecord)> = edits.junctions.iter().filter(|(_, r)| !is_stale_record(*r)).collect();
        let ids: Vec<Ids> = records.iter().map(|(k, r)| Ids::from_junction_record(k, r)).collect();
        for (i, taken) in assign(&places, &ids).into_iter().enumerate() {
            let Some(ri) = taken else { continue };
            let n = nodes[i];
            let record = records[ri].1;
            let mut state = record.state.clone();
            // each arm goes back on the street at the junction it was kept with, now where it stands in the city
            let on_streets = state.arms.iter_mut().all(|arm| {
                let Some(e) = record.arm_streets.get(&arm.uid).and_then(|street| self.arm_street(n, street)) else { return false };
                arm.edge = e as u32 + 1;
                true
            });
            if on_streets && self.layout.junction_fits(&state, n) {
                let uid = node_uid(n);
                let mut state = self.read_state(n, state);
                let mut scenarios = record.scenarios.clone();
                if record.import.is_some_and(|i| i < SIGNS_READ_SINCE) {
                    self.follow_signs(n, &mut state, &mut scenarios);
                }
                self.edited_junctions.insert(uid, state);
                self.took_junctions.insert(uid, records[ri].0.clone());
                if !scenarios.is_empty() {
                    self.junction_scenarios.insert(uid, scenarios);
                }
                if let Some(claims) = &record.claims {
                    self.junction_claims.insert(uid, claims.clone());
                }
            }
        }
    }

    /// Makes a junction kept before stop signs were read today's, where it is the all-way stop every one was first laid
    /// out as then: nobody chose it. So is each scenario still the same as it. Beside a baseline a person changed, a
    /// scenario stays as it is: what it says differs from that baseline is theirs.
    fn follow_signs(&self, node: usize, state: &mut State, scenarios: &mut Scenarios<State>) {
        if state.control != ALL_WAY_STOP {
            return;
        }
        let Some(before) = self.layout.before_signs(node, &self.today_streets).filter(|before| same_junction(state, before)) else { return };
        let Some(today) = self.today_junction(node_uid(node)).cloned() else { return };
        // a scenario's arms are kept with no street
        let as_kept = |s: &State| {
            let mut s = s.clone();
            s.arms.iter_mut().for_each(|a| a.edge = 0);
            s
        };
        let (kept_before, kept_today) = (as_kept(&before), as_kept(&today));
        for design in scenarios.designs_mut() {
            if same_junction(&self.read_state(node, design.clone()), &kept_before) {
                *design = kept_today.clone();
            }
        }
        *state = self.read_state(node, today);
    }

    /// Which of the streets at the junction at `node` is the one a record's arm names: the one with its key, or
    /// failing that the only one made from one of its ways that leaves the junction the same way. None when no
    /// street, or more than one, is.
    fn arm_street(&self, node: usize, street: &ArmStreet) -> Option<usize> {
        let at = self.layout.edges_at(node);
        if let Some(key) = &street.key {
            let mut exact = at.iter().copied().filter(|&e| self.street_keys[e].as_ref() == Some(key));
            if let (Some(e), None) = (exact.next(), exact.next()) {
                return Some(e);
            }
        }
        let mut near = at.iter().copied().filter(|&e| {
            !super::keys::ids(&self.layout.edges[e].section.source).is_disjoint(&street.ways)
                && degrees_apart(self.layout.leaving_deg(e, node).round() as i32, street.leaving) < SAME_WAY_DEG
        });
        match (near.next(), near.next()) {
            (Some(e), None) => Some(e),
            _ => None,
        }
    }

    /// The key and the record to keep for street `edge` as it now stands; None where the street has no key, or one
    /// another place shares, so that what is written is always what comes back. Unstamped (`import` is None):
    /// `CityStore` alone stamps what it writes, with the importer of the network it holds.
    pub fn street_record(&self, edge: u32) -> Option<(String, StreetRecord)> {
        let e = self.edge_index(edge)?;
        let key = self.street_keys[e].clone()?;
        let ids = self.layout.street_ids(e, None);
        let street = recorded_street(self.today_streets.get(&edge)?, self.streets.get(&edge)?.clone());
        Some((
            key,
            StreetRecord {
                ways: ids.ways,
                nodes: ids.nodes,
                leaving: ids.leaving,
                street,
                scenarios: self.street_scenarios.get(&edge).cloned().unwrap_or_default(),
                claims: self.street_claims.get(&edge).cloned(),
                import: None,
            },
        ))
    }

    /// The junction at `uid` as first laid out, made now if it was not yet. None for a node that is no junction.
    fn today_junction(&self, uid: u32) -> Option<&State> {
        let node = self.node_index(uid)?;
        Some(self.today_junctions.get(&uid)?.get_or_init(|| self.layout.generate(node, &self.today_streets)))
    }

    /// Every junction as it now stands, by uid (tests only: it makes them all).
    #[cfg(test)]
    fn all_junctions(&self) -> Vec<(u32, &State)> {
        self.today_junctions.keys().map(|&uid| (uid, self.junction(uid).expect("a junction has a state"))).collect()
    }

    /// The junction at `uid` to change in place, as it now stands (tests only).
    #[cfg(test)]
    fn junction_mut(&mut self, uid: u32) -> Option<&mut State> {
        let today = self.today_junction(uid)?.clone();
        Some(self.edited_junctions.entry(uid).or_insert(today))
    }

    /// The junction at `uid` as it now stands: as edited, or else as first laid out.
    fn junction(&self, uid: u32) -> Option<&State> {
        self.edited_junctions.get(&uid).map_or_else(|| self.today_junction(uid), Some)
    }

    /// The key and the record to keep for the junction at `node` as it now stands; None where it has no key of its
    /// own, or an arm's street could not be found again from what the record says of it.
    /// Unstamped, as `street_record` is.
    pub fn junction_record(&self, node: u32) -> Option<(String, JunctionRecord)> {
        let n = self.node_index(node).filter(|&n| self.layout.nodes[n].junction)?;
        let key = self.junction_keys[n].clone()?;
        let mut state = self.junction(node)?.clone();
        let mut arm_streets = BTreeMap::new();
        for arm in &mut state.arms {
            let e = self.edge_index(arm.edge)?;
            let ways = super::keys::ids(&self.layout.edges[e].section.source);
            let street = ArmStreet { key: self.street_keys[e].clone(), ways, leaving: self.layout.leaving_deg(e, n).round() as i32 % 360 };
            // the arm must find this street again, and no other, when the record is read
            if self.arm_street(n, &street) != Some(e) {
                return None;
            }
            arm_streets.insert(arm.uid, street);
            arm.edge = 0;
        }
        let scenarios = self.junction_scenarios.get(&node).cloned().unwrap_or_default();
        let claims = self.junction_claims.get(&node).cloned();
        Some((key, JunctionRecord { nodes: self.layout.junction_ids(n, None).nodes, state, arm_streets, scenarios, claims, import: None }))
    }

    /// The scenarios of street `edge`, as its record keeps them (none where it keeps none).
    pub fn street_scenarios(&self, edge: u32) -> Option<&Scenarios<Street>> {
        self.street_scenarios.get(&edge)
    }

    /// The same for the junction at `node` (each arm's `edge` 0, as the record keeps it).
    pub fn junction_scenarios(&self, node: u32) -> Option<&Scenarios<State>> {
        self.junction_scenarios.get(&node)
    }

    /// The claims chosen for street `edge`'s baseline (`scenario` None) or for one of its scenarios; none where none
    /// were chosen.
    pub fn street_claims(&self, edge: u32, scenario: Option<u32>) -> Option<Choice> {
        match scenario {
            None => self.street_claims.get(&edge).cloned(),
            Some(id) => self.street_scenarios.get(&edge)?.get(id)?.claims.clone(),
        }
    }

    /// The same for the junction at `node`.
    pub fn junction_claims(&self, node: u32, scenario: Option<u32>) -> Option<Choice> {
        match scenario {
            None => self.junction_claims.get(&node).cloned(),
            Some(id) => self.junction_scenarios.get(&node)?.get(id)?.claims.clone(),
        }
    }

    /// Keeps `claims` as those chosen for street `edge`'s baseline or one of its scenarios. False, changing nothing,
    /// where the street took no record (its baseline is unedited, so it offers no claim) or has no such scenario.
    pub fn set_street_claims(&mut self, edge: u32, scenario: Option<u32>, claims: Option<Choice>) -> bool {
        match scenario {
            None if self.took_streets.contains_key(&edge) => set_or_clear(&mut self.street_claims, edge, claims),
            None => false,
            Some(id) => self.street_scenarios.get_mut(&edge).is_some_and(|s| s.set_claims(id, claims).is_ok()),
        }
    }

    /// The same for the junction at `node`.
    pub fn set_junction_claims(&mut self, node: u32, scenario: Option<u32>, claims: Option<Choice>) -> bool {
        match scenario {
            None if self.took_junctions.contains_key(&node) => set_or_clear(&mut self.junction_claims, node, claims),
            None => false,
            Some(id) => self.junction_scenarios.get_mut(&node).is_some_and(|s| s.set_claims(id, claims).is_ok()),
        }
    }

    /// `street` as scenario design of street `edge` is kept: None where the street could not take it as its own
    /// state (`keep_street`); its speed, as the record's, left undecided where it is the road's.
    pub fn street_design(&self, edge: u32, street: Street) -> Option<Street> {
        self.takes_street(edge, &street).then(|| recorded_street(&self.today_streets[&edge], street))
    }

    /// `state` as scenario design of the junction at `node` is kept: None where the junction could not take it as its
    /// own (`keep_junction`) or an arm is not one of the junction's as it now stands (the record names the streets
    /// of those arms only); each arm's `edge` 0.
    pub fn junction_design(&self, node: u32, mut state: State) -> Option<State> {
        let n = self.node_index(node).filter(|&n| self.layout.nodes[n].junction)?;
        let arms: Vec<u32> = self.junction(node)?.arms.iter().map(|a| a.uid).collect();
        if !self.layout.junction_fits(&state, n) || state.arms.iter().any(|a| !arms.contains(&a.uid)) {
            return None;
        }
        state.arms.iter_mut().for_each(|a| a.edge = 0);
        Some(state)
    }

    /// The key of the record street `edge` took its edit from when the city was loaded, if it took one. When the
    /// street is written under a key of its own that differs (the record was found by its ids), that record is
    /// the one it replaces.
    pub fn took_street(&self, edge: u32) -> Option<&str> {
        self.took_streets.get(&edge).map(String::as_str)
    }

    /// The same for the junction at `node`.
    pub fn took_junction(&self, node: u32) -> Option<&str> {
        self.took_junctions.get(&node).map(String::as_str)
    }

    /// How long street `edge` is, as the editor places things along it; none where it has no frame to measure in.
    pub fn street_length_mm(&self, edge: u32) -> Option<i32> {
        Some(self.layout.zone_frame(self.edge_index(edge)?)?.length_mm)
    }

    /// The key street `edge` is kept under; None where it has none of its own.
    pub fn street_key(&self, edge: u32) -> Option<String> {
        self.street_keys[self.edge_index(edge)?].clone()
    }

    /// The same for the junction at `node`.
    pub fn junction_key(&self, node: u32) -> Option<String> {
        self.junction_keys[self.node_index(node)?].clone()
    }

    /// The street kept under `key`: the inverse of `street_key`.
    pub fn street_uid(&self, key: &str) -> Option<u32> {
        self.street_keys.iter().position(|k| k.as_deref() == Some(key)).map(|e| e as u32 + 1)
    }

    /// The junction kept under `key`: the inverse of `junction_key`.
    pub fn junction_uid(&self, key: &str) -> Option<u32> {
        self.junction_keys.iter().position(|k| k.as_deref() == Some(key)).map(node_uid)
    }

    /// What the place kept under `key` (a street or a junction) is called, as `view` names it, without making the
    /// view. None where the city has no such place.
    pub fn place_name(&self, key: &str) -> Option<Said> {
        if let Some(uid) = self.street_uid(key) {
            return Some(self.layout.edge_title(uid as usize - 1, &self.streets[&uid]));
        }
        let node = self.junction_keys.iter().position(|k| k.as_deref() == Some(key))?;
        Some(self.layout.node_name(node))
    }

    /// Every distinct scenario name across the city's places, trimmed, the first spelling of each name (ignoring
    /// case) kept, sorted ignoring case.
    pub fn scenario_names(&self) -> Vec<String> {
        let names = self
            .street_scenarios
            .values()
            .flat_map(|s| s.iter().map(|s| s.name.trim()))
            .chain(self.junction_scenarios.values().flat_map(|s| s.iter().map(|s| s.name.trim())));
        let mut seen = std::collections::BTreeSet::new();
        let mut kept: Vec<String> = names.filter(|n| seen.insert(n.to_lowercase())).map(str::to_string).collect();
        kept.sort_by_key(|n| n.to_lowercase());
        kept
    }

    /// Whether the place kept under `key` (a street or a junction) has a scenario called `name`.
    pub fn has_scenario(&self, key: &str, name: &str) -> bool {
        let street = self.street_uid(key).and_then(|uid| self.street_scenarios.get(&uid)).is_some_and(|s| named(s, name).is_some());
        street || self.junction_uid(key).and_then(|uid| self.junction_scenarios.get(&uid)).is_some_and(|s| named(s, name).is_some())
    }

    /// The id of the scenario of street `edge` called `name` (trimmed, ignoring case).
    pub fn street_scenario_named(&self, edge: u32, name: &str) -> Option<u32> {
        named(self.street_scenarios.get(&edge)?, name).map(|s| s.id)
    }

    /// The id of the scenario of the junction at `node` called `name` (trimmed, ignoring case).
    pub fn junction_scenario_named(&self, node: u32, name: &str) -> Option<u32> {
        named(self.junction_scenarios.get(&node)?, name).map(|s| s.id)
    }

    fn edge_index(&self, uid: u32) -> Option<usize> {
        (uid as usize).checked_sub(1).filter(|&e| e < self.layout.edges.len())
    }

    fn node_index(&self, uid: u32) -> Option<usize> {
        (uid as usize).checked_sub(1).filter(|&n| n < self.layout.nodes.len())
    }

    pub fn junction_name(&self, node: u32) -> Option<Said> {
        self.node_index(node).filter(|&n| self.layout.nodes[n].junction).map(|n| self.layout.node_name(n))
    }

    /// The two ends of a street, first the one the street editor looks from.
    pub fn street_ends(&self, edge: u32) -> Vec<EndView> {
        self.edge_index(edge).map(|e| self.layout.end_views(e)).unwrap_or_default()
    }

    /// The centreline of a street, in layout millimetres: its own shape, or the straight line between its ends.
    pub fn street_shape(&self, edge: u32) -> Option<Vec<[i32; 2]>> {
        let e = self.edge_index(edge)?;
        Some(self.layout.shape_of(e).into_iter().map(|(x, y)| [x, y]).collect())
    }

    /// Where the layout's origin lies in the network it was made from (`CityView::origin_m`), without drawing the city.
    pub fn origin_m(&self) -> Option<[f64; 2]> {
        self.layout.origin_m.map(|(x, y)| [x, y])
    }

    /// Where the point `x_m`, `y_m` of the network's frame (metres east and north) falls along street `edge`, in
    /// millimetres from node `a` along `street_shape`: that of the nearest point of the centreline. Not clamped:
    /// beyond an end it is negative or over the street's length, measured along the end segment's line. None for a
    /// city on no network, a street not in the city and a centreline of no length.
    pub fn along_street_mm(&self, edge: u32, x_m: f64, y_m: f64) -> Option<i64> {
        let (origin_x, origin_y) = self.layout.origin_m?;
        along_mm(&self.layout.shape_of(self.edge_index(edge)?), ((x_m - origin_x) * 1000.0, (origin_y - y_m) * 1000.0))
    }

    /// What the junctions say of the two ends of a street, node `a` first: whether the end is a junction, whether it
    /// has a pedestrian crossing on this street's arm, and, for a street with transit stops, how far the junction
    /// reaches along it; and whether the end is cut by the area's box (no OpenStreetMap node, as `zone_frame` reads
    /// it). A plain connection, a map edge and a street not in the city are no junction and have neither of the
    /// others.
    pub fn street_end_infos(&self, edge: u32, region: usize) -> [EndInfo; 2] {
        self.street_end_infos_of(edge, region, false)
    }

    /// `street_end_infos` read from the junctions and streets as imported (`today`) or as edited.
    fn street_end_infos_of(&self, edge: u32, region: usize, today: bool) -> [EndInfo; 2] {
        let streets = if today { &self.today_streets } else { &self.streets };
        let Some(e) = self.edge_index(edge) else { return [EndInfo::default(); 2] };
        let has_stops = streets.get(&edge).is_some_and(|s| !s.stops.is_empty());
        let (a, b) = (self.layout.edges[e].a, self.layout.edges[e].b);
        let at = |n: usize, first_end: bool| {
            let arm_state = self.layout.nodes[n]
                .junction
                .then(|| if today { self.today_junction(node_uid(n)) } else { self.junction(node_uid(n)) })
                .flatten()
                .map(|j| (j, arm_at_end(&j.arms, edge, first_end, a == b)));
            let crossing = arm_state.is_some_and(|(_, a)| a.is_some_and(|a| a.crossing.is_some()));
            let reach_mm = match arm_state {
                Some((j, Some(arm))) if has_stops => {
                    let open = self.with_streets_of(streets, n, j, region);
                    crate::junction::model::read_model::arm_reaches(&open, region).into_iter().find(|&(uid, _)| uid == arm.uid).map_or(0, |(_, r)| r)
                }
                _ => 0,
            };
            EndInfo { crossing, reach_mm, junction: self.layout.nodes[n].junction, cut: self.layout.nodes[n].source.is_empty() }
        };
        [at(a, true), at(b, false)]
    }

    /// The street editor on one street of the city.
    pub fn street_editor(&self, edge: u32, region: usize) -> Option<Editor> {
        self.street_editor_of(edge, region, false)
    }

    /// The street editor on one street of the city with scenario `scenario`'s design (`None`: the baseline, as
    /// `street_editor`). None where the street has no such scenario.
    pub fn street_editor_in(&self, edge: u32, region: usize, scenario: Option<u32>) -> Option<Editor> {
        let Some(id) = scenario else { return self.street_editor(edge, region) };
        let design = &self.street_scenarios.get(&edge)?.get(id)?.design;
        // read as the baseline is (`read_street`), and drawn on the streets as they now stand
        let street = read_street(self.today_streets.get(&edge)?, design);
        self.street_editor_on(edge, region, &street, false)
    }

    /// The street editor on one street as it was imported: its view is the "before" of `street_editor`'s.
    pub fn street_editor_today(&self, edge: u32, region: usize) -> Option<Editor> {
        self.street_editor_of(edge, region, true)
    }

    fn street_editor_of(&self, edge: u32, region: usize, today: bool) -> Option<Editor> {
        let streets = if today { &self.today_streets } else { &self.streets };
        self.street_editor_on(edge, region, streets.get(&edge)?, today)
    }

    /// The street editor on `street` at `edge`: its "before" the street as imported, in the street's frame, with what
    /// the junctions at its ends say, read from the city as imported (`today`) or as edited.
    fn street_editor_on(&self, edge: u32, region: usize, street: &Street, today: bool) -> Option<Editor> {
        let frame = self.layout.zone_frame(self.edge_index(edge)?);
        let editor = Editor::from_street(self.today_streets.get(&edge)?, street, region);
        Some(editor.with_frame(frame).with_ends(self.street_end_infos_of(edge, region, today)))
    }

    /// Whether street `edge` takes `street` as its state, as a record's or the editor's: it has the room the street
    /// was made for (the class is not compared: an edit changes it, a street made pedestrian, say) and it is sound.
    /// The one rule for the baseline and its scenarios, kept, loaded or written.
    fn takes_street(&self, edge: u32, street: &Street) -> bool {
        self.has_room_of(edge, street.row_mm) && street.is_sound()
    }

    /// Whether a street saved with this room is the one at `edge`: it has that room now, or had it when it was
    /// laid out by an earlier importer. The room it has now is taken first, and an edit is never rewritten for it.
    fn has_room_of(&self, edge: u32, row_mm: i32) -> bool {
        let legacy = (edge as usize).checked_sub(1).and_then(|i| self.layout.edges.get(i)).is_some_and(|e| e.legacy_rows_mm.contains(&row_mm));
        self.today_streets.get(&edge).is_some_and(|t| t.row_mm == row_mm) || legacy
    }

    /// Keeps what the street editor has made of a street.
    pub fn keep_street(&mut self, edge: u32, street: Street) -> bool {
        let ok = self.takes_street(edge, &street);
        if ok {
            // a street taken by the width it had keeps it, so that its pieces and its width agree; it is found by it
            // at every import (`legacy_rows_mm`), and Start over gives it the width it has now
            self.streets.insert(edge, street);
        }
        ok
    }

    fn with_streets(&self, node: usize, s: &State, region: usize) -> State {
        self.with_streets_of(&self.streets, node, s, region)
    }

    /// The junction `s` with the streets it reads, their stops under the side of the road `region` drives on.
    fn with_streets_of(&self, streets: &BTreeMap<u32, Street>, node: usize, s: &State, region: usize) -> State {
        let driving = REGIONS[region.min(REGIONS.len() - 1)].drive_side;
        let mut s = s.clone();
        for a in &mut s.arms {
            let edge = a.edge;
            let street = self.edge_index(edge).and_then(|e| streets.get(&edge).map(|st| (e, st)));
            a.section = street.map(|(e, st)| seen_from(&self.layout, e, node, st));
            a.beyond = street.and_then(|(e, st)| beyond_from(&self.layout, e, node, st));
            a.stops = street.map_or_else(Vec::new, |(e, st)| stops_from(&self.layout, e, node, st, driving));
            a.curb_near = street.map_or_else(Vec::new, |(e, st)| curb_from(&self.layout, e, node, st));
        }
        s
    }

    /// The checks a junction fails as the city first laid it out, by id. A real city's streets
    /// fall short of the rules as they stand; only what a change adds is flagged.
    fn failing_today(&self, node: u32, region: usize) -> Vec<&'static str> {
        let Some(n) = self.node_index(node) else { return Vec::new() };
        let Some(state) = self.today_junction(node) else { return Vec::new() };
        let today = self.with_streets_of(&self.today_streets, n, state, region);
        Junction::from_city(junction::unlabelled(), &today, &today, region)
            .map_or_else(Vec::new, |j| j.view().checks.iter().filter(|c| !c.ok).map(|c| c.id).collect())
    }

    /// The junction editor on one junction of the city, reading the streets as
    /// they now stand. None when it cannot be drawn with them.
    pub fn junction_editor(&self, node: u32, region: usize) -> Option<Junction> {
        let n = self.node_index(node).filter(|&n| self.layout.nodes[n].junction)?;
        let today = self.with_streets(n, self.today_junction(node)?, region);
        let now = self.with_streets(n, self.junction(node)?, region);
        Junction::from_city(self.layout.node_name(n), &today, &now, region)
    }

    /// The junction editor on one junction of the city with scenario `scenario`'s design (`None`: the baseline, as
    /// `junction_editor`), reading the streets as they now stand. None where the junction has no such scenario, an
    /// arm of it is not one of the junction's or it cannot be drawn.
    pub fn junction_editor_in(&self, node: u32, region: usize, scenario: Option<u32>) -> Option<Junction> {
        let Some(id) = scenario else { return self.junction_editor(node, region) };
        let n = self.node_index(node).filter(|&n| self.layout.nodes[n].junction)?;
        let baseline = self.junction(node)?;
        let mut state = self.junction_scenarios.get(&node)?.get(id)?.design.clone();
        // each arm stands on the street its uid's arm does now
        for arm in &mut state.arms {
            arm.edge = baseline.arms.iter().find(|a| a.uid == arm.uid)?.edge;
        }
        let state = self.read_state(n, state);
        let today = self.with_streets(n, self.today_junction(node)?, region);
        let now = self.with_streets(n, &state, region);
        Junction::from_city(self.layout.node_name(n), &today, &now, region)
    }

    /// The junction editor on one junction as it was imported, reading the streets as imported: its view is the
    /// "before" of `junction_editor`'s. None when it cannot be drawn.
    pub fn junction_editor_today(&self, node: u32, region: usize) -> Option<Junction> {
        let n = self.node_index(node).filter(|&n| self.layout.nodes[n].junction)?;
        let today = self.with_streets_of(&self.today_streets, n, self.today_junction(node)?, region);
        Junction::from_city(self.layout.node_name(n), &today, &today, region)
    }

    /// A junction's state as a record keeps it, read as the junction at `node` (index) has it: made from that node's
    /// OpenStreetMap nodes, its step "Earlier changes". The one rule for the baseline and its scenarios.
    fn read_state(&self, node: usize, state: State) -> State {
        State { source: self.layout.nodes[node].source.clone(), label: junction::earlier(), ..state }
    }

    /// Keeps what the junction editor has made of a junction.
    pub fn keep_junction(&mut self, node: u32, state: State) -> bool {
        let fits = self.node_index(node).filter(|&n| self.layout.nodes[n].junction).is_some_and(|n| self.layout.junction_fits(&state, n));
        if fits {
            self.edited_junctions.insert(node, state);
        }
        fits
    }

    // ---- the map ----------------------------------------------------------

    /// Everything the map draws, and the state of each place.
    pub fn view(&self, region: usize) -> CityView {
        self.view_of(region, None)
    }

    /// `view`, with each street drawn as the design of its scenario called `scenario` (trimmed, ignoring case)
    /// where it has one, and as it is otherwise. Only the streets' drawing changes: the junctions are as `view`'s,
    /// a junction being drawn from `junction_editor_in`. `None` is `view`.
    pub fn view_after(&self, region: usize, scenario: Option<&str>) -> CityView {
        self.view_of(region, scenario)
    }

    /// The street `uid` as drawn with the scenario called `scenario`: its design as `street_editor_in` reads it,
    /// else the street as it is.
    fn street_in(&self, uid: u32, scenario: Option<&str>) -> std::borrow::Cow<'_, Street> {
        let design = scenario.and_then(|name| named(self.street_scenarios.get(&uid)?, name));
        match design {
            Some(s) => std::borrow::Cow::Owned(read_street(&self.today_streets[&uid], &s.design)),
            None => std::borrow::Cow::Borrowed(&self.streets[&uid]),
        }
    }

    fn view_of(&self, region: usize, scenario: Option<&str>) -> CityView {
        let region = region.min(REGIONS.len() - 1);
        let mut nodes = Vec::new();
        let mut edges = Vec::new();
        let trim_at = |n: usize| -> i32 {
            if !self.layout.nodes[n].junction {
                return 0;
            }
            self.layout.edges_at(n).iter().map(|&e| self.today_streets[&(e as u32 + 1)].row_mm / 2).max().unwrap_or(0)
        };
        for (i, e) in self.layout.edges.iter().enumerate() {
            let uid = i as u32 + 1;
            let today = &self.today_streets[&uid];
            let now = &*self.street_in(uid, scenario);
            let editor = Editor::from_street(today, now, region).with_frame(self.layout.zone_frame(i)).with_ends(self.street_end_infos(uid, region));
            let v = editor.view();
            let first = Editor::from_street(today, today, region).view();
            let at_first: Vec<&str> = first.checks.iter().filter(|c| !c.ok).map(|c| c.id).collect();
            let failing: Vec<Said> = v.checks.iter().filter(|c| !c.ok && !at_first.contains(&c.id)).map(|c| c.label.clone()).collect();
            let row = v.row_mm;
            let shape = self.layout.shape_of(i);
            let drawn = map_uses(now, self.layout.zone_frame(i));
            let length = path_mm(&shape).round() as i32;
            let stretches = piece_stretches(now, &zone_breaks(now, self.layout.zone_frame(i)), length, row, v.time_min);
            let calming = drawn.as_ref().map(|m| m.calming.clone()).unwrap_or_default();
            // a street not edited is the same as imported: its stretches and calming are not made twice
            let edited = !now.same_layout(today);
            let (imported, imported_calming) = if !edited {
                (stretches.clone(), calming.clone())
            } else {
                (
                    piece_stretches(today, &zone_breaks(today, self.layout.zone_frame(i)), length, first.row_mm, first.time_min),
                    // the importer gives no calming today: the uses and stops are not laid out for nothing
                    if today.calming.is_empty() { Vec::new() } else { map_uses(today, self.layout.zone_frame(i)).map(|m| m.calming).unwrap_or_default() },
                )
            };
            edges.push(EdgeView {
                uid,
                a: node_uid(e.a),
                b: node_uid(e.b),
                called: self.layout.edge_title(i, now),
                ends: self.layout.edge_ends(i),
                row_mm: row,
                total_mm: v.total_mm,
                length_mm: path_mm(&shape).round() as i32,
                shape_mm: shape.iter().map(|&(x, y)| [x, y]).collect(),
                trim_a_mm: trim_at(e.a),
                trim_b_mm: trim_at(e.b),
                freeway: e.class.is_freeway(),
                class: now.class,
                pieces: v
                    .segments
                    .iter()
                    .map(|s| PieceView { kind: KINDS[s.kind].id, offset_mm: s.x_mm + s.width_mm / 2 - row / 2, width_mm: s.width_mm })
                    .collect(),
                stretches,
                imported,
                edited,
                ok: failing.is_empty(),
                failing,
                zones: now.zones.len().max(1),
                zone_breaks_mm: zone_breaks(now, self.layout.zone_frame(i)),
                zone_bands_mm: zone_bands(now, self.layout.zone_frame(i)),
                curb_count: drawn.as_ref().map_or(0, |m| m.drawn_uses),
                stop_count: drawn.as_ref().map_or(0, |m| m.drawn_stops),
                curb_mm: drawn.as_ref().map(|m| m.uses.clone()).unwrap_or_default(),
                stops_mm: drawn.as_ref().map(|m| m.stops.clone()).unwrap_or_default(),
                calming_mm: calming,
                imported_calming_mm: imported_calming,
            });
        }
        for (i, def) in self.layout.nodes.iter().enumerate() {
            let uid = node_uid(i);
            let mut v = NodeView {
                uid,
                name: self.layout.node_name(i),
                number: if def.junction { self.layout.junction_number(i) as u32 } else { 0 },
                x_mm: def.x_mm,
                y_mm: def.y_mm,
                junction: def.junction,
                radius_mm: trim_at(i),
                control: None,
                arms: 0,
                edited: false,
                ok: true,
                failing: Vec::new(),
            };
            if def.junction {
                if let Some(now) = self.junction(uid) {
                    v.edited = self.edited_junctions.contains_key(&uid) && self.today_junction(uid).is_some_and(|today| !same_junction(now, today));
                    v.arms = now.arms.len();
                    v.control = Some(junction::control_key(now.control));
                }
                match self.junction_editor(uid, region) {
                    Some(j) => {
                        let at_first = self.failing_today(uid, region);
                        v.failing = j.view().checks.iter().filter(|c| !c.ok && !at_first.contains(&c.id)).map(|c| c.label.clone()).collect();
                        v.ok = v.failing.is_empty();
                    }
                    None => {
                        v.ok = false;
                        v.failing = vec![Said::new("city-cannot-draw")];
                    }
                }
            }
            nodes.push(v);
        }
        // A city of no places lies at its origin, not in a box turned inside out.
        let (x0, y0, x1, y1) = if nodes.is_empty() {
            (0, 0, 0, 0)
        } else {
            nodes.iter().fold((i32::MAX, i32::MAX, i32::MIN, i32::MIN), |(x0, y0, x1, y1), n| (x0.min(n.x_mm), y0.min(n.y_mm), x1.max(n.x_mm), y1.max(n.y_mm)))
        };
        let places = nodes.iter().filter(|n| n.junction).count() + edges.len();
        let failing = nodes.iter().filter(|n| !n.ok).count() + edges.iter().filter(|e| !e.ok).count();
        let edited = nodes.iter().filter(|n| n.edited).count() + edges.iter().filter(|e| e.edited).count();
        CityView {
            name: self.layout.name.clone(),
            nodes,
            edges,
            bounds_mm: [x0, y0, x1, y1],
            places,
            failing,
            edited,
            origin_m: self.layout.origin_m.map(|(x, y)| [x, y]),
        }
    }
}

// ---- serialised view ------------------------------------------------------

#[derive(Clone, Serialize)]
pub struct PieceView {
    pub kind: &'static str,
    /// Where the piece's middle lies across the street, to the right of its
    /// axis when looking from the street's first end to its second.
    pub offset_mm: i32,
    pub width_mm: i32,
}

/// A stretch of a street with one layout: its pieces from left to right, at their widths.
#[derive(Clone, Serialize)]
pub struct PieceStretch {
    /// Where it runs, in millimetres from node `a` along `shape_mm`.
    pub from_mm: i32,
    pub to_mm: i32,
    pub pieces: Vec<PieceView>,
}

#[derive(Serialize)]
pub struct EdgeView {
    pub uid: u32,
    pub a: u32,
    pub b: u32,
    /// What the street is called: its own name, or what sort of street it is.
    pub called: Said,
    /// Where it runs: from one place to another, or through the city.
    pub ends: Said,
    pub row_mm: i32,
    pub total_mm: i32,
    pub length_mm: i32,
    /// The street's centreline from node `a` to node `b`, in millimetres: two points or more.
    pub shape_mm: Vec<[i32; 2]>,
    /// How far in from each end the street's details are left out, because
    /// the junction there is drawn over them.
    pub trim_a_mm: i32,
    pub trim_b_mm: i32,
    pub freeway: bool,
    /// The class the street has now (an edit can make it pedestrian).
    pub class: StreetClass,
    pub pieces: Vec<PieceView>,
    /// The pieces of the current design, stretch by stretch: from node `a`, ascending, over the whole length (see
    /// `piece_stretches`).
    pub stretches: Vec<PieceStretch>,
    /// The same of the street as imported from OpenStreetMap: the Before of the report (`City::street_editor_today`).
    pub imported: Vec<PieceStretch>,
    pub edited: bool,
    pub ok: bool,
    pub failing: Vec<Said>,
    /// How many zones the street has: 1 for a street with none.
    pub zones: usize,
    /// Where its zone boundaries lie, in millimetres from node `a` along `shape_mm`, ascending: only those that sit
    /// on this road as they were drawn (see `zone_breaks`).
    pub zone_breaks_mm: Vec<i32>,
    /// Where the transitions lie, as `(n, start, end)`: the boundary's number as in `zone_breaks_mm` (from 1, its place
    /// there), then millimetres from node `a` along `shape_mm`, start before end: a
    /// band per boundary that has one, on its host side of the boundary and within the host zone (see `zone_bands`).
    /// Empty wherever `zone_breaks_mm` is.
    pub zone_bands_mm: Vec<(usize, i32, i32)>,
    /// The curbside uses to draw, part by part (a use crossing a zone boundary is two parts): along from node `a`,
    /// across right of the axis, in millimetres (see `Street::map_uses`). Empty where `zone_bands_mm` is.
    pub curb_mm: Vec<MapUse>,
    /// The transit stops to draw, in the same terms as `curb_mm`.
    pub stops_mm: Vec<MapStop>,
    /// The parts of the traffic-calming elements of the current design to draw, in the same terms as `curb_mm`.
    pub calming_mm: Vec<MapCalming>,
    /// The same of the street as imported from OpenStreetMap: the Before of the report.
    pub imported_calming_mm: Vec<MapCalming>,
    /// How many uses and stops the street has, the instances that draw at least one part, whatever the parts they are cut
    /// into; 0 where the programme cannot be placed on this road.
    pub curb_count: usize,
    pub stop_count: usize,
}

/// The distances from the street's first node (`a`) of its zone boundaries that can be drawn. A boundary is drawn
/// only when the zones are measured from the same real node the road is anchored at now and the boundary lies inside
/// the road as loaded; a length that differs does not matter, positions being measured from that node.
fn zone_breaks(street: &Street, frame: Option<ZoneFrame>) -> Vec<i32> {
    let Some(frame) = frame.filter(|f| f.from_end == street.from_end) else { return Vec::new() };
    let mut breaks: Vec<i32> = street
        .zones
        .iter()
        .skip(1)
        .filter(|z| z.from_mm < frame.length_mm)
        .map(|z| if frame.from_end == ZoneEnd::First { z.from_mm } else { frame.length_mm - z.from_mm })
        .collect();
    breaks.sort_unstable();
    breaks
}

/// The street's pieces as they are at `time_min`, stretch by stretch from node `a`, each zone's own between the
/// boundaries drawn (`breaks_mm`, see `zone_breaks`). With none drawn, the first zone's cover the whole length.
fn piece_stretches(street: &Street, breaks_mm: &[i32], length_mm: i32, row_mm: i32, time_min: i32) -> Vec<PieceStretch> {
    drawn_stretches(street, breaks_mm, length_mm)
        .map(|(from_mm, to_mm, section)| {
            let mut left = -row_mm / 2;
            let pieces = section
                .iter()
                .map(|p| {
                    let offset_mm = left + p.width_mm / 2;
                    left += p.width_mm;
                    PieceView { kind: KINDS[p.kind_at(time_min)].id, offset_mm, width_mm: p.width_mm }
                })
                .collect();
            PieceStretch { from_mm, to_mm, pieces }
        })
        .collect()
}

/// The sections of the zones drawn on a road of `length_mm`, in their order from node `a`, each with where it runs.
fn drawn_stretches<'a>(street: &'a Street, breaks_mm: &[i32], length_mm: i32) -> impl Iterator<Item = (i32, i32, &'a [crate::street::model::Segment])> {
    let mut sections = street.sections();
    sections.truncate(breaks_mm.len() + 1);
    if !breaks_mm.is_empty() && street.from_end == ZoneEnd::Last {
        sections.reverse();
    }
    let starts: Vec<i32> = std::iter::once(0).chain(breaks_mm.iter().copied()).collect();
    let ends: Vec<i32> = breaks_mm.iter().copied().chain(std::iter::once(length_mm)).collect();
    starts.into_iter().zip(ends).zip(sections).map(|((from_mm, to_mm), section)| (from_mm, to_mm, section))
}

/// The road's frame where the street's programme can be placed on it, as the street page decides "elsewhere"
/// (`Editor::elsewhere`): a frame at the end the zoning is anchored at, and a drawn length within
/// `LENGTH_TOLERANCE_MM` of the road's.
fn fitting_frame(street: &Street, frame: Option<ZoneFrame>) -> Option<ZoneFrame> {
    frame.filter(|f| f.from_end == street.from_end && street.length_mm.is_none_or(|drawn| (drawn - f.length_mm).abs() <= LENGTH_TOLERANCE_MM))
}

/// The curbside uses and stops of the street laid on the road, or `None` where the programme cannot be placed.
fn map_uses(street: &Street, frame: Option<ZoneFrame>) -> Option<MapUses> {
    Some(street.map_uses(fitting_frame(street, frame)?))
}

/// The bands of the transitions at the street's zone boundaries, from node `a` (see `EdgeView::zone_bands_mm`): the
/// transition of each boundary drawn in `zone_breaks`, as long as `street::model::transition` says, on its host
/// zone's side of the boundary and cut at the host zone's other end (or the road's end). Ordered by boundary.
fn zone_bands(street: &Street, frame: Option<ZoneFrame>) -> Vec<(usize, i32, i32)> {
    // a zoning that cannot be placed on this road has no transition, so no band
    let Some(frame) = fitting_frame(street, frame) else {
        return Vec::new();
    };
    let sections = street.sections();
    let mut bands: Vec<(usize, i32, i32)> = Vec::new();
    let count = street.zones.iter().skip(1).filter(|z| z.from_mm < frame.length_mm).count();
    for (b, pair) in sections.windows(2).enumerate() {
        let at = street.zones[b + 1].from_mm;
        if at >= frame.length_mm {
            break;
        }
        let Some(t) = transition(pair[0], pair[1], street.taper_speed_kmh(b), street.from_end) else { continue };
        // measured from the anchored end, then turned round when that is the last one
        let (from, to) = match t.host {
            Host::Near => ((at - t.length_mm).max(street.zones[b].from_mm), at),
            Host::Far => (at, (at + t.length_mm).min(street.zones.get(b + 2).map_or(frame.length_mm, |z| z.from_mm).min(frame.length_mm))),
        };
        bands.push(if frame.from_end == ZoneEnd::First { (b + 1, from, to) } else { (count - b, frame.length_mm - to, frame.length_mm - from) });
    }
    bands.sort_unstable();
    bands
}

impl EdgeView {
    /// The street's whole name: what it is called and where it runs.
    pub fn name(&self) -> Said {
        Said::new("city-edge-name").with("street", Arg::Said(Box::new(self.called.clone()))).with("ends", Arg::Said(Box::new(self.ends.clone())))
    }
}

#[derive(Serialize)]
pub struct NodeView {
    pub uid: u32,
    pub name: Said,
    /// Which junction it is, counting in reading order from 1; 0 where a street leaves the map.
    pub number: u32,
    pub x_mm: i32,
    pub y_mm: i32,
    /// A junction of streets, or else where a street leaves the map.
    pub junction: bool,
    pub radius_mm: i32,
    /// The message that names the junction's control (`junction::control_key`).
    pub control: Option<&'static str>,
    pub arms: usize,
    pub edited: bool,
    pub ok: bool,
    pub failing: Vec<Said>,
}

#[derive(Serialize)]
pub struct CityView {
    pub name: String,
    pub nodes: Vec<NodeView>,
    pub edges: Vec<EdgeView>,
    pub bounds_mm: [i32; 4],
    /// Junctions and streets together.
    pub places: usize,
    pub failing: usize,
    pub edited: usize,
    /// Where the layout's origin lies in the network, in metres east and north of its corner; None for the sample city.
    pub origin_m: Option<[f64; 2]>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::said::Arg;

    fn tuned_so_far() -> u32 {
        TUNED.with(|t| t.get())
    }

    #[test]
    fn building_a_city_tunes_no_junction_and_a_junction_is_tuned_once_when_first_asked_for() {
        let before = tuned_so_far();
        let city = City::new();
        assert_eq!(tuned_so_far(), before, "a city is built without tuning any corner");
        let node = (0..city.layout.nodes.len()).find(|&n| city.layout.nodes[n].junction).map(node_uid).expect("the sample has a junction");
        assert!(city.junction_editor(node, 0).is_some());
        assert_eq!(tuned_so_far(), before + 1);
        assert!(city.junction_editor(node, 0).is_some());
        assert!(city.junction_editor_today(node, 0).is_some());
        assert_eq!(tuned_so_far(), before + 1, "the tuned junction is kept");
    }

    #[test]
    fn a_junction_is_first_laid_out_the_same_under_every_standards_profile() {
        use crate::standards::model::{Field, Standards, activate_for_test};
        let radii = || {
            let city = City::new();
            let nodes: Vec<usize> = (0..city.layout.nodes.len()).filter(|&n| city.layout.nodes[n].junction).collect();
            nodes
                .into_iter()
                .filter_map(|n| city.junction_editor(node_uid(n), 0))
                .map(|j| j.current().arms.iter().map(|a| a.corner_mm).collect::<Vec<_>>())
                .collect::<Vec<_>>()
        };
        let built_in = radii();
        assert!(!built_in.is_empty());
        let mut s = Standards::default();
        assert!(s.set_figure(Field::TurnSpeed, 10) && s.set_figure(Field::CornerSidewalk, 3_600));
        let _guard = activate_for_test("Strict", s);
        assert_eq!(radii(), built_in, "the map's junctions are not the profile's to redraw");
    }

    #[test]
    fn a_street_editor_tunes_only_the_junctions_at_the_ends_of_its_street() {
        let before = tuned_so_far();
        let city = City::new();
        let junctions = city.layout.nodes.iter().filter(|n| n.junction).count();
        assert!(junctions > 2, "the sample has more junctions than a street has ends");
        assert!(city.street_editor(1, 0).is_some());
        assert!(tuned_so_far() - before <= 2, "{} of {junctions} junctions tuned", tuned_so_far() - before);
    }

    #[test]
    fn every_place_of_the_sample_city_has_a_key_and_no_two_places_share_one() {
        let layout = Layout::sample();
        let mut keys: Vec<Option<String>> = (0..layout.nodes.len()).filter(|&n| layout.nodes[n].junction).map(|n| layout.node_key(n)).collect();
        keys.extend(layout.edge_keys());
        assert!(keys.iter().all(Option::is_some));
        let distinct: std::collections::BTreeSet<_> = keys.iter().collect();
        assert_eq!(distinct.len(), keys.len());
    }

    #[test]
    fn a_street_made_pedestrian_loses_its_crossing_at_the_junction_and_gets_it_back_with_its_traffic() {
        let mut city = City::new();
        let edge = 1u32;
        let end =
            [city.layout.edges[0].a, city.layout.edges[0].b].into_iter().find(|&n| city.layout.nodes[n].junction).expect("an end of street 1 is a junction");
        let crossing_of = |city: &City| {
            let j = city.junction_editor(node_uid(end), 0).expect("the junction can be opened");
            j.current().arms.iter().find(|a| a.edge == edge).map(|a| (a.crossing.is_some(), a.is_pedestrian())).expect("street 1 is an arm")
        };
        assert_eq!(crossing_of(&city), (true, false));
        let today = city.today_streets[&edge].clone();
        let into = |city: &City| {
            let j = city.junction_editor(node_uid(end), 0).unwrap();
            let walk = j.current().arms.iter().find(|a| a.edge == edge).unwrap().uid;
            j.current()
                .arms
                .iter()
                .flat_map(|a| a.lanes.iter().enumerate().map(move |(i, l)| (a.uid, i, l.to.contains(&walk))))
                .filter(|x| x.2)
                .map(|x| (x.0, x.1))
                .collect::<Vec<_>>()
        };
        let before = into(&city);
        assert!(!before.is_empty(), "other arms have lanes leading into street 1");
        let walkway = crate::street::model::pedestrianised(&today);
        assert!(city.keep_street(edge, walkway));
        assert_eq!(crossing_of(&city), (false, true), "the arm of a pedestrian street has no crossing");
        let j = city.junction_editor(node_uid(end), 0).unwrap();
        let walk = j.current().arms.iter().find(|a| a.edge == edge).unwrap().uid;
        assert!(j.current().arms.iter().flat_map(|a| &a.lanes).all(|l| !l.to.contains(&walk)), "no lane goes into it");
        assert!(into(&city).is_empty());
        assert!(city.keep_street(edge, today));
        assert_eq!(crossing_of(&city), (true, false), "the junction's own record never lost it");
        assert_eq!(into(&city), before, "the lanes leading into it come back with its traffic");
    }

    #[test]
    fn the_imported_street_view_differs_from_the_edited_one_after_an_edit() {
        let mut city = City::new();
        let today = city.today_streets[&1].clone();
        assert!(city.keep_street(1, crate::street::model::pedestrianised(&today)));
        let (before, now) = (city.street_editor_today(1, 0).unwrap().view(), city.street_editor(1, 0).unwrap().view());
        assert_eq!(before.class, today.class);
        assert_eq!(now.class, StreetClass::Pedestrian);
        assert_ne!(before.class, now.class);
        assert_eq!(city.street_editor_today(1, 0).unwrap().frame(), city.street_editor(1, 0).unwrap().frame());
    }

    #[test]
    fn an_unedited_street_has_the_same_view_today_and_now() {
        let city = City::new();
        let (before, now) = (city.street_editor_today(1, 0).unwrap().view(), city.street_editor(1, 0).unwrap().view());
        assert_eq!(before.class, now.class);
        assert_eq!(before.total_mm, now.total_mm);
        assert!(city.street_editor_today(999, 0).is_none());
    }

    #[test]
    fn the_imported_street_ends_come_from_the_imported_junctions() {
        let mut city = City::new();
        let end =
            [city.layout.edges[0].a, city.layout.edges[0].b].into_iter().find(|&n| city.layout.nodes[n].junction).expect("an end of street 1 is a junction");
        let mut state = city.junction(node_uid(end)).unwrap().clone();
        state.arms.iter_mut().filter(|arm| arm.edge == 1).for_each(|arm| arm.crossing = None);
        assert!(city.keep_junction(node_uid(end), state));
        let today = city.street_end_infos_of(1, 0, true);
        assert!(today.iter().any(|x| x.crossing), "the imported street has its crossing");
        assert!(city.street_end_infos(1, 0).iter().all(|x| !x.crossing), "the edited one has none");
        assert_ne!(today, city.street_end_infos(1, 0));
        let (before, now) = (city.street_editor_today(1, 0).unwrap().view(), city.street_editor(1, 0).unwrap().view());
        assert_eq!(before.checks.len(), now.checks.len());
    }

    fn a_junction_node(city: &City) -> u32 {
        (0..city.layout.nodes.len()).find(|&n| city.layout.nodes[n].junction && city.junction_editor(node_uid(n), 0).is_some()).map(node_uid).unwrap()
    }

    #[test]
    fn the_imported_junction_differs_from_the_edited_one_after_an_edit() {
        let mut city = City::new();
        let node = a_junction_node(&city);
        let mut state = city.junction(node).unwrap().clone();
        state.control = (state.control + 1) % crate::junction::model::CONTROLS.len();
        assert!(city.keep_junction(node, state.clone()));
        assert_eq!(city.junction_editor(node, 0).unwrap().current().control, state.control);
        assert_eq!(city.junction_editor_today(node, 0).unwrap().current().control, city.today_junction(node).unwrap().control);
        assert_ne!(city.junction_editor_today(node, 0).unwrap().current().control, state.control);
    }

    #[test]
    fn an_unedited_junction_is_the_same_today_and_now() {
        let city = City::new();
        let node = a_junction_node(&city);
        assert_eq!(city.junction_editor_today(node, 0).unwrap().current(), city.junction_editor(node, 0).unwrap().current());
    }

    #[test]
    fn a_junction_that_cannot_be_drawn_gives_none_today_too() {
        let city = City::new();
        let plain = (0..city.layout.nodes.len()).find(|&n| !city.layout.nodes[n].junction).expect("a plain node");
        assert!(city.junction_editor(node_uid(plain), 0).is_none());
        assert!(city.junction_editor_today(node_uid(plain), 0).is_none());
        assert!(city.junction_editor_today(9999, 0).is_none());
    }

    #[test]
    fn street_ends_know_their_crossings() {
        let mut city = City::new();
        let edge = 1u32;
        let e = &city.layout.edges[0];
        let (a, b) = (e.a, e.b);
        let ends = city.street_end_infos(edge, 0);
        for (n, info) in [a, b].into_iter().zip(ends) {
            let has = city.layout.nodes[n].junction && city.junction(node_uid(n)).unwrap().arms.iter().any(|arm| arm.edge == edge && arm.crossing.is_some());
            assert_eq!(info.crossing, has);
        }
        assert!(ends.iter().any(|x| x.crossing), "an end of street 1 is a junction with a crossing");
        // Taking the crossing off that arm clears the end; a street the city does not have has none.
        let n = [a, b][ends.iter().position(|x| x.crossing).unwrap()];
        let state = city.junction_mut(node_uid(n)).unwrap();
        state.arms.iter_mut().filter(|arm| arm.edge == edge).for_each(|arm| arm.crossing = None);
        assert!(city.street_end_infos(edge, 0).iter().all(|x| !x.crossing));
        assert_eq!(city.street_end_infos(999, 0), [EndInfo::default(); 2]);
        assert_eq!(city.street_editor(edge, 0).unwrap().frame(), city.layout.zone_frame(0));
    }

    #[test]
    fn end_infos_say_which_end_is_a_junction() {
        let city = City::new();
        let edge = 1u32;
        let e = &city.layout.edges[0];
        let ends = city.street_end_infos(edge, 0);
        for (n, info) in [e.a, e.b].into_iter().zip(ends) {
            assert_eq!(info.junction, city.layout.nodes[n].junction);
        }
        assert!(ends.iter().any(|x| x.junction), "an end of street 1 is a junction");
        assert!(city.streets.get(&edge).is_some_and(|s| s.stops.is_empty()), "and it is so with no stops to measure");
        assert!(ends.iter().all(|x| x.reach_mm == 0), "the reach is still filled only for a street with stops");
        assert!(city.street_end_infos(999, 0).iter().all(|x| !x.junction));
    }

    #[test]
    fn end_infos_say_which_end_is_cut_by_the_box() {
        // Every node of the sample is an OpenStreetMap node: no end is cut, a plain connection as much as a junction.
        let city = City::new();
        let v = city.view(0);
        let is_junction = |uid: u32| v.nodes.iter().find(|n| n.uid == uid).expect("the street's end is a node").junction;
        let street = &v.edges[0];
        assert!(city.street_end_infos(street.uid, 0).iter().all(|x| !x.cut));
        let plain = v.edges.iter().find(|e| !is_junction(e.a) || !is_junction(e.b)).expect("a street ending at a plain node");
        let ends = city.street_end_infos(plain.uid, 0);
        assert!(ends.iter().any(|x| !x.junction) && ends.iter().all(|x| !x.cut), "a plain connection is not cut");
        // The box cuts the street at its first end: that end has no node of its own.
        let mut layout = Layout::sample();
        let first = city.node_index(street.a).expect("the street's first end");
        layout.nodes[first].source.clear();
        let cut = City::on(layout);
        assert_eq!(cut.street_end_infos(street.uid, 0).map(|x| x.cut), [true, false]);
        assert!(!cut.street_end_infos(999, 0)[0].cut, "a street the city does not have says nothing");
    }

    fn junction_number(node: usize) -> usize {
        Layout::sample().junction_number(node)
    }

    fn edges_at(node: usize) -> Vec<usize> {
        Layout::sample().edges_at(node)
    }

    use crate::shared::testing::{en, fr};

    /// The sample layout with names given to some of its streets, by edge index.
    fn named(names: &[(usize, &str)]) -> Layout {
        let mut layout = Layout::sample();
        for &(e, name) in names {
            layout.edges[e].name = Some(name.to_string());
        }
        layout
    }

    fn gaps(b: &[i32]) -> Vec<i32> {
        (0..b.len()).map(|i| (b[(i + 1) % b.len()] - b[i]).rem_euclid(360)).collect()
    }

    #[test]
    fn a_bend_with_a_side_street_on_its_inside_is_made_a_junction_and_a_fan_is_not() {
        // 185 degrees across the outside of the bend
        let mut b = [0, 185, 270];
        spread(&mut b);
        assert!(gaps(&b).iter().all(|g| (30..=180).contains(g)), "{b:?}");
        // a larger excess is closed a step at a time on each side
        let mut b = [0, 80, 150];
        spread(&mut b);
        assert!(gaps(&b).iter().all(|g| (30..=180).contains(g)), "{b:?}");
        // three streets all within a quarter of the compass are a fan, which no junction is
        let mut b = [0, 50, 100];
        let before = b;
        spread(&mut b);
        assert_eq!(b, before);
        // what was already a junction is left as it is
        let mut b = [0, 90, 180, 270];
        spread(&mut b);
        assert_eq!(b, [0, 90, 180, 270]);
    }

    #[test]
    fn the_network_is_well_formed() {
        for (i, e) in EDGES.iter().enumerate() {
            assert_ne!(e.a, e.b, "edge {i}");
            assert!(e.a < NODES.len() && e.b < NODES.len());
        }
        for (n, def) in NODES.iter().enumerate() {
            let degree = edges_at(n).len();
            if def.junction {
                assert!((junction::MIN_ARMS..=junction::MAX_ARMS).contains(&degree), "node {n} has {degree} streets");
            } else {
                assert_eq!(degree, 1, "gate {n}");
            }
        }
        // Reading order: the first junction is the top left one.
        assert_eq!(junction_number(2), 1);
        assert_eq!(junction_number(15), 7);
    }

    #[test]
    fn every_place_in_the_first_city_works() {
        let v = City::new().view(0);
        let bad: Vec<_> = v
            .nodes
            .iter()
            .filter(|n| !n.ok)
            .map(|n| (en(&n.name), &n.failing))
            .chain(v.edges.iter().filter(|e| !e.ok).map(|e| (en(&e.name()), &e.failing)))
            .collect();
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!((v.failing, v.edited), (0, 0));
        assert_eq!(v.places, 9 + 23);
    }

    #[test]
    fn the_first_city_works_on_the_other_side_of_the_road_too() {
        let left = REGIONS.iter().position(|r| r.drive_side == Side::Left).unwrap();
        let v = City::new().view(left);
        assert_eq!(v.failing, 0, "{:?}", v.nodes.iter().filter(|n| !n.ok).map(|n| (en(&n.name), &n.failing)).collect::<Vec<_>>());
    }

    #[test]
    fn a_junction_is_laid_out_without_refuge_islands_whatever_the_width() {
        let city = City::new();
        let mut crossings = 0;
        for n in 0..city.layout.nodes.len() {
            let Some(j) = city.junction_editor(node_uid(n), 0) else { continue };
            for c in j.current().arms.iter().filter_map(|a| a.crossing) {
                crossings += 1;
                assert!(!c.island, "node {n} starts with an island");
            }
        }
        assert!(crossings > 0);
    }

    #[test]
    fn a_junction_is_its_streets_seen_from_the_junction() {
        let city = City::new();
        // Junction 4 is node 1: the avenue arrives from the west and leaves to the east.
        let j = city.junction_editor(node_uid(1), 0).unwrap();
        let arms = &j.current().arms;
        assert_eq!(arms.len(), 4);
        assert_eq!(arms.iter().map(|a| a.bearing).collect::<Vec<_>>(), [0, 90, 180, 270]);
        assert!(arms.iter().all(|a| a.edge != 0));
        // Every arm of the sample city brings the lanes its street has.
        for a in arms {
            assert_eq!(a.lanes.len(), a.profile(0).enter_x.len());
        }
    }

    #[test]
    fn a_one_way_street_enters_one_junction_and_leaves_the_other() {
        let mut city = City::new();
        // Edge 2 joins node 1 to node 6. Make every lane run toward whoever looks from node 1.
        let mut s = city.streets[&2].clone();
        for seg in &mut s.segments {
            if seg.direction.is_some() {
                seg.direction = Some(1);
            }
        }
        assert!(city.keep_street(2, s));
        let arm_at = |node: usize| {
            let j = city.junction_editor(node_uid(node), 0).unwrap();
            let a = j.current().arms.iter().find(|a| a.edge == 2).unwrap().clone();
            a.profile(0)
        };
        let (at_a, at_b) = (arm_at(1), arm_at(6));
        assert!(!at_a.enter_x.is_empty() && at_a.leave_x.is_empty());
        assert!(at_b.enter_x.is_empty() && !at_b.leave_x.is_empty());
    }

    #[test]
    fn a_change_to_a_street_shows_in_the_junctions_at_its_ends() {
        let mut city = City::new();
        let mut s = city.streets[&5].clone();
        s.segments.retain(|g| KINDS[g.kind].id != "parking");
        assert!(city.keep_street(5, s));
        let v = city.view(0);
        assert!(v.edges[4].edited && v.edges[4].ok);
        let j = city.junction_editor(node_uid(1), 0).unwrap();
        let arm = j.current().arms.iter().find(|a| a.edge == 5).unwrap();
        assert_eq!(arm.profile(0).park, [0, 0]);
        // Edge 5 joins node 2 to node 1; the other arms still have their parking.
        assert!(j.current().arms.iter().filter(|a| a.edge != 5).any(|a| a.profile(0).park != [0, 0]));
    }

    /// A copy of street `uid` as first laid out with 100 mm moved from its first piece to its second, so that its
    /// class and total width, which an edit must keep, are unchanged.
    fn narrowed(city: &City, uid: u32) -> Street {
        let mut s = city.today_streets[&uid].clone();
        s.segments[0].width_mm -= 100;
        s.segments[1].width_mm += 100;
        s
    }

    fn json<T: Serialize>(v: &T) -> serde_json::Value {
        serde_json::to_value(v).unwrap()
    }

    fn widened(city: &City, uid: u32) -> Street {
        let mut s = city.today_streets[&uid].clone();
        s.segments[0].width_mm += 100;
        s.segments[1].width_mm -= 100;
        s
    }

    /// Gives street `uid` a scenario called `name` designed as `street`; its id.
    fn add_scenario(city: &mut City, uid: u32, name: &str, street: Street) -> u32 {
        city.street_scenarios.entry(uid).or_default().create(name, street).unwrap()
    }

    #[test]
    fn view_after_none_is_view() {
        let mut city = City::new();
        assert!(city.keep_street(1, narrowed(&city, 1)));
        assert_eq!(json(&city.view_after(0, None)), json(&city.view(0)));
    }

    #[test]
    fn view_after_takes_the_named_scenario_where_a_place_has_it() {
        let mut city = City::new();
        assert!(city.keep_street(1, narrowed(&city, 1)));
        assert!(city.keep_street(2, narrowed(&city, 2)));
        let wide = widened(&city, 1);
        let id = add_scenario(&mut city, 1, "Wider", wide);
        let after = city.view_after(0, Some(" wider "));
        let base = city.view(0);
        let stretches = |v: &CityView, uid: u32| json(&v.edges.iter().find(|e| e.uid == uid).unwrap().stretches);
        let editor = city.street_editor_in(1, 0, Some(id)).unwrap();
        let expected = json(&editor.view().segments.iter().map(|s| (s.kind, s.width_mm)).collect::<Vec<_>>());
        let shown = after.edges.iter().find(|e| e.uid == 1).unwrap();
        assert_ne!(stretches(&after, 1), stretches(&base, 1), "the scenario's design is drawn");
        assert_eq!(json(&shown.pieces.iter().map(|p| (KINDS.iter().position(|k| k.id == p.kind).unwrap(), p.width_mm)).collect::<Vec<_>>()), expected);
        assert_eq!(stretches(&after, 2), stretches(&base, 2), "a street without the scenario keeps its baseline");
        assert_eq!(json(&after.nodes), json(&base.nodes), "junctions are as they are");
    }

    #[test]
    fn scenario_names_are_distinct_and_sorted() {
        let mut city = City::new();
        let (wide, narrow, other) = (widened(&city, 1), narrowed(&city, 1), widened(&city, 2));
        add_scenario(&mut city, 1, "b", wide);
        add_scenario(&mut city, 1, "A", narrow);
        add_scenario(&mut city, 2, " a ", other);
        assert_eq!(city.scenario_names(), ["A", "b"]);
    }

    #[test]
    fn has_scenario_matches_the_name_trimmed_and_ignoring_case() {
        let mut city = City::new();
        let wide = widened(&city, 1);
        add_scenario(&mut city, 1, "Wider", wide);
        let key = city.street_key(1).unwrap();
        assert!(city.has_scenario(&key, " WIDER "));
        assert!(!city.has_scenario(&key, "narrow"));
        assert!(!city.has_scenario("no such key", "wider"));
    }

    #[test]
    fn a_place_is_named_as_the_view_names_it() {
        let city = City::new();
        let view = city.view(0);
        for e in &view.edges {
            if let Some(key) = city.street_key(e.uid) {
                assert_eq!(city.place_name(&key).as_ref(), Some(&e.called));
            }
        }
        for n in view.nodes.iter().filter(|n| n.junction) {
            if let Some(key) = city.junction_key(n.uid) {
                assert_eq!(city.place_name(&key).as_ref(), Some(&n.name));
            }
        }
        assert_eq!(city.place_name("no such key"), None);
    }

    #[test]
    fn keys_round_trip_to_uids() {
        let city = City::new();
        for uid in 1..=city.layout.edges.len() as u32 {
            if let Some(key) = city.street_key(uid) {
                assert_eq!(city.street_uid(&key), Some(uid));
            }
        }
        for n in 0..city.layout.nodes.len() {
            if let Some(key) = city.junction_key(node_uid(n)) {
                assert_eq!(city.junction_uid(&key), Some(node_uid(n)));
            }
        }
        assert_eq!(city.street_uid("no such key"), None);
        assert_eq!(city.junction_uid("no such key"), None);
    }

    /// Every place of `city` that differs from first laid out, as the store would keep it.
    fn edits_of(city: &City) -> Edits {
        let mut e = Edits::new();
        for uid in 1..=city.layout.edges.len() as u32 {
            if city.streets[&uid] != city.today_streets[&uid]
                && let Some((key, record)) = city.street_record(uid)
            {
                e.streets.insert(key, StreetRecord { import: Some(cityloom_streetsmodel::IMPORTER_VERSION), ..record });
            }
        }
        for (uid, state) in city.all_junctions() {
            if !same_junction(state, city.today_junction(uid).unwrap())
                && let Some((key, record)) = city.junction_record(uid)
            {
                e.junctions.insert(key, JunctionRecord { import: Some(cityloom_streetsmodel::IMPORTER_VERSION), ..record });
            }
        }
        e
    }

    /// The sample layout with its streets and its places in the other order, as a refreshed tile or importer may
    /// give them: the same roads, other positions.
    fn reordered() -> Layout {
        let mut layout = Layout::sample();
        let last = layout.nodes.len() - 1;
        layout.nodes.reverse();
        for e in &mut layout.edges {
            (e.a, e.b) = (last - e.a, last - e.b);
        }
        layout.edges.reverse();
        layout
    }

    #[test]
    fn a_saved_turbo_must_name_a_layout_a_block_and_two_arms_of_the_junction() {
        use crate::junction::model::turbo::Turbo;
        let mut city = City::new();
        let state = city.junction(node_uid(1)).unwrap().clone();
        let (a, b) = (state.arms[0].uid, state.arms[1].uid);
        let with = |t: Turbo| State { turbo: Some(t), ..state.clone() };
        assert!(city.keep_junction(node_uid(1), with(Turbo { layout: 0, size: 0, main: vec![a, b] })), "indexes in range, two arms of the junction");
        let bad = [
            Turbo { layout: 5, size: 0, main: vec![a, b] },
            Turbo { layout: 0, size: 4, main: vec![a, b] },
            Turbo { layout: 0, size: 0, main: vec![a] },
            Turbo { layout: 0, size: 0, main: vec![a, a] },
            Turbo { layout: 0, size: 0, main: vec![a, 9_999] },
        ];
        for t in bad {
            assert!(!city.keep_junction(node_uid(1), with(t.clone())), "{t:?} is not kept");
        }
    }

    #[test]
    fn what_the_editors_keep_comes_back_through_the_edits() {
        let mut city = City::new();
        let street = narrowed(&city, 1);
        assert!(city.keep_street(1, street.clone()));
        let mut state = city.junction(node_uid(1)).unwrap().clone();
        state.ring_extra_mm = 500;
        assert!(city.keep_junction(node_uid(1), state));
        let back = City::load(&edits_of(&city));
        assert_eq!(back.streets[&1], street);
        assert_eq!(back.junction(node_uid(1)).unwrap().ring_extra_mm, 500);
        assert_eq!(back.streets[&2], back.today_streets[&2], "what was not edited is as first laid out");
        assert_eq!(back.view(0).edited, 2);
    }

    #[test]
    fn an_edit_stays_with_its_street_when_the_layout_is_reordered() {
        // The defect: positions shift when a tile or the importer is refreshed. The old positional load would
        // give the edit to whatever street now has uid 1.
        let mut city = City::new();
        let street = narrowed(&city, 1);
        assert!(city.keep_street(1, street.clone()));
        let edits = edits_of(&city);
        let mut layout = Layout::sample();
        layout.edges.reverse();
        let back = City::load_on(layout, &edits);
        let last = back.layout.edges.len() as u32; // street 1 is now the last
        assert_eq!(back.streets[&last], street, "the edit followed its street");
        for other in 1..last {
            assert_eq!(back.streets[&other], back.today_streets[&other], "no other street took an edit (street {other})");
        }
    }

    #[test]
    fn an_edit_whose_street_is_gone_is_not_applied_and_the_record_is_still_there_to_try_again() {
        let mut city = City::new();
        assert!(city.keep_street(1, narrowed(&city, 1)));
        let edits = edits_of(&city);
        let mut layout = Layout::sample();
        layout.edges[0].section.source = vec![OsmRef { id: 9_999_999, version: None }]; // another way now
        let back = City::load_on(layout, &edits);
        assert_eq!(back.streets[&1], back.today_streets[&1]);
        assert_eq!(edits.streets.len(), 1, "loading does not take a record out of the document");
        // and the street comes back: the record applies again
        assert_eq!(City::load_on(Layout::sample(), &edits).streets[&1], narrowed(&City::new(), 1));
    }

    /// The sample city with street 1 narrowed and given `kept` as its speed, saved, then loaded on a layout
    /// whose street 1 says `imported`: the speed the street has.
    fn speed_after_load(kept: crate::street::model::Speed, imported: crate::street::model::Speed) -> Option<u16> {
        let mut city = City::new();
        let mut street = narrowed(&city, 1);
        street.speed = kept;
        assert!(city.keep_street(1, street));
        let edits = edits_of(&city);
        let mut layout = Layout::sample();
        layout.edges[0].section.speed = imported;
        let back = City::load_on(layout, &edits);
        assert!(back.took_streets.contains_key(&1), "the record applied");
        back.streets[&1].speed_kmh()
    }

    /// The sample city on a layout whose street 1 is imported at `imported`, with its width edited and its speed
    /// set to `chosen`: the street's record as it would be written.
    fn speed_record(imported: crate::street::model::Speed, chosen: crate::street::model::Speed) -> StreetRecord {
        let mut layout = Layout::sample();
        layout.edges[0].section.speed = imported;
        let mut city = City::load_on(layout, &Edits::new());
        let mut street = narrowed(&city, 1);
        street.speed = chosen;
        assert!(city.keep_street(1, street));
        city.street_record(1).expect("a record").1
    }

    #[test]
    fn an_unchanged_speed_is_not_written() {
        use crate::street::model::Speed;
        let record = speed_record(Speed::Kmh(30), Speed::Kmh(30));
        assert!(record.street.speed.is_undecided());
        assert!(!serde_json::to_string(&record).unwrap().contains("speed_kmh"));
        let record = speed_record(Speed::NotSet, Speed::NotSet);
        assert!(record.street.speed.is_undecided());
    }

    #[test]
    fn a_changed_speed_is_written() {
        use crate::street::model::Speed;
        let record = speed_record(Speed::Kmh(30), Speed::Kmh(50));
        assert_eq!(record.street.speed, Speed::Kmh(50));
        assert!(serde_json::to_string(&record).unwrap().contains("\"speed_kmh\":50"));
    }

    #[test]
    fn not_set_against_an_imported_speed_is_written_as_null() {
        use crate::street::model::Speed;
        let record = speed_record(Speed::Kmh(30), Speed::NotSet);
        assert_eq!(record.street.speed, Speed::NotSet);
        assert!(serde_json::to_string(&record).unwrap().contains("\"speed_kmh\":null"));
    }

    #[test]
    fn an_unchanged_speed_follows_a_later_import() {
        use crate::street::model::Speed;
        let mut layout = Layout::sample();
        layout.edges[0].section.speed = Speed::Kmh(30);
        let mut city = City::load_on(layout, &Edits::new());
        let street = narrowed(&city, 1);
        assert!(city.keep_street(1, street));
        let edits = edits_of(&city);
        let mut layout = Layout::sample();
        layout.edges[0].section.speed = Speed::Kmh(40);
        let back = City::load_on(layout, &edits);
        assert!(back.took_streets.contains_key(&1), "the record applied");
        assert_eq!(back.streets[&1].speed_kmh(), Some(40));
    }

    #[test]
    fn a_record_without_a_speed_takes_the_imported_one() {
        use crate::street::model::Speed;
        assert_eq!(speed_after_load(Speed::Undecided, Speed::Kmh(50)), Some(50));
    }

    #[test]
    fn a_record_that_says_no_speed_keeps_none_against_the_import() {
        use crate::street::model::Speed;
        assert_eq!(speed_after_load(Speed::NotSet, Speed::Kmh(50)), None);
    }

    #[test]
    fn a_record_speed_wins_over_the_import() {
        use crate::street::model::Speed;
        assert_eq!(speed_after_load(Speed::Kmh(30), Speed::Kmh(50)), Some(30));
    }

    #[test]
    fn a_street_with_the_same_key_but_another_width_does_not_take_the_edit() {
        let mut city = City::new();
        assert!(city.keep_street(1, narrowed(&city, 1)));
        let mut edits = edits_of(&city);
        for record in edits.streets.values_mut() {
            record.street.row_mm += 100; // the way is wider now: the saved section no longer fits it
        }
        let back = City::load(&edits);
        assert_eq!(back.streets[&1], back.today_streets[&1]);
    }

    #[test]
    fn a_saved_street_whose_class_was_edited_still_finds_its_place_and_its_class_is_what_the_map_says() {
        let mut city = City::new();
        let s = crate::street::model::pedestrianised(&narrowed(&city, 1));
        assert_ne!(s.class, city.today_streets[&1].class);
        assert!(city.keep_street(1, s.clone()), "the class is not compared: an edit changes it");
        let back = City::load(&edits_of(&city));
        assert_eq!((back.streets[&1].class, back.streets[&1].class_before), (StreetClass::Pedestrian, s.class_before));
        assert_eq!(back.view(0).edges[0].class, StreetClass::Pedestrian);
        assert!(back.view(0).edges[0].edited);
    }

    #[test]
    fn the_map_names_an_unnamed_street_by_the_class_it_has_now() {
        let mut layout = Layout::sample();
        layout.edges[0].name = None;
        layout.edges[0].section.name = None;
        let mut city = City::on(layout);
        let s = crate::street::model::pedestrianised(&city.street_editor(1, 0).unwrap().snapshot());
        assert!(city.keep_street(1, s));
        assert_eq!(en(&city.view(0).edges[0].called), "Unnamed pedestrian street");
    }

    /// The sample city with an edited junction 1, its edits, and the junction's node index.
    fn edited_junction() -> (Edits, usize) {
        let mut city = City::new();
        let mut state = city.junction(node_uid(1)).unwrap().clone();
        state.ring_extra_mm = 500;
        assert!(city.keep_junction(node_uid(1), state));
        let edits = edits_of(&city);
        assert_eq!(edits.junctions.len(), 1);
        (edits, 1)
    }

    fn junction_is_as_first_laid_out(back: &City) -> bool {
        back.junction(node_uid(1)).unwrap().ring_extra_mm == back.today_junction(node_uid(1)).unwrap().ring_extra_mm
    }

    #[test]
    fn a_junction_record_that_does_not_say_which_street_an_arm_is_on_is_not_applied() {
        let (mut edits, _) = edited_junction();
        for record in edits.junctions.values_mut() {
            let uid = *record.arm_streets.keys().next().unwrap();
            record.arm_streets.remove(&uid);
        }
        assert!(junction_is_as_first_laid_out(&City::load(&edits)));
    }

    /// The sample layout with a copy of street 1 somewhere that is not junction 1 (the same way and end nodes).
    fn with_a_twin_of_street_1_elsewhere() -> Layout {
        let mut layout = Layout::sample();
        let (a, b) = (layout.edges[0].a, layout.edges[0].b);
        let copy = |n: &NodeDef| NodeDef { x_mm: n.x_mm, y_mm: n.y_mm, junction: false, control: 0, corner_mm: 0, source: n.source.clone() };
        let (na, nb) = (copy(&layout.nodes[a]), copy(&layout.nodes[b]));
        layout.nodes.push(na);
        layout.nodes.push(nb);
        let n = layout.nodes.len();
        let e = &layout.edges[0];
        let twin = EdgeDef {
            a: n - 2,
            b: n - 1,
            class: e.class,
            name: e.name.clone(),
            section: e.section.clone(),
            headings: e.headings,
            shape: e.shape.clone(),
            legacy_rows_mm: Vec::new(),
        };
        layout.edges.push(twin);
        layout
    }

    fn clone_layout(l: &Layout) -> Layout {
        let node = |n: &NodeDef| NodeDef { source: n.source.clone(), ..*n };
        let edge =
            |e: &EdgeDef| EdgeDef { name: e.name.clone(), section: e.section.clone(), shape: e.shape.clone(), legacy_rows_mm: e.legacy_rows_mm.clone(), ..*e };
        Layout {
            name: l.name.clone(),
            side: l.side,
            nodes: l.nodes.iter().map(node).collect(),
            edges: l.edges.iter().map(edge).collect(),
            origin_m: l.origin_m,
        }
    }

    #[test]
    fn two_streets_with_the_same_key_have_none_and_are_neither_written_nor_given_an_edit() {
        let mut city = City::new();
        assert!(city.keep_street(1, narrowed(&city, 1)));
        let edits = edits_of(&city);
        let layout = with_a_twin_of_street_1_elsewhere();
        let keys = layout.edge_keys();
        let last = keys.len() - 1;
        assert_eq!(keys[0], keys[last], "the twin has the same key, the way it leaves its first end too");
        let mut back = City::load_on(layout, &edits);
        assert_eq!(back.streets[&1], back.today_streets[&1], "neither takes the edit by its key");
        assert!(back.street_record(1).is_none() && back.street_record(last as u32 + 1).is_none(), "and neither can be written");
        assert!(back.keep_street(1, narrowed(&back, 1)));
        assert!(back.street_record(1).is_none(), "an edit that could not come back is refused, not lost");
    }

    #[test]
    fn a_junction_arm_finds_its_street_among_those_at_the_junction_whatever_other_street_has_its_key() {
        let (edits, _) = edited_junction();
        assert!(!junction_is_as_first_laid_out(&City::load_on(with_a_twin_of_street_1_elsewhere(), &edits)));
    }

    #[test]
    fn a_junction_arm_whose_street_key_changed_finds_its_street_by_its_way_and_the_way_it_leaves() {
        // kept where the arm's street was `w2000~n1000~n1001`; here the box cuts it, so its key is another
        let (edits, node) = edited_junction();
        let mut layout = Layout::sample();
        let far = layout.edges[0].a;
        assert_ne!(far, node);
        layout.nodes[far].source.clear();
        assert!(layout.edge_keys()[0].as_deref().is_some_and(|k| k.contains("~x~")), "{:?}", layout.edge_keys()[0]);
        assert!(!junction_is_as_first_laid_out(&City::load_on(layout, &edits)));
    }

    #[test]
    fn a_junction_kept_where_an_arm_street_was_cut_at_the_box_comes_back_where_the_street_is_whole() {
        let mut cut = Layout::sample();
        let far = cut.edges[0].a;
        cut.nodes[far].source.clear();
        let mut city = City::on(cut);
        let mut state = city.junction(node_uid(1)).unwrap().clone();
        state.ring_extra_mm = 500;
        assert!(city.keep_junction(node_uid(1), state));
        let edits = edits_of(&city);
        let arms: Vec<&ArmStreet> = edits.junctions.values().flat_map(|r| r.arm_streets.values()).collect();
        assert!(arms.iter().any(|a| a.key.as_deref().is_some_and(|k| k.contains("~x~"))), "{arms:?}");
        assert!(!junction_is_as_first_laid_out(&City::load(&edits)));
    }

    #[test]
    fn a_junction_arm_without_a_key_is_found_by_its_way_and_bearing_and_not_on_a_street_that_leaves_another_way() {
        let (mut edits, _) = edited_junction();
        for record in edits.junctions.values_mut() {
            for street in record.arm_streets.values_mut() {
                street.key = None; // only the way and the bearing say which street it is
            }
        }
        assert!(!junction_is_as_first_laid_out(&City::load(&edits)), "found again by way and bearing");
        let mut turned = edits.clone();
        for record in turned.junctions.values_mut() {
            let street = record.arm_streets.values_mut().next().unwrap();
            street.leaving = (street.leaving + 90) % 360;
        }
        assert!(junction_is_as_first_laid_out(&City::load(&turned)), "the street of the way leaves the junction another way");
    }

    #[test]
    fn of_two_streets_of_one_way_at_a_junction_an_arm_takes_the_one_leaving_its_way_and_neither_if_both_do() {
        let node = 1;
        let mut layout = Layout::sample();
        let at = layout.edges_at(node);
        let way = layout.edges[at[0]].section.source.clone();
        layout.edges[at[1]].section.source = way.clone(); // the way runs on through the junction
        let leaving = layout.leaving_deg(at[0], node).round() as i32;
        let street = ArmStreet { key: None, ways: super::super::keys::ids(&way), leaving };
        assert_eq!(City::on(clone_layout(&layout)).arm_street(node, &street), Some(at[0]));
        // the other street of the way now leaves the junction almost as the first does
        let far = layout.other_end(at[1], node);
        let near = &layout.nodes[layout.other_end(at[0], node)];
        (layout.nodes[far].x_mm, layout.nodes[far].y_mm) = (near.x_mm + 1_000, near.y_mm - 5_000);
        assert_eq!(City::on(layout).arm_street(node, &street), None);
    }

    #[test]
    fn a_junction_arm_whose_street_key_names_a_street_that_does_not_meet_it_is_not_applied() {
        let (mut edits, node) = edited_junction();
        let layout = Layout::sample();
        let at = layout.edges_at(node);
        let away = (0..layout.edges.len()).find(|e| !at.contains(e)).expect("a street that does not meet the junction");
        let key = layout.edge_keys()[away].clone();
        let ways = super::super::keys::ids(&layout.edges[away].section.source);
        for record in edits.junctions.values_mut() {
            let street = record.arm_streets.values_mut().next().unwrap();
            (street.key, street.ways) = (key.clone(), ways.clone());
        }
        assert!(junction_is_as_first_laid_out(&City::load_on(layout, &edits)));
    }

    #[test]
    fn a_street_without_a_key_stays_as_first_laid_out_while_the_others_take_their_edits() {
        let mut city = City::new();
        assert!(city.keep_street(2, narrowed(&city, 2)));
        let mut state = city.junction(node_uid(1)).unwrap().clone();
        state.ring_extra_mm = 500;
        assert!(city.keep_junction(node_uid(1), state));
        let edits = edits_of(&city);
        let mut layout = Layout::sample();
        layout.edges[0].section.source.clear(); // street 1 has no way
        let back = City::load_on(layout, &edits);
        assert_eq!(back.streets[&1], back.today_streets[&1], "the street with no key is left as it was");
        assert_eq!(back.streets[&2], narrowed(&City::new(), 2), "another street takes its edit");
        assert!(junction_is_as_first_laid_out(&back), "a junction with an arm on a street that has no key cannot find it again");
    }

    #[test]
    fn a_junction_comes_back_from_the_edits_document_with_the_label_a_saved_state_has() {
        let (edits, _) = edited_junction();
        // what is kept comes back as the earlier changes: the label is not stored, and loading says the same
        let text = edits.to_json();
        let crate::city::edits::Document::Current(read) = crate::city::edits::parse(Some(&text)) else { panic!("not read back") };
        assert_eq!(read.junctions.values().next().unwrap().state.label, junction::earlier());
        assert_eq!(City::load(&read).junction(node_uid(1)).unwrap().label, junction::earlier());
    }

    #[test]
    fn a_junction_edit_comes_back_with_its_arms_on_the_right_streets() {
        let mut city = City::new();
        let mut state = city.junction(node_uid(1)).unwrap().clone();
        state.ring_extra_mm = 500;
        assert!(city.keep_junction(node_uid(1), state));
        let edits = edits_of(&city);
        let back = City::load_on(reordered(), &edits);
        // node index 1 is now at the other end of the table
        let node = back.layout.nodes.len() - 2;
        let uid = node_uid(node);
        assert_eq!(back.junction(uid).unwrap().ring_extra_mm, 500);
        let mut arms: Vec<u32> = back.junction(uid).unwrap().arms.iter().map(|a| a.edge).collect();
        arms.sort_unstable();
        let mut want: Vec<u32> = back.layout.edges_at(node).iter().map(|&e| e as u32 + 1).collect();
        want.sort_unstable();
        assert_eq!(arms, want, "every arm is on a street that meets the junction");
        // and each arm is on the street it was on: the same key
        let was: BTreeMap<u32, ArmStreet> = edits.junctions.values().next().unwrap().arm_streets.clone();
        let keys = back.layout.edge_keys();
        for arm in &back.junction(uid).unwrap().arms {
            assert_eq!(keys[arm.edge as usize - 1], was[&arm.uid].key);
        }
    }

    #[test]
    fn a_junction_whose_arm_street_is_no_longer_there_is_not_applied() {
        let mut city = City::new();
        let mut state = city.junction(node_uid(1)).unwrap().clone();
        state.ring_extra_mm = 500;
        assert!(city.keep_junction(node_uid(1), state));
        let mut edits = edits_of(&city);
        for record in edits.junctions.values_mut() {
            if let Some(street) = record.arm_streets.values_mut().next() {
                // a street the city does not have
                (street.key, street.ways) = (Some("w1~n1~n2".to_string()), [1].into());
            }
        }
        let back = City::load(&edits);
        assert_eq!(back.junction(node_uid(1)).unwrap().ring_extra_mm, back.today_junction(node_uid(1)).unwrap().ring_extra_mm);
    }

    /// A city with a street and a junction edited, and the document of them.
    fn edited_city() -> (City, Edits) {
        let mut city = City::new();
        let mut e = city.street_editor(1, 0).unwrap();
        let uid = e.view().segments[2].uid;
        assert!(e.set_width(uid, 2_700));
        assert!(city.keep_street(1, e.snapshot()));
        let mut j = city.junction_editor(node_uid(1), 0).unwrap();
        let arm = j.current().arms[0].uid;
        assert!(j.set_corner(arm, 4_500));
        assert!(city.keep_junction(node_uid(1), j.snapshot()));
        let edits = edits_of(&city);
        assert!(!edits.streets.is_empty() && !edits.junctions.is_empty());
        (city, edits)
    }

    #[test]
    fn a_record_the_city_makes_is_left_for_the_store_to_stamp() {
        let city = City::new();
        assert_eq!(city.street_record(1).unwrap().1.import, None);
        assert_eq!(city.junction_record(node_uid(1)).unwrap().1.import, None);
    }

    #[test]
    fn a_stale_street_record_is_not_applied() {
        let (city, mut edits) = edited_city();
        edits.streets.values_mut().for_each(|r| r.import = None);
        let back = City::load(&edits);
        assert_eq!(back.streets[&1], back.today_streets[&1], "the street is as imported");
        assert!(back.took_street(1).is_none());
        edits.streets.values_mut().for_each(|r| r.import = Some(10));
        assert_eq!(City::load(&edits).streets[&1], City::load(&edits).today_streets[&1]);
        edits.streets.values_mut().for_each(|r| r.import = Some(cityloom_streetsmodel::IMPORTER_VERSION));
        assert_eq!(City::load(&edits).streets, city.streets);
    }

    #[test]
    fn a_stale_junction_record_is_not_applied() {
        let (_, mut edits) = edited_city();
        edits.junctions.values_mut().for_each(|r| r.import = None);
        let back = City::load(&edits);
        assert!(same_junction(back.junction(node_uid(1)).unwrap(), back.today_junction(node_uid(1)).unwrap()));
        assert!(back.took_junction(node_uid(1)).is_none());
    }

    const CROSSROADS: usize = 1;

    /// The sample city with the junction at `CROSSROADS` run by `control`.
    fn crossroads_with(control: usize) -> Layout {
        let mut layout = Layout::sample();
        layout.nodes[CROSSROADS].control = control;
        layout
    }

    /// A record of the junction at `CROSSROADS`, first laid out as an all-way stop, that a build of importer `import`
    /// kept once `change` was made to it.
    fn kept_as_all_way_stop(import: u32, change: impl FnOnce(&mut JunctionRecord)) -> Edits {
        let (key, mut record) = City::on(crossroads_with(ALL_WAY_STOP)).junction_record(node_uid(CROSSROADS)).unwrap();
        record.import = Some(import);
        change(&mut record);
        let mut edits = Edits::new();
        edits.junctions.insert(key, record);
        edits
    }

    /// The control the crossroads have in a city first laid out with side streets stopping, and whether they are edited.
    fn now_with(edits: &Edits) -> (City, usize, bool) {
        let city = City::load_on(crossroads_with(PRIORITY), edits);
        let uid = node_uid(CROSSROADS);
        assert!(city.took_junction(uid).is_some(), "the record is the junction's still");
        let (control, edited) = (city.junction(uid).unwrap().control, city.view(0).nodes.iter().find(|n| n.uid == uid).unwrap().edited);
        (city, control, edited)
    }

    #[test]
    fn a_junction_only_looked_at_before_signs_were_read_is_not_an_edit() {
        let (city, control, edited) = now_with(&kept_as_all_way_stop(16, |_| {}));
        assert_eq!((control, edited), (PRIORITY, false));
        let uid = node_uid(CROSSROADS);
        assert!(same_junction(city.junction(uid).unwrap(), city.today_junction(uid).unwrap()), "its corners too");
    }

    #[test]
    fn a_junction_edited_before_signs_were_read_keeps_its_all_way_stop() {
        let (_, control, edited) = now_with(&kept_as_all_way_stop(16, |r| r.state.raised = true));
        assert_eq!((control, edited), (ALL_WAY_STOP, true));
    }

    #[test]
    fn an_all_way_stop_chosen_since_signs_are_read_stays() {
        let (_, control, edited) = now_with(&kept_as_all_way_stop(SIGNS_READ_SINCE, |_| {}));
        assert_eq!((control, edited), (ALL_WAY_STOP, true));
    }

    #[test]
    fn a_junction_that_is_an_all_way_stop_or_has_signals_now_is_as_it_was_kept() {
        for control in [ALL_WAY_STOP, SIGNAL] {
            let city = City::load_on(crossroads_with(control), &kept_as_all_way_stop(16, |_| {}));
            assert_eq!(city.junction(node_uid(CROSSROADS)).unwrap().control, ALL_WAY_STOP);
        }
    }

    #[test]
    fn a_scenario_only_created_before_signs_were_read_follows_them_and_an_edited_one_does_not() {
        let edits = kept_as_all_way_stop(16, |r| {
            r.scenarios.create("As it is", r.state.clone()).unwrap();
            let mut raised = r.state.clone();
            raised.raised = true;
            r.scenarios.create("Raised", raised).unwrap();
        });
        let (city, ..) = now_with(&edits);
        let uid = node_uid(CROSSROADS);
        let designs: Vec<&State> = city.junction_scenarios(uid).unwrap().iter().map(|s| &s.design).collect();
        assert_eq!(designs.iter().map(|d| d.control).collect::<Vec<_>>(), [PRIORITY, ALL_WAY_STOP]);
        assert!(designs.iter().all(|d| d.arms.iter().all(|a| a.edge == 0)), "as a record keeps them");
        let baseline = city.junction_record(uid).unwrap().1.state;
        assert!(same_junction(designs[0], &baseline), "still the same as the baseline");
    }

    #[test]
    fn a_scenario_beside_a_baseline_a_person_changed_keeps_its_all_way_stop() {
        let edits = kept_as_all_way_stop(16, |r| {
            r.scenarios.create("All stop", r.state.clone()).unwrap();
            r.state.control = PRIORITY;
        });
        let (city, control, _) = now_with(&edits);
        assert_eq!(control, PRIORITY);
        assert_eq!(city.junction_scenarios(node_uid(CROSSROADS)).unwrap().iter().next().unwrap().design.control, ALL_WAY_STOP);
    }

    #[test]
    fn a_record_stamped_by_a_newer_importer_is_applied() {
        let (city, mut edits) = edited_city();
        edits.streets.values_mut().for_each(|r| r.import = Some(cityloom_streetsmodel::IMPORTER_VERSION + 1));
        edits.junctions.values_mut().for_each(|r| r.import = Some(cityloom_streetsmodel::IMPORTER_VERSION + 1));
        let back = City::load(&edits);
        assert_eq!(back.streets, city.streets);
        assert!(back.took_junction(node_uid(1)).is_some());
    }

    #[test]
    fn a_place_without_a_key_has_no_record() {
        let mut layout = Layout::sample();
        layout.edges[0].section.source.clear();
        let mut city = City::on(layout);
        assert!(city.keep_street(1, narrowed(&city, 1)));
        assert!(city.street_record(1).is_none(), "a street with no way has no key");
        assert!(city.street_record(2).is_some());
        assert!(city.junction_record(node_uid(0)).is_none(), "an end of a street is not a junction");
    }

    #[test]
    fn a_junction_record_stores_arms_without_edges_and_names_their_streets() {
        let city = City::new();
        let (key, record) = city.junction_record(node_uid(1)).unwrap();
        assert_eq!(Some(key), city.layout.node_key(1));
        assert!(record.state.arms.iter().all(|a| a.edge == 0));
        assert_eq!(record.arm_streets.len(), record.state.arms.len());
        assert_eq!(record.nodes, [1001].into());
    }

    #[test]
    fn a_street_record_carries_the_ids_of_the_street_and_of_both_its_ends() {
        let city = City::new();
        let (key, record) = city.street_record(1).unwrap();
        assert_eq!(key, "w2000~n1000~n1001");
        assert_eq!((record.ways, record.nodes), ([2000].into(), [1000, 1001].into()));
    }

    #[test]
    fn what_the_editors_keep_is_saved_and_comes_back() {
        let mut city = City::new();
        let mut e = city.street_editor(1, 0).unwrap();
        let uid = e.view().segments[2].uid;
        assert!(e.set_width(uid, 2_700));
        assert!(city.keep_street(1, e.snapshot()));
        let mut j = city.junction_editor(node_uid(1), 0).unwrap();
        let arm = j.current().arms[0].uid;
        assert!(j.set_corner(arm, 4_500));
        assert!(city.keep_junction(node_uid(1), j.snapshot()));

        let back = City::load(&edits_of(&city));
        assert_eq!(back.streets, city.streets);
        // A junction comes back the same but for its history label, which is not kept (an edited one reads "earlier").
        assert_eq!(back.all_junctions().iter().map(|(u, _)| *u).collect::<Vec<_>>(), city.all_junctions().iter().map(|(u, _)| *u).collect::<Vec<_>>());
        assert!(back.all_junctions().iter().all(|(k, s)| same_junction(s, city.junction(*k).unwrap())));
        assert_eq!(back.junction(node_uid(1)).unwrap().label, junction::earlier());
        let v = back.view(0);
        assert!(v.edges[0].edited && v.nodes[1].edited);
        assert_eq!(v.edited, 2);
        // The editors reopen with the earlier changes as one revision, and Start over undoes them, in each editor.
        let mut e = back.street_editor(1, 0).unwrap();
        assert!(e.view().changed);
        assert!(e.reset());
        let mut j = back.junction_editor(node_uid(1), 0).unwrap();
        assert!(j.changed());
        assert!(j.reset());
    }

    #[test]
    fn a_save_whose_junction_has_other_streets_is_not_used() {
        let mut city = City::new();
        let mut state = city.junction(node_uid(1)).unwrap().clone();
        state.arms[0].edge = 99;
        assert!(!city.keep_junction(node_uid(1), state));
        assert!(!city.keep_junction(node_uid(0), city.junction(node_uid(1)).unwrap().clone()));
        assert!(!city.keep_junction(999, city.junction(node_uid(1)).unwrap().clone()));
    }

    #[test]
    fn a_street_that_loses_its_room_marks_the_places_it_breaks() {
        let mut city = City::new();
        // Strip a street of everything but a sidewalk: it no longer works, and a
        // junction that meets it either still draws or says it cannot.
        let mut s = city.streets[&2].clone();
        s.segments.retain(|g| KINDS[g.kind].id == "sidewalk");
        // Narrow ones: a street of walkway alone is pedestrian now, and wants 3 m of unbroken sidewalk.
        s.segments.iter_mut().for_each(|g| g.width_mm = 1000);
        assert!(city.keep_street(2, s));
        let v = city.view(0);
        assert!(!v.edges[1].ok);
        assert!(v.failing >= 1);
        for n in v.nodes.iter().filter(|n| n.junction) {
            // Whatever happens, asking for the junction never panics.
            let _ = city.junction_editor(n.uid, 0).map(|j| j.view());
        }
    }

    #[test]
    fn a_street_knows_its_ends() {
        let ends = City::new().street_ends(1);
        assert_eq!(
            ends.iter().map(|e| (en(&e.name), e.junction)).collect::<Vec<_>>(),
            [("the edge of the map".to_string(), false), ("Junction 4".to_string(), true)]
        );
        assert!(City::new().street_ends(99).is_empty());
    }

    #[test]
    fn names_say_where_a_street_goes() {
        let layout = Layout::sample();
        assert_eq!(en(&layout.edge_title(0, &layout.edges[0].section)), "Sample Avenue 2");
        assert_eq!(en(&layout.edge_ends(0)), "the edge of the map to Junction 4");
        assert_eq!(fr(&layout.edge_ends(0)), "entre la limite de la carte et Jonction 4");
        assert_eq!(en(&layout.edge_ends(22)), "through the city");
        assert_eq!(fr(&layout.edge_ends(22)), "à travers la ville");
        assert_eq!(layout.edge_ends(22), Said::new("city-edge-through"));
        let v = City::new().view(0);
        assert_eq!(en(&v.edges[0].name()), "Sample Avenue 2 · the edge of the map to Junction 4");
        assert_eq!(en(&v.edges[22].name()), "Sample Freeway 4 · through the city");
        assert_eq!(fr(&v.edges[22].name()), "Sample Freeway 4 · à travers la ville");
    }

    #[test]
    fn a_place_is_titled_by_the_streets_that_meet_there_in_each_language() {
        // node 15 meets edges 5, 16, 19, 20 and 21; the sample city's streets have no names of their own
        let five = [5, 16, 19, 20, 21];
        let names = ["A", "B", "C", "D", "E"];
        let title = |k: usize| named(&five.iter().zip(names).take(k).map(|(&e, n)| (e, n)).collect::<Vec<_>>()).node_name(15);
        assert_eq!(title(0), Said::new("city-junction-number").with("n", Arg::Num(7)));
        assert_eq!(title(1), Said::new("city-junction-of-one").with("a", Arg::Text("A".into())));
        assert_eq!(title(2).key, "city-junction-of-two");
        assert_eq!(title(3).key, "city-junction-of-three");
        assert_eq!(title(5), Said::new("city-junction-of-many").with("a", Arg::Text("A".into())).with("b", Arg::Text("B".into())).with("rest", Arg::Num(3)));
        let english: Vec<String> = [0, 1, 2, 3, 5].into_iter().map(|k| en(&title(k))).collect();
        assert_eq!(english, ["Junction 7", "A junction", "A and B", "A, B and C", "A, B and 3 more"]);
        let french: Vec<String> = [0, 1, 2, 3, 5].into_iter().map(|k| fr(&title(k))).collect();
        assert_eq!(french, ["Jonction 7", "Jonction A", "A et B", "A, B et C", "A, B et 3 autres"]);
        assert!(french.iter().all(|t| !t.contains("Junction") && !t.contains(" and ")), "{french:?}");
        // a junction is said the same in a sentence
        assert_eq!(named(&[(5, "Main Street"), (16, "Side Road")]).end_name(15), named(&[(5, "Main Street"), (16, "Side Road")]).node_name(15));
        assert_eq!(en(&named(&[(5, "Main Street"), (16, "Side Road")]).node_name(15)), "Main Street and Side Road");

        // the end of a named street, where it leaves the map
        let lane = named(&[(19, "Lane X")]);
        assert_eq!(lane.node_name(16), Said::new("city-end-of").with("street", Arg::Text("Lane X".into())));
        assert_eq!((en(&lane.node_name(16)), fr(&lane.node_name(16))), ("End of Lane X".into(), "Bout de Lane X".into()));
        assert_eq!((en(&lane.end_name(16)), fr(&lane.end_name(16))), ("the end of Lane X".into(), "le bout de Lane X".into()));
        // a meeting the junction editor cannot draw is a connection on its street
        let mut meeting = named(&[(0, "Avenue Y")]);
        meeting.nodes[1].junction = false;
        assert_eq!((en(&meeting.node_name(1)), fr(&meeting.node_name(1))), ("Connection on Avenue Y".into(), "Raccordement sur Avenue Y".into()));
        assert_eq!(en(&meeting.end_name(1)), "a connection on Avenue Y");
        // an end where no road has wording of its own to lend (the sample city's streets are named in their
        // sections, not by the network) is the edge of the map
        let layout = Layout::sample();
        assert_eq!(layout.node_name(0), Said::new("city-map-edge"));
        assert_eq!((en(&layout.node_name(0)), fr(&layout.node_name(0))), ("Edge of the map".into(), "Limite de la carte".into()));
        assert_eq!(en(&layout.end_name(0)), "the edge of the map");
        assert_eq!(City::new().junction_name(node_uid(1)).map(|n| en(&n)), Some("Junction 4".to_string()));
        assert_eq!(City::new().junction_name(node_uid(0)), None, "an end of a street is not a junction");
    }

    #[test]
    fn an_end_is_named_without_the_street_for_the_heading_and_in_full_to_match_the_place() {
        let layout = named(&[(0, "Avenue Y"), (1, "Avenue Z")]);
        let ends = layout.end_views(0);
        assert_eq!((en(&ends[1].name), en(&ends[1].title)), ("Avenue Z junction".to_string(), "Avenue Y and Avenue Z".to_string()));
        assert_eq!(ends[1].title, layout.node_name(1));
    }

    #[test]
    fn an_end_says_which_way_one_heading_to_it_travels_and_a_loop_s_does_not() {
        let mut layout = named(&[(0, "Avenue Y")]);
        let (a, b) = (layout.edges[0].a, layout.edges[0].b);
        (layout.nodes[a].x_mm, layout.nodes[a].y_mm) = (0, 0);
        (layout.nodes[b].x_mm, layout.nodes[b].y_mm) = (100_000, 100_000);
        let headings = |layout: &Layout| layout.end_views(0).iter().map(|end| end.heading.as_ref().map(en)).collect::<Vec<_>>();
        assert_eq!(headings(&layout), [Some("north-west".to_string()), Some("south-east".to_string())]);
        layout.edges[0].b = a;
        assert_eq!(headings(&layout), [None, None]);
    }

    #[test]
    fn a_street_s_own_name_is_left_out_of_the_names_of_its_ends() {
        // a junction is titled by the other streets that meet there
        let cross = named(&[(5, "Main Street"), (16, "Side Road"), (19, "Lane X")]);
        assert_eq!(en(&cross.end_name_beside(15, 5)), "Side Road and Lane X");
        assert_eq!(en(&cross.end_name_beside(15, 16)), "Main Street and Lane X");
        let two = named(&[(5, "Main Street"), (16, "Side Road")]);
        assert_eq!((en(&two.end_name_beside(15, 5)), fr(&two.end_name_beside(15, 5))), ("Side Road junction".into(), "Jonction Side Road".into()));
        // a street with no name of its own leaves nothing out
        assert_eq!(en(&two.end_name_beside(15, 19)), en(&two.end_name(15)));
        // a connection on the street itself is only a connection; the end of it keeps the street's name
        let mut meeting = named(&[(0, "Avenue Y")]);
        meeting.nodes[1].junction = false;
        assert_eq!((en(&meeting.end_name_beside(1, 0)), fr(&meeting.end_name_beside(1, 0))), ("a connection".into(), "un raccordement".into()));
        let lane = named(&[(19, "Lane X")]);
        assert_eq!(en(&lane.end_name_beside(16, 19)), "the end of Lane X");
        // an unnamed road that also meets there is what the connection is on, not left unsaid
        meeting.edges[1].section.name = None;
        let said = en(&meeting.end_name_beside(1, 0));
        assert!(said.starts_with("a connection on ") && said.contains("unnamed"), "{said}");
    }

    #[test]
    fn what_fails_is_said_in_the_language_of_the_map() {
        let mut city = City::new();
        let mut s = city.streets[&2].clone();
        s.segments.retain(|g| KINDS[g.kind].id == "sidewalk");
        // Narrow ones: a street of walkway alone is pedestrian now, and wants 3 m of unbroken sidewalk.
        s.segments.iter_mut().for_each(|g| g.width_mm = 1000);
        assert!(city.keep_street(2, s));
        let v = city.view(0);
        let failing = &v.edges[1].failing;
        assert!(!failing.is_empty());
        assert!(failing.iter().all(|f| en(f) != fr(f)), "{failing:?}");
    }

    // ---- zones in the city ----------------------------------------------------

    /// Street `uid` with its zones starting at `starts` tenths of its length; zone `own` is given a section of its
    /// own with the first piece 100 mm wider and the second 100 mm narrower.
    fn zoned_street(city: &City, uid: u32, starts: &[i32], own: Option<usize>) -> Street {
        let length = city.layout.zone_frame(uid as usize - 1).unwrap().length_mm;
        let base = city.streets[&uid].clone();
        let at: Vec<i32> = starts.iter().map(|t| length / 10 * t).collect();
        let mut s = crate::street::model::zoned(base.clone(), &at, length);
        if let Some(z) = own {
            let mut section = base.segments.clone();
            section[0].width_mm += 100;
            section[1].width_mm -= 100;
            s.zones[z].segments = Some(section);
        }
        s
    }

    #[test]
    fn a_zoned_street_reports_its_boundaries_from_node_a_and_its_zone_count() {
        let mut city = City::new();
        let length = city.layout.zone_frame(1).unwrap().length_mm;
        assert!(city.keep_street(2, zoned_street(&city, 2, &[0, 5], None)));
        let edge = &city.view(0).edges[1];
        assert_eq!(edge.zones, 2);
        assert_eq!(edge.zone_breaks_mm, vec![length / 10 * 5]);
    }

    #[test]
    fn anchored_at_the_last_end_the_distance_is_measured_back_from_it() {
        let mut city = City::new();
        let (a, b) = (city.layout.edges[1].a, city.layout.edges[1].b);
        city.layout.nodes[a].source.clear();
        assert!(!city.layout.nodes[b].source.is_empty(), "street 2 can be anchored at b");
        let frame = city.layout.zone_frame(1).unwrap();
        assert_eq!(frame.from_end, ZoneEnd::Last);
        let mut street = zoned_street(&city, 2, &[0, 3], None);
        street.from_end = ZoneEnd::Last;
        assert!(city.keep_street(2, street));
        let p = frame.length_mm / 10 * 3;
        assert_eq!(city.view(0).edges[1].zone_breaks_mm, vec![frame.length_mm - p]);
    }

    #[test]
    fn a_street_loaded_at_another_length_keeps_ticks_measured_from_its_anchor() {
        let mut city = City::new();
        let frame = city.layout.zone_frame(1).unwrap();
        let mut street = zoned_street(&city, 2, &[0, 5], None);
        street.length_mm = Some(frame.length_mm + 5_000);
        let p = frame.length_mm / 10 * 5;
        street.zones[1].from_mm = p;
        assert!(city.keep_street(2, street));
        assert_eq!(city.view(0).edges[1].zone_breaks_mm, vec![p]);
    }

    #[test]
    fn a_flipped_anchor_or_a_zone_beyond_the_loaded_end_has_no_tick_but_is_counted() {
        let mut city = City::new();
        let frame = city.layout.zone_frame(1).unwrap();
        let mut flipped = zoned_street(&city, 2, &[0, 5], None);
        flipped.from_end = ZoneEnd::Last;
        assert!(city.keep_street(2, flipped));
        let edge = &city.view(0).edges[1];
        assert_eq!((edge.zones, edge.zone_breaks_mm.clone()), (2, Vec::new()));
        let mut beyond = zoned_street(&city, 2, &[0, 5, 8], None);
        beyond.from_end = ZoneEnd::First;
        beyond.length_mm = Some(frame.length_mm + 2_000);
        beyond.zones[2].from_mm = frame.length_mm + 1_000;
        assert!(beyond.is_sound());
        assert!(city.keep_street(2, beyond));
        let edge = &city.view(0).edges[1];
        assert_eq!((edge.zones, edge.zone_breaks_mm.clone()), (3, vec![frame.length_mm / 10 * 5]));
    }

    /// A street of `len` mm with zones at 0 and `at`, the second with one travel lane more (a taper of 52 500 mm at the
    /// default 50 km/h, on the first zone's side), anchored at `end`.
    fn lane_added(len: i32, at: i32, end: ZoneEnd) -> Street {
        let mut s = crate::street::model::zoned(Street::sample(0, Side::Right), &[0, at], len);
        let mut own = s.segments.clone();
        let mut lane = crate::street::model::Segment::new(900, crate::shared::catalogue::kind_index("travel").unwrap(), 3_500);
        lane.direction = Some(0);
        own.push(lane);
        s.zones[1].segments = Some(own);
        s.from_end = end;
        s
    }

    fn frame(len: i32, end: ZoneEnd) -> Option<ZoneFrame> {
        Some(ZoneFrame { length_mm: len, from_end: end })
    }

    #[test]
    fn a_transition_gives_a_band_on_its_host_side() {
        let s = lane_added(200_000, 100_000, ZoneEnd::First);
        assert_eq!(zone_bands(&s, frame(200_000, ZoneEnd::First)), vec![(1, 100_000 - 52_500, 100_000)]);
    }

    #[test]
    fn the_page_and_the_map_agree_on_a_transition_whatever_the_clock_shows() {
        // zone 1's parking lane has a bus window the second zone's does not, and the second zone has a lane more
        let mut s = lane_added(200_000, 50_000, ZoneEnd::First);
        let parking = crate::shared::catalogue::kind_index("parking").unwrap();
        let uid = s.segments.iter().find(|p| p.kind == parking).unwrap().uid;
        s.segments.iter_mut().find(|p| p.uid == uid).unwrap().variants.push(crate::street::model::Variant {
            kind: crate::shared::catalogue::kind_index("bus").unwrap(),
            material: 0,
            direction: Some(0),
            from_min: 7 * 60,
            to_min: 10 * 60,
            days: None,
        });
        let bands = zone_bands(&s, frame(200_000, ZoneEnd::First));
        assert_eq!(bands, vec![(1, 0, 50_000)]);
        for time in [3 * 60, 8 * 60] {
            let mut e = Editor::from_street(&s, &s, 0).with_frame(frame(200_000, ZoneEnd::First));
            e.set_time(time);
            let taper = e.view().zones.joint.expect("the boundary is near").taper.expect("the page draws the taper");
            assert_eq!(taper.length_mm, 52_500, "at {time}");
            assert!(taper.changes.iter().all(|c| c.kind != crate::shared::catalogue::kind_index("bus").unwrap()), "own kinds at {time}");
        }
    }

    #[test]
    fn a_zoning_drawn_on_a_road_of_another_length_has_no_band() {
        let s = lane_added(200_000, 100_000, ZoneEnd::First);
        assert!(zone_bands(&s, frame(205_000, ZoneEnd::First)).is_empty(), "the street page shows no taper there either");
        assert_eq!(zone_bands(&s, frame(200_900, ZoneEnd::First)).len(), 1, "within the metre the page allows");
        let mut loaded = s.clone();
        loaded.length_mm = None;
        assert_eq!(zone_bands(&loaded, frame(205_000, ZoneEnd::First)).len(), 1, "a length not recorded is not elsewhere");
    }

    /// Street 2 with a short first zone and a second zone with a travel lane more, so the boundary lacks the room.
    fn short_zone_before_a_lane(city: &City, drawn_for_mm: Option<i32>) -> Street {
        let mut s = zoned_street(city, 2, &[0, 1], None);
        let mut own = s.segments.clone();
        let mut lane = crate::street::model::Segment::new(s.next_uid, crate::shared::catalogue::kind_index("travel").unwrap(), 3_500);
        s.next_uid += 1;
        lane.direction = Some(0);
        own.push(lane);
        s.zones[1].segments = Some(own);
        if let Some(mm) = drawn_for_mm {
            s.length_mm = Some(mm);
        }
        s
    }

    #[test]
    fn the_map_counts_a_boundary_failure_only_where_the_street_page_does() {
        let mut city = City::new();
        let frame = city.layout.zone_frame(1).unwrap();
        assert!(city.keep_street(2, short_zone_before_a_lane(&city, None)));
        let edge = &city.view(0).edges[1];
        assert!(edge.failing.contains(&Said::new("check-label-transition-room")), "the short zone cannot hold the transition");
        assert_eq!(edge.zone_bands_mm.len(), 1);
        // the same zoning drawn on a road 5 m longer: no check, no band
        assert!(city.keep_street(2, short_zone_before_a_lane(&city, Some(frame.length_mm + 5_000))));
        let edge = &city.view(0).edges[1];
        let boundary = |s: &Said| *s == Said::new("check-label-transition-room") || *s == Said::new("check-label-lane-drop");
        assert!(!edge.failing.iter().any(boundary), "{:?}", edge.failing);
        assert!(edge.zone_bands_mm.is_empty());
    }

    fn with_one_use(city: &City, drawn_mm: Option<i32>, from_end: ZoneEnd) -> Street {
        let mut s = city.streets[&1].clone();
        let parking = crate::shared::catalogue::kind_index("parking").unwrap();
        if !s.segments.iter().any(|g| g.kind == parking) {
            let uid = s.next_uid;
            s.next_uid += 1;
            s.segments.push(crate::street::model::Segment::new(uid, parking, 2_500));
            s.row_mm += 2_500;
        }
        s.curb = vec![crate::street::model::Instance { side: Side::Right, from_mm: 10_000, length_mm: 6_000, use_: crate::street::model::Use::Parking }];
        s.length_mm = drawn_mm;
        s.from_end = from_end;
        s
    }

    #[test]
    fn edge_view_carries_the_uses_of_a_street_with_a_programme() {
        let mut city = City::new();
        let frame = city.layout.zone_frame(0).unwrap();
        assert!(city.keep_street(1, with_one_use(&city, Some(frame.length_mm), frame.from_end)));
        let edge = &city.view(0).edges[0];
        assert_eq!(edge.curb_mm.len(), 1);
        assert_eq!(edge.curb_mm[0].to_mm - edge.curb_mm[0].from_mm, 6_000);
        assert_eq!((edge.curb_count, edge.stop_count), (1, 0));
    }

    #[test]
    fn no_map_uses_without_a_programme_or_for_another_length() {
        let mut city = City::new();
        let edge = &city.view(0).edges[0];
        assert!(edge.curb_mm.is_empty() && edge.stops_mm.is_empty());
        assert_eq!((edge.curb_count, edge.stop_count), (0, 0));
        let frame = city.layout.zone_frame(0).unwrap();
        assert!(city.keep_street(1, with_one_use(&city, Some(frame.length_mm + 2_000), frame.from_end)));
        let edge = &city.view(0).edges[0];
        assert!(edge.curb_mm.is_empty(), "drawn on a length 2 m different");
        assert_eq!(edge.curb_count, 0);
        let other = if frame.from_end == ZoneEnd::First { ZoneEnd::Last } else { ZoneEnd::First };
        assert!(city.keep_street(1, with_one_use(&city, Some(frame.length_mm), other)));
        assert!(city.view(0).edges[0].curb_mm.is_empty(), "anchored at the other end");
    }

    /// The sample city with a parking use on street 1, kept by a build of importer `import` when the street was
    /// `longer_mm` longer; and a scenario of the same.
    fn kept_when_longer(import: u32, longer_mm: i32) -> City {
        let mut city = City::new();
        let frame = city.layout.zone_frame(0).unwrap();
        let design = with_one_use(&city, Some(frame.length_mm + longer_mm), frame.from_end);
        assert!(city.keep_street(1, design.clone()));
        let mut edits = edits_of(&city);
        for record in edits.streets.values_mut() {
            record.import = Some(import);
            record.scenarios.create("Another", design.clone()).unwrap();
        }
        City::load(&edits)
    }

    #[test]
    fn a_street_kept_before_junction_points_moved_keeps_its_uses_where_they_were() {
        for longer_mm in [1_500, -1_500, POINTS_MOVED_MM, -POINTS_MOVED_MM] {
            let city = kept_when_longer(POINTS_MOVED_SINCE - 1, longer_mm);
            assert_eq!(city.view(0).edges[0].curb_mm.len(), 1, "{longer_mm}");
            let now = Some(city.layout.zone_frame(0).unwrap().length_mm);
            assert_eq!((city.streets[&1].length_mm, city.streets[&1].curb[0].from_mm), (now, 10_000), "{longer_mm}");
            let scenario = &city.street_scenarios[&1].iter().next().unwrap().design;
            assert_eq!((scenario.length_mm, scenario.curb[0].from_mm), (now, 10_000), "{longer_mm}, the scenario");
        }
    }

    #[test]
    fn a_street_of_another_length_is_still_another_road() {
        for (import, longer_mm) in [(POINTS_MOVED_SINCE, 1_500), (POINTS_MOVED_SINCE - 1, POINTS_MOVED_MM + 1)] {
            let city = kept_when_longer(import, longer_mm);
            assert!(city.view(0).edges[0].curb_mm.is_empty(), "importer {import}, {longer_mm} mm longer");
            let drawn = Some(city.layout.zone_frame(0).unwrap().length_mm + longer_mm);
            assert_eq!(city.streets[&1].length_mm, drawn);
            assert_eq!(city.street_scenarios[&1].iter().next().unwrap().design.length_mm, drawn);
        }
    }

    #[test]
    fn a_street_kept_from_its_other_end_or_under_another_key_is_not_fitted() {
        let mut city = City::new();
        let frame = city.layout.zone_frame(0).unwrap();
        let drawn = Some(frame.length_mm + 1_500);
        let other = if frame.from_end == ZoneEnd::First { ZoneEnd::Last } else { ZoneEnd::First };
        for (from_end, key) in [(other, None), (frame.from_end, Some("w1~n1~n2"))] {
            assert!(city.keep_street(1, with_one_use(&city, drawn, from_end)));
            let (own, mut record) = city.street_record(1).unwrap();
            record.import = Some(POINTS_MOVED_SINCE - 1);
            let mut edits = Edits::new();
            edits.streets.insert(key.map_or(own, str::to_string), record);
            let back = City::load(&edits);
            assert!(back.took_street(1).is_some(), "the record is the street's still");
            assert_eq!(back.streets[&1].length_mm, drawn);
        }
    }

    #[test]
    fn edge_view_carries_the_calming_of_the_current_design_under_the_same_gate_as_the_uses() {
        use crate::street::model::{Calming, CalmingKind};
        let mut city = City::new();
        let frame = city.layout.zone_frame(0).unwrap();
        let with_table = |city: &City, length_mm: i32, from_end: ZoneEnd| {
            let mut s = with_one_use(city, Some(length_mm), from_end);
            s.curb.clear();
            s.calming = vec![Calming { from_mm: 10_000, length_mm: 7_000, kind: CalmingKind::Table, first: None }];
            s
        };
        assert!(city.view(0).edges[0].calming_mm.is_empty(), "none as imported");
        assert!(city.keep_street(1, with_table(&city, frame.length_mm, frame.from_end)));
        let edge = &city.view(0).edges[0];
        assert_eq!(edge.calming_mm.len(), 1);
        assert_eq!((edge.calming_mm[0].kind, edge.calming_mm[0].to_mm - edge.calming_mm[0].from_mm), (CalmingKind::Table, 7_000));
        assert!(city.keep_street(1, with_table(&city, frame.length_mm + 2_000, frame.from_end)));
        assert!(city.view(0).edges[0].calming_mm.is_empty(), "drawn on a length 2 m different");
    }

    #[test]
    fn the_imported_calming_is_the_streets_before_the_change() {
        use crate::street::model::{Calming, CalmingKind};
        let mut city = City::new();
        let frame = city.layout.zone_frame(0).unwrap();
        let edge = &city.view(0).edges[0];
        assert_eq!(edge.imported_calming_mm, edge.calming_mm, "the same, unedited");
        let mut s = with_one_use(&city, Some(frame.length_mm), frame.from_end);
        s.curb.clear();
        s.calming = vec![Calming { from_mm: 10_000, length_mm: 7_000, kind: CalmingKind::Table, first: None }];
        assert!(city.keep_street(1, s));
        let edge = &city.view(0).edges[0];
        assert_eq!(edge.calming_mm.len(), 1, "the table added");
        assert!(edge.imported_calming_mm.is_empty(), "none as imported");
    }

    #[test]
    fn edge_view_counts_a_stop_it_draws() {
        let mut city = City::new();
        let frame = city.layout.zone_frame(0).unwrap();
        let mut s = with_one_use(&city, Some(frame.length_mm), frame.from_end);
        s.curb.clear();
        s.stops = vec![crate::street::model::Stop {
            side: Side::Right,
            from_mm: 10_000,
            length_mm: 12_000,
            kind: crate::street::model::StopKind::Bulb,
            shelter: false,
            name: None,
        }];
        assert!(city.keep_street(1, s));
        let edge = &city.view(0).edges[0];
        assert!(!edge.stops_mm.is_empty());
        assert_eq!((edge.stop_count, edge.curb_count), (1, 0));
    }

    #[test]
    fn a_band_is_measured_from_node_a_when_zones_run_from_last() {
        let s = lane_added(200_000, 80_000, ZoneEnd::Last);
        // the host zone is the one at the anchored (last) end: its band lies 80 000 - 56 500 .. 80 000 from it. The lane
        // runs first to last, out of the far zone (the one toward the first end), so it ends there: a merge taper
        assert_eq!(zone_bands(&s, frame(200_000, ZoneEnd::Last)), vec![(1, 120_000, 120_000 + 56_500)]);
        assert_eq!(zone_breaks(&s, frame(200_000, ZoneEnd::Last)), vec![120_000]);
    }

    #[test]
    fn no_band_where_the_frame_does_not_match() {
        let s = lane_added(200_000, 100_000, ZoneEnd::First);
        assert!(zone_bands(&s, frame(200_000, ZoneEnd::Last)).is_empty());
        assert!(zone_bands(&s, None).is_empty());
    }

    #[test]
    fn a_band_is_clipped_to_its_zone() {
        let s = lane_added(200_000, 30_000, ZoneEnd::First);
        assert_eq!(zone_bands(&s, frame(200_000, ZoneEnd::First)), vec![(1, 0, 30_000)]);
    }

    #[test]
    fn a_clipped_band_does_not_take_the_previous_boundary() {
        // zones at 0, 100 000 and 120 000: the middle one is 20 000 long, shorter than the 52 500 taper before
        // boundary 2, which is clipped to the middle zone's start (boundary 1, which has no transition)
        let mut s = crate::street::model::zoned(Street::sample(0, Side::Right), &[0, 100_000, 120_000], 200_000);
        let mut own = s.segments.clone();
        let mut lane = crate::street::model::Segment::new(900, crate::shared::catalogue::kind_index("travel").unwrap(), 3_500);
        lane.direction = Some(0);
        own.push(lane);
        s.zones[2].segments = Some(own);
        assert_eq!(zone_bands(&s, frame(200_000, ZoneEnd::First)), vec![(2, 100_000, 120_000)]);
        assert_eq!(zone_breaks(&s, frame(200_000, ZoneEnd::First)), vec![100_000, 120_000]);
    }

    #[test]
    fn a_street_without_a_transition_has_no_band() {
        let s = crate::street::model::zoned(Street::sample(0, Side::Right), &[0, 100_000], 200_000);
        assert!(zone_bands(&s, frame(200_000, ZoneEnd::First)).is_empty());
    }

    /// The pieces of a section laid from the left edge of a street `row_mm` wide: kind, middle and width.
    fn laid(section: &[crate::street::model::Segment], row_mm: i32) -> Vec<(&'static str, i32, i32)> {
        let mut x = -row_mm / 2;
        section
            .iter()
            .map(|p| {
                let middle = x + p.width_mm / 2;
                x += p.width_mm;
                (KINDS[p.kind].id, middle, p.width_mm)
            })
            .collect()
    }

    /// The stretches of a street: where each runs and its pieces, as `laid` gives them.
    #[allow(clippy::type_complexity)]
    fn stretches_of(e: &EdgeView) -> Vec<(i32, i32, Vec<(&'static str, i32, i32)>)> {
        runs(&e.stretches)
    }

    /// The same of the street as imported.
    #[allow(clippy::type_complexity)]
    fn imported_of(e: &EdgeView) -> Vec<(i32, i32, Vec<(&'static str, i32, i32)>)> {
        runs(&e.imported)
    }

    #[allow(clippy::type_complexity)]
    fn runs(stretches: &[PieceStretch]) -> Vec<(i32, i32, Vec<(&'static str, i32, i32)>)> {
        stretches.iter().map(|s| (s.from_mm, s.to_mm, s.pieces.iter().map(|p| (p.kind, p.offset_mm, p.width_mm)).collect())).collect()
    }

    #[test]
    fn an_unzoned_street_is_one_stretch_of_its_pieces_at_their_widths_left_to_right() {
        let city = City::new();
        for e in &city.view(0).edges {
            let section = &city.streets[&e.uid].segments;
            assert_eq!(stretches_of(e), vec![(0, e.length_mm, laid(section, e.row_mm))]);
            let middles: Vec<i32> = e.stretches[0].pieces.iter().map(|p| p.offset_mm).collect();
            assert!(middles.windows(2).all(|w| w[0] < w[1]), "left to right: {middles:?}");
        }
    }

    #[test]
    fn a_zoned_street_has_each_zones_pieces_between_its_boundaries() {
        let mut city = City::new();
        let street = zoned_street(&city, 2, &[0, 3, 7], Some(1));
        assert!(city.keep_street(2, street.clone()));
        let e = &city.view(0).edges[1];
        let (first, second) = (e.zone_breaks_mm[0], e.zone_breaks_mm[1]);
        let (base, own) = (laid(&street.segments, e.row_mm), laid(street.zones[1].segments.as_ref().unwrap(), e.row_mm));
        assert_ne!(base, own);
        assert_eq!(stretches_of(e), vec![(0, first, base.clone()), (first, second, own), (second, e.length_mm, base)]);
    }

    #[test]
    fn zones_measured_from_the_last_end_run_from_node_a_in_reverse() {
        let mut city = City::new();
        let a = city.layout.edges[1].a;
        city.layout.nodes[a].source.clear();
        let mut street = zoned_street(&city, 2, &[0, 3], Some(1));
        street.from_end = ZoneEnd::Last;
        assert!(city.keep_street(2, street.clone()));
        let e = &city.view(0).edges[1];
        let at = e.zone_breaks_mm[0];
        let own = laid(street.zones[1].segments.as_ref().unwrap(), e.row_mm);
        assert_eq!(stretches_of(e), vec![(0, at, own), (at, e.length_mm, laid(&street.segments, e.row_mm))]);
    }

    #[test]
    fn zones_that_cannot_be_placed_give_one_stretch_of_the_first_zone() {
        let mut city = City::new();
        let mut flipped = zoned_street(&city, 2, &[0, 5], Some(0));
        flipped.from_end = ZoneEnd::Last;
        assert!(city.keep_street(2, flipped.clone()));
        let e = &city.view(0).edges[1];
        assert!(e.zone_breaks_mm.is_empty());
        assert_eq!(stretches_of(e), vec![(0, e.length_mm, laid(flipped.zones[0].segments.as_ref().unwrap(), e.row_mm))]);
        // a zone past the end of the road as loaded has no stretch: the ones before it go to that end
        let mut city = City::new();
        let length = city.layout.zone_frame(1).unwrap().length_mm;
        for end in [ZoneEnd::First, ZoneEnd::Last] {
            let mut beyond = zoned_street(&city, 2, &[0, 5, 8], Some(1));
            beyond.zones[2].from_mm = length + 1_000;
            beyond.length_mm = Some(length + 5_000);
            beyond.from_end = end;
            if end == ZoneEnd::Last {
                let a = city.layout.edges[1].a;
                city.layout.nodes[a].source.clear();
            }
            assert!(city.keep_street(2, beyond.clone()));
            let e = &city.view(0).edges[1];
            let at = e.zone_breaks_mm[0];
            let (base, own) = (laid(&beyond.segments, e.row_mm), laid(beyond.zones[1].segments.as_ref().unwrap(), e.row_mm));
            let (before, after) = if end == ZoneEnd::First { (base, own) } else { (own, base) };
            assert_eq!(stretches_of(e), vec![(0, at, before), (at, e.length_mm, after)]);
        }
    }

    #[test]
    fn the_stretches_are_the_current_design_not_the_street_as_imported() {
        let mut city = City::new();
        let mut street = city.streets[&2].clone();
        street.segments[0].width_mm += 100;
        street.segments[1].width_mm -= 100;
        assert!(city.keep_street(2, street.clone()));
        let e = &city.view(0).edges[1];
        let today = laid(&city.today_streets[&2].segments, e.row_mm);
        assert_eq!(e.stretches[0].pieces[0].width_mm, today[0].2 + 100);
        assert_eq!(stretches_of(e), vec![(0, e.length_mm, laid(&street.segments, e.row_mm))]);
    }

    #[test]
    fn the_imported_stretches_are_the_reports_before_and_the_stretches_the_edit() {
        let mut city = City::new();
        let mut street = city.streets[&2].clone();
        street.segments[0].width_mm += 100;
        street.segments[1].width_mm -= 100;
        assert!(city.keep_street(2, street.clone()));
        let e = &city.view(0).edges[1];
        let before = city.street_editor_today(2, 0).unwrap().snapshot();
        assert_eq!(stretches_of(e), vec![(0, e.length_mm, laid(&street.segments, e.row_mm))]);
        let imported = imported_of(e);
        assert_eq!(imported, vec![(0, e.length_mm, laid(&before.segments, e.row_mm))]);
        assert_ne!(imported, stretches_of(e));
    }

    #[test]
    fn a_street_given_zones_is_one_imported_stretch() {
        let mut city = City::new();
        let street = zoned_street(&city, 2, &[0, 3, 7], Some(1));
        assert!(city.keep_street(2, street));
        let e = &city.view(0).edges[1];
        assert_eq!(e.stretches.len(), 3);
        let before = city.street_editor_today(2, 0).unwrap().snapshot();
        assert_eq!(imported_of(e), vec![(0, e.length_mm, laid(&before.segments, e.row_mm))]);
    }

    #[test]
    fn an_unedited_street_is_the_same_before_and_after() {
        let city = City::new();
        for e in &city.view(0).edges {
            let imported = imported_of(e);
            assert_eq!(imported, stretches_of(e), "street {}", e.uid);
        }
    }

    #[test]
    fn a_timed_lane_is_its_noon_kind_in_the_stretches() {
        let kind = |id: &str| KINDS.iter().position(|k| k.id == id).unwrap();
        let shown = |from_min: i32, to_min: i32| {
            let mut city = City::new();
            let mut street = city.streets[&2].clone();
            let lane = street.segments.iter().position(|p| KINDS[p.kind].id == "travel").expect("a driving lane");
            let base = &mut street.segments[lane];
            let (material, direction) = (base.material, base.direction);
            base.variants.push(crate::street::model::Variant { kind: kind("bus"), material, direction, from_min, to_min, days: None });
            assert!(city.keep_street(2, street));
            city.view(0).edges[1].stretches[0].pieces[lane].kind
        };
        assert_eq!(shown(11 * 60, 13 * 60), "bus", "a window that holds noon");
        assert_eq!(shown(6 * 60, 9 * 60), "travel", "a window that does not");
    }

    #[test]
    fn a_street_without_zones_has_one_zone_and_no_break() {
        let city = City::new();
        for e in &city.view(0).edges {
            assert_eq!((e.zones, e.zone_breaks_mm.clone()), (1, Vec::new()));
        }
    }

    /// What the junction at `node` reads of street `edge`.
    fn arm_section(city: &City, node: usize, edge: u32) -> Street {
        let state = city.with_streets(node, &city.junction(node_uid(node)).unwrap(), 0);
        state.arms.iter().find(|a| a.edge == edge).and_then(|a| a.section.clone()).unwrap()
    }

    #[test]
    fn a_junction_arm_reads_the_zone_at_its_end_from_both_ends() {
        let mut city = City::new();
        // Edge 2 joins node 1 (a) to node 6 (b); both are junctions.
        let street = zoned_street(&city, 2, &[0, 5], Some(1));
        let (first, last) = (street.sections()[0].to_vec(), street.sections()[1].to_vec());
        assert_ne!(first, last);
        assert!(city.keep_street(2, street.clone()));
        let plain = |segments: Vec<crate::street::model::Segment>| Street { segments, zones: Vec::new(), length_mm: None, ..street.clone() };
        assert_eq!(arm_section(&city, 1, 2), plain(first.clone()), "at a, the first zone as it is");
        assert_eq!(arm_section(&city, 6, 2), plain(last.clone()).reversed(), "at b, the last zone reversed");
        // anchored at the last end, the zone nearest each end swaps
        let mut other = street.clone();
        other.from_end = crate::street::model::ZoneEnd::Last;
        assert!(city.keep_street(2, other));
        assert_eq!(arm_section(&city, 1, 2), plain(last), "at a, the last zone");
        assert_eq!(arm_section(&city, 6, 2), plain(first).reversed(), "at b, the first zone reversed");
    }

    fn arm_beyond(city: &City, node: usize, edge: u32) -> Option<crate::street::model::Beyond> {
        let state = city.with_streets(node, &city.junction(node_uid(node)).unwrap(), 0);
        state.arms.iter().find(|a| a.edge == edge).unwrap().beyond.clone()
    }

    #[test]
    fn an_arm_carries_the_beyond_of_its_street() {
        let mut city = City::new();
        // Edge 2 joins node 1 (a) to node 6 (b); zone 1 is the pocket at a, zone 2 has its own section.
        let street = zoned_street(&city, 2, &[0, 5], Some(1));
        assert!(city.keep_street(2, street));
        let length = city.layout.zone_frame(1).unwrap().length_mm;
        let at_a = arm_beyond(&city, 1, 2).expect("a boundary beyond the end at a");
        assert_eq!(at_a.boundary_mm, length / 10 * 5);
        let at_b = arm_beyond(&city, 6, 2).expect("the street has a boundary seen from b too");
        assert_eq!(at_b.boundary_mm, length - length / 10 * 5);
        // a street of one zone has none
        assert_eq!(arm_beyond(&city, 1, 1), None);
    }

    #[test]
    fn a_zone_wider_than_the_street_gives_no_arm_a_beyond() {
        let mut city = City::new();
        let mut street = zoned_street(&city, 2, &[0, 5], None);
        let mut section = street.segments.clone();
        let mut lane = section.iter().find(|g| g.kind == crate::shared::catalogue::kind_index("travel").unwrap()).unwrap().clone();
        lane.uid = street.next_uid - 1;
        lane.width_mm = 3_300;
        section.push(lane);
        street.zones[1].segments = Some(section);
        assert!(city.keep_street(2, street), "the street is kept with its zones");
        assert_eq!(city.streets[&2].zones.len(), 2);
        assert_eq!(arm_beyond(&city, 1, 2), None);
        assert_eq!(arm_beyond(&city, 6, 2), None);
    }

    #[test]
    fn an_under_filled_zone_gives_the_arm_a_beyond_that_the_junction_draws_and_checks() {
        let mut city = City::new();
        let length = city.layout.zone_frame(1).unwrap().length_mm;
        let mut street = zoned_street(&city, 2, &[0, 1], None);
        // the end zone drops a driving lane and leaves its width unused: "left to use", which still fits
        let mut section = street.segments.clone();
        let lane = section.iter().position(|g| g.kind == crate::shared::catalogue::kind_index("travel").unwrap()).unwrap();
        section.remove(lane);
        assert!(section.iter().map(|g| g.width_mm).sum::<i32>() < street.row_mm);
        street.zones[0].segments = Some(section);
        assert!(city.keep_street(2, street));
        let b = arm_beyond(&city, 1, 2).expect("a street with width left to use still has a beyond");
        assert_eq!(b.boundary_mm, length / 10);
        let view = city.junction_editor(node_uid(1), 0).unwrap().view();
        let arm = view.arms.iter().find(|a| !a.beyond.is_empty()).expect("the junction draws the beyond");
        assert!(!arm.beyond_marks.is_empty());
        assert!(view.checks.iter().any(|c| c.id == "approach"), "the approach check runs");
    }

    #[test]
    fn a_zone_edit_reaches_an_open_junction() {
        let mut city = City::new();
        let street = zoned_street(&city, 2, &[0, 5], Some(1));
        assert!(city.keep_street(2, street));
        let before = city.junction_editor(node_uid(1), 0).unwrap();
        let first = arm_beyond(&city, 1, 2).unwrap();
        let moved = zoned_street(&city, 2, &[0, 3], Some(1));
        assert!(city.keep_street(2, moved));
        let after = city.junction_editor(node_uid(1), 0).unwrap();
        assert!(!after.drawn_as(&before), "the junction open is not drawn as the city now has it");
        assert_ne!(arm_beyond(&city, 1, 2).unwrap(), first);
        assert_eq!(after.current().arms.iter().find(|a| a.edge == 2).unwrap().beyond, arm_beyond(&city, 1, 2));
    }

    #[test]
    fn the_beyond_is_not_kept() {
        let mut city = City::new();
        let street = zoned_street(&city, 2, &[0, 5], Some(1));
        assert!(city.keep_street(2, street));
        let j = city.junction_editor(node_uid(1), 0).unwrap();
        assert!(j.current().arms.iter().any(|a| a.beyond.is_some()), "the open junction has one");
        let kept = j.snapshot();
        assert!(kept.arms.iter().all(|a| a.beyond.is_none() && a.section.is_none()));
        assert!(!serde_json::to_string(&j.current()).unwrap().contains("beyond"));
        assert!(city.all_junctions().iter().all(|(_, s)| s.arms.iter().all(|a| a.beyond.is_none())));
    }

    /// Street `uid` as the city has it, with a stop of 10 m from `from_mm` on its right (the city's length for it).
    fn with_stop(city: &City, uid: u32, from_mm: i32) -> Street {
        let length = city.layout.zone_frame(uid as usize - 1).unwrap().length_mm;
        let mut s = city.streets[&uid].clone();
        s.length_mm = Some(length);
        s.stops = vec![crate::street::model::Stop {
            side: Side::Right,
            from_mm,
            length_mm: 10_000,
            kind: crate::street::model::StopKind::Curb,
            shelter: false,
            name: None,
        }];
        s
    }

    fn arm_stops(city: &City, node: usize, edge: u32) -> Vec<EndStop> {
        let state = city.with_streets(node, &city.junction(node_uid(node)).unwrap(), 0);
        state.arms.iter().find(|a| a.edge == edge).unwrap().stops.clone()
    }

    /// What both pages say of the stops of street 2 at node `n`'s end, in `region`: for each stop, whether the
    /// junction has the bus entering and whether the lane it names runs toward the centre in the arm's profile, and
    /// whether the junction and the street page both find the stop clear of the junction.
    fn both_pages(side: Side, from_mm: i32, region: usize) -> (Vec<(bool, bool)>, bool, bool) {
        let mut city = City::new();
        let mut street = with_stop(&city, 2, from_mm);
        street.stops[0].side = side;
        assert!(city.keep_street(2, street));
        let j = city.junction_editor(node_uid(1), region).unwrap();
        let arm = j.current().arms.iter().find(|a| a.edge == 2).unwrap().clone();
        let prof = arm.profile(region);
        let lanes = arm.stops.iter().map(|e| (e.enters, e.lane.is_some_and(|l| prof.pieces[l].direction == Some("toward")))).collect();
        let junction_ok = j.view().checks.iter().find(|c| c.id == "stop-clear").unwrap().ok;
        let street_ok = city.street_editor(2, region).unwrap().view().checks.iter().find(|c| c.id == "stop-junction").is_none_or(|c| c.ok);
        (lanes, junction_ok, street_ok)
    }

    #[test]
    fn both_pages_judge_a_stop_alike_whichever_side_the_region_drives_on() {
        // City::new() is right-hand traffic; region 3 (the United Kingdom) drives on the left.
        for region in [0, 3] {
            for side in [Side::Left, Side::Right] {
                for from_mm in [1_000, 12_000, 30_000] {
                    let (lanes, junction_ok, street_ok) = both_pages(side, from_mm, region);
                    assert_eq!(lanes.len(), 1);
                    assert_eq!(lanes[0].0, lanes[0].1, "enters agrees with the lane's direction: region {region} {side:?} {from_mm}");
                    assert_eq!(junction_ok, street_ok, "the pages agree: region {region} {side:?} {from_mm}");
                }
            }
        }
    }

    #[test]
    fn in_a_left_hand_region_a_right_hand_streets_right_stop_is_near_side() {
        // Opened in the United Kingdom the street's right-hand side is the far side of the arm's approach.
        assert!(both_pages(Side::Left, 12_000, 0).0[0].0, "right-hand traffic: the left stop enters");
        assert!(!both_pages(Side::Right, 12_000, 0).0[0].0);
        assert!(!both_pages(Side::Left, 12_000, 3).0[0].0, "left-hand traffic: the left stop is far-side");
        assert!(both_pages(Side::Right, 12_000, 3).0[0].0);
    }

    #[test]
    fn an_arm_carries_the_stops_of_its_street() {
        let mut city = City::new();
        let street = with_stop(&city, 2, 12_000);
        assert!(city.keep_street(2, street));
        let at_a = arm_stops(&city, 1, 2);
        assert_eq!(at_a.len(), 1);
        assert_eq!((at_a[0].near_mm, at_a[0].far_mm, at_a[0].index), (12_000, 22_000, 0));
        // seen from b, the same stop is measured from the last end, on the other side
        let length = city.layout.zone_frame(1).unwrap().length_mm;
        let at_b = arm_stops(&city, 6, 2);
        assert_eq!(at_b.len(), 1);
        assert_eq!((at_b[0].near_mm, at_b[0].far_mm, at_b[0].side), (length - 22_000, length - 12_000, Side::Left));
        assert!(arm_stops(&city, 1, 1).is_empty(), "a street with no stops gives its arm none");
    }

    #[test]
    fn a_stop_edit_reaches_an_open_junction() {
        let mut city = City::new();
        let before = city.junction_editor(node_uid(1), 0).unwrap();
        assert!(before.current().arms.iter().all(|a| a.stops.is_empty()));
        assert!(city.keep_street(2, with_stop(&city, 2, 12_000)));
        let after = city.junction_editor(node_uid(1), 0).unwrap();
        assert!(!after.drawn_as(&before), "the junction open is not drawn as the city now has it");
        let open = &after.current().arms.iter().find(|a| a.edge == 2).unwrap().stops;
        assert_eq!(open.len(), 1, "the stop is on the arm of the junction that was opened after the edit");
        assert_eq!(open, &arm_stops(&city, 1, 2));
    }

    #[test]
    fn the_stops_are_not_kept() {
        let mut city = City::new();
        assert!(city.keep_street(2, with_stop(&city, 2, 12_000)));
        let j = city.junction_editor(node_uid(1), 0).unwrap();
        assert!(j.current().arms.iter().any(|a| !a.stops.is_empty()), "the open junction has them");
        assert!(j.snapshot().arms.iter().all(|a| a.stops.is_empty()));
        assert!(!serde_json::to_string(&j.current()).unwrap().contains("stops"));
        assert!(city.all_junctions().iter().all(|(_, s)| s.arms.iter().all(|a| a.stops.is_empty())));
    }

    /// Street `uid` as the city has it, with a parking use of 6 m from `from_mm` on its right.
    fn with_use(city: &City, uid: u32, from_mm: i32) -> Street {
        let length = city.layout.zone_frame(uid as usize - 1).unwrap().length_mm;
        let mut s = city.streets[&uid].clone();
        s.length_mm = Some(length);
        s.curb = vec![crate::street::model::Instance { side: Side::Right, from_mm, length_mm: 6_000, use_: crate::street::model::Use::Parking }];
        s
    }

    #[test]
    fn an_arm_carries_the_curbside_uses_of_its_street_and_keeps_none() {
        let mut city = City::new();
        assert!(city.keep_street(2, with_use(&city, 2, 12_000)));
        let state = city.with_streets(1, &city.junction(node_uid(1)).unwrap(), 0);
        let arm = state.arms.iter().find(|a| a.edge == 2).unwrap();
        assert_eq!(arm.curb_near.len(), 1);
        assert_eq!((arm.curb_near[0].near_mm, arm.curb_near[0].far_mm), (12_000, 18_000));
        assert!(state.arms.iter().filter(|a| a.edge != 2).all(|a| a.curb_near.is_empty()));
        let j = city.junction_editor(node_uid(1), 0).unwrap();
        assert!(j.snapshot().arms.iter().all(|a| a.curb_near.is_empty()));
        assert!(!serde_json::to_string(&j.current()).unwrap().contains("curb_near"));
        assert!(city.all_junctions().iter().all(|(_, s)| s.arms.iter().all(|a| a.curb_near.is_empty())));
    }

    #[test]
    fn end_infos_carry_the_reach_of_a_street_with_stops() {
        let mut city = City::new();
        assert!(city.keep_street(2, with_stop(&city, 2, 12_000)));
        let e = city.edge_index(2).unwrap();
        let n = city.layout.edges[e].a;
        let reach = |city: &City| city.street_end_infos(2, 0)[0].reach_mm;
        let arm_of = |city: &City| {
            let state = city.with_streets(n, &city.junction(node_uid(n)).unwrap(), 0);
            let arm = state.arms.iter().find(|a| a.edge == 2).unwrap().clone();
            let mouth = crate::junction::model::read_model::layout(&state, 0).unwrap().arms[state.arms.iter().position(|a| a.uid == arm.uid).unwrap()]
                .mouth
                .round() as i32;
            (arm, mouth)
        };
        let (arm, mouth) = arm_of(&city);
        let c = arm.crossing.expect("the sample junction's arm has a crossing");
        assert_eq!(reach(&city), mouth + c.setback_mm + c.width_mm);
        let uid = node_uid(n);
        city.junction_mut(uid).unwrap().arms.iter_mut().filter(|a| a.edge == 2).for_each(|a| a.crossing = None);
        let (_, mouth) = arm_of(&city);
        assert_eq!(reach(&city), mouth);
        assert!(mouth > 0);
    }

    #[test]
    fn a_street_that_returns_to_its_junction_has_one_arm_at_its_first_end() {
        let arm = |uid, edge| {
            let mut a = Arm::new(uid, 0, 0);
            a.edge = edge;
            a
        };
        let arms = [arm(1, 5), arm(2, 7), arm(4, 9)];
        let uid = |first, loops| arm_at_end(&arms, 7, first, loops).map(|a| a.uid);
        assert_eq!((uid(true, true), uid(false, true)), (Some(2), None), "a loop: the one arm is its first end's");
        assert_eq!((uid(true, false), uid(false, false)), (Some(2), Some(2)), "otherwise the one arm");
        assert_eq!(arm_at_end(&arms, 8, true, false).map(|a| a.uid), None);
    }

    #[test]
    fn a_street_without_stops_does_not_compute_the_reach() {
        let city = City::new();
        let infos = city.street_end_infos(2, 0);
        assert!(infos.iter().any(|i| i.crossing), "the ends are junctions with crossings");
        assert!(infos.iter().all(|i| i.reach_mm == 0));
    }

    #[test]
    fn a_one_zone_street_gives_the_arm_it_always_gave() {
        let city = City::new();
        for (edge, e) in city.layout.edges.iter().enumerate() {
            for node in [e.a, e.b] {
                let street = &city.streets[&(edge as u32 + 1)];
                let old = if e.a == node { street.clone() } else { street.reversed() };
                assert_eq!(seen_from(&city.layout, edge, node, street), old);
            }
        }
    }

    #[test]
    fn an_edit_to_a_junction_never_changes_a_zone() {
        let mut city = City::new();
        let street = zoned_street(&city, 2, &[0, 5], Some(1));
        assert!(city.keep_street(2, street));
        let before = city.streets[&2].clone();
        let mut j = city.junction_editor(node_uid(1), 0).unwrap();
        let arm = j.current().arms[0].uid;
        assert!(j.set_corner(arm, 7_000));
        assert!(city.keep_junction(node_uid(1), j.snapshot()));
        assert_eq!(city.streets[&2], before);
    }

    #[test]
    fn a_zoned_record_whose_zones_are_not_sound_is_not_applied_or_kept() {
        let mut city = City::new();
        let mut bad = zoned_street(&city, 2, &[0, 5], Some(1));
        let length = bad.length_mm.unwrap();
        bad.zones[1].from_mm = length + 1_000; // beyond the length it was drawn against
        let today = city.today_streets[&2].clone();
        assert!(!bad.is_sound());
        assert!(!city.keep_street(2, bad.clone()), "the room still matches, but it is not kept, and that is what is said");
        assert_eq!(city.streets[&2], today);
        let mut edits = Edits::new();
        let (key, mut record) = city.street_record(2).unwrap();
        record.import = Some(cityloom_streetsmodel::IMPORTER_VERSION);
        record.street = bad;
        edits.streets.insert(key, record);
        let back = City::load(&edits);
        assert_eq!(back.streets[&2], today, "and not applied on load");
    }

    #[test]
    fn the_zone_frame_anchors_at_the_first_end_when_it_is_an_osm_node_else_at_the_second_and_none_when_both_are_cut() {
        use crate::street::model::{ZoneEnd, ZoneFrame};
        let mut city = City::new();
        let length = path_mm(&city.layout.shape_of(0)).round() as i32;
        assert!(length > 0);
        assert_eq!(city.layout.zone_frame(0), Some(ZoneFrame { length_mm: length, from_end: ZoneEnd::First }));
        let (a, b) = (city.layout.edges[0].a, city.layout.edges[0].b);
        city.layout.nodes[a].source.clear();
        assert_eq!(city.layout.zone_frame(0), Some(ZoneFrame { length_mm: length, from_end: ZoneEnd::Last }));
        city.layout.nodes[b].source.clear();
        assert_eq!(city.layout.zone_frame(0), None);
    }

    #[test]
    fn the_street_editor_carries_the_frame_and_a_street_cut_at_both_ends_refuses_to_split() {
        let mut city = City::new();
        let e = city.street_editor(1, 0).unwrap();
        assert_eq!(e.frame(), city.layout.zone_frame(0));
        let (a, b) = (city.layout.edges[0].a, city.layout.edges[0].b);
        city.layout.nodes[a].source.clear();
        city.layout.nodes[b].source.clear();
        let mut e = city.street_editor(1, 0).unwrap();
        assert_eq!(e.frame(), None);
        assert_eq!(e.split_zone(None), Err(crate::street::model::ZoneRefusal::NoAnchor));
    }

    #[test]
    fn a_street_zoned_in_one_area_and_loaded_shorter_in_another_keeps_its_zones_and_the_record_on_write() {
        let mut city = City::new();
        let frame = city.layout.zone_frame(1).unwrap();
        // drawn on a road 2 m longer than the one loaded
        let drawn = frame.length_mm + 2_000;
        let mut street = zoned_street(&city, 2, &[0, 5], Some(1));
        street.length_mm = Some(drawn);
        street.zones[1].from_mm = drawn / 2;
        assert!(street.is_sound());
        assert!(city.keep_street(2, street.clone()));
        let mut e = city.street_editor(2, 0).unwrap();
        let elsewhere = e.view().zones.elsewhere.expect("another length");
        assert_eq!((elsewhere.drawn_mm, elsewhere.loaded_mm), (drawn, frame.length_mm));
        let piece = e.snapshot().segments[0].clone();
        assert!(e.set_width(piece.uid, piece.width_mm - 100));
        let written = e.snapshot();
        assert_eq!(written.length_mm, Some(drawn));
        assert_eq!(written.zones.iter().map(|z| z.from_mm).collect::<Vec<_>>(), street.zones.iter().map(|z| z.from_mm).collect::<Vec<_>>());
        assert!(city.keep_street(2, written));
        assert_eq!(city.streets[&2].length_mm, Some(drawn));
    }

    #[test]
    fn a_zone_copied_from_a_failing_base_is_not_flagged_but_one_that_breaks_a_check_the_original_passed_is() {
        let mut city = City::new();
        // street 1 as first laid out breaks a check: every piece as wide as it goes
        let mut e = city.street_editor(1, 0).unwrap();
        for g in e.snapshot().segments {
            e.set_width(g.uid, 1_000_000);
        }
        let bad = e.snapshot();
        assert!(e.view().checks.iter().any(|c| !c.ok), "the base fails a check");
        city.today_streets.insert(1, bad.clone());
        let length = city.layout.zone_frame(0).unwrap().length_mm;
        city.streets.insert(1, crate::street::model::zoned(bad, &[0, length / 2], length));
        let v = city.view(0);
        assert!(v.edges[0].ok && v.edges[0].failing.is_empty(), "copied from a failing base: not flagged");
        // street 2 passes; its second zone is widened until it does not fit
        let mut wide = city.street_editor(2, 0).unwrap();
        for g in wide.snapshot().segments {
            wide.set_width(g.uid, 1_000_000);
        }
        let mut s = zoned_street(&city, 2, &[0, 5], None);
        s.zones[1].segments = Some(wide.snapshot().segments);
        assert!(city.keep_street(2, s));
        let v = city.view(0);
        assert!(!v.edges[1].ok && !v.edges[1].failing.is_empty(), "a zone that breaks a check the original passed is flagged");
        assert!(v.edges[1].edited);
        assert_eq!(v.edges.iter().filter(|e| !e.ok).count(), 1, "only the street itself; the junctions at its ends are counted apart");
    }

    #[test]
    fn the_map_shows_the_zone_at_the_anchored_end() {
        let mut city = City::new();
        let street = zoned_street(&city, 2, &[0, 5], Some(1));
        let first: i32 = street.sections()[0].iter().map(|s| s.width_mm).sum();
        assert!(city.keep_street(2, street));
        let v = city.view(0);
        assert_eq!(v.edges[1].total_mm, first);
        assert!(v.edges[1].edited);
    }

    #[test]
    fn an_edit_to_a_zone_keeps_a_street_found_by_its_width() {
        let mut city = City::new();
        let mut e = city.street_editor(2, 0).unwrap();
        let length = city.layout.zone_frame(1).unwrap().length_mm;
        assert!(e.split_zone(Some(length / 2)).is_ok());
        let piece = e.snapshot().segments[0].clone();
        assert!(e.set_width(piece.uid, piece.width_mm + 100));
        let s = e.snapshot();
        assert_eq!(s.row_mm, city.today_streets[&2].row_mm);
        assert!(city.has_room_of(2, s.row_mm));
        assert!(city.keep_street(2, s.clone()));
        let back = City::load(&edits_of(&city));
        assert_eq!(back.streets[&2], s, "found by its width and key");
    }

    /// The sample city with street 1 bent (30 m east, then 40 m south), its layout origin 100 m east and 200 m north
    /// of its network's.
    fn bent_on_a_network() -> City {
        let mut layout = Layout::sample();
        layout.origin_m = Some((100.0, 200.0));
        layout.edges[0].shape = Some(vec![(0, 0), (30_000, 0), (30_000, 40_000)]);
        City::on(layout)
    }

    #[test]
    fn a_point_beside_the_middle_is_half_way() {
        // 3 m east of the point 5 m down the second leg
        assert_eq!(bent_on_a_network().along_street_mm(1, 133.0, 195.0), Some(35_000));
    }

    #[test]
    fn a_point_past_the_first_end_is_negative() {
        // 4 m short of the first end and 2 m beside the first leg
        assert_eq!(bent_on_a_network().along_street_mm(1, 96.0, 198.0), Some(-4_000));
    }

    #[test]
    fn a_point_past_the_last_end_is_over_the_length() {
        // 6 m beyond the last end and 1 m beside the second leg
        assert_eq!(bent_on_a_network().along_street_mm(1, 131.0, 154.0), Some(76_000));
    }

    #[test]
    fn the_sample_city_on_no_network_has_no_answer() {
        assert_eq!(City::new().along_street_mm(1, 0.0, 0.0), None);
        assert_eq!(bent_on_a_network().along_street_mm(99, 133.0, 195.0), None);
    }

    #[test]
    fn a_point_outside_the_bend_is_at_the_bend() {
        assert_eq!(bent_on_a_network().along_street_mm(1, 133.0, 204.0), Some(30_000));
    }

    #[test]
    fn points_of_the_line_given_twice_are_passed_over() {
        let mut city = bent_on_a_network();
        city.layout.edges[0].shape = Some(vec![(0, 0), (0, 0), (30_000, 0), (30_000, 0)]);
        assert_eq!(city.along_street_mm(1, 96.0, 198.0), Some(-4_000));
        assert_eq!(city.along_street_mm(1, 136.0, 198.0), Some(36_000));
        city.layout.edges[0].shape = Some(vec![(0, 0), (0, 0)]);
        assert_eq!(city.along_street_mm(1, 96.0, 198.0), None);
    }
}
