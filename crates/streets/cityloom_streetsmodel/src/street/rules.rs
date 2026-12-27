//! Rules that hold for every street, tried on streets made at random (`proptest`), which is how a case nobody thought
//! of is found: a piece turned in one place and not in another, a zone that settles a second time.
//!
//! The streets are the same on every run, so a pull request never fails for a street it did not cause. To look
//! further, `bazel test //crates/streets/cityloom_streetsmodel:unit --test_arg=rules --test_env=PROPTEST_CASES=100000
//! --test_env=PROPTEST_RNG_SEED=1`. A failure prints the
//! smallest street that breaks the rule: give that street a test of its own beside the code it is about.

use proptest::collection::vec;
use proptest::option;
use proptest::prelude::*;
use proptest::sample::select;
use proptest::test_runner::RngSeed;

use super::{
    Calming, CalmingKind, Green, GreenKind, Instance, PieceSource, ReadLane, ReadWay, RoadSide, Segment, Speed, Stop, StopKind, Street, TreeSize, Use, Variant,
    Zone, ZoneEnd, same_pieces, total,
};
use crate::catalogue::{DIRECTIONS, DirectionRule, KINDS, Side, StreetClass, kind_index};
use crate::{BufferType, Direction, LaneKind, SourceRef, WayRef};

/// How many streets each rule is tried on, and the seed they are made from, unless the environment names others.
const CASES: u32 = 256;
const SEED: u64 = 1;

fn config() -> ProptestConfig {
    let mut config = ProptestConfig { failure_persistence: None, ..ProptestConfig::default() };
    if std::env::var_os("PROPTEST_CASES").is_none() {
        config.cases = CASES;
    }
    if std::env::var_os("PROPTEST_RNG_SEED").is_none() {
        config.rng_seed = RngSeed::Fixed(SEED);
    }
    config
}

fn side() -> impl Strategy<Value = Side> {
    prop_oneof![Just(Side::Left), Just(Side::Right)]
}

fn speed() -> impl Strategy<Value = Speed> {
    prop_oneof![Just(Speed::Undecided), Just(Speed::NotSet), select(vec![30, 40, 50]).prop_map(Speed::Kmh)]
}

/// A class, and for a pedestrian street at times the one it had before.
fn class() -> impl Strategy<Value = (StreetClass, Option<StreetClass>)> {
    let before = select(vec![None, Some(StreetClass::Arterial), Some(StreetClass::Local)]);
    (select(StreetClass::ALL.to_vec()), before).prop_map(|(class, before)| (class, before.filter(|_| class == StreetClass::Pedestrian)))
}

fn name() -> impl Strategy<Value = Option<String>> {
    option::of(select(vec!["Main".to_string(), "Rue de l’Église".to_string(), String::new()]))
}

/// A surface and a direction that `kind` allows.
fn surface_and_direction(kind: usize) -> impl Strategy<Value = (usize, Option<usize>)> {
    let direction = match KINDS[kind].direction {
        DirectionRule::None => Just(None).boxed(),
        DirectionRule::Required => (0..DIRECTIONS.len()).prop_map(Some).boxed(),
        DirectionRule::Optional => option::of(0..DIRECTIONS.len()).boxed(),
    };
    (select(KINDS[kind].materials), direction)
}

/// A curb that `kind` may have, or none.
fn curb(kind: usize) -> BoxedStrategy<Option<usize>> {
    if KINDS[kind].has_curb { option::of(select(KINDS[kind].curbs)).boxed() } else { Just(None).boxed() }
}

/// Up to two windows that do not overlap, the later one past midnight at times.
fn windows() -> impl Strategy<Value = Vec<Variant>> {
    let hours = select(vec![vec![], vec![(360, 600)], vec![(1_320, 300)], vec![(360, 600), (900, 0)]]);
    hours.prop_flat_map(|hours| {
        hours
            .into_iter()
            .map(|(from_min, to_min)| {
                (0..KINDS.len())
                    .prop_flat_map(|kind| (Just(kind), surface_and_direction(kind), option::of(Just("Mo-Fr".to_string()))))
                    .prop_map(move |(kind, (material, direction), days)| Variant { kind, material, direction, from_min, to_min, days })
            })
            .collect::<Vec<_>>()
    })
}

/// What an untouched piece like `piece` was read from: it says the kind, width, direction and windows the piece has.
fn source_of(piece: &Segment, side: RoadSide, way: i64) -> PieceSource {
    PieceSource {
        kind: piece.kind,
        read_width_mm: piece.width_mm + 50,
        width_mm: piece.width_mm,
        direction: piece.direction,
        variants: piece.variants.clone(),
        side,
        lanes: vec![ReadLane { kind: LaneKind::Buffer, direction: Direction::Both, width_mm: 500, buffer_type: Some(BufferType::Curb) }],
        ways: vec![ReadWay { id: way, version: (way % 2 == 0).then_some(3), against: way % 3 == 0 }],
        tracks: vec![WayRef::new(way + 100)],
    }
}

