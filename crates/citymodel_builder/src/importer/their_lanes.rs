//! osm2streets' lanes beside our own (`lanes.rs`). This goes when osm2streets does.

use std::collections::{BTreeMap, BTreeSet};

use abstutil::{Tags, Timer};
use osm2streets::osm::WayID;
use osm2streets::{Direction as StreetsDirection, DrivingSide, IntersectionID, LaneSpec, LaneType, MapConfig, StreetNetwork, get_lane_specs_ltr};
use streets_reader::OsmExtract;
use streets_reader::osm_reader::{Document, Way as OsmWay};

use super::lanes::{Angle, Kind, WayLane, lanes_of, lists_disagree, text};
use super::{BufferType, Direction, config, distance_to_line, is_off_road, middle, open, pieces_of_ways, prepare_ways};

/// A way whose lanes are not the ones osm2streets gives it.
#[derive(Clone, Debug)]
pub struct LaneDifference {
    pub way: i64,
    /// Its tags as the lanes are read from them, after the importer made them explicit.
    pub tags: BTreeMap<String, String>,
    pub ours: String,
    pub theirs: String,
}

/// What `lane_differences` found.
#[derive(Clone, Debug)]
pub struct LaneCheck {
    pub ways: usize,
    /// The ways that differ where their own lists disagree on how many lanes there are (`bus:lanes` of four beside
    /// `psv:lanes` of three): osm2streets' answer to them changes with tags that say nothing of lanes, such as `name`,
    /// so no rule can give it. They are not among `differences`.
    pub undecided: Vec<i64>,
    pub differences: Vec<LaneDifference>,
}

/// Reads the lanes of every way the importer gives osm2streets, by our rules and by theirs. The painted buffers are left
/// out: osm2streets has a lane for nobody there, of no width too, and we do not on purpose.
pub fn lane_differences(osm: &[u8]) -> Result<LaneCheck, String> {
    let (config, _, mut doc) = open(osm, None, config(), &mut Timer::throwaway())?;
    prepare_ways(&mut doc);
    doc.ways.values_mut().for_each(|way| way.tags = without_buffers(&way.tags));
    let mut check = LaneCheck { ways: 0, undecided: Vec::new(), differences: Vec::new() };
    let mut extract = OsmExtract::new();
    for (id, way) in &doc.ways {
        if is_off_road(&way.tags) || !extract.handle_way(*id, way, &config) {
            continue;
        }
        check.ways += 1;
        let Some((ours, theirs)) = differs(&way.tags, &config) else { continue };
        if lists_disagree(way.tags.inner()) {
            check.undecided.push(id.0);
        } else {
            check.differences.push(LaneDifference { way: id.0, tags: way.tags.inner().clone(), ours, theirs });
        }
    }
    Ok(check)
}

fn without_buffers(tags: &Tags) -> Tags {
    Tags::new(tags.inner().iter().filter(|(key, _)| !key.ends_with(":buffer")).map(|(key, value)| (key.clone(), value.clone())).collect())
}

/// Our lanes and theirs for a way with these tags, in words; none when they are the same.
fn differs(tags: &Tags, config: &MapConfig) -> Option<(String, String)> {
    let theirs: Vec<WayLane> = get_lane_specs_ltr(tags, config).iter().map(ours_from).collect();
    // to the tenth of a millimetre, as osm2streets keeps a length
    let round = |l: &WayLane| WayLane { width_m: geom::Distance::meters(l.width_m).inner_meters(), ..*l };
    let ours: Vec<WayLane> = lanes_of(tags.inner(), config.driving_side == DrivingSide::Left).iter().map(round).collect();
    (ours != theirs).then(|| (in_words(&ours), in_words(&theirs)))
}

