//! The curbside uses the 2.5D shows: the instances that overlap the stretch it draws, mapped from the positions they
//! are kept at (along the whole street from the anchored end) to millimetres along the stretch.
//!
//! The drawing's direction is the section's: its near end is the street's first end and it recedes toward the last
//! end, whatever end the positions are measured from (`Street::from_end`). The stretch is the selected zone's first
//! `SHOWN_MM` from the zone's start (anchored), and across a near boundary (`Joint`) the half of the stretch the zone
//! has, the 20 m beside the boundary. Anchored positions increase away from the anchored end, so with the street
//! anchored at its last end the stretch is mirrored.

use serde::Serialize;

use super::StopKind;
use super::curb::curbside;
use super::green::host_at;
use super::joint::SHOWN_MM;
use super::stop::{Stand, bus_lane, stand};
use super::{Editor, REGIONS, Segment, Use, ZoneEnd};
use super::{GreenKind, TreeSize};
use cityloom_util_text_model::catalogue::is_roadway;

/// One transit stop as the 2.5D shows it, on the selected zone's section.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ShownStop {
    /// The pieces the platform raises to sidewalk height, indices into `View.segments`: a bulb's parking piece, an
    /// island's pieces. Empty for a curb stop: its sidewalk is the platform.
    pub raised: Vec<usize>,
    /// The piece the stop's sign and shelter stand on, an index into `View.segments`: the sidewalk beside the bus's
    /// lane (curb stop), the platform (bulb, island). None when there is nothing to stand on.
    pub stand: Option<usize>,
    /// The bike lanes riders cross between the bus and the edge of the street, indices into `View.segments`: no post
    /// stands on them along the stop.
    pub crossed: Vec<usize>,
    /// Where it lies along the stretch, in millimetres from the stretch's near end: only the part inside the stretch
    /// and the zone.
    pub along: (f64, f64),
    /// The whole stop in the same coordinates; it may lie partly outside the stretch. The shelter and the sign are
    /// placed from it, so they stay where they are as the stretch moves.
    pub full: (f64, f64),
    pub kind: StopKind,
    pub shelter: bool,
}

/// One use of the curbside as the 2.5D shows it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct ShownInstance {
    /// The curbside piece, an index into `View.segments`.
    pub piece: usize,
    /// Where it lies along the stretch, in millimetres from the stretch's near end: only the part inside the stretch
    /// and the zone.
    pub along: (f64, f64),
    /// The whole use in the same coordinates; it may lie partly outside the stretch. Trees and racks are placed from
    /// it, so they stay where they are as the stretch moves.
    pub full: (f64, f64),
    #[serde(rename = "use")]
    pub use_: Use,
}

/// One green element as the 2.5D shows it, on the selected zone's section.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct ShownGreen {
    /// The piece under its centre, an index into `View.segments`. Never a roadway piece: such an element is not shown.
    pub piece: usize,
    /// Where it lies along the stretch, in millimetres from the stretch's near end: only the part inside the stretch
    /// and the zone.
    pub along: (f64, f64),
    /// The whole element in the same coordinates; it may lie partly outside the stretch. A tree's trunk is placed from
    /// it, so it stays where it is as the stretch moves.
    pub full: (f64, f64),
    /// Where it lies across, in millimetres from the section's left edge (`SegView.x_mm`): its own span, which may
    /// reach past its piece.
    pub across: (f64, f64),
    pub kind: GreenKind,
    pub size: Option<TreeSize>,
}

/// The stretch the 2.5D shows of the selected zone: where it lies along the street, and how a position along the
/// street (from the anchored end) maps into it.
pub(super) struct Stretch {
    /// The reach of the selected zone's run along the stretch, in millimetres from the near end.
    near: f64,
    far: f64,
    /// The anchored position of the run's low end, and the part of the zone it covers.
    start: i32,
    lo: i32,
    hi: i32,
    from_end: ZoneEnd,
}

