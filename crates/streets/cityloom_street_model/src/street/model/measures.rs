//! The lane arrangements of the Transit Priority Atlas toolbox (families A to
//! F) as the street editor models them: recognising which of them a section
//! forms, what each is missing, and arranging a section as one.
//!
//! The definitions are CityLoom's own simplification of the Atlas's names,
//! worded in the comments below. They are not the Atlas's guidance.

use serde::Serialize;

use crate::street::model::{Segment, Variant};
use cityloom_util_text_model::catalogue::{DirectionRule, KINDS, Side, kind_index};
use cityloom_util_text_model::i18n::{Args, I18n};

/// One measure: its Atlas code, and whether it is for a freeway. Its name is the Atlas's (`name`).
pub struct Def {
    pub code: &'static str,
    /// `Some(true)` only on a freeway, `Some(false)` only off one.
    pub freeway: Option<bool>,
}

pub const DEFS: [Def; 14] = [
    Def { code: "A1", freeway: Some(false) },
    Def { code: "A2", freeway: Some(false) },
    Def { code: "A3", freeway: Some(false) },
    Def { code: "B1", freeway: Some(false) },
    Def { code: "B2", freeway: Some(true) },
    Def { code: "B3", freeway: Some(false) },
    Def { code: "B4", freeway: Some(false) },
    Def { code: "C1", freeway: Some(false) },
    Def { code: "D1", freeway: Some(false) },
    Def { code: "E1", freeway: Some(false) },
    Def { code: "E2", freeway: Some(false) },
    Def { code: "E3", freeway: Some(true) },
    Def { code: "F1", freeway: Some(false) },
    Def { code: "F2", freeway: Some(false) },
];

/// A transit lane should be at least this wide (synthetic).
pub const MIN_TRANSIT_LANE_MM: i32 = 3_300;

/// What is wrong with a measure that is recognised, said by `Problem::say` in the language of the page.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub enum Problem {
    /// A transit lane narrower than `MIN_TRANSIT_LANE_MM`.
    NarrowTransitLane { width_mm: i32 },
    /// Center-running lanes with no median or platform beside them.
    NoPlatform,
}

impl Problem {
    pub fn say(&self, i18n: &I18n) -> String {
        match self {
            Problem::NarrowTransitLane { width_mm } => {
                i18n.tr("problem-narrow-lane", &Args::new().str("width", width_mm.to_string()).str("min", MIN_TRANSIT_LANE_MM.to_string()))
            }
            Problem::NoPlatform => i18n.tr("problem-no-platform", &Args::new()),
        }
    }
}

pub struct Found {
    pub code: &'static str,
    pub present: bool,
    pub problems: Vec<Problem>,
}

fn id(s: &Segment) -> &'static str {
    KINDS[s.kind].id
}

fn is_road(s: &Segment) -> bool {
    cityloom_util_text_model::catalogue::is_roadway(s.kind)
}

/// Which direction (0 away, 1 toward) lanes on the left half of the street run.
fn left_half(side: Side) -> usize {
    usize::from(side == Side::Right)
}

/// Recognises the measures a section forms. `raw` is the section with its
/// other-times windows; `now` is the same section as it is at the shown time.
pub fn detect(raw: &[Segment], now: &[Segment], side: Side, freeway: bool) -> Vec<Found> {
    let road = Road::of(raw, now, side);

    // What any transit lane needs, and what centre-running lanes need besides.
    let base: Vec<Problem> = road
        .bus
        .iter()
        .map(|&i| road.pieces[i].width_mm)
        .filter(|&width_mm| width_mm < MIN_TRANSIT_LANE_MM)
        .map(|width_mm| Problem::NarrowTransitLane { width_mm })
        .collect();
    let median_beside =
        now.iter().enumerate().any(|(k, s)| id(s) == "median" && (k > 0 && id(&now[k - 1]) == "bus" || k + 1 < now.len() && id(&now[k + 1]) == "bus"));
    DEFS.iter()
        .map(|d| {
            let present = road.shows(d.code, freeway);
            let mut problems = Vec::new();
            if present {
                for b in &base {
                    if !problems.contains(b) {
                        problems.push(b.clone());
                    }
                }
                if matches!(d.code, "B1" | "B2") && !median_beside {
                    problems.push(Problem::NoPlatform);
                }
            }
            Found { code: d.code, present, problems }
        })
        .collect()
}

