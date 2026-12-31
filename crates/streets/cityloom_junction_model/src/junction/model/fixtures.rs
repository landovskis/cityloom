//! The sample junctions the tests are written against. They are not part of the app: a junction
//! in the app is a place in a city, with the streets and name the network gives it.

use super::{ALL_WAY_STOP, Arm, Junction, Lane, PRIORITY, ROUNDABOUT, SIGNAL, State, Target, normalize, plans, today};
use crate::street::model::{Street, StreetExt, named_said};
use cityloom_util_text_model::catalogue::Side;

pub struct SampleArm {
    pub street: usize,
    pub bearing: i32,
    pub offset_mm: i32,
    pub corner_mm: i32,
    /// Starts with a refuge island in its crossing.
    pub island: bool,
}

const fn sa(street: usize, bearing: i32, offset_mm: i32, corner_mm: i32, island: bool) -> SampleArm {
    SampleArm { street, bearing, offset_mm, corner_mm, island }
}

pub struct JunctionSample {
    pub name: &'static str,
    pub control: usize,
    pub arms: &'static [SampleArm],
}

pub const JUNCTION_SAMPLES: [JunctionSample; 4] = [
    JunctionSample {
        name: "Avenue and street",
        control: SIGNAL,
        arms: &[sa(1, 0, 0, 6_000, true), sa(0, 90, 0, 6_000, false), sa(1, 180, 0, 6_000, true), sa(0, 270, 0, 6_000, false)],
    },
    JunctionSample {
        name: "Street and lane",
        control: PRIORITY,
        arms: &[sa(0, 90, 0, 3_000, false), sa(2, 180, 0, 3_000, false), sa(0, 270, 0, 3_000, false)],
    },
    JunctionSample {
        name: "Offset crossing",
        control: PRIORITY,
        arms: &[sa(2, 0, 2_500, 3_000, false), sa(0, 90, 0, 3_000, false), sa(2, 180, 2_500, 3_000, false), sa(0, 270, 0, 3_000, false)],
    },
    JunctionSample {
        name: "Five ways",
        control: ALL_WAY_STOP,
        arms: &[sa(0, 0, 0, 4_000, false), sa(2, 70, 0, 3_000, false), sa(1, 145, 0, 4_000, true), sa(2, 215, 0, 3_000, false), sa(0, 290, 0, 4_000, false)],
    },
];

impl Junction {
    /// The sandbox junction the tests are written against, on one of the samples. It is not part of the app.
    pub fn new(sample: usize) -> Junction {
        let mut j = Junction {
            linked: false,
            name: crate::street::model::named_said(""),
            region: 0,
            states: Vec::new(),
            cursor: 0,
            floor: None,
            selected: Target::None,
            refusal: None,
            refusal_arm: None,
            calls_dropped: 0,
            phases_cut: 0,
            viewing: plans::DEFAULT_PLAN,
        };
        j.load_sample(sample);
        j
    }

    pub fn load_sample(&mut self, sample: usize) {
        let sample = sample.min(JUNCTION_SAMPLES.len() - 1);
        let s = &JUNCTION_SAMPLES[sample];
        self.name = crate::street::model::named_said(s.name);
        let mut arms: Vec<Arm> = s
            .arms
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let mut arm = self.fresh_arm(i as u32 + 1, a.street, a.bearing, a.offset_mm);
                arm.corner_mm = a.corner_mm;
                if let Some(c) = arm.crossing.as_mut() {
                    c.island = a.island;
                }
                arm
            })
            .collect();
        arms.sort_by_key(|a| a.bearing);
        normalize(&mut arms, self.region);
        self.states = vec![State {
            label: today(),
            arms,
            control: s.control,
            ring_extra_mm: 0,
            bus: None,
            cycle: None,
            raised: false,
            turbo: None,
            signal_plan: None,
            plans: Vec::new(),
            schedule: plans::Schedule::default(),
            source: Vec::new(),
        }];
        self.cursor = 0;
        self.floor = None;
        self.selected = Target::None;
        self.viewing = plans::DEFAULT_PLAN;
    }

    /// An arm of a sample junction: it reads the sample street `sample`, laid out for the right-hand side.
    fn fresh_arm(&self, uid: u32, sample: usize, bearing: i32, offset_mm: i32) -> Arm {
        let mut arm = Arm::new(uid, bearing, offset_mm);
        arm.section = Some(Street::sample(sample, Side::Right));
        arm
    }
}