/// Gives every road the lanes our own rules read from its way's tags, and lays out again the roads and junctions whose
/// lanes that changes. The signals osm2streets has put on the roads by then stay as its own lanes placed them.
pub(super) fn use_our_lanes(streets: &mut StreetNetwork, doc: &Document) {
    let left_hand = streets.config.driving_side == DrivingSide::Left;
    let mut pieces: BTreeMap<WayID, Vec<&OsmWay>> = BTreeMap::new();
    for (id, way) in pieces_of_ways(doc) {
        pieces.entry(id).or_default().push(way);
    }
    let mut changed: BTreeSet<IntersectionID> = BTreeSet::new();
    // the roads of a way follow one another, so its lanes are read once
    let mut read: Option<(&OsmWay, Vec<LaneSpec>)> = None;
    for road in streets.roads.values_mut() {
        // a street whose own lists disagree keeps osm2streets' lanes, whatever they are, so that its edits are not lost
        let Some(way) = piece_under(&pieces, road).filter(|way| !lists_disagree(way.tags.inner())) else { continue };
        let (_, lanes) = match read.take() {
            Some(last) if std::ptr::eq(last.0, way) => read.insert(last),
            _ => read.insert((way, lanes_of(way.tags.inner(), left_hand).iter().map(theirs_from).collect())),
        };
        let is_same = |(a, b): (&LaneSpec, &LaneSpec)| (a.lt, a.dir, a.width) == (b.lt, b.dir, b.width);
        if lanes.len() == road.lane_specs_ltr.len() && lanes.iter().zip(&road.lane_specs_ltr).all(is_same) {
            continue;
        }
        let before = std::mem::replace(&mut road.lane_specs_ltr, lanes.clone());
        // osm2streets joins two blocks only where their lanes are equal in this too. Where a road gets more lanes or
        // fewer, nothing says which of them was which, so theirs stays empty.
        if before.len() == road.lane_specs_ltr.len() {
            for (lane, before) in road.lane_specs_ltr.iter_mut().zip(before) {
                (lane.allowed_turns, lane.lane) = (before.allowed_turns, before.lane);
            }
        }
        // the junctions trim it anew for its new width
        (road.trim_start, road.trim_end) = (geom::Distance::ZERO, geom::Distance::ZERO);
        road.update_center_line(streets.config.driving_side);
        changed.extend([road.src_i, road.dst_i]);
    }
    for junction in changed {
        streets.update_i(junction);
    }
}

/// The piece of its way a road lies on: a clip may cut a way into several, each with tags of its own by then (a bike
/// track runs beside some of them only).
fn piece_under<'a>(pieces: &BTreeMap<WayID, Vec<&'a OsmWay>>, road: &osm2streets::Road) -> Option<&'a OsmWay> {
    let pieces = pieces.get(road.osm_ids.first()?)?;
    if let [whole] = pieces[..] {
        return Some(whole);
    }
    let (middle, _) = middle(road.reference_line.points())?;
    pieces.iter().copied().min_by(|a, b| distance_to_line(middle, &a.pts).total_cmp(&distance_to_line(middle, &b.pts)))
}

/// The lanes of a way with these tags: by our rules, or osm2streets' where the way's own lists disagree, whatever they
/// are, so that its edits are not lost. Widths to the tenth of a millimetre, as osm2streets keeps a length.
pub(super) fn lanes_of_way(tags: &Tags, config: &MapConfig) -> Vec<WayLane> {
    if lists_disagree(tags.inner()) {
        return get_lane_specs_ltr(tags, config).iter().map(ours_from).collect();
    }
    let rounded = |lane: WayLane| WayLane { width_m: geom::Distance::meters(lane.width_m).inner_meters(), ..lane };
    lanes_of(tags.inner(), config.driving_side == DrivingSide::Left).into_iter().map(rounded).collect()
}

fn in_words(lanes: &[WayLane]) -> String {
    let widths: Vec<String> = lanes.iter().map(|l| format!("{}", l.width_m)).collect();
    format!("{} @{}", text(lanes), widths.join(","))
}