/// The roadway of a section, as the measures look at it.
struct Road<'a> {
    pieces: Vec<&'a Segment>,
    /// The roadway with its other-times windows.
    raw: Vec<&'a Segment>,
    side: Side,
    /// Where the bus lanes are in `pieces`.
    bus: Vec<usize>,
    /// How many general traffic lanes there are.
    general: usize,
    /// Bus lanes both ways.
    both_ways: bool,
    /// The bus lanes are next to each other.
    contiguous: bool,
    /// The way all general traffic goes, when it all goes one way.
    one_way: Option<usize>,
}

impl<'a> Road<'a> {
    fn of(raw: &'a [Segment], now: &'a [Segment], side: Side) -> Road<'a> {
        let pieces: Vec<&Segment> = now.iter().filter(|s| is_road(s)).collect();
        let n = pieces.len();
        let bus: Vec<usize> = (0..n).filter(|&i| id(pieces[i]) == "bus").collect();
        let runs = |d: usize| bus.iter().any(|&i| pieces[i].direction == Some(d));
        let dirs: Vec<usize> = pieces.iter().filter(|s| id(s) == "travel").filter_map(|s| s.direction).collect();
        Road {
            raw: raw.iter().filter(|s| is_road(s)).collect(),
            side,
            general: pieces.iter().filter(|s| id(s) == "travel").count(),
            both_ways: runs(0) && runs(1),
            contiguous: !bus.is_empty() && bus[bus.len() - 1] - bus[0] + 1 == bus.len(),
            one_way: dirs.first().copied().filter(|&first| dirs.iter().all(|&d| d == first)),
            bus,
            pieces,
        }
    }

    fn has(&self, kind: &str) -> bool {
        self.pieces.iter().any(|s| id(s) == kind)
    }

    fn at_edge(&self, i: usize) -> bool {
        i == 0 || i + 1 == self.pieces.len()
    }

    /// One in from an edge, with parking or loading outside.
    fn offset(&self, i: usize) -> bool {
        let n = self.pieces.len();
        let kerbed = |k: usize| matches!(id(self.pieces[k]), "parking" | "loading");
        (i == 1 && kerbed(0)) || (i + 2 == n && kerbed(n - 1))
    }

    /// A lane runs with the traffic of its half of the street unless it is two-way.
    fn with_flow(&self, i: usize) -> bool {
        let half = if i < self.pieces.len() / 2 { left_half(self.side) } else { 1 - left_half(self.side) };
        self.pieces[i].direction.is_none_or(|d| d == half)
    }

    /// Against the traffic of a one-way street.
    fn contra(&self, i: usize) -> bool {
        self.one_way.is_some_and(|way| self.pieces[i].direction.is_some_and(|d| d != way))
    }

    /// One bus lane, away from both edges.
    fn centre_one(&self) -> bool {
        self.bus.len() == 1 && !self.at_edge(self.bus[0])
    }

    /// Bus lanes both ways side by side, away from both edges.
    fn centre_pair(&self) -> bool {
        self.both_ways && self.contiguous && self.bus.len() >= 2 && self.bus[0] > 0 && self.bus[self.bus.len() - 1] + 1 < self.pieces.len()
    }

    /// A lone centre lane that turns round at other times.
    fn alternating(&self) -> bool {
        let lane = self.raw.iter().find(|s| id(s) == "bus");
        self.centre_one()
            && lane.is_some_and(|s| {
                s.direction.is_some() && s.variants.iter().any(|v| KINDS[v.kind].id == "bus" && v.direction.is_some() && v.direction != s.direction)
            })
    }

    /// The first or last roadway piece, as it is at any time of day, is `a` at some times and `b` at others.
    fn edge_turns(&self, a: &str, b: &str) -> bool {
        let turns =
            |s: &&Segment| (id(s) == a && s.variants.iter().any(|v| KINDS[v.kind].id == b)) || (id(s) == b && s.variants.iter().any(|v| KINDS[v.kind].id == a));
        self.raw.first().is_some_and(turns) || self.raw.last().is_some_and(turns)
    }

    /// Whether the section forms measure `code`.
    fn shows(&self, code: &str, freeway: bool) -> bool {
        match code {
            "A1" | "A2" | "A3" => !freeway && self.shows_transit_only(code),
            "B2" => freeway && self.centre_pair(),
            "E2" => self.edge_turns("parking", "bus"),
            "E3" => freeway && (self.bus.iter().any(|&i| self.at_edge(i)) || self.edge_turns("shoulder", "bus")),
            _ => !freeway && self.shows_shared(code),
        }
    }

    /// The streets given to buses: no general lane and no parking.
    fn shows_transit_only(&self, code: &str) -> bool {
        let both = self.general == 0 && !self.has("parking") && self.both_ways;
        match code {
            "A1" => both && !self.has("loading"),
            "A2" => both && !self.has("loading") && !self.has("bike"),
            _ => both && self.has("loading"),
        }
    }

    /// The bus lanes beside other traffic, off a freeway.
    fn shows_shared(&self, code: &str) -> bool {
        let mixed = self.general > 0;
        let pair_at_edge = self.bus.len() == 2 && self.both_ways && self.contiguous;
        match code {
            "B1" => self.centre_pair(),
            "B3" => self.alternating(),
            "B4" => self.centre_one() && self.pieces[self.bus[0]].direction.is_none(),
            "C1" => mixed && pair_at_edge && (self.bus[0] == 0 || self.bus[1] + 1 == self.pieces.len()),
            "D1" => mixed && self.bus.iter().any(|&i| self.offset(i) && !self.contra(i)),
            "E1" => mixed && !pair_at_edge && self.bus.iter().any(|&i| self.at_edge(i) && !self.contra(i) && self.with_flow(i)),
            "F1" => self.bus.iter().any(|&i| self.at_edge(i) && self.contra(i)),
            "F2" => self.bus.iter().any(|&i| self.offset(i) && self.contra(i)),
            _ => false,
        }
    }
}