/// A piece as it is read, with what it was read from when `sourced`. Its `uid` is given with its street's (`street`).
fn piece(sourced: bool) -> impl Strategy<Value = Segment> {
    let road_side = select(vec![RoadSide::Left, RoadSide::Middle, RoadSide::Right]);
    (0..KINDS.len(), any::<bool>())
        .prop_flat_map(move |(kind, tram)| (Just((kind, tram)), (surface_and_direction(kind), curb(kind)), 1..80i32, windows(), road_side.clone(), 1..9i64))
        .prop_map(move |((kind, tram), ((material, direction), curb), tenths, variants, road_side, way)| {
            let bus = kind_index("bus").unwrap();
            let tram = tram && (kind == bus || variants.iter().any(|v| v.kind == bus));
            let mut piece = Segment { material, curb, direction, tram, variants, ..Segment::new(0, kind, tenths * 100) };
            piece.source = sourced.then(|| source_of(&piece, road_side, way));
            piece
        })
}

fn section(sourced: bool) -> impl Strategy<Value = Vec<Segment>> {
    vec(piece(sourced), 1..6)
}

/// What a zone after the first holds: the base section, the same pieces read from another way, or pieces of its own.
#[derive(Clone, Debug)]
enum Own {
    Base,
    SamePieces,
    Pieces(Vec<Segment>),
}

/// The zones of a street whose base section is `base`, `lengths` long each. They start at 0, in order.
fn zoned(base: &[Segment], zones: Vec<(i32, Own, Option<String>, Speed)>) -> Vec<Zone> {
    let mut from_mm = 0;
    zones
        .into_iter()
        .map(|(length, own, name, speed)| {
            let segments = match own {
                Own::Base => None,
                Own::Pieces(pieces) => Some(pieces),
                Own::SamePieces => {
                    let mut pieces = base.to_vec();
                    pieces.iter_mut().filter_map(|p| p.source.as_mut()).for_each(|s| s.ways[0].id += 50);
                    Some(pieces)
                }
            };
            let zone = Zone { from_mm, segments, name, speed };
            from_mm += length;
            zone
        })
        .collect()
}

type Along = (Vec<(Side, Use)>, Vec<(Side, StopKind, bool, Option<String>)>, Vec<(CalmingKind, Option<Side>)>, Vec<(GreenKind, i32)>);

/// What stands along a street, in groups placed one after the other. A chicane that starts on the right leaves its side
/// out, as `Street::reversed` writes it.
fn along() -> impl Strategy<Value = Along> {
    (
        vec((side(), select(Use::ALL.to_vec())), 0..4),
        vec((side(), select(StopKind::ALL.to_vec()), any::<bool>(), name()), 0..3),
        vec((select(CalmingKind::ALL.to_vec()), option::of(Just(Side::Left))), 0..3),
        vec((select(GreenKind::ALL.to_vec()), 0..=100i32), 0..4),
    )
}

/// Puts `along` on the street, each kind of thing every 7 m from its own start, in the order the editor keeps them.
fn place(street: &mut Street, (curb, stops, calming, green): Along) {
    let at = |i: usize| i as i32 * 7_000;
    street.curb = curb.into_iter().enumerate().map(|(i, (side, use_))| Instance { side, from_mm: at(i), length_mm: 5_000, use_ }).collect();
    street.curb.sort_by_key(|c| (c.side == Side::Right, c.from_mm));
    street.stops =
        stops.into_iter().enumerate().map(|(i, (side, kind, shelter, name))| Stop { side, from_mm: at(i), length_mm: 6_000, kind, shelter, name }).collect();
    street.stops.sort_by_key(|s| (s.side == Side::Right, s.from_mm));
    street.calming = calming
        .into_iter()
        .enumerate()
        .map(|(i, (kind, first))| Calming { from_mm: at(i), length_mm: 4_000, kind, first: first.filter(|_| kind == CalmingKind::Chicane) })
        .collect();
    street.green = green
        .into_iter()
        .enumerate()
        .map(|(i, (kind, percent))| {
            let (from_mm, length_mm) = (at(i), 2_000);
            let offset_mm = street.section_total_at(from_mm + length_mm / 2) * percent / 100;
            Green { kind, from_mm, length_mm, offset_mm, width_mm: 1_500, size: (kind == GreenKind::Tree).then_some(TreeSize::M) }
        })
        .collect();
}

