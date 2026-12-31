//! What the network-level checks read of the city: plain data about each street and junction, with no wording and
//! no editor. `City::network_read` makes it from the streets and junctions as they stand now; the rules that judge it
//! are the map plugins' (`map::model::network::check` runs them).

use super::street_note;
use super::{City, drawn_stretches, node_uid, path_mm, zone_breaks};
use crate::street::model::{Editor, Segment, Street, ZoneEnd, walkway_access};
use cityloom_util_text_model::catalogue::{KINDS, REGIONS, StreetClass};
use cityloom_util_text_model::said::Said;

/// Something said of each way along a street: forward is from its first end to its last.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct BusWays<T> {
    pub forward: T,
    pub backward: T,
}

impl<T: Copy> BusWays<T> {
    pub fn of(&self, forward: bool) -> T {
        if forward { self.forward } else { self.backward }
    }
}

/// A CityLoom stop on a street, as a route passing it needs it.
#[derive(Clone, Debug, PartialEq)]
pub struct StopRead {
    /// The way along the street it serves: the side the region drives on serves forward.
    pub forward: bool,
    /// Where it runs, in millimetres from node `a`.
    pub from_mm: i32,
    pub to_mm: i32,
    pub name: Option<String>,
    pub shelter: bool,
    /// What the street's `stop-length` and `stop-width` checks say of it, when it breaks them.
    pub short: Option<Said>,
    pub narrow: Option<Said>,
    /// Why it has no boarding area, where it has none.
    pub no_area: Option<Said>,
}

/// One end of a street: the zone that meets the node, as the junction there reads it.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct EndRead {
    /// The driving and transit lanes of that zone.
    pub lanes: usize,
    /// Whether that zone has a bike lane.
    pub bike: bool,
    /// Whether that zone has a transit lane.
    pub bus: bool,
    /// Which ways that zone has a transit lane for.
    pub bus_ways: BusWays<bool>,
    /// Whether people can walk along that zone: it has a sidewalk, or the street is pedestrian-only.
    pub sidewalk: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StreetRead {
    pub uid: u32,
    /// The nodes (their uids) at the first and last ends.
    pub a: u32,
    pub b: u32,
    /// How the notes name the street: what it is called and where it runs.
    pub name: Said,
    /// What it is called, for a sentence.
    pub called: Said,
    pub pedestrian: bool,
    pub freeway: bool,
    /// The street's length along its centreline, in millimetres.
    pub length_mm: i32,
    /// Whether people can walk the street: not a freeway, and either pedestrian-only or with a sidewalk at some end.
    /// A street that is not walkable is a barrier to the walking routes, whatever its sidewalks elsewhere.
    pub walkable: bool,
    /// Whether any zone has a bike lane.
    pub bike: bool,
    /// Whether every zone has an unbroken run of sidewalk wide enough for emergency access.
    pub walkway_ok: bool,
    /// The zone at `a`, then the zone at `b`.
    pub ends: [EndRead; 2],
    /// How much of the street's length has a transit lane each way, in millimetres.
    pub bus_mm: BusWays<i32>,
    /// The same of the street as imported from OpenStreetMap.
    pub bus_imported_mm: BusWays<i32>,
    /// The stops that can be placed on the road, as it stands and as imported.
    pub stops: Vec<StopRead>,
    pub imported_stops: Vec<StopRead>,
}