impl Stretch {
    /// The part `from..to` (anchored) of a street `length_mm` long, placed in millimetres from the street's first end.
    pub(super) fn of_street((from, to): (i32, i32), length_mm: i32, from_end: ZoneEnd) -> Stretch {
        let (near, far) = match from_end {
            ZoneEnd::First => (from, to),
            ZoneEnd::Last => (length_mm - to, length_mm - from),
        };
        Stretch { near: f64::from(near), far: f64::from(far), start: from, lo: from, hi: to, from_end }
    }

    /// Where it begins and ends in the coordinates it places things in.
    pub(super) fn reach(&self) -> (f64, f64) {
        (self.near, self.far)
    }

    /// The anchored position `pos` in stretch coordinates.
    pub(super) fn place(&self, pos: i32) -> f64 {
        match self.from_end {
            ZoneEnd::First => self.near + f64::from(pos - self.start),
            ZoneEnd::Last => self.far - f64::from(pos - self.start),
        }
    }

    /// Where the span `from..to` lies along the stretch: the part inside the stretch and the zone, and the whole.
    /// None when no part of it is.
    pub(super) fn map(&self, from: i32, to: i32) -> Option<((f64, f64), (f64, f64))> {
        let (s, e) = (from.max(self.lo), to.min(self.hi));
        if s >= e {
            return None;
        }
        let (a, b) = (self.place(s), self.place(e));
        let (c, d) = (self.place(from), self.place(to));
        Some(((a.min(b), a.max(b)), (c.min(d), c.max(d))))
    }
}

impl Editor {
    /// The stretch shown for the selected zone, and the length of the street it lies in. None without a length.
    pub(super) fn stretch(&self) -> Option<Stretch> {
        let content = &self.states[self.cursor].content;
        let length_mm = self.street_length_mm().unwrap_or(0);
        if length_mm <= 0 {
            return None;
        }
        let (from, to) = content.span(self.zone.min(content.zone_count().saturating_sub(1)), length_mm);
        let half = f64::from(SHOWN_MM) / 2.0;
        let (near, far, start) = match self.joint() {
            None => (0.0, f64::from(SHOWN_MM), from),
            Some(j) => {
                let (near, far) = if j.far { (0.0, half) } else { (half, f64::from(SHOWN_MM)) };
                (near, far, if j.zone > self.zone { to - SHOWN_MM / 2 } else { from })
            }
        };
        let (lo, hi) = (start.max(from), (start + (far - near) as i32).min(to));
        Some(Stretch { near, far, start, lo, hi, from_end: content.from_end })
    }

    /// The transit stops that overlap the stretch the 2.5D shows, on the selected zone's section. A stop the section
    /// has no bus lane or platform for is not drawn: there is nothing to draw it on (its check fails).
    pub(super) fn stops_shown(&self) -> Vec<ShownStop> {
        if self.states[self.cursor].content.stops.is_empty() {
            return Vec::new();
        }
        self.stretch().map(|stretch| self.stops_on(self.current(), &stretch)).unwrap_or_default()
    }

    /// `stops_shown` on the section `segs`, over `stretch`.
    pub(super) fn stops_on(&self, segs: &[Segment], stretch: &Stretch) -> Vec<ShownStop> {
        let content = &self.states[self.cursor].content;
        let driving = REGIONS[self.region].drive_side;
        content
            .stops
            .iter()
            .filter_map(|s| {
                let (along, full) = stretch.map(s.from_mm, s.to_mm())?;
                let lane = bus_lane(segs, s.side, driving)?;
                let Stand { raised, stand, crossed } = stand(segs, lane, s.side, s.kind)?;
                Some(ShownStop { raised, stand, crossed, along, full, kind: s.kind, shelter: s.shelter })
            })
            .collect()
    }