/// A four-way, in a city, whose every arm reads a street of these pieces, left to right: (kind id, width in mm).
pub fn junction_of(pieces: &[(&str, i32)]) -> Junction {
    use crate::street::model::Piece;
    use cityloom_util_text_model::catalogue::{Side, StreetClass, kind_index};
    let pieces: Vec<Piece> = pieces
        .iter()
        .map(|&(id, width_mm)| Piece { kind: kind_index(id).unwrap(), width_mm, direction: (id == "travel").then_some(1), variants: Vec::new() })
        .collect();
    let street = Street::imported(StreetClass::Local, Side::Right, &pieces);
    let mut state = Junction::new(0).current().clone();
    for a in &mut state.arms {
        a.section = Some(street.clone());
        a.edge = a.uid;
    }
    Junction::from_city(named_said("Test"), &state, &state, 0).expect("the street draws")
}

/// A four-way on a signal, in a city, whose every street is a sidewalk, a bike lane, two travel lanes in, a bike lane and
/// a sidewalk, each street's traffic going straight on: north's phase runs north's and south's bike movements, east's
/// runs east's and west's (CLM-13).
pub fn junction_biked() -> Junction {
    let j = junction_of(&[("sidewalk", 2000), ("bike", 1500), ("travel", 3200), ("travel", 3200), ("bike", 1500), ("sidewalk", 2000)]);
    let mut state = j.current().clone();
    let across = |s: &State, uid: u32| {
        let bearing = s.arms.iter().find(|a| a.uid == uid).unwrap().bearing;
        s.arms.iter().find(|a| a.bearing == (bearing + 180) % 360).unwrap().uid
    };
    let opposite: Vec<u32> = state.arms.iter().map(|a| across(&state, a.uid)).collect();
    for (a, to) in state.arms.iter_mut().zip(opposite) {
        a.lanes = vec![Lane { to: vec![to] }, Lane { to: vec![to] }];
    }
    state.control = SIGNAL;
    Junction::from_city(named_said("Test"), &state, &state, 0).expect("the street draws")
}

/// A four-way, in a city, whose every arm reads a street of a sidewalk, `leave` travel lanes out, `enter` travel lanes in
/// and a sidewalk, each lane 3.5 m (`junction_of` makes every travel lane come in, so a four-way of it has no movement).
/// `region` is an index into `REGIONS`; a left-hand one gets left-hand pieces, so a turbo can stand on it.
pub fn junction_two_way(enter: usize, leave: usize, region: usize) -> Junction {
    use crate::street::model::Piece;
    use cityloom_util_text_model::catalogue::{REGIONS, StreetClass, kind_index};
    let piece = |id: &str, width_mm, direction| Piece { kind: kind_index(id).unwrap(), width_mm, direction, variants: Vec::new() };
    let mut pieces = vec![piece("sidewalk", 3_000, None)];
    pieces.extend((0..leave).map(|_| piece("travel", 3_500, Some(0))));
    pieces.extend((0..enter).map(|_| piece("travel", 3_500, Some(1))));
    pieces.push(piece("sidewalk", 3_000, None));
    let street = Street::imported(StreetClass::Local, REGIONS[region].drive_side, &pieces);
    let mut state = Junction::new(0).current().clone();
    for a in &mut state.arms {
        a.section = Some(street.clone());
        a.edge = a.uid;
    }
    Junction::from_city(named_said("Test"), &state, &state, region).expect("the street draws")
}

/// A four-way, in a city, whose arms facing `bearings` (0, 90, 180 or 270) read a pedestrian street of these
/// pieces, left to right: (kind id, width in mm). The other arms read the first sample street.
pub fn junction_with_walkways(bearings: &[i32], pieces: &[(&str, i32)]) -> Junction {
    use crate::street::model::Piece;
    use cityloom_util_text_model::catalogue::{Side, StreetClass, kind_index};
    let pieces: Vec<Piece> =
        pieces.iter().map(|&(id, width_mm)| Piece { kind: kind_index(id).unwrap(), width_mm, direction: None, variants: Vec::new() }).collect();
    let walkway = Street::imported(StreetClass::Pedestrian, Side::Right, &pieces);
    let street = Street::sample(0, Side::Right);
    let mut state = Junction::new(0).current().clone();
    for a in &mut state.arms {
        a.section = Some(if bearings.contains(&a.bearing) { walkway.clone() } else { street.clone() });
        a.edge = a.uid;
    }
    Junction::from_city(named_said("Test"), &state, &state, 0).expect("the junction draws")
}

