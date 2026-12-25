//! osm2streets' lanes beside our own (`lanes.rs`): to compare them, and for a way whose own lists disagree. This goes
//! when osm2streets does.

use std::collections::BTreeMap;

use abstutil::{Tags, Timer};
use osm2streets::{Direction as StreetsDirection, DrivingSide, LaneSpec, LaneType, MapConfig, get_lane_specs_ltr};
use streets_reader::OsmExtract;

use super::lanes::{Angle, Kind, WayLane, lanes_of, lists_disagree, text};
use super::{BufferType, Direction, config, is_off_road, open, prepare_ways};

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

/// Reads the lanes of every way the importer makes a road of, by our rules and by theirs. The painted buffers are left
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
    let ours = own_lanes(tags, config);
    (ours != theirs).then(|| (in_words(&ours), in_words(&theirs)))
}

/// The lanes of a way with these tags: by our rules, or osm2streets' where the way's own lists disagree, whatever they
/// are, so that its edits are not lost.
pub(super) fn lanes_of_way(tags: &Tags, config: &MapConfig) -> Vec<WayLane> {
    if lists_disagree(tags.inner()) {
        return get_lane_specs_ltr(tags, config).iter().map(ours_from).collect();
    }
    own_lanes(tags, config)
}

/// Our lanes, their widths to the tenth of a millimetre, as osm2streets keeps a length.
fn own_lanes(tags: &Tags, config: &MapConfig) -> Vec<WayLane> {
    let rounded = |lane: WayLane| WayLane { width_m: geom::Distance::meters(lane.width_m).inner_meters(), ..lane };
    lanes_of(tags.inner(), config.driving_side == DrivingSide::Left).into_iter().map(rounded).collect()
}

fn in_words(lanes: &[WayLane]) -> String {
    let widths: Vec<String> = lanes.iter().map(|l| format!("{}", l.width_m)).collect();
    format!("{} @{}", text(lanes), widths.join(","))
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
    fn a_lane_of_osm2streets_is_the_same_lane_here() {
        use osm2streets::{BufferType as TheirBuffer, ParkingType};
        let pairs = [
            (LaneType::Driving, Kind::Driving),
            (LaneType::Bus, Kind::Bus),
            (LaneType::Biking, Kind::Bike),
            (LaneType::SharedUse, Kind::SharedPath),
            (LaneType::Sidewalk, Kind::Sidewalk),
            (LaneType::Footway, Kind::Footway),
            (LaneType::Parking(ParkingType::Parallel), Kind::Parking(Angle::Parallel)),
            (LaneType::Parking(ParkingType::Diagonal), Kind::Parking(Angle::Diagonal)),
            (LaneType::Parking(ParkingType::Perpendicular), Kind::Parking(Angle::Perpendicular)),
            (LaneType::Shoulder, Kind::Shoulder),
            (LaneType::Buffer(TheirBuffer::Stripes), Kind::Buffer(BufferType::Stripes)),
            (LaneType::Buffer(TheirBuffer::FlexPosts), Kind::Buffer(BufferType::FlexPosts)),
            (LaneType::Buffer(TheirBuffer::Planters), Kind::Buffer(BufferType::Planters)),
            (LaneType::Buffer(TheirBuffer::JerseyBarrier), Kind::Buffer(BufferType::JerseyBarrier)),
            (LaneType::Buffer(TheirBuffer::Curb), Kind::Buffer(BufferType::Curb)),
            (LaneType::Buffer(TheirBuffer::Verge), Kind::Buffer(BufferType::Verge)),
            (LaneType::SharedLeftTurn, Kind::TurnBothWays),
            (LaneType::Construction, Kind::Construction),
            (LaneType::LightRail, Kind::Rail),
        ];
        for (lt, kind) in pairs {
            for (dir, direction) in [(StreetsDirection::Forward, Direction::Forward), (StreetsDirection::Backward, Direction::Backward)] {
                let theirs = LaneSpec { lt, dir, width: geom::Distance::meters(3.25), allowed_turns: Default::default(), lane: None };
                assert_eq!(ours_from(&theirs), WayLane { kind, direction, width_m: 3.25 });
            }
        }
    }
}