    /// The green elements that overlap the stretch the 2.5D shows, on the selected zone's section. One whose centre lies
    /// on a roadway piece, or off the section, is not shown: there is nothing to stand it on (its check fails).
    pub(super) fn green_shown(&self) -> Vec<ShownGreen> {
        if self.states[self.cursor].content.green.is_empty() {
            return Vec::new();
        }
        self.stretch().map(|stretch| self.green_on(self.current(), &stretch)).unwrap_or_default()
    }

    /// `green_shown` on the section `segs`, over `stretch`.
    pub(super) fn green_on(&self, segs: &[Segment], stretch: &Stretch) -> Vec<ShownGreen> {
        let content = &self.states[self.cursor].content;
        content
            .green
            .iter()
            .filter_map(|g| {
                let (along, full) = stretch.map(g.from_mm, g.from_mm.saturating_add(g.length_mm))?;
                let host = host_at(segs, g.offset_mm).filter(|&h| !is_roadway(segs[h].kind))?;
                let half = f64::from(g.width_mm) / 2.0;
                let across = (f64::from(g.offset_mm) - half, f64::from(g.offset_mm) + half);
                Some(ShownGreen { piece: host, along, full, across, kind: g.kind, size: g.size })
            })
            .collect()
    }

    /// The instances that overlap the stretch the 2.5D shows, on the selected zone's curbside pieces. None across a
    /// boundary: the neighbour's half shows no uses.
    pub(super) fn curb_shown(&self) -> Vec<ShownInstance> {
        if self.states[self.cursor].content.curb.is_empty() {
            return Vec::new();
        }
        self.stretch().map(|stretch| self.curb_on(self.current(), &stretch)).unwrap_or_default()
    }