// ---- arranging a section --------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Dir {
    None,
    /// With the traffic of its half of the street.
    Half,
    Fixed(usize),
}

/// One piece of a section to lay out (`lay_out`): its catalogue kind, which way it runs, whether it may be left out
/// when the street is too narrow, and its other-times windows.
pub(super) struct Spec {
    pub(super) kind: &'static str,
    pub(super) dir: Dir,
    /// May be left out when the street is too narrow.
    pub(super) removable: bool,
    /// Other times: (kind, from, to) with the same direction rule as the piece, reversed if `flip`.
    other: Vec<(&'static str, i32, i32, bool)>,
}

pub(super) fn sp(kind: &'static str, dir: Dir, removable: bool) -> Spec {
    Spec { kind, dir, removable, other: Vec::new() }
}

const PEAKS: [(i32, i32); 2] = [(7 * 60, 10 * 60), (16 * 60, 19 * 60)];

fn recipe(code: &str) -> Option<Vec<Spec>> {
    use Dir::*;
    let (t, tr) = (|| sp("travel", Half, false), || sp("travel", Half, true));
    let bus = || sp("bus", Half, false);
    let median = || sp("median", None, false);
    let shoulder = || sp("shoulder", None, false);
    let v = match code {
        "A1" => vec![sp("bike", None, true), bus(), sp("median", None, true), bus(), sp("bike", None, true)],
        "A2" => vec![sp("planting", None, true), bus(), median(), bus(), sp("planting", None, true)],
        "A3" => vec![sp("loading", None, false), bus(), sp("median", None, true), bus(), sp("loading", None, false)],
        "B1" => vec![tr(), t(), bus(), median(), bus(), t(), tr()],
        "B2" => vec![shoulder(), tr(), t(), bus(), median(), bus(), t(), tr(), shoulder()],
        "B3" => {
            let mut c = sp("bus", Half, false);
            c.other = PEAKS[1..].iter().map(|&(a, b)| ("bus", a, b, true)).collect();
            vec![tr(), t(), c, t(), tr()]
        }
        "B4" => vec![tr(), t(), sp("bus", None, false), t(), tr()],
        "C1" => vec![tr(), t(), sp("median", None, true), t(), tr(), sp("bus", Fixed(1), false), sp("bus", Fixed(0), false)],
        "D1" => vec![sp("parking", None, false), bus(), t(), t(), bus(), sp("parking", None, false)],
        "E1" => vec![bus(), tr(), t(), t(), tr(), bus()],
        "E2" => {
            let mut p = sp("parking", None, false);
            p.other = PEAKS.iter().map(|&(a, b)| ("bus", a, b, false)).collect();
            vec![p, tr(), t(), t(), tr(), {
                let mut q = sp("parking", None, false);
                q.other = PEAKS.iter().map(|&(a, b)| ("bus", a, b, false)).collect();
                q
            }]
        }
        "E3" => vec![bus(), tr(), t(), t(), median(), t(), t(), tr(), bus()],
        "F1" => vec![bus(), sp("travel", Fixed(0), true), sp("travel", Fixed(0), false), sp("travel", Fixed(0), false), sp("travel", Fixed(0), true)],
        "F2" => vec![
            sp("parking", None, false),
            bus(),
            sp("travel", Fixed(0), true),
            sp("travel", Fixed(0), false),
            sp("travel", Fixed(0), true),
            sp("parking", None, true),
        ],
        _ => return Option::None,
    };
    Some(v)
}

/// Arranges a section as measure `code`: the sidewalks and planting at its
/// edges stay, the roadway between them is laid out afresh. None when the
/// measure does not suit this street or will not fit its width.
pub fn arrange(code: &str, existing: &[Segment], row_mm: i32, side: Side, freeway: bool, next_uid: &mut u32) -> Option<Vec<Segment>> {
    let def = DEFS.iter().find(|d| d.code == code)?;
    if def.freeway.is_some_and(|f| f != freeway) {
        return None;
    }
    let mut specs = recipe(code)?;
    if side == Side::Left {
        specs.reverse();
    }
    // Edge zones stay as they are.
    let lead = existing.iter().take_while(|s| !is_road(s)).cloned().collect::<Vec<_>>();
    let trail = existing.iter().rev().take_while(|s| !is_road(s)).cloned().collect::<Vec<_>>();
    let (lead, trail): (Vec<Segment>, Vec<Segment>) = if lead.len() == existing.len() { (lead, Vec::new()) } else { (lead, trail.into_iter().rev().collect()) };
    lay_out(specs, lead, trail, row_mm, side, false, next_uid)
}

/// Lays `specs` out between the `lead` and `trail` pieces that stay, in the width left of `row_mm`: leaves out
/// what can go until the minimums fit, squeezes and grows the widths, and gives each piece its direction (by the
/// half of the street it is in). None when the minimums of what cannot go do not fit. The sum of the widths is
/// `row_mm` unless every piece is at its maximum first. Shared by the Atlas measures and the street templates.
///
/// `by_lane` says how the halves are counted: false (the measures) among the roadway pieces, so parking and loading
/// count; true (the templates) among the pieces that take a direction only, so a lane each way stays one each way
/// whatever is left out beside them.
pub(super) fn lay_out(
    mut specs: Vec<Spec>,
    lead: Vec<Segment>,
    trail: Vec<Segment>,
    row_mm: i32,
    side: Side,
    by_lane: bool,
    next_uid: &mut u32,
) -> Option<Vec<Segment>> {
    let edge: i32 = lead.iter().chain(&trail).map(|s| s.width_mm).sum();
    let room = row_mm - edge;
    leave_out(&mut specs, room)?;
    let widths = fit_widths(&specs, room)?;

    // Which half a lane is in is counted among roadway pieces only.
    let on_road = |s: &Spec| {
        if by_lane { KINDS[s.index()].direction != DirectionRule::None } else { !matches!(s.kind, "median" | "planting" | "sidewalk" | "terrace") }
    };
    let count = specs.iter().filter(|s| on_road(s)).count();
    let mut out: Vec<Segment> = lead;
    let mut idx = 0;
    for (s, width) in specs.iter().zip(widths) {
        let half = if idx < count / 2 { left_half(side) } else { 1 - left_half(side) };
        out.push(s.segment(*next_uid, width, half));
        *next_uid += 1;
        if on_road(s) {
            idx += 1;
        }
    }
    out.extend(trail);
    Some(out)
}

impl Spec {
    fn index(&self) -> usize {
        kind_index(self.kind).expect("recipes use catalogue kinds")
    }