/// A basic turbo roundabout, in a city, whose east, south and west streets are walkways: one street carries traffic, so
/// the control is suspended and the turbo with it.
pub fn suspended_turbo() -> Junction {
    use cityloom_util_text_model::catalogue::{Side, StreetClass};
    let mut j = Junction::new(0);
    assert!(j.set_control(ROUNDABOUT) && j.set_turbo(Some(0)));
    let mut state = j.snapshot();
    let walkway = Street::imported(StreetClass::Pedestrian, Side::Right, &[]);
    for a in &mut state.arms {
        a.section = Some(if a.bearing == 0 { Street::sample(0, Side::Right) } else { walkway.clone() });
        a.edge = a.uid;
    }
    Junction::from_city(named_said("Test"), &state, &state, 0).expect("it draws")
}

/// A sample junction whose north arm has a beyond: the end zone's first entering lane is a pocket that is planting
/// across the boundary, 20 m out, tapering out by 30 m. Returns the junction and the arm's uid.
pub fn junction_with_a_pocket(configure: impl Fn(&mut State)) -> (Junction, u32) {
    junction_with_a_beyond(configure, |_| {})
}

/// The same, with the beyond changed by `tweak` before the junction is built.
pub fn junction_with_a_beyond(configure: impl Fn(&mut State), tweak: impl Fn(&mut crate::street::model::Beyond)) -> (Junction, u32) {
    use crate::street::model::{Beyond, BeyondTaper, TaperPiece};
    let mut state = Junction::new(0).current().clone();
    configure(&mut state);
    let arm = state.arms.iter_mut().find(|a| a.bearing == 0).unwrap();
    let prof = arm.profile(0);
    let x = prof.enter_x[0];
    let lane = prof.pieces.iter().find(|p| p.x_mm <= x && x < p.x_mm + p.width_mm).unwrap();
    let was = (lane.x_mm, lane.x_mm + lane.width_mm);
    let mut next = arm.section.clone().unwrap().segments;
    // the piece the lane was: the same place in the zone across is planting
    let at = prof.pieces.iter().position(|p| p.x_mm == lane.x_mm).unwrap();
    let planting = cityloom_util_text_model::catalogue::kind_index("planting").unwrap();
    next[at].kind = planting;
    let mut beyond = Beyond {
        boundary_mm: 20_000,
        next,
        zone: cityloom_util_text_model::said::Said::new("zone-unnamed-mid").with("n", cityloom_util_text_model::said::Arg::Num(2)),
        taper: Some(BeyondTaper {
            from_mm: 20_000,
            to_mm: 30_000,
            need_mm: 10_000,
            room_mm: 80_000,
            merges: true,
            pieces: vec![TaperPiece { kind: lane.kind, from: was, to: (was.0, was.0), was: Some(was), becomes: None }],
        }),
    };
    tweak(&mut beyond);
    arm.beyond = Some(beyond);
    let uid = arm.uid;
    let named = cityloom_util_text_model::said::Said::new("city-name").with("name", cityloom_util_text_model::said::Arg::Text("Test".into()));
    (Junction::from_city(named, &state, &state, 0).expect("draws"), uid)
}

/// A sample junction whose north arm has the stops `make` builds from the arm's section, and that arm's uid. `make`
/// is given the index of the first entering lane's piece and of the left sidewalk.
pub fn junction_with_stops(configure: impl Fn(&mut State), make: impl Fn(usize, usize) -> Vec<crate::street::model::EndStop>) -> (Junction, u32) {
    let mut state = Junction::new(0).current().clone();
    configure(&mut state);
    let arm = state.arms.iter_mut().find(|a| a.bearing == 0).unwrap();
    let prof = arm.profile(0);
    let lane = prof.pieces.iter().position(|p| p.direction == Some("toward") && cityloom_util_text_model::catalogue::KINDS[p.kind].id == "travel").unwrap();
    let walk = prof.pieces.iter().position(|p| cityloom_util_text_model::catalogue::KINDS[p.kind].id == "sidewalk").unwrap();
    arm.stops = make(lane, walk);
    let uid = arm.uid;
    let named = cityloom_util_text_model::said::Said::new("city-name").with("name", cityloom_util_text_model::said::Arg::Text("Test".into()));
    (Junction::from_city(named, &state, &state, 0).expect("draws"), uid)
}