    /// `curb_shown` on the section `segs`, over `stretch`.
    pub(super) fn curb_on(&self, segs: &[Segment], stretch: &Stretch) -> Vec<ShownInstance> {
        let content = &self.states[self.cursor].content;
        content
            .curb
            .iter()
            .filter_map(|i| {
                let (along, full) = stretch.map(i.from_mm, i.from_mm + i.length_mm)?;
                let piece = curbside(segs, i.side)?;
                Some(ShownInstance { piece, along, full, use_: i.use_ })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::street::model::StreetExt;
    use crate::street::model::{Street, ZoneFrame};
    use cityloom_util_text_model::catalogue::Side;

    const LEN: i32 = 60_000;

    fn editor(from_end: ZoneEnd) -> Editor {
        let s = Street::sample(0, Side::Right);
        Editor::from_street(&s, &s, 0).with_frame(Some(ZoneFrame { length_mm: LEN, from_end }))
    }

    fn shown(e: &Editor) -> Vec<(usize, (f64, f64), Use)> {
        e.view().curb_shown.iter().map(|s| (s.piece, s.along, s.use_)).collect()
    }

    #[test]
    fn a_street_with_no_instances_shows_none() {
        assert!(Editor::new(0).view().curb_shown.is_empty());
    }

    #[test]
    fn the_stretch_is_the_first_40_m_from_the_anchored_end_and_clips_what_crosses_its_edge() {
        let mut e = editor(ZoneEnd::First);
        e.add_curb(Side::Right, 12_000, 6_000, Use::Parking).unwrap();
        e.add_curb(Side::Right, 38_000, 6_000, Use::Loading).unwrap();
        e.add_curb(Side::Right, 50_000, 6_000, Use::Parking).unwrap();
        e.add_curb(Side::Left, 2_000, 2_000, Use::Tree).unwrap();
        // Right is the last piece of the section, Left the first, whichever end the positions are measured from.
        assert_eq!(shown(&e), vec![(1, (2_000.0, 4_000.0), Use::Tree), (4, (12_000.0, 18_000.0), Use::Parking), (4, (38_000.0, 40_000.0), Use::Loading)]);
    }

    #[test]
    fn anchored_at_the_last_end_the_stretch_is_mirrored_and_the_sides_stay_the_sections() {
        let mut e = editor(ZoneEnd::Last);
        e.add_curb(Side::Right, 12_000, 6_000, Use::Parking).unwrap();
        e.add_curb(Side::Right, 38_000, 6_000, Use::Loading).unwrap();
        // Position 12 m from the anchored end is 28 m to 22 m from the stretch's own near end.
        assert_eq!(shown(&e), vec![(4, (22_000.0, 28_000.0), Use::Parking), (4, (0.0, 2_000.0), Use::Loading)]);
    }

    fn zoned_editor(from_end: ZoneEnd) -> Editor {
        let mut e = editor(from_end);
        e.add_curb(Side::Right, 12_000, 6_000, Use::Parking).unwrap();
        e.add_curb(Side::Right, 24_000, 6_000, Use::Tree).unwrap();
        e.split_zone(Some(20_000)).unwrap();
        e
    }

    #[test]
    fn across_a_boundary_the_zone_shows_the_half_beside_it_and_only_its_own_span() {
        let mut e = zoned_editor(ZoneEnd::First);
        assert!(e.select_zone(0));
        assert!(e.view().zones.joint.is_some());
        assert_eq!(shown(&e), vec![(4, (12_000.0, 18_000.0), Use::Parking)], "zone 1 is the near half, the use beyond the boundary is not shown");
        assert!(e.select_zone(1));
        // The zone after the boundary is the far half, 20 m to 40 m, its start at the boundary.
        assert_eq!(shown(&e), vec![(4, (24_000.0, 30_000.0), Use::Tree)]);
    }

    #[test]
    fn across_a_boundary_from_the_last_end_the_halves_swap() {
        let mut e = zoned_editor(ZoneEnd::Last);
        assert!(e.select_zone(0));
        // Zone 1 is anchored at the last end, so it is the far half and its start is the stretch's 40 m.
        assert_eq!(shown(&e), vec![(4, (22_000.0, 28_000.0), Use::Parking)]);
        assert!(e.select_zone(1));
        assert_eq!(shown(&e), vec![(4, (10_000.0, 16_000.0), Use::Tree)]);
    }

    // ---- the stops, mapped by the same stretch ----

    use crate::street::model::{Piece, StopKind};
    use cityloom_util_text_model::catalogue::kind_index;

    /// Right-hand traffic, the bus in the last lane; a parking lane between it and the right sidewalk.
    fn bus_street(extra: &[(&str, i32, Option<usize>)]) -> Street {
        let mut ids = vec![("sidewalk", 3000, None), ("travel", 3300, Some(1)), ("bus", 3300, Some(0))];
        ids.extend_from_slice(extra);
        ids.push(("sidewalk", 3000, None));
        street_of(&ids)
    }

    fn street_of(ids: &[(&str, i32, Option<usize>)]) -> Street {
        let pieces: Vec<Piece> =
            ids.iter().map(|&(id, width_mm, direction)| Piece { kind: kind_index(id).unwrap(), width_mm, direction, variants: Vec::new() }).collect();
        Street::imported(cityloom_util_text_model::catalogue::StreetClass::Local, Side::Right, &pieces)
    }

    fn stop_editor(s: &Street, from_end: ZoneEnd) -> Editor {
        let region = cityloom_util_text_model::catalogue::REGIONS.iter().position(|r| r.drive_side == Side::Right).unwrap();
        Editor::from_street(s, s, region).with_frame(Some(ZoneFrame { length_mm: LEN, from_end }))
    }

    #[test]
    fn a_street_with_no_stops_shows_none() {
        assert!(Editor::new(0).view().stops_shown.is_empty());
        assert!(stop_editor(&bus_street(&[]), ZoneEnd::First).view().stops_shown.is_empty());
    }

    #[test]
    fn a_stop_is_mapped_like_a_curb_use_from_either_end_with_the_platform_found() {
        let street = bus_street(&[("parking", 2400, None)]);
        let mut e = stop_editor(&street, ZoneEnd::First);
        e.add_stop(Side::Right, 36_000, 12_000, StopKind::Bulb).unwrap();
        let s = &e.view().stops_shown;
        assert_eq!(s.len(), 1);
        // The part inside the 40 m stretch and the whole stop, which runs past its end; the parking lane is raised.
        assert_eq!(
            (s[0].along, s[0].full, s[0].raised.clone(), s[0].stand, s[0].kind),
            ((36_000.0, 40_000.0), (36_000.0, 48_000.0), vec![3], Some(3), StopKind::Bulb)
        );
        // From the last end, the stretch is mirrored: 10 m to 22 m is 30 m to 18 m from the near end.
        let mut e = stop_editor(&street, ZoneEnd::Last);
        e.add_stop(Side::Right, 10_000, 12_000, StopKind::Bulb).unwrap();
        let s = &e.view().stops_shown;
        assert_eq!((s[0].along, s[0].full), ((18_000.0, 30_000.0), (18_000.0, 30_000.0)));
        // A curb stop raises nothing and stands on the sidewalk beside the lane; the part inside is clipped.
        let street = bus_street(&[]);
        let mut e = stop_editor(&street, ZoneEnd::Last);
        e.add_stop(Side::Right, 34_000, 12_000, StopKind::Curb).unwrap();
        let s = &e.view().stops_shown;
        assert_eq!((s[0].along, s[0].full, s[0].raised.clone(), s[0].stand), ((0.0, 6_000.0), (-6_000.0, 6_000.0), Vec::<usize>::new(), Some(3)));
        // One wholly past the stretch is not shown.
        let mut e = stop_editor(&street, ZoneEnd::First);
        e.add_stop(Side::Right, 41_000, 12_000, StopKind::Curb).unwrap();
        assert!(e.view().stops_shown.is_empty());
    }

    #[test]
    fn a_stop_names_the_bike_lanes_its_riders_cross() {
        let (bike, parking, buffer) = (("bike", 1800, Some(0)), ("parking", 2400, None), ("buffer", 1000, None));
        for (extra, kind, crossed) in [
            (vec![bike], StopKind::Curb, vec![3]),
            (vec![], StopKind::Curb, vec![]),
            (vec![bike, parking], StopKind::Bulb, vec![3]),
            (vec![parking, bike], StopKind::Bulb, vec![4]),
            (vec![buffer, bike], StopKind::Island, vec![4]),
            (vec![bike, buffer, bike], StopKind::Curb, vec![3, 5]),
        ] {
            let mut e = stop_editor(&bus_street(&extra), ZoneEnd::First);
            e.add_stop(Side::Right, 10_000, 12_000, kind).unwrap();
            assert_eq!(e.view().stops_shown[0].crossed, crossed, "{kind:?} {extra:?}");
        }
    }

    #[test]
    fn a_stop_on_the_left_names_the_left_s_bike_lanes_from_either_end() {
        let bikes = [
            ("sidewalk", 3000, None),
            ("bike", 1800, Some(1)),
            ("travel", 3300, Some(1)),
            ("bus", 3300, Some(0)),
            ("bike", 1800, Some(0)),
            ("sidewalk", 3000, None),
        ];
        for end in [ZoneEnd::First, ZoneEnd::Last] {
            let mut e = stop_editor(&street_of(&bikes), end);
            e.add_stop(Side::Left, 10_000, 12_000, StopKind::Curb).unwrap();
            assert_eq!(e.view().stops_shown[0].crossed, [1]);
        }
    }

    #[test]
    fn a_curb_stop_with_no_sidewalk_is_not_drawn_so_its_riders_cross_nothing() {
        let mut e =
            stop_editor(&street_of(&[("sidewalk", 3000, None), ("travel", 3300, Some(1)), ("bus", 3300, Some(0)), ("bike", 1800, Some(0))]), ZoneEnd::First);
        e.add_stop(Side::Right, 10_000, 12_000, StopKind::Curb).unwrap();
        let s = &e.view().stops_shown[0];
        assert_eq!((s.raised.clone(), s.stand, s.crossed.clone()), (vec![], None, vec![]));
    }

    // ---- the green elements, mapped by the same stretch ----

    use crate::street::model::{Green, GreenKind, TreeSize};

    /// Sample Street 1: sidewalk 0 to 3 300 mm across, the left; sidewalk 14 700 to 18 000 mm, the right.
    fn tree_at(from_mm: i32, offset_mm: i32) -> Green {
        Green { kind: GreenKind::Tree, from_mm, length_mm: 1_900, offset_mm, width_mm: 1_900, size: Some(TreeSize::M) }
    }

    fn green(e: &Editor) -> Vec<(usize, (f64, f64), (f64, f64), (f64, f64), GreenKind)> {
        e.view().green_shown.iter().map(|g| (g.piece, g.along, g.full, g.across, g.kind)).collect()
    }

    #[test]
    fn a_street_with_no_green_shows_none() {
        assert!(Editor::new(0).view().green_shown.is_empty());
        assert!(editor(ZoneEnd::First).view().green_shown.is_empty());
    }

    #[test]
    fn a_tree_is_found_on_its_host_and_mapped_like_a_curb_use() {
        let mut e = editor(ZoneEnd::First);
        // A medium tree in its 1 900 mm pit, centred 1 750 mm from the section's left edge: on the left sidewalk.
        e.add_green(tree_at(12_000, 1_750)).unwrap();
        assert_eq!(green(&e), vec![(0, (12_000.0, 13_900.0), (12_000.0, 13_900.0), (800.0, 2_700.0), GreenKind::Tree)]);
        assert_eq!(e.view().green_shown[0].size, Some(TreeSize::M));
        // The right sidewalk is the section's last piece, whichever end the positions are measured from.
        let mut e = editor(ZoneEnd::First);
        e.add_green(tree_at(12_000, 16_300)).unwrap();
        assert_eq!(green(&e)[0].0, 5);
    }

    #[test]
    fn anchored_at_the_last_end_the_element_is_mirrored_along_the_stretch_and_not_across() {
        let mut e = editor(ZoneEnd::Last);
        e.add_green(tree_at(12_000, 1_750)).unwrap();
        // 12 m to 13.9 m from the anchored (last) end is 28 m to 26.1 m from the stretch's near end.
        assert_eq!(green(&e), vec![(0, (26_100.0, 28_000.0), (26_100.0, 28_000.0), (800.0, 2_700.0), GreenKind::Tree)]);
    }

    #[test]
    fn what_crosses_the_edge_of_the_stretch_is_clipped_and_keeps_its_whole() {
        let mut e = editor(ZoneEnd::First);
        let bed = Green { kind: GreenKind::Bed, from_mm: 38_000, length_mm: 4_000, offset_mm: 1_600, width_mm: 3_200, size: None };
        e.add_green(bed).unwrap();
        e.add_green(tree_at(41_000, 16_300)).unwrap();
        assert_eq!(green(&e), vec![(0, (38_000.0, 40_000.0), (38_000.0, 42_000.0), (0.0, 3_200.0), GreenKind::Bed)]);
    }

    #[test]
    fn an_element_whose_host_is_roadway_in_its_zone_is_not_shown() {
        let mut s = Street::sample(0, Side::Right);
        s.length_mm = Some(LEN);
        // 8 000 mm across is the first driving lane.
        s.green.push(tree_at(12_000, 8_000));
        s.green.push(tree_at(20_000, 1_700));
        let e = Editor::from_street(&s, &s, 0).with_frame(Some(ZoneFrame { length_mm: LEN, from_end: ZoneEnd::First }));
        assert_eq!(green(&e).iter().map(|g| g.0).collect::<Vec<_>>(), vec![0]);
    }
}
