//! The street a road of the network is read as: its class, its pieces from the road's lanes, and the OSM ways it was
//! made from. The street editor brings each width inside what its kind allows when it builds the street from these
//! pieces (`StreetExt::imported` in the editor).

use crate::catalogue::{KINDS, StreetClass, kind_index};
use crate::{BufferType, Direction, Lane, LaneKind, Provenance, RoadType};

use super::{Piece, Window};
use crate::{SourceRef, SourceWay};

/// The class of a road, by its type.
pub fn class_of(road_type: RoadType) -> StreetClass {
    match road_type {
        RoadType::Motorway => StreetClass::Motorway,
        RoadType::Highway | RoadType::Arterial => StreetClass::Arterial,
        RoadType::Collector => StreetClass::Collector,
        RoadType::Local => StreetClass::Local,
    }
}

/// The catalogue kind that stands for a lane. A buffer is planting only when its type says it is planted or grass
/// (`Planters`, `Verge`); a curb, paint, posts, a barrier, a shoulder or a buffer of no known type is the neutral
/// `buffer`, a strip of concrete that is not green (a curb between a bike lane or sidewalk and a road lane is that
/// piece's own: see `pieces`).
/// Anything else (a turn lane, a rail track, the median between two carriageways) is a median: what is left of the
/// road when no lane uses it. A shoulder is not the catalogue's `shoulder`: that kind is a motor kind, and osm2streets,
/// whose lanes the importer takes for a way whose own lists disagree, gives a lane anything may use that name, a shared
/// path's included, which would make a footpath a street for cars.
fn kind_of(lane: &Lane) -> &'static str {
    match lane.kind {
        LaneKind::Buffer if matches!(lane.buffer_type, Some(BufferType::Planters | BufferType::Verge)) => "planting",
        kind => kind_id(kind),
    }
}

/// The catalogue kind a kind of lane is, a buffer being the neutral `buffer` (see `kind_of` for when it is planted).
fn kind_id(kind: LaneKind) -> &'static str {
    match kind {
        LaneKind::Driving => "travel",
        LaneKind::Parking => "parking",
        LaneKind::Sidewalk => "sidewalk",
        LaneKind::Bike => "bike",
        LaneKind::Bus => "bus",
        LaneKind::Buffer => "buffer",
        LaneKind::Other => "median",
    }
}

/// Whether a lane is a piece of the roadway a curb stands against.
fn is_road(lane: &Lane) -> bool {
    matches!(lane.kind, LaneKind::Driving | LaneKind::Parking | LaneKind::Bus)
}

/// Whether a lane has a curb of its own the editor draws against a road piece: a bike lane or a sidewalk.
fn has_own_curb(lane: &Lane) -> bool {
    matches!(lane.kind, LaneKind::Bike | LaneKind::Sidewalk)
}

/// The pieces importer version 4 made of the lanes: every buffer that is not planted a median of its own (so at least
/// 600 mm), and nothing merged. Only their width is kept, as `EdgeDef::legacy_rows_mm`.
pub fn legacy_pieces(lanes: &[Lane]) -> Vec<Piece> {
    let median = kind_index("median").unwrap_or_default();
    lanes.iter().map(|l| Piece { kind: if kind_of(l) == "buffer" { median } else { piece(l).kind }, ..piece(l) }).collect()
}

/// The lanes as they were read before the ways of a bike track were fetched: a lane that runs both ways, which that
/// made of a track beside a one-way road, is a one-way lane of half the width (the join made it of two). Known limits:
/// a side whose two lanes were not equal (a `cycleway:<side>:width`) gives no width that was, so its record stays an
/// orphan; and a lane that was two-way before (`cycleway:<side>:oneway=no`) is offered a width it never had.
pub fn one_way_bike_lanes(lanes: &[Lane]) -> Vec<Lane> {
    lanes
        .iter()
        .map(|l| {
            if l.kind == LaneKind::Bike && l.direction == Direction::Both {
                Lane { direction: Direction::Forward, width_m: l.width_m / 2.0, ..l.clone() }
            } else {
                l.clone()
            }
        })
        .collect()
}