/// An arm of a junction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArmRead {
    pub street: u32,
    /// The width of the pedestrian crossing across the arm, if it has one.
    pub crossing_mm: Option<i32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NodeRead {
    pub uid: u32,
    pub name: Said,
    /// A junction of streets, as opposed to a plain connection or where a street leaves the map.
    pub junction: bool,
    /// The arms, for a junction.
    pub arms: Vec<ArmRead>,
    /// A junction the editor could not read, so its arms are not known.
    pub unreadable: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct NetworkRead {
    pub streets: Vec<StreetRead>,
    pub nodes: Vec<NodeRead>,
}

/// Which ways the pieces of `section` give a transit lane for, as laid out all day; one with no direction is two-way.
fn bus_ways(section: &[Segment]) -> BusWays<bool> {
    let has = |direction| section.iter().any(|p| KINDS[p.kind].id == "bus" && p.direction.is_none_or(|own| own == direction));
    BusWays { forward: has(0), backward: has(1) }
}

/// The stops of `editor`'s street, a road of `length_mm` whose zones are measured from `from_end`.
fn stop_reads(editor: &Editor, from_end: ZoneEnd, length_mm: i32, region: usize) -> Vec<StopRead> {
    editor
        .stop_reviews()
        .into_iter()
        .map(|r| {
            let (from_mm, to_mm) = if from_end == ZoneEnd::First { (r.from_mm, r.to_mm) } else { (length_mm - r.to_mm, length_mm - r.from_mm) };
            StopRead {
                forward: r.side == REGIONS[region].drive_side,
                from_mm,
                to_mm,
                name: r.name,
                shelter: r.shelter,
                short: r.short,
                narrow: r.narrow,
                no_area: r.no_area,
            }
        })
        .collect()
}

fn end_of(street: &Street, first_end: bool) -> EndRead {
    let zone = street.end_segments(first_end);
    let has = |id: &str| zone.iter().any(|s| KINDS[s.kind].id == id);
    EndRead {
        lanes: zone.iter().filter(|s| matches!(KINDS[s.kind].id, "travel" | "bus")).count(),
        bike: has("bike"),
        bus: has("bus"),
        bus_ways: bus_ways(zone),
        sidewalk: street.class == StreetClass::Pedestrian || has("sidewalk"),
    }
}

impl City {
    /// The streets and junctions as they stand now, for the network-level checks, under the side of the road of `region`.
    pub fn network_read(&self, region: usize) -> NetworkRead {
        let mut streets = Vec::new();
        for (i, e) in self.layout.edges.iter().enumerate() {
            let uid = i as u32 + 1;
            let now = &self.streets[&uid];
            let freeway = e.class.is_freeway();
            let ends = [end_of(now, true), end_of(now, false)];
            let length_mm = path_mm(&self.layout.shape_of(i)).round() as i32;
            let frame = self.layout.zone_frame(i);
            let bus_length = |street: &Street| {
                drawn_stretches(street, &zone_breaks(street, frame), length_mm).fold(BusWays::default(), |total: BusWays<i32>, (from, to, section)| {
                    let ways = bus_ways(section);
                    BusWays {
                        forward: total.forward + if ways.forward { to - from } else { 0 },
                        backward: total.backward + if ways.backward { to - from } else { 0 },
                    }
                })
            };
            let walkable =
                !freeway && (now.class == StreetClass::Pedestrian || now.sections().iter().any(|s| s.iter().any(|p| KINDS[p.kind].id == "sidewalk")));
            // a stop is placed only on the road its street was drawn for, as the map draws it
            let stops = |street: &Street, editor: &dyn Fn() -> Option<Editor>| match super::fitting_frame(street, frame) {
                Some(f) if !street.stops.is_empty() => editor().map(|e| stop_reads(&e, f.from_end, length_mm, region)).unwrap_or_default(),
                _ => Vec::new(),
            };
            streets.push(StreetRead {
                uid,
                a: node_uid(e.a),
                b: node_uid(e.b),
                name: street_note(self.layout.edge_title(i, now), self.layout.edge_ends(i)),
                called: self.layout.edge_title(i, now),
                pedestrian: now.class == StreetClass::Pedestrian,
                freeway,
                length_mm,
                walkable,
                bike: now.sections().iter().any(|s| s.iter().any(|p| KINDS[p.kind].id == "bike")),
                walkway_ok: walkway_access(now),
                ends,
                bus_mm: bus_length(now),
                bus_imported_mm: bus_length(&self.today_streets[&uid]),
                stops: stops(now, &|| self.street_editor(uid, region)),
                imported_stops: stops(&self.today_streets[&uid], &|| self.street_editor_today(uid, region)),
            });
        }
        let mut nodes = Vec::new();
        for (i, def) in self.layout.nodes.iter().enumerate() {
            let uid = node_uid(i);
            // the junction as its editor reads it, with the crossings the streets now allow
            let editor = def.junction.then(|| self.junction_editor(uid, region));
            let unreadable = matches!(editor, Some(None));
            let arms = editor
                .flatten()
                .map(|j| j.current().arms.iter().map(|a| ArmRead { street: a.edge, crossing_mm: a.crossing.map(|c| c.width_mm) }).collect())
                .unwrap_or_default();
            nodes.push(NodeRead { uid, name: self.layout.node_name(i), junction: def.junction, arms, unreadable });
        }
        NetworkRead { streets, nodes }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_read_has_every_street_and_node_with_the_arms_of_its_junctions() {
        let city = City::new();
        let read = city.network_read(0);
        assert_eq!(read.streets.len(), crate::city::model::Layout::sample().edges.len());
        assert!(read.streets.iter().any(|s| s.freeway) && read.streets.iter().all(|s| !s.pedestrian));
        let junctions: Vec<_> = read.nodes.iter().filter(|n| n.junction).collect();
        assert!(!junctions.is_empty() && junctions.iter().all(|n| n.arms.len() >= 3));
        assert!(read.nodes.iter().filter(|n| !n.junction).all(|n| n.arms.is_empty()));
        // a street with travel lanes reads them at both ends
        assert!(read.streets.iter().filter(|s| !s.freeway).all(|s| s.ends[0].lanes > 0 && s.ends[1].lanes > 0));
    }

    #[test]
    fn a_street_made_pedestrian_reads_as_one_with_no_lanes_and_its_arm_has_no_crossing() {
        let mut city = City::new();
        let mut e = city.street_editor(10, 0).unwrap();
        assert!(e.make_pedestrian(cityloom_util_text_model::catalogue::kind_index("sidewalk").unwrap()));
        assert!(city.keep_street(10, e.snapshot()));
        let read = city.network_read(0);
        let s = read.streets.iter().find(|s| s.uid == 10).unwrap();
        assert!(s.pedestrian && s.ends[0].lanes == 0 && s.ends[1].lanes == 0);
        assert!(read.nodes.iter().flat_map(|n| &n.arms).filter(|a| a.street == 10).all(|a| a.crossing_mm.is_none()));
    }

    /// Street 10 of the sample with its travel pieces that run `direction` made transit lanes.
    fn with_bus_lane(city: &mut City, direction: usize) -> u32 {
        let kind = |id| cityloom_util_text_model::catalogue::kind_index(id).unwrap();
        let mut street = city.street_editor(10, 0).unwrap().snapshot();
        let piece = street.segments.iter_mut().find(|p| p.kind == kind("travel") && p.direction == Some(direction)).unwrap();
        piece.kind = kind("bus");
        assert!(city.keep_street(10, street));
        10
    }

    #[test]
    fn a_bus_lane_reads_its_length_and_ends_in_its_own_direction_only() {
        let mut city = City::new();
        let uid = with_bus_lane(&mut city, 1);
        let read = city.network_read(0);
        let s = read.streets.iter().find(|s| s.uid == uid).unwrap();
        assert_eq!(s.bus_mm, BusWays { forward: 0, backward: s.length_mm });
        assert_eq!(s.bus_imported_mm, BusWays::default(), "the sample has no transit lane as imported");
        assert!(s.ends.iter().all(|e| e.bus_ways == BusWays { forward: false, backward: true }));
    }

    #[test]
    fn a_two_way_transit_lane_serves_both_directions() {
        let mut city = City::new();
        let uid = with_bus_lane(&mut city, 1);
        city.streets
            .get_mut(&uid)
            .unwrap()
            .segments
            .iter_mut()
            .find(|p| p.kind == cityloom_util_text_model::catalogue::kind_index("bus").unwrap())
            .unwrap()
            .direction = None;
        let read = city.network_read(0);
        let s = read.streets.iter().find(|s| s.uid == uid).unwrap();
        assert_eq!(s.bus_mm, BusWays { forward: s.length_mm, backward: s.length_mm });
        assert!(s.ends.iter().all(|e| e.bus_ways == BusWays { forward: true, backward: true }));
    }

    #[test]
    fn a_lane_as_imported_stays_in_the_before_when_the_street_no_longer_has_it() {
        let mut city = City::new();
        let uid = with_bus_lane(&mut city, 0);
        city.today_streets.insert(uid, city.streets[&uid].clone());
        let mut street = city.street_editor(uid, 0).unwrap().snapshot();
        for p in &mut street.segments {
            if KINDS[p.kind].id == "bus" {
                p.kind = cityloom_util_text_model::catalogue::kind_index("travel").unwrap();
            }
        }
        assert!(city.keep_street(uid, street));
        let read = city.network_read(0);
        let s = read.streets.iter().find(|s| s.uid == uid).unwrap();
        assert_eq!((s.bus_mm, s.bus_imported_mm), (BusWays::default(), BusWays { forward: s.length_mm, backward: 0 }));
    }

    #[test]
    fn a_lane_in_one_zone_counts_that_zone_s_length_and_only_its_end() {
        let mut city = City::new();
        let kind = |id| cityloom_util_text_model::catalogue::kind_index(id).unwrap();
        let mut editor = city.street_editor(2, 0).unwrap();
        let frame = city.layout.zone_frame(1).unwrap();
        assert!(editor.split_zone(Some(frame.length_mm / 2)).is_ok());
        let mut street = editor.snapshot();
        let mut own = street.zones[1].segments.clone().unwrap_or_else(|| street.segments.clone());
        own.iter_mut().find(|p| p.kind == kind("travel") && p.direction == Some(0)).unwrap().kind = kind("bus");
        street.zones[1].segments = Some(own);
        let break_mm = street.zones[1].from_mm;
        assert!(city.keep_street(2, street));
        let read = city.network_read(0);
        let s = read.streets.iter().find(|s| s.uid == 2).unwrap();
        // the second zone is the far one from the end the zones are measured from
        let at_b = frame.from_end == crate::street::model::ZoneEnd::First;
        assert_eq!(s.bus_mm, BusWays { forward: s.length_mm - break_mm, backward: 0 });
        assert_eq!((s.ends[0].bus_ways.forward, s.ends[1].bus_ways.forward), (!at_b, at_b));
    }

    #[test]
    fn a_stop_reads_the_way_it_serves_its_range_from_the_first_node_and_what_the_street_says_of_it() {
        let mut city = City::new();
        let mut editor = city.street_editor(2, 0).unwrap();
        let side = cityloom_util_text_model::catalogue::REGIONS[0].drive_side;
        editor.add_stop(side, 20_000, 12_000, crate::street::model::StopKind::Curb).unwrap();
        let review = editor.stop_reviews().remove(0);
        assert!(city.keep_street(2, editor.snapshot()));
        let read = city.network_read(0);
        let s = read.streets.iter().find(|s| s.uid == 2).unwrap();
        let from_a = if city.layout.zone_frame(1).unwrap().from_end == crate::street::model::ZoneEnd::First { 20_000 } else { s.length_mm - 32_000 };
        assert_eq!(s.stops.len(), 1);
        let stop = &s.stops[0];
        assert_eq!((stop.forward, stop.from_mm, stop.to_mm), (true, from_a, from_a + 12_000), "the driving side serves forward");
        assert_eq!((stop.shelter, &stop.short, &stop.narrow), (review.shelter, &review.short, &review.narrow));
        assert!(s.imported_stops.is_empty(), "the sample has no stop as imported");
    }

    #[test]
    fn an_imported_stop_stays_in_the_before_and_a_stop_on_the_other_side_serves_backward() {
        let mut city = City::new();
        let near = cityloom_util_text_model::catalogue::REGIONS[0].drive_side;
        let far = if near == cityloom_util_text_model::catalogue::Side::Right {
            cityloom_util_text_model::catalogue::Side::Left
        } else {
            cityloom_util_text_model::catalogue::Side::Right
        };
        let mut editor = city.street_editor(2, 0).unwrap();
        editor.add_stop_named(far, 20_000, 12_000, crate::street::model::StopKind::Curb, false, Some("Far")).unwrap();
        let street = editor.snapshot();
        city.streets.insert(2, street.clone());
        city.today_streets.insert(2, street.clone());
        let mut now = street;
        now.stops.clear();
        city.streets.insert(2, now);
        let read = city.network_read(0);
        let s = read.streets.iter().find(|s| s.uid == 2).unwrap();
        assert!(s.stops.is_empty());
        assert_eq!(s.imported_stops.iter().map(|x| (x.forward, x.name.as_deref())).collect::<Vec<_>>(), [(false, Some("Far"))]);
    }

    #[test]
    fn zones_measured_from_the_far_end_put_a_stop_as_far_from_the_first_node() {
        let city = City::new();
        let mut editor = city.street_editor(2, 0).unwrap();
        editor.add_stop(cityloom_util_text_model::catalogue::REGIONS[0].drive_side, 20_000, 12_000, crate::street::model::StopKind::Curb).unwrap();
        let from_a = stop_reads(&editor, ZoneEnd::First, 100_000, 0);
        let from_b = stop_reads(&editor, ZoneEnd::Last, 100_000, 0);
        assert_eq!((from_a[0].from_mm, from_a[0].to_mm), (20_000, 32_000));
        assert_eq!((from_b[0].from_mm, from_b[0].to_mm), (68_000, 80_000));
    }

    #[test]
    fn a_stop_drawn_for_a_road_of_another_length_is_not_placed_and_one_with_no_boarding_area_says_so() {
        let mut city = City::new();
        let kind = |id| cityloom_util_text_model::catalogue::kind_index(id).unwrap();
        let near = cityloom_util_text_model::catalogue::REGIONS[0].drive_side;
        let mut editor = city.street_editor(2, 0).unwrap();
        editor.add_stop(near, 20_000, 12_000, crate::street::model::StopKind::Curb).unwrap();
        let street = editor.snapshot();
        let mut bare = street.clone();
        for p in &mut bare.segments {
            if p.kind == kind("travel") || p.kind == kind("bus") {
                p.kind = kind("parking");
                p.direction = None;
            }
        }
        city.streets.insert(2, bare);
        let read = city.network_read(0);
        let stop = &read.streets.iter().find(|s| s.uid == 2).unwrap().stops[0];
        assert_eq!(stop.no_area.as_ref().map(|s| s.key), Some("check-detail-stop-lane"));
        let drawn = city.layout.zone_frame(1).unwrap().length_mm + 5_000;
        city.streets.insert(2, Street { length_mm: Some(drawn), ..street });
        assert!(city.network_read(0).streets.iter().find(|s| s.uid == 2).unwrap().stops.is_empty());
    }
}