/// A lane as osm2streets keeps it, without its turn arrows and its tags' own words for it (`lane`).
fn theirs_from(lane: &WayLane) -> LaneSpec {
    let lt = match lane.kind {
        Kind::Driving => LaneType::Driving,
        Kind::Bus => LaneType::Bus,
        Kind::Bike => LaneType::Biking,
        Kind::SharedPath => LaneType::SharedUse,
        Kind::Sidewalk => LaneType::Sidewalk,
        Kind::Footway => LaneType::Footway,
        Kind::Parking(Angle::Parallel) => LaneType::Parking(osm2streets::ParkingType::Parallel),
        Kind::Parking(Angle::Diagonal) => LaneType::Parking(osm2streets::ParkingType::Diagonal),
        Kind::Parking(Angle::Perpendicular) => LaneType::Parking(osm2streets::ParkingType::Perpendicular),
        Kind::Shoulder => LaneType::Shoulder,
        Kind::Buffer(of) => LaneType::Buffer(match of {
            BufferType::Stripes => osm2streets::BufferType::Stripes,
            BufferType::FlexPosts => osm2streets::BufferType::FlexPosts,
            BufferType::Planters => osm2streets::BufferType::Planters,
            BufferType::JerseyBarrier => osm2streets::BufferType::JerseyBarrier,
            BufferType::Curb => osm2streets::BufferType::Curb,
            BufferType::Verge => osm2streets::BufferType::Verge,
        }),
        Kind::TurnBothWays => LaneType::SharedLeftTurn,
        Kind::Construction => LaneType::Construction,
        Kind::Rail => LaneType::LightRail,
    };
    let dir = if lane.direction == Direction::Backward { StreetsDirection::Backward } else { StreetsDirection::Forward };
    LaneSpec { lt, dir, width: geom::Distance::meters(lane.width_m), allowed_turns: Default::default(), lane: None }
}