/// Every list of lanes importer version 15 may have made of these, which read a painted buffer beside a bike lane as a
/// lane for nobody, a median here, and one of no width too. `had_empty` (`has_empty_buffer`) says that there was one,
/// which the lanes no longer show, nor on which side: each edge of a bike lane is tried, alone and with the others, but
/// one that has a painted buffer, or beyond which there is nothing but a sidewalk. Known limit: a buffer of no width
/// beside a sidewalk, a shoulder or a busway with no bike lane is not looked for.
pub fn lanes_before_buffers(lanes: &[Lane], had_empty: bool) -> Vec<Vec<Lane>> {
    let painted = |l: &Lane| l.kind == LaneKind::Buffer && l.buffer_type == Some(BufferType::Stripes);
    let nobodys = |l: &Lane, width_m| Lane { kind: LaneKind::Other, buffer_type: None, width_m, windows: Vec::new(), ..l.clone() };
    let was: Vec<Lane> = lanes.iter().map(|l| if painted(l) { nobodys(l, l.width_m) } else { l.clone() }).collect();
    // whether a buffer may have been between a bike lane and the lane `next` to it, `beyond` being the first lane there
    // that is no buffer
    let open = |next: &Lane, beyond: Option<&Lane>| !painted(next) && beyond.is_some_and(|l| l.kind != LaneKind::Sidewalk);
    let no_buffer = |l: &&Lane| l.kind != LaneKind::Buffer;
    let is_bike = |at: usize| lanes[at].kind == LaneKind::Bike;
    // a buffer at `at` is between the lanes `at - 1` and `at`
    let places: Vec<usize> = (1..lanes.len())
        .filter(|&at| {
            let (before, after) = lanes.split_at(at);
            (is_bike(at - 1) && open(&lanes[at], after.iter().find(no_buffer))) || (is_bike(at) && open(&lanes[at - 1], before.iter().rev().find(no_buffer)))
        })
        .filter(|_| had_empty)
        .take(MOST_EDGES)
        .collect();
    // each number is a choice of the places, a bit for each
    (0..1_usize << places.len())
        .map(|chosen| {
            let mut lanes = was.clone();
            // from the right, so that a place on the left stays where it is
            for (_, &at) in places.iter().enumerate().rev().filter(|(i, _)| chosen >> i & 1 == 1) {
                lanes.insert(at, nobodys(&lanes[at], 0.0));
            }
            lanes
        })
        .collect()
}

/// The most edges of bike lanes `lanes_before_buffers` tries, two for each of four bike lanes: each one more doubles
/// the lists.
const MOST_EDGES: usize = 8;

/// Whether one of the ways has a buffer tagged as wide as nothing (`cycleway:right:buffer=0`).
pub fn has_empty_buffer<'a>(ways: impl IntoIterator<Item = &'a SourceWay>) -> bool {
    let number = |value: &str| value[..value.find(|c: char| !matches!(c, '0'..='9' | '.' | '-')).unwrap_or(value.len())].parse::<f64>().ok();
    ways.into_iter().flat_map(|way| &way.tags).any(|(key, value)| key.ends_with(":buffer") && number(value).is_some_and(|width| width <= 0.0))
}

/// The pieces of a road's lanes, left to right. A curb buffer between a bike lane or a sidewalk and a road lane is
/// that piece's own curb, as the editor has it (`curb`, which the section and the 2.5D stand against a road piece,
/// inside the piece's width): the buffer's width goes to the piece, up to its maximum. Any other curb buffer is a
/// `buffer`.
pub fn pieces(lanes: &[Lane]) -> Vec<Piece> {
    pieces_of(lanes).into_iter().map(|(p, _)| p).collect()
}

/// For each of `pieces(lanes)`, in order, the lanes it was made of, by their index in `lanes`: its own, and the curb
/// it took in (a curb shared with the buffer left past the piece's maximum, or with the road lane given what was too
/// little for a buffer, is a lane of both). For the editor's OSM source panel (CLM-179), which has yet to call it.
pub fn piece_lanes(lanes: &[Lane]) -> Vec<Vec<usize>> {
    pieces_of(lanes).into_iter().map(|(_, of)| of).collect()
}