/// A street as it can be read or kept, before it is settled: sound, with up to three zones and things along it. When
/// it was read with sources, each piece is as it was read.
fn street() -> impl Strategy<Value = Street> {
    any::<(bool, bool)>().prop_flat_map(|(sourced, curb_chosen)| {
        let own = prop_oneof![Just(Own::Base), Just(Own::SamePieces), section(sourced).prop_map(Own::Pieces)];
        let zones = vec((1..30i32, own, name(), speed()), 0..4);
        let ends = prop_oneof![Just(ZoneEnd::First), Just(ZoneEnd::Last)];
        (section(sourced), zones, along(), (class(), name(), side(), speed(), ends)).prop_map(
            move |(segments, zones, along, ((class, class_before), name, side, speed, from_end))| {
                let zones = zoned(&segments, zones.into_iter().map(|(metres, own, name, speed)| (metres * 1_000, own, name, speed)).collect());
                let mut street = Street {
                    class,
                    class_before,
                    name,
                    row_mm: total(&segments),
                    side,
                    segments,
                    next_uid: 1,
                    source: vec![SourceRef { id: 7, version: None }],
                    zones,
                    from_end: ZoneEnd::First,
                    length_mm: None,
                    speed,
                    curb: Vec::new(),
                    stops: Vec::new(),
                    calming: Vec::new(),
                    green: Vec::new(),
                    pieces_sourced: sourced,
                    curb_chosen,
                };
                place(&mut street, along);
                let anchored =
                    !(street.zones.is_empty() && street.curb.is_empty() && street.stops.is_empty()) || !(street.calming.is_empty() && street.green.is_empty());
                if anchored {
                    (street.from_end, street.length_mm) = (from_end, Some(120_000));
                }
                for piece in street.segments.iter_mut().chain(street.zones.iter_mut().filter_map(|z| z.segments.as_mut()).flatten()) {
                    piece.uid = street.next_uid;
                    street.next_uid += 1;
                }
                street
            },
        )
    })
}

/// A direction the other way, said here apart from `flip` so that the rules do not check it with itself.
fn opposite(direction: Option<usize>) -> Option<usize> {
    direction.map(|d| [1, 0][d])
}

fn across(side: Side) -> Side {
    if side == Side::Left { Side::Right } else { Side::Left }
}

/// Which piece each is and which way it runs, at its base and in each window.
fn runs(section: &[Segment]) -> Vec<(u32, Option<usize>, Vec<Option<usize>>)> {
    section.iter().map(|p| (p.uid, p.direction, p.variants.iter().map(|v| v.direction).collect())).collect()
}

/// `runs` with every direction the other way.
fn turned(section: &[Segment]) -> Vec<(u32, Option<usize>, Vec<Option<usize>>)> {
    runs(section).into_iter().map(|(uid, direction, windows)| (uid, opposite(direction), windows.into_iter().map(opposite).collect())).collect()
}