pub(super) fn ours_from(lane: &LaneSpec) -> WayLane {
    let kind = match lane.lt {
        LaneType::Driving => Kind::Driving,
        LaneType::Bus => Kind::Bus,
        LaneType::Biking => Kind::Bike,
        LaneType::SharedUse => Kind::SharedPath,
        LaneType::Sidewalk => Kind::Sidewalk,
        LaneType::Footway => Kind::Footway,
        LaneType::Parking(osm2streets::ParkingType::Parallel) => Kind::Parking(Angle::Parallel),
        LaneType::Parking(osm2streets::ParkingType::Diagonal) => Kind::Parking(Angle::Diagonal),
        LaneType::Parking(osm2streets::ParkingType::Perpendicular) => Kind::Parking(Angle::Perpendicular),
        LaneType::Shoulder => Kind::Shoulder,
        LaneType::Buffer(of) => Kind::Buffer(match of {
            osm2streets::BufferType::Stripes => BufferType::Stripes,
            osm2streets::BufferType::FlexPosts => BufferType::FlexPosts,
            osm2streets::BufferType::Planters => BufferType::Planters,
            osm2streets::BufferType::JerseyBarrier => BufferType::JerseyBarrier,
            osm2streets::BufferType::Curb => BufferType::Curb,
            osm2streets::BufferType::Verge => BufferType::Verge,
        }),
        LaneType::SharedLeftTurn => Kind::TurnBothWays,
        LaneType::Construction => Kind::Construction,
        LaneType::LightRail => Kind::Rail,
    };
    let direction = if lane.dir == StreetsDirection::Forward { Direction::Forward } else { Direction::Backward };
    WayLane { kind, direction, width_m: lane.width.inner_meters() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(tags: &str) -> LaneCheck {
        let tags: String = tags.split(' ').map(|t| t.split_once('=').unwrap()).map(|(k, v)| format!(r#"<tag k="{k}" v="{v}"/>"#)).collect();
        let osm = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<osm version="0.6">
            <bounds minlat="45.5" minlon="-73.6" maxlat="45.51" maxlon="-73.59"/>
            <node id="1" version="1" lat="45.501" lon="-73.599"/>
            <node id="2" version="1" lat="45.505" lon="-73.595"/>
            <way id="7" version="1"><nd ref="1"/><nd ref="2"/>{tags}</way></osm>"#
        );
        lane_differences(osm.as_bytes()).unwrap()
    }

    #[test]
    fn a_plain_street_has_the_same_lanes_by_both_rules() {
        let check = found("highway=residential name=A sidewalk=none");
        assert_eq!((check.ways, check.differences.len()), (1, 0), "{check:?}");
    }

    #[test]
    fn a_painted_buffer_is_left_out_of_the_comparison() {
        let check = found("highway=tertiary sidewalk=none cycleway=lane cycleway:left:buffer=1 cycleway:right:buffer=0");
        assert_eq!((check.ways, check.differences.len()), (1, 0), "{check:?}");
    }

    #[test]
    fn a_way_the_importer_leaves_out_is_not_compared() {
        assert_eq!(found("highway=footway footway=sidewalk").ways, 0);
    }

    #[test]
    fn lists_disagree_when_they_count_the_same_lanes_differently() {
        let disagree = |tags: &[(&str, &str)]| lists_disagree(&tags.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect());
        assert!(disagree(&[("bus:lanes", "yes|yes|designated"), ("psv:lanes", "yes|designated")]));
        assert!(disagree(&[("bus:lanes:forward", "yes|yes"), ("turn:lanes:forward", "left||")]));
        assert!(!disagree(&[("bus:lanes", "yes|designated"), ("turn:lanes", "left|"), ("lanes", "3")]));
        assert!(!disagree(&[("turn:lanes", "left|"), ("destination:lanes", "A")]), "not a list that counts lanes");
        assert!(disagree(&[("turn:lanes:both_ways", "left|left"), ("bus:lanes:both_ways", "yes")]));
        assert!(!disagree(&[("turn:lanes:backward", "left"), ("turn:lanes:forward", "left||")]), "two directions are not the same lanes");
    }

    #[test]
    fn a_way_whose_lists_disagree_is_counted_apart_only_when_it_differs() {
        let check = found("highway=primary oneway=yes sidewalk=none bus:lanes=yes|yes|yes|designated psv:lanes=yes|yes|designated maxspeed=50 name=b lit=yes");
        assert_eq!((check.ways, check.undecided, check.differences.len()), (1, vec![7], 0));
        let check = found("highway=primary oneway=yes sidewalk=none change:lanes=yes|no turn:lanes=left");
        assert_eq!((check.undecided.len(), check.differences.len()), (0, 0));
    }

    #[test]
    fn two_lists_of_lanes_that_differ_in_a_width_are_not_the_same() {
        let tags: Tags = Tags::new([("highway", "residential"), ("sidewalk", "none")].map(|(k, v)| (k.to_string(), v.to_string())).into());
        assert_eq!(differs(&tags, &config()), None);
        let lane = |width_m| WayLane { kind: Kind::Driving, direction: Direction::Forward, width_m };
        assert_ne!(in_words(&[lane(3.0)]), in_words(&[lane(3.1)]));
    }

    #[test]
    fn every_kind_of_lane_is_the_same_there_and_back() {
        use BufferType::*;
        let buffers = [Stripes, FlexPosts, Planters, JerseyBarrier, Curb, Verge].map(Kind::Buffer);
        let parking = [Angle::Parallel, Angle::Diagonal, Angle::Perpendicular].map(Kind::Parking);
        let others = [
            Kind::Driving,
            Kind::Bus,
            Kind::Bike,
            Kind::SharedPath,
            Kind::Sidewalk,
            Kind::Footway,
            Kind::Shoulder,
            Kind::TurnBothWays,
            Kind::Construction,
            Kind::Rail,
        ];
        for kind in buffers.into_iter().chain(parking).chain(others) {
            for direction in [Direction::Forward, Direction::Backward] {
                let lane = WayLane { kind, direction, width_m: 3.25 };
                assert_eq!(ours_from(&theirs_from(&lane)), lane);
            }
        }
    }

    mod switch {
        use super::super::super::read_streets;
        use super::*;

        const CROSSING: &[u8] = include_bytes!("../../tests/importer/crossing.osm");
        const PLATEAU: &[u8] = include_bytes!("../../../../tests/e2e/fixtures/plateau.osm.pbf");

        fn read(osm: &[u8]) -> (StreetNetwork, Document) {
            let (streets, doc, _) = read_streets(osm, None, config(), &mut Timer::throwaway()).unwrap();
            (streets, doc)
        }

        /// `read`, as if no way had a painted buffer: the one thing osm2streets' lanes are meant to differ in.
        fn read_without_buffers(osm: &[u8]) -> (StreetNetwork, Document) {
            let (mut streets, mut doc) = read(osm);
            doc.ways.values_mut().for_each(|way| way.tags = without_buffers(&way.tags));
            let mut changed = BTreeSet::new();
            for road in streets.roads.values_mut() {
                let lanes = get_lane_specs_ltr(&doc.ways[&road.osm_ids[0]].tags, &streets.config);
                if lanes.len() != road.lane_specs_ltr.len() {
                    (road.lane_specs_ltr, road.trim_start, road.trim_end) = (lanes, geom::Distance::ZERO, geom::Distance::ZERO);
                    road.update_center_line(streets.config.driving_side);
                    changed.extend([road.src_i, road.dst_i]);
                }
            }
            changed.into_iter().for_each(|junction| streets.update_i(junction));
            (streets, doc)
        }

        /// The lanes, the centre lines and the junctions' outlines.
        fn layout(streets: &StreetNetwork) -> Vec<String> {
            let lanes = |r: &osm2streets::Road| in_words(&r.lane_specs_ltr.iter().map(ours_from).collect::<Vec<_>>());
            let roads = streets.roads.values().map(|r| format!("{:?} {} {:?}", r.id, lanes(r), r.center_line));
            roads.chain(streets.intersections.values().map(|i| format!("{:?} {:?} {:?} {:?}", i.id, i.kind, i.roads, i.polygon))).collect()
        }

        #[test]
        fn a_network_is_the_same_with_our_lanes() {
            for osm in [CROSSING, PLATEAU] {
                let (mut streets, doc) = read_without_buffers(osm);
                let before = layout(&streets);
                use_our_lanes(&mut streets, &doc);
                assert!(layout(&streets) == before);
            }
        }

        #[test]
        fn a_road_with_other_lanes_gets_ours_and_its_junctions_are_laid_out_for_them() {
            for osm in [CROSSING, PLATEAU] {
                let (mut streets, doc) = read_without_buffers(osm);
                let before = layout(&streets);
                for road in streets.roads.values_mut() {
                    road.lane_specs_ltr.truncate(1);
                }
                let junctions: Vec<_> = streets.intersections.keys().copied().collect();
                junctions.iter().for_each(|&i| streets.update_i(i));
                assert!(layout(&streets) != before, "the lanes were taken away");
                use_our_lanes(&mut streets, &doc);
                assert!(layout(&streets) == before);
            }
        }

        #[test]
        fn a_road_with_a_painted_buffer_is_laid_out_for_it() {
            let (mut streets, doc) = read(PLATEAU);
            use_our_lanes(&mut streets, &doc);
            let kinds =
                |kind| streets.roads.values().flat_map(|r| &r.lane_specs_ltr).filter(|l| l.lt == kind).map(|l| l.width.inner_meters()).collect::<Vec<_>>();
            assert_eq!(kinds(LaneType::Buffer(osm2streets::BufferType::Stripes)), [1.0], "one of 1 m, and one of 0 that is not there");
            assert_eq!(kinds(LaneType::Construction).len(), 0);
        }

        #[test]
        fn a_lane_that_only_changes_keeps_what_osm2streets_compares_blocks_by() {
            let osm = br#"<?xml version="1.0" encoding="UTF-8"?>
<osm version="0.6">
<bounds minlat="45.5" minlon="-73.6" maxlat="45.51" maxlon="-73.59"/>
<node id="1" lat="45.501" lon="-73.599"/><node id="2" lat="45.505" lon="-73.595"/>
<way id="7"><nd ref="1"/><nd ref="2"/><tag k="highway" v="primary"/><tag k="oneway" v="yes"/><tag k="sidewalk" v="none"/><tag k="turn:lanes" v="left|through|right"/></way></osm>"#;
            let (mut streets, doc) = read(osm);
            let specs = |streets: &StreetNetwork| streets.roads.values().map(|r| r.lane_specs_ltr.clone()).collect::<Vec<_>>();
            let before = specs(&streets);
            assert!(before.iter().flatten().any(|lane| !lane.allowed_turns.is_empty()), "a lane has turn arrows");
            let lanes = streets.roads.values_mut().flat_map(|road| &mut road.lane_specs_ltr);
            lanes.for_each(|lane| lane.width = lane.width + geom::Distance::meters(1.0));
            use_our_lanes(&mut streets, &doc);
            assert!(specs(&streets) == before);
        }

        #[test]
        fn a_road_takes_the_lanes_of_the_piece_of_its_way_it_lies_on() {
            // the street leaves the area in the north and comes back; only its eastern half has a bike track beside it,
            // which runs both ways
            let osm = br#"<?xml version="1.0" encoding="UTF-8"?>
<osm version="0.6">
<node id="1" lat="45.500" lon="-73.600"/><node id="2" lat="45.504" lon="-73.600"/>
<node id="3" lat="45.504" lon="-73.596"/><node id="4" lat="45.500" lon="-73.596"/>
<node id="5" lat="45.5005" lon="-73.5959"/><node id="6" lat="45.5015" lon="-73.5959"/>
<way id="100"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="4"/><tag k="highway" v="tertiary"/><tag k="name" v="A"/><tag k="sidewalk" v="none"/><tag k="cycleway:left" v="separate"/></way>
<way id="200"><nd ref="5"/><nd ref="6"/><tag k="highway" v="cycleway"/><tag k="oneway" v="no"/></way></osm>"#;
            let area = [(-73.601, 45.499), (-73.595, 45.499), (-73.595, 45.502), (-73.601, 45.502), (-73.601, 45.499)];
            let area = area.map(|(lon, lat)| geom::LonLat::new(lon, lat)).to_vec();
            let (mut streets, doc, _) = read_streets(osm, Some(area), config(), &mut Timer::throwaway()).unwrap();
            assert_eq!(doc.clipped_copied_ways.len(), 2, "the way was cut in two");
            let before = layout(&streets);
            assert_eq!(streets.roads.values().map(|r| r.lane_specs_ltr.len()).collect::<Vec<_>>(), [4, 5], "the halves have other lanes");
            use_our_lanes(&mut streets, &doc);
            assert_eq!(layout(&streets), before);
            // and again where each has lost its own
            streets.roads.values_mut().for_each(|road| road.lane_specs_ltr.truncate(1));
            use_our_lanes(&mut streets, &doc);
            assert_eq!(layout(&streets), before);
        }

        #[test]
        fn a_street_whose_own_lists_disagree_keeps_the_lanes_it_had() {
            let osm = br#"<?xml version="1.0" encoding="UTF-8"?>
<osm version="0.6">
<bounds minlat="45.5" minlon="-73.6" maxlat="45.51" maxlon="-73.59"/>
<node id="1" lat="45.501" lon="-73.599"/><node id="2" lat="45.505" lon="-73.595"/>
<way id="7"><nd ref="1"/><nd ref="2"/><tag k="highway" v="primary"/><tag k="oneway" v="yes"/><tag k="sidewalk" v="none"/><tag k="bus:lanes" v="yes|yes|yes|designated"/><tag k="psv:lanes" v="yes|yes|designated"/><tag k="maxspeed" v="50"/><tag k="name" v="b"/><tag k="lit" v="yes"/></way></osm>"#;
            let (mut streets, doc) = read(osm);
            let before = layout(&streets);
            use_our_lanes(&mut streets, &doc);
            assert_eq!(layout(&streets), before);
        }
    }
}