/// `pieces` with the lanes each was made of (`piece_lanes`).
fn pieces_of(lanes: &[Lane]) -> Vec<(Piece, Vec<usize>)> {
    let is_curb = |l: &Lane| l.kind == LaneKind::Buffer && l.buffer_type == Some(BufferType::Curb);
    // the curb at `i` belongs to the bike lane or sidewalk on one side when a road lane is on the other
    let owner = |i: usize| -> Option<usize> {
        let (before, after) = (i.checked_sub(1).map(|j| &lanes[j])?, lanes.get(i + 1)?);
        match (has_own_curb(before), has_own_curb(after)) {
            (true, false) if is_road(after) => Some(i - 1),
            (false, true) if is_road(before) => Some(i + 1),
            _ => None,
        }
    };
    // what each owner can still take: its kind's maximum less its own width
    let mut room: Vec<i32> = lanes
        .iter()
        .map(|l| has_own_curb(l).then(|| kind_index(kind_of(l)).map_or(0, |k| KINDS[k].max_mm) - (l.width_m * 1000.0).round() as i32).unwrap_or(0).max(0))
        .collect();
    let buffer_min_mm = kind_index("buffer").map_or(0, |k| KINDS[k].min_mm);
    let mut merged: Vec<Lane> = lanes.to_vec();
    let mut made_of: Vec<Vec<usize>> = (0..lanes.len()).map(|i| vec![i]).collect();
    let mut gone = vec![false; lanes.len()];
    for i in (0..lanes.len()).filter(|&i| is_curb(&lanes[i])) {
        if let Some(owner) = owner(i) {
            let width_mm = (lanes[i].width_m * 1000.0).round() as i32;
            let taken = width_mm.min(room[owner]);
            room[owner] -= taken;
            merged[owner].width_m += f64::from(taken) / 1000.0;
            if taken > 0 {
                made_of[owner].push(i);
            }
            let rest = width_mm - taken;
            if rest == 0 {
                gone[i] = true;
            } else if rest < buffer_min_mm {
                // too little for a buffer: the road lane beside the curb takes it, so the street keeps its width
                let road = 2 * i - owner;
                merged[road].width_m += f64::from(rest) / 1000.0;
                made_of[road].push(i);
                gone[i] = true;
            } else {
                // what is past the maximum stays beside the piece as a buffer
                merged[i].width_m = f64::from(rest) / 1000.0;
            }
        }
    }
    merged
        .iter()
        .zip(made_of)
        .zip(&gone)
        .filter(|(_, gone)| !**gone)
        .map(|((l, mut of), _)| {
            of.sort_unstable();
            (piece(l), of)
        })
        .collect()
}

fn piece(lane: &Lane) -> Piece {
    let kind = |id| kind_index(id).expect("the catalogue has every kind of lane");
    // what the lane is at certain hours, the rest of the day being its own kind
    let variants = lane
        .windows
        .iter()
        .map(|w| Window { kind: kind(kind_id(w.kind)), from_min: w.hours.from_min, to_min: w.hours.to_min, days: w.hours.days.clone() })
        .collect();
    Piece {
        kind: kind(kind_of(lane)),
        width_mm: (lane.width_m * 1000.0).round() as i32,
        direction: (lane.direction != Direction::Both || lane.kind != LaneKind::Bike).then_some(usize::from(lane.direction == Direction::Backward)),
        variants,
    }
}