    fn min_mm(&self) -> i32 {
        crate::standards::model::kind_bounds(self.index()).0
    }

    /// The piece this asks for, `width` wide, in the half of the street whose traffic runs `half`.
    fn segment(&self, uid: u32, width: i32, half: usize) -> Segment {
        let k = self.index();
        let dir = |d: Dir| match d {
            Dir::None => None,
            Dir::Half => Some(half),
            Dir::Fixed(x) => Some(x),
        };
        let mut seg = Segment::new(uid, k, width);
        match KINDS[k].direction {
            DirectionRule::None => {}
            DirectionRule::Required => seg.direction = Some(dir(self.dir).unwrap_or(0)),
            DirectionRule::Optional => seg.direction = dir(self.dir),
        }
        for &(vk, from, to, flip) in &self.other {
            let vk = kind_index(vk).expect("catalogue kind");
            let vdir = match KINDS[vk].direction {
                DirectionRule::None => None,
                _ => Some(if flip { 1 - seg.direction.unwrap_or(half) } else { half }),
            };
            seg.variants.push(Variant { kind: vk, material: KINDS[vk].materials[0], direction: vdir, from_min: from, to_min: to, days: None });
        }
        seg
    }
}

/// Leaves out what can go until the minimums fit, from one end and then the other so the street stays balanced. None
/// when the minimums of what cannot go do not fit.
fn leave_out(specs: &mut Vec<Spec>, room: i32) -> Option<()> {
    let mut removed = 0;
    while specs.iter().map(Spec::min_mm).sum::<i32>() > room {
        let i = if removed % 2 == 0 { specs.iter().rposition(|s| s.removable)? } else { specs.iter().position(|s| s.removable)? };
        specs.remove(i);
        removed += 1;
    }
    Some(())
}

/// The width of each piece in `room`, squeezed or grown from its default 100 mm at a time.
fn fit_widths(specs: &[Spec], room: i32) -> Option<Vec<i32>> {
    let mut w: Vec<i32> = specs.iter().map(|s| crate::standards::model::kind_default(s.index())).collect();
    // Squeeze other traffic before the transit lanes: a transit lane wants its width.
    'squeeze: while w.iter().sum::<i32>() > room {
        for pick in ["travel", "parking", "bike", "loading", "shoulder", "planting", "median", "bus", "sidewalk", "terrace"] {
            if let Some(i) = (0..w.len()).filter(|&i| specs[i].kind == pick && w[i] > specs[i].min_mm()).max_by_key(|&i| w[i]) {
                w[i] -= 100;
                continue 'squeeze;
            }
        }
        return None;
    }
    'grow: while w.iter().sum::<i32>() + 100 <= room {
        for pick in ["bus", "travel", "median", "planting", "bike", "shoulder", "loading", "parking", "sidewalk", "terrace"] {
            if let Some(i) = (0..w.len()).filter(|&i| specs[i].kind == pick && w[i] + 100 <= KINDS[specs[i].index()].max_mm).min_by_key(|&i| w[i]) {
                w[i] += 100;
                continue 'grow;
            }
        }
        break;
    }
    Some(w)
}