pub fn end_stop(near_mm: i32, far_mm: i32, lane: usize, pad: usize) -> crate::street::model::EndStop {
    use crate::street::model::{EndStop, StopKind};
    use cityloom_util_text_model::catalogue::Side;
    EndStop {
        index: 0,
        side: Side::Left,
        near_mm,
        far_mm,
        kind: StopKind::Curb,
        shelter: true,
        name: Some("Main".into()),
        enters: true,
        lane: Some(lane),
        pad: vec![pad],
    }
}

/// A four-way whose every arm reads a street of `pieces` (kind id, width, direction: 1 in, 0 out), in `region`, with
/// one stop on the north arm: `make` is given that arm's profile and returns it.
pub fn stopped(region: usize, pieces: &[(&str, i32, Option<usize>)], make: impl Fn(&super::Profile) -> crate::street::model::EndStop) -> (Junction, u32) {
    use crate::street::model::Piece;
    use cityloom_util_text_model::catalogue::{REGIONS, StreetClass, kind_index};
    let pieces: Vec<Piece> =
        pieces.iter().map(|&(id, width_mm, direction)| Piece { kind: kind_index(id).unwrap(), width_mm, direction, variants: Vec::new() }).collect();
    let street = crate::street::model::Street::imported(StreetClass::Local, REGIONS[region].drive_side, &pieces);
    let mut state = Junction::new(0).current().clone();
    for a in &mut state.arms {
        a.section = Some(street.clone());
        a.edge = a.uid;
    }
    let arm = state.arms.iter_mut().find(|a| a.bearing == 0).unwrap();
    arm.stops = vec![make(&arm.profile(region))];
    let uid = arm.uid;
    let named = cityloom_util_text_model::said::Said::new("city-name").with("name", cityloom_util_text_model::said::Arg::Text("Test".into()));
    (Junction::from_city(named, &state, &state, region).expect("draws"), uid)
}

pub fn at_lane(prof: &super::Profile, lane: usize, near_mm: i32, enters: bool) -> crate::street::model::EndStop {
    use crate::street::model::{EndStop, StopKind};
    use cityloom_util_text_model::catalogue::Side;
    let piece = (0..prof.pieces.len()).find(|&i| super::stops::lane_of(prof, i) == Some(lane)).expect("a lane");
    EndStop {
        index: 0,
        side: Side::Left,
        near_mm,
        far_mm: near_mm + 12_000,
        kind: StopKind::Curb,
        shelter: false,
        name: None,
        enters,
        lane: Some(piece),
        pad: Vec::new(),
    }
}

/// A sample junction whose north arm has the curbside uses `make` builds from the index of that arm's parking piece
/// (or its first sidewalk when it has none), and that arm's uid.
pub fn junction_with_uses(make: impl Fn(usize) -> Vec<crate::street::model::EndUse>) -> (Junction, u32) {
    let mut state = Junction::new(0).current().clone();
    let arm = state.arms.iter_mut().find(|a| a.bearing == 0).unwrap();
    let prof = arm.profile(0);
    let piece = prof.pieces.iter().position(|p| cityloom_util_text_model::catalogue::KINDS[p.kind].id == "parking").unwrap_or(0);
    arm.curb_near = make(piece);
    let uid = arm.uid;
    let named = cityloom_util_text_model::said::Said::new("city-name").with("name", cityloom_util_text_model::said::Arg::Text("Test".into()));
    (Junction::from_city(named, &state, &state, 0).expect("draws"), uid)
}

pub fn end_use(near_mm: i32, use_: crate::street::model::Use, piece: usize) -> crate::street::model::EndUse {
    crate::street::model::EndUse {
        index: 0,
        side: cityloom_util_text_model::catalogue::Side::Right,
        use_,
        near_mm,
        far_mm: near_mm + 6_000,
        piece: Some(piece),
    }
}