/// Whether a piece is as it was read: what the editor asks before it says so.
fn as_read(piece: &Segment) -> bool {
    piece.source.as_ref().is_none_or(|s| (s.kind, s.width_mm, s.direction, &s.variants) == (piece.kind, piece.width_mm, piece.direction, &piece.variants))
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn every_street_made_here_is_sound(street in street()) {
        prop_assert!(street.is_sound());
        prop_assert!(street.settled().is_sound());
    }

    #[test]
    fn a_street_reversed_twice_is_the_street(street in street()) {
        prop_assert_eq!(street.reversed().reversed(), street);
    }

    #[test]
    fn a_street_written_for_the_other_side_and_back_is_the_street(street in street()) {
        for side in [Side::Left, Side::Right] {
            prop_assert_eq!(street.for_side(side).for_side(street.side), street.clone());
        }
    }

    #[test]
    fn a_street_kept_and_read_again_is_the_street(street in street()) {
        let kept = serde_json::to_string(&street).unwrap();
        prop_assert_eq!(serde_json::from_str::<Street>(&kept).unwrap(), street);
    }

    #[test]
    fn a_settled_street_settles_to_itself(street in street()) {
        let settled = street.settled();
        prop_assert_eq!(settled.clone().settled(), settled);
    }

    #[test]
    fn a_street_written_for_the_other_side_runs_the_other_way_in_every_section(street in street()) {
        let other = street.for_side(across(street.side));
        prop_assert_eq!(other.side, across(street.side));
        prop_assert_eq!(other.sections().len(), street.sections().len());
        for (now, before) in other.sections().into_iter().zip(street.sections()) {
            prop_assert_eq!(runs(now), turned(before));
        }
    }

    #[test]
    fn a_street_seen_from_its_other_end_is_mirrored_in_every_section(street in street()) {
        let back = street.reversed();
        prop_assert_eq!(back.sections().len(), street.sections().len());
        for (now, before) in back.sections().into_iter().zip(street.sections()) {
            let mut mirrored = turned(before);
            mirrored.reverse();
            prop_assert_eq!(runs(now), mirrored);
        }
        // Positions stay measured from the same end of the ground, which is now the street's other end.
        let from_end = if street.length_mm.is_some() { street.from_end.other() } else { ZoneEnd::First };
        prop_assert_eq!(back.from_end, from_end);
    }

    #[test]
    fn what_stands_along_a_street_seen_from_its_other_end_keeps_its_place_on_the_other_side(street in street()) {
        let back = street.reversed();
        let mut curb: Vec<_> = street.curb.iter().map(|c| Instance { side: across(c.side), ..*c }).collect();
        curb.sort_by_key(|c| (c.side == Side::Right, c.from_mm));
        prop_assert_eq!(&back.curb, &curb);
        let mut stops: Vec<_> = street.stops.iter().map(|s| Stop { side: across(s.side), ..s.clone() }).collect();
        stops.sort_by_key(|s| (s.side == Side::Right, s.from_mm));
        prop_assert_eq!(&back.stops, &stops);
        prop_assert_eq!(back.calming.len(), street.calming.len());
        for (now, before) in back.calming.iter().zip(&street.calming) {
            prop_assert_eq!((now.kind, now.from_mm, now.length_mm), (before.kind, before.from_mm, before.length_mm));
            if before.kind == CalmingKind::Chicane {
                prop_assert_eq!(now.first_side(), across(before.first_side()));
            } else {
                prop_assert_eq!(now.first, None);
            }
        }
        prop_assert_eq!(back.green.len(), street.green.len());
        for (now, before) in back.green.iter().zip(&street.green) {
            let width = street.section_total_at(before.centre_mm());
            prop_assert_eq!(*now, Green { offset_mm: width - before.offset_mm, ..*before });
        }
    }

    #[test]
    fn a_piece_nobody_edited_is_still_as_read_however_its_street_is_turned(street in street()) {
        for turned in [street.for_side(across(street.side)), street.reversed()] {
            let read = |s: &Street| s.sections().into_iter().flatten().filter(|p| p.source.is_some()).count();
            prop_assert_eq!(read(&turned), read(&street));
            prop_assert!(turned.sections().into_iter().flatten().all(as_read), "{turned:?}");
        }
        prop_assert!(street.settled().sections().into_iter().flatten().all(as_read));
    }

    #[test]
    fn settling_changes_nothing_a_street_has_along_its_length(street in street()) {
        let settled = street.clone().settled();
        prop_assert_eq!(settled.sections().len(), street.sections().len());
        for (z, (now, before)) in settled.sections().into_iter().zip(street.sections()).enumerate() {
            prop_assert!(same_pieces(now, before));
            prop_assert_eq!(settled.zone_speed(z), street.zone_speed(z));
        }
        if street.zones.len() > 1 {
            let kept = |s: &Street| s.zones.iter().map(|z| (z.from_mm, z.name.clone())).collect::<Vec<_>>();
            prop_assert_eq!(kept(&settled), kept(&street));
            prop_assert_eq!((settled.from_end, settled.length_mm), (street.from_end, street.length_mm));
        }
        prop_assert_eq!((settled.curb, settled.stops), (street.curb, street.stops));
        prop_assert_eq!((settled.calming, settled.green), (street.calming, street.green));
    }

    #[test]
    fn a_settled_street_is_pedestrian_only_without_a_motor_piece(street in street()) {
        let settled = street.clone().settled();
        prop_assert_eq!(settled.class == StreetClass::Pedestrian, !street.has_motor());
        if street.has_motor() && street.class == StreetClass::Pedestrian {
            prop_assert_eq!(settled.class, street.class_before.unwrap_or(StreetClass::Local));
        } else if street.has_motor() {
            prop_assert_eq!(settled.class, street.class);
        }
    }

    #[test]
    fn a_settled_street_has_no_lone_zone_and_no_zone_that_repeats_the_street(street in street()) {
        let settled = street.settled();
        prop_assert_ne!(settled.zones.len(), 1);
        for zone in &settled.zones {
            prop_assert!(zone.segments.as_ref().is_none_or(|own| !same_pieces(own, &settled.segments)));
            prop_assert!(zone.speed.is_undecided() || zone.speed != settled.speed);
        }
    }

    #[test]
    fn what_its_pieces_were_read_from_does_not_change_how_a_street_settles(street in street()) {
        prop_assert_eq!(street.clone().settled().without_sources(), street.without_sources().settled());
    }
}