/// The OSM ways or nodes with the version each had.
pub fn refs(p: &Provenance) -> Vec<SourceRef> {
    p.refs
        .iter()
        .map(|r| match r {
            crate::OsmRef::Way(w) => SourceRef { id: w.id, version: w.version },
            crate::OsmRef::Node(n) => SourceRef { id: n.id, version: n.version },
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lane(kind: LaneKind, way: Direction, width_m: f64) -> Lane {
        Lane { tracks: Vec::new(), ways: Vec::new(), kind, direction: way, width_m, buffer_type: None, windows: vec![], shape: vec![] }
    }

    fn bus_lane(hours: Option<&str>) -> Lane {
        let mut lane = lane(LaneKind::Bus, Direction::Forward, 3.2);
        if let Some(hours) = hours {
            lane.only_during(hours, LaneKind::Parking);
        }
        lane
    }

    fn windows(p: &Piece) -> Vec<(&'static str, i32, i32)> {
        p.variants.iter().map(|w| (KINDS[w.kind].id, w.from_min, w.to_min)).collect()
    }

    fn buffer(buffer_type: Option<BufferType>) -> Lane {
        Lane { buffer_type, ..lane(LaneKind::Buffer, Direction::Forward, 0.6) }
    }

    fn kind_id(lane: &Lane) -> &'static str {
        KINDS[piece(lane).kind].id
    }

    fn ids(lanes: &[Lane]) -> Vec<&'static str> {
        pieces(lanes).iter().map(|p| KINDS[p.kind].id).collect()
    }

    fn widths(lanes: &[Lane]) -> Vec<i32> {
        pieces(lanes).iter().map(|p| p.width_mm).collect()
    }

    fn curb() -> Lane {
        buffer(Some(BufferType::Curb))
    }

    fn bike() -> Lane {
        lane(LaneKind::Bike, Direction::Forward, 1.8)
    }

    fn driving() -> Lane {
        lane(LaneKind::Driving, Direction::Forward, 3.3)
    }

    fn painted(width_m: f64) -> Lane {
        Lane { width_m, ..buffer(Some(BufferType::Stripes)) }
    }

    /// The kinds and widths of each of the lists of lanes a street may have had.
    fn before(lanes: &[Lane], had_empty: bool) -> Vec<Vec<(&'static str, i32)>> {
        lanes_before_buffers(lanes, had_empty).iter().map(|l| pieces(l).iter().map(|p| (KINDS[p.kind].id, p.width_mm)).collect()).collect()
    }

    #[test]
    fn a_painted_buffer_was_a_median() {
        let (cycle, travel) = (("bike", 1800), ("travel", 3300));
        assert_eq!(before(&[bike(), painted(0.5), driving()], false), [[cycle, ("median", 500), travel]]);
        assert_eq!(before(&[bike(), driving()], false), [[cycle, travel]], "a street with no buffer was what it is");
    }

    #[test]
    fn a_buffer_of_no_width_was_a_median_between_the_bike_lane_and_the_traffic_on_either_side_or_both() {
        let (cycle, travel, none) = (("bike", 1800), ("travel", 3300), ("median", 0));
        assert_eq!(
            before(&[bike(), driving(), driving(), bike()], true),
            [
                vec![cycle, travel, travel, cycle],
                vec![cycle, none, travel, travel, cycle],
                vec![cycle, travel, travel, none, cycle],
                vec![cycle, none, travel, travel, none, cycle]
            ]
        );
        // a side that has a painted buffer had no other
        assert_eq!(
            before(&[bike(), painted(1.0), driving(), bike()], true),
            [vec![cycle, ("median", 1000), travel, cycle], vec![cycle, ("median", 1000), travel, none, cycle]]
        );
        assert_eq!(before(&[driving()], true), [[travel]], "there is no buffer without a bike lane");
        assert_eq!(before(&[bike()], true), [[cycle]], "nor without traffic");
    }

    #[test]
    fn a_buffer_of_no_width_is_looked_for_at_every_inner_edge_of_a_bike_lane() {
        let (cycle, travel, none) = (("bike", 1800), ("travel", 3300), ("median", 0));
        let closed = || lane(LaneKind::Other, Direction::Forward, 3.0);
        let shut = ("median", 3000);
        // no lane to drive in (Rue Notre-Dame), and a closed lane is not the buffer (Rue de Louvain Est)
        assert_eq!(before(&[closed(), bike()], true), [vec![shut, cycle], vec![shut, none, cycle]]);
        assert_eq!(before(&[bike(), closed(), driving()], true), [vec![cycle, shut, travel], vec![cycle, none, shut, travel]]);
        assert_eq!(before(&[bike(), bike()], true), [vec![cycle, cycle], vec![cycle, none, cycle]]);
        // the two halves of a divided street, their bike lanes beside the median (Chemin de l'Anse-à-l'Orme)
        let halves = before(&[driving(), bike(), closed(), bike(), driving()], true);
        assert!(halves.contains(&vec![travel, none, cycle, shut, cycle, none, travel]));
        // nothing was between a bike lane and its sidewalk
        let beside_a_sidewalk = [lane(LaneKind::Sidewalk, Direction::Forward, 1.5), curb(), bike(), driving()];
        assert_eq!(before(&beside_a_sidewalk, true).len(), 2);
    }

    #[test]
    fn a_curb_beside_a_buffer_of_no_width_was_not_the_tracks_own() {
        let found = before(&[driving(), curb(), bike()], true);
        assert_eq!(found[1], [("travel", 3300), ("buffer", 600), ("median", 0), ("bike", 1800)]);
    }

    #[test]
    fn a_way_has_an_empty_buffer_where_its_tag_gives_no_width() {
        let has = |key: &str, value: &str| {
            let way = SourceWay { id: 7, version: None, tags: [(key.to_string(), value.to_string())].into() };
            has_empty_buffer([&way])
        };
        for value in ["0", "0.0", "0 m", "0m", "-1"] {
            assert!(has("cycleway:right:buffer", value), "{value}");
        }
        for value in ["0.5", "1 m", "no", "yes", ""] {
            assert!(!has("cycleway:both:buffer", value), "{value}");
        }
        assert!(has("cycleway:buffer", "0"));
        assert!(!has("cycleway:right:width", "0"), "not a buffer");
    }

    #[test]
    fn a_two_way_bike_lane_has_no_direction_and_a_one_way_one_keeps_it() {
        assert_eq!(piece(&lane(LaneKind::Bike, Direction::Both, 3.0)).direction, None);
        assert_eq!(piece(&lane(LaneKind::Bike, Direction::Forward, 1.5)).direction, Some(0));
        assert_eq!(piece(&lane(LaneKind::Bike, Direction::Backward, 1.5)).direction, Some(1));
        // only a bike lane can run both ways: a driving lane always has a direction
        assert_eq!(piece(&lane(LaneKind::Driving, Direction::Both, 3.0)).direction, Some(0));
    }

    #[test]
    fn a_buffer_is_planting_only_when_it_is_planted_or_grass() {
        for t in [BufferType::Planters, BufferType::Verge] {
            assert_eq!(kind_id(&buffer(Some(t))), "planting", "{t:?}");
        }
    }

    #[test]
    fn any_other_buffer_and_one_of_no_known_type_is_the_neutral_buffer_and_not_a_median() {
        let others = [None, Some(BufferType::Curb), Some(BufferType::Stripes), Some(BufferType::FlexPosts), Some(BufferType::JerseyBarrier)];
        for t in others {
            assert_eq!(kind_id(&buffer(t)), "buffer", "{t:?}");
        }
    }

    #[test]
    fn a_curb_buffer_with_no_bike_lane_or_sidewalk_to_belong_to_is_the_neutral_buffer() {
        // beside a driving lane only, at the edge, between two sidewalks, two bike lanes, or a bike lane and a sidewalk
        let sidewalk = || lane(LaneKind::Sidewalk, Direction::Forward, 2.0);
        assert_eq!(ids(&[driving(), curb(), driving()]), ["travel", "buffer", "travel"]);
        assert_eq!(ids(&[curb(), driving()]), ["buffer", "travel"]);
        assert_eq!(ids(&[sidewalk(), curb(), sidewalk()]), ["sidewalk", "buffer", "sidewalk"]);
        assert_eq!(ids(&[bike(), curb(), bike()]), ["bike", "buffer", "bike"]);
        assert_eq!(ids(&[bike(), curb(), sidewalk()]), ["bike", "buffer", "sidewalk"], "no road for the curb to stand against");
        assert_eq!(widths(&[bike(), curb(), sidewalk()]), [1800, 600, 2000]);
        assert_eq!(ids(&[sidewalk(), curb(), bike()]), ["sidewalk", "buffer", "bike"]);
    }

    fn bike_of(width_m: f64) -> Lane {
        lane(LaneKind::Bike, Direction::Forward, width_m)
    }

    #[test]
    fn each_piece_says_which_lanes_it_was_made_of() {
        let lanes = [bike(), curb(), driving(), driving(), curb(), lane(LaneKind::Sidewalk, Direction::Forward, 2.0)];
        assert_eq!(pieces(&lanes).len(), 4, "the two curbs join their pieces");
        assert_eq!(piece_lanes(&lanes), [vec![0, 1], vec![2], vec![3], vec![4, 5]]);
        assert_eq!(piece_lanes(&[driving(), bike()]), [vec![0], vec![1]], "a lane of its own is one piece");
        assert_eq!(piece_lanes(&[]), Vec::<Vec<usize>>::new());
    }

    #[test]
    fn the_pieces_of_one_way_bike_lanes_name_the_road_s_own_lanes() {
        // one_way_bike_lanes reads a two-way track as the one-way lane it was before, lane for lane, so its pieces'
        // lanes are still the road's
        let lanes = [lane(LaneKind::Bike, Direction::Both, 3.0), curb(), driving()];
        let one_way = one_way_bike_lanes(&lanes);
        assert_eq!(one_way.len(), lanes.len());
        assert_eq!(piece_lanes(&one_way), [vec![0, 1], vec![2]], "the curb goes to the narrower lane");
        assert_eq!(piece_lanes(&lanes), [vec![0], vec![1], vec![2]], "a lane at its maximum takes none");
    }

    #[test]
    fn a_curb_shared_between_a_piece_and_what_is_left_of_it_is_a_lane_of_both() {
        // the bike lane takes 200 mm up to its 3 m maximum; 400 mm stay a buffer
        let past = [bike_of(2.8), curb(), driving()];
        assert_eq!(ids(&past), ["bike", "buffer", "travel"]);
        assert_eq!(piece_lanes(&past), [vec![0, 1], vec![1], vec![2]]);
        // the bike lane takes 500 mm; the 100 mm left, too little for a buffer, go to the road lane beside it
        let under = [bike_of(2.5), curb(), driving()];
        assert_eq!(ids(&under), ["bike", "travel"]);
        assert_eq!(piece_lanes(&under), [vec![0, 1], vec![1, 2]]);
        // a bike lane at its maximum takes none of it
        assert_eq!(piece_lanes(&[bike_of(3.0), curb(), driving()]), [vec![0], vec![1], vec![2]]);
    }

    #[test]
    fn paint_posts_a_barrier_and_a_shoulder_beside_a_bike_lane_stay_buffers_of_their_own() {
        for t in [Some(BufferType::Stripes), Some(BufferType::FlexPosts), Some(BufferType::JerseyBarrier), None] {
            let lanes = [bike(), buffer(t), driving()];
            assert_eq!(ids(&lanes), ["bike", "buffer", "travel"], "{t:?}");
            assert_eq!(widths(&lanes), [1800, 600, 3300], "{t:?}");
        }
        let shoulder = lane(LaneKind::Buffer, Direction::Forward, 1.0);
        assert_eq!(ids(&[shoulder, driving()]), ["buffer", "travel"]);
    }

    #[test]
    fn the_other_lanes_keep_their_kinds() {
        let kinds = [
            (LaneKind::Driving, "travel"),
            (LaneKind::Parking, "parking"),
            (LaneKind::Sidewalk, "sidewalk"),
            (LaneKind::Bike, "bike"),
            (LaneKind::Bus, "bus"),
            (LaneKind::Other, "median"),
        ];
        for (kind, id) in kinds {
            assert_eq!(kind_id(&lane(kind, Direction::Forward, 3.0)), id, "{kind:?}");
        }
    }

    #[test]
    fn the_days_of_the_hours_go_with_each_window() {
        let days = |hours| piece(&bus_lane(Some(hours))).variants.iter().map(|w| w.days.clone()).collect::<Vec<_>>();
        assert_eq!(days("Mo-Fr 06:00-10:00,14:30-19:00"), [Some("Mo-Fr".to_string()), Some("Mo-Fr".to_string())]);
        assert_eq!(days("Sa,Su 08:00-12:00"), [Some("Sa,Su".to_string())]);
        assert_eq!(days("06:00-10:00"), [None]);
    }

    #[test]
    fn a_bus_lane_with_hours_is_parking_outside_them() {
        let p = piece(&bus_lane(Some("Mo-Fr 06:00-10:00,14:30-19:00")));
        assert_eq!(KINDS[p.kind].id, "parking");
        assert_eq!(windows(&p), [("bus", 360, 600), ("bus", 870, 1140)]);
    }

    #[test]
    fn a_bus_lane_without_hours_or_with_hours_that_cannot_be_read_stays_a_bus_lane() {
        for hours in [None, Some("Sa,Su 07:00-09:00; Mo-Fr 06:00-10:00"), Some("sunrise-sunset"), Some("Mo-Fr")] {
            let p = piece(&bus_lane(hours));
            assert_eq!((KINDS[p.kind].id, p.variants.len()), ("bus", 0), "{hours:?}");
        }
    }

    #[test]
    fn a_road_is_classed_by_its_type() {
        use crate::catalogue::StreetClass::*;
        for (road_type, class) in [
            (RoadType::Motorway, Motorway),
            (RoadType::Highway, Arterial),
            (RoadType::Arterial, Arterial),
            (RoadType::Collector, Collector),
            (RoadType::Local, Local),
        ] {
            assert_eq!(class_of(road_type), class, "{road_type:?}");
        }
    }
}
