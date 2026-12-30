//! The curbside uses and transit stops as the map draws them: where each stands along the street and across it, in
//! millimetres, with the sides and positions of the section turned into the street's own axes.
//!
//! Along values count from node `a` (the street's first end), ascending, whatever end the programme is measured
//! from (`Street::from_end`). Lateral values are positive to the right of the axis looking from `a` to `b`, so
//! `Side::Left` (the section's first piece) is negative and a point is `offset * (-ty, tx)` from the axis in layout
//! millimetres. A programme crossing a zone boundary is cut there, because each zone has its own section.

use serde::Serialize;

use super::StopKind;
use super::Use;
use super::calming::{CHICANE_WIDTH_MM, CalmingExt};
use super::curb::curbside;
use super::stop::{bus_lane, stand};
use super::{Calming, CalmingKind, Segment, Side, Street, ZoneEnd, ZoneFrame};
use crate::standards::model::{Field, figure_mm};
use cityloom_util_text_model::catalogue::{KINDS, Mode, is_motor};

/// One part of a curbside use: where it stands along the street and across it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct MapUse {
    pub side: Side,
    pub use_: Use,
    pub from_mm: i32,
    pub to_mm: i32,
    pub lo_mm: i32,
    pub hi_mm: i32,
}

/// One part of a transit stop: where its platform stands along the street and across it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MapStop {
    pub side: Side,
    pub kind: StopKind,
    pub name: Option<String>,
    pub from_mm: i32,
    pub to_mm: i32,
    pub lo_mm: i32,
    pub hi_mm: i32,
}

/// One part of a traffic-calming element (`Street::calming`): where it stands along the street and across it. A raised
/// table or crossing, and a modal filter, is one part to each zone it lies in; a chicane is one to each build-out, in
/// each zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct MapCalming {
    /// Which of the street's elements it is a part of: an index into `Street::calming`.
    pub element: usize,
    pub kind: CalmingKind,
    pub from_mm: i32,
    pub to_mm: i32,
    /// The whole element, cut to the road: along from node `a`.
    pub element_mm: (i32, i32),
    /// A raised table's or crossing's plateau, between its ramps, not cut: along from node `a`. For the other kinds,
    /// the whole element.
    pub plateau_mm: (i32, i32),
    pub lo_mm: i32,
    pub hi_mm: i32,
}

/// Everything a street has to draw on the map.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MapUses {
    pub uses: Vec<MapUse>,
    pub stops: Vec<MapStop>,
    /// The parts of the traffic-calming elements, ordered along the street.
    pub calming: Vec<MapCalming>,
    /// How many uses and stops of the programme draw at least one part (a use cut into zone parts counts once).
    pub drawn_uses: usize,
    pub drawn_stops: usize,
}

/// The lateral edges of every piece of a section, as `PieceView.offset_mm` places them: laid from the edge of the
/// street's row (`row_mm`, one value for all its zones), so a section narrower than the row sits left-aligned.
fn edges(segs: &[Segment], row_mm: i32) -> Vec<(i32, i32)> {
    let mut at = -row_mm / 2;
    segs.iter()
        .map(|s| {
            let e = (at, at + s.width_mm);
            at += s.width_mm;
            e
        })
        .collect()
}

/// A zone as the map's parts are laid in it: its anchored span, its section and the lateral edges of the section's
/// pieces.
type ZoneParts<'a> = ((i32, i32), &'a [Segment], Vec<(i32, i32)>);

/// The parts of the programme (`curb`, `stops`) to draw on the map, laid along `frame.length_mm` (the street as
/// loaded). A part is one use or stop inside one zone; a part whose zone has no piece to stand on draws nothing.
pub(super) fn map_uses(street: &Street, frame: ZoneFrame) -> MapUses {
    let length = frame.length_mm;
    let zones: Vec<ZoneParts> = street
        .sections()
        .into_iter()
        .enumerate()
        .map(|(z, segs)| {
            ((street.zones.get(z).map_or(0, |g| g.from_mm), street.zones.get(z + 1).map_or(length, |g| g.from_mm)), segs, edges(segs, street.row_mm))
        })
        .collect();
    // The parts of the anchored span `from..to` inside the street, one per zone, as positions from node a.
    let parts = |from: i32, to: i32| {
        let (from, to) = (from.max(0), to.min(length));
        zones
            .iter()
            .filter_map(|((z_from, z_to), segs, edges)| {
                let (a, b) = (from.max(*z_from), to.min(*z_to));
                let along = if frame.from_end == ZoneEnd::Last { (length - b, length - a) } else { (a, b) };
                (a < b).then_some((along, *segs, edges))
            })
            .collect::<Vec<_>>()
    };

    let mut uses = Vec::new();
    let mut drawn_uses = 0;
    for i in &street.curb {
        let before = uses.len();
        for ((from_mm, to_mm), segs, edges) in parts(i.from_mm, i.from_mm + i.length_mm) {
            if let Some(p) = curbside(segs, i.side) {
                uses.push(MapUse { side: i.side, use_: i.use_, from_mm, to_mm, lo_mm: edges[p].0, hi_mm: edges[p].1 });
            }
        }
        drawn_uses += usize::from(uses.len() > before);
    }
    let mut stops = Vec::new();
    let mut drawn_stops = 0;
    for st in &street.stops {
        let before = stops.len();
        for ((from_mm, to_mm), segs, edges) in parts(st.from_mm, st.to_mm()) {
            let Some(extent) = stop_extent(segs, edges, st.side, street.side, st.kind) else { continue };
            stops.push(MapStop { side: st.side, kind: st.kind, name: st.name.clone(), from_mm, to_mm, lo_mm: extent.0, hi_mm: extent.1 });
        }
        drawn_stops += usize::from(stops.len() > before);
    }
    uses.sort_by_key(|u| (u.from_mm, u.side == Side::Right));
    stops.sort_by_key(|s| (s.from_mm, s.side == Side::Right));
    let turned = |(from, to): (i32, i32)| if frame.from_end == ZoneEnd::Last { (length - to, length - from) } else { (from, to) };
    let mut calming = Vec::new();
    for (element, c) in street.calming.iter().enumerate() {
        let (from, to) = (c.from_mm.max(0), c.to_mm().min(length));
        if from >= to {
            continue;
        }
        // As the 2.5D lays it: each ramp the profile's length, or half the element when that is shorter.
        let ramp = if matches!(c.kind, CalmingKind::Table | CalmingKind::Crossing) { figure_mm(Field::Ramp).min(c.length_mm / 2) } else { 0 };
        let (element_mm, plateau_mm) = (turned((from, to)), turned((c.from_mm + ramp, c.to_mm() - ramp)));
        let spans: Vec<(i32, i32, Option<Side>)> = if c.kind == CalmingKind::Chicane {
            buildouts_within(c, length).into_iter().map(|(from, to, side)| (from, to, Some(side))).collect()
        } else {
            vec![(c.from_mm, c.to_mm(), None)]
        };
        for (from, to, side) in spans {
            for ((from_mm, to_mm), segs, edges) in parts(from, to) {
                let Some((lo_mm, hi_mm)) = calming_across(segs, edges, c.kind, side) else { continue };
                calming.push(MapCalming { element, kind: c.kind, from_mm, to_mm, element_mm, plateau_mm, lo_mm, hi_mm });
            }
        }
    }
    calming.sort_by_key(|c| (c.from_mm, c.lo_mm));
    MapUses { uses, stops, calming, drawn_uses, drawn_stops }
}

/// A chicane's build-outs that start inside a road `length_mm` long, each as the whole element has it. Never more:
/// a saved element needs only a positive length, so one from a share link or a sync may run far past its road, and
/// every street's are laid each time the map reads the city.
fn buildouts_within(c: &Calming, length_mm: i32) -> Vec<(i32, i32, Side)> {
    // a build-out is laid when it fits the element whole, so the element cut where the last one starting inside the
    // road ends
    let reach = (length_mm - 1 - c.from_mm).saturating_add(figure_mm(Field::ChicaneBuildout));
    Calming { length_mm: c.length_mm.min(reach), ..*c }.buildouts()
}

/// Where a part of an element of `kind` stands across a section, or `None` where it has nothing to stand on, as the
/// 2.5D draws it (`street::draw::iso::calming::Laid`): a table or a crossing across the pieces it lifts, a chicane's
/// build-out `CHICANE_WIDTH_MM` in from their edge on its `side` (no more than half their span), a modal filter across
/// the motor pieces among them.
fn calming_across(segs: &[Segment], edges: &[(i32, i32)], kind: CalmingKind, side: Option<Side>) -> Option<(i32, i32)> {
    let span = |pieces: &mut dyn Iterator<Item = usize>| {
        pieces.fold(None, |span: Option<(i32, i32)>, i| Some(span.map_or(edges[i], |(lo, hi)| (lo.min(edges[i].0), hi.max(edges[i].1)))))
    };
    let lifted = (0..segs.len()).filter(|&i| calming_lifts(segs[i].kind));
    match kind {
        CalmingKind::Table | CalmingKind::Crossing => span(&mut lifted.into_iter()),
        CalmingKind::Chicane => {
            let (lo, hi) = span(&mut lifted.into_iter())?;
            let width = CHICANE_WIDTH_MM.min((hi - lo) / 2);
            Some(if side == Some(Side::Left) { (lo, lo + width) } else { (hi - width, hi) })
        }
        CalmingKind::ModalFilter => span(&mut lifted.filter(|&i| is_motor(segs[i].kind))),
    }
}

/// Whether a traffic-calming element lifts or stands over a piece of this kind (an index into `KINDS`): the pieces the
/// street page's 2.5D draws flat on the roadway, so the roadway and a buffer beside it, never a sidewalk, a planted
/// strip or anything standing on them.
pub fn calming_lifts(kind: usize) -> bool {
    !matches!(KINDS[kind].mode, Mode::Foot | Mode::Green)
}

/// The lateral extent of the platform a stop of `kind` stands on in a section, or `None` when the section has no bus
/// lane on `side` or lacks what the kind needs (the stop's check fails, so there is nothing to draw it on).
fn stop_extent(segs: &[Segment], edges: &[(i32, i32)], side: Side, driving: Side, kind: StopKind) -> Option<(i32, i32)> {
    let lane = bus_lane(segs, side, driving)?;
    let found = stand(segs, lane, side, kind)?;
    let pieces: Vec<usize> = match kind {
        StopKind::Island => found.raised,
        StopKind::Curb | StopKind::Bulb => found.stand.into_iter().collect(),
    };
    let lo = pieces.iter().map(|&p| edges[p].0).min()?;
    let hi = pieces.iter().map(|&p| edges[p].1).max()?;
    Some((lo, hi))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::street::model::StreetExt;
    use crate::street::model::{Calming, CalmingKind, Instance, Stop, Zone};
    use cityloom_util_text_model::catalogue::kind_index;

    const LEN: i32 = 60_000;

    fn first() -> ZoneFrame {
        ZoneFrame { length_mm: LEN, from_end: ZoneEnd::First }
    }

    fn section(pieces: &[(&str, i32)]) -> Vec<Segment> {
        pieces.iter().enumerate().map(|(i, (k, w))| Segment::new(i as u32 + 1, kind_index(k).unwrap(), *w)).collect()
    }

    /// Sidewalk 3 000, parking 2 500, two travel lanes (one each way), parking 2 500, sidewalk 3 000: 18 000.
    fn base() -> Vec<(&'static str, i32)> {
        vec![("sidewalk", 3_000), ("parking", 2_500), ("travel", 3_500), ("travel", 3_500), ("parking", 2_500), ("sidewalk", 3_000)]
    }

    fn street(pieces: &[(&str, i32)]) -> Street {
        let mut s = Street::sample(0, Side::Right);
        s.segments = section(pieces);
        // Right-hand traffic: the right half runs away from you (direction 0), the left half toward you.
        let lanes: Vec<usize> = (0..s.segments.len()).filter(|&i| s.segments[i].kind == kind_index("travel").unwrap()).collect();
        s.segments[lanes[0]].direction = Some(1);
        s.segments[lanes[1]].direction = Some(0);
        s.row_mm = pieces.iter().map(|p| p.1).sum();
        s
    }

    fn use_of(side: Side, from_mm: i32, length_mm: i32) -> Instance {
        Instance { side, from_mm, length_mm, use_: Use::Parking }
    }

    fn stop(side: Side, from_mm: i32, length_mm: i32, kind: StopKind) -> Stop {
        Stop { side, from_mm, length_mm, kind, shelter: false, name: None }
    }

    /// The point `offset` to the right of `at` for a street running along `(tx, ty)`, in layout mm (x east, y south).
    fn point(at: (f64, f64), t: (f64, f64), offset: f64) -> (f64, f64) {
        (at.0 - t.1 * offset, at.1 + t.0 * offset)
    }

    #[test]
    fn left_is_the_first_piece_on_a_street_running_east_and_north() {
        let mut s = street(&base());
        s.curb = vec![use_of(Side::Left, 10_000, 6_000), use_of(Side::Right, 10_000, 6_000)];
        s.length_mm = Some(LEN);
        let m = s.map_uses(first());
        let (l, r) = (m.uses.iter().find(|u| u.side == Side::Left).unwrap(), m.uses.iter().find(|u| u.side == Side::Right).unwrap());
        assert_eq!((l.lo_mm, l.hi_mm), (-6_000, -3_500));
        assert_eq!((r.lo_mm, r.hi_mm), (3_500, 6_000));
        // Heading east (+x), right is south (+y): Left is north, so its y is smaller.
        let (e, n) = ((1.0, 0.0), (0.0, -1.0));
        assert!(point((0.0, 0.0), e, f64::from(l.lo_mm)).1 < 0.0);
        assert!(point((0.0, 0.0), e, f64::from(r.lo_mm)).1 > 0.0);
        // Heading north (-y), right is east: Left is west, so its x is smaller.
        assert!(point((0.0, 0.0), n, f64::from(l.lo_mm)).0 < 0.0);
        assert!(point((0.0, 0.0), n, f64::from(r.lo_mm)).0 > 0.0);
    }

    #[test]
    fn anchored_at_the_last_end_the_range_is_turned_round() {
        let mut s = street(&base());
        s.curb = vec![use_of(Side::Left, 10_000, 6_000)];
        s.length_mm = Some(LEN);
        s.from_end = ZoneEnd::Last;
        let m = s.map_uses(ZoneFrame { length_mm: LEN, from_end: ZoneEnd::Last });
        assert_eq!(m.uses.len(), 1);
        assert_eq!((m.uses[0].from_mm, m.uses[0].to_mm), (44_000, 50_000));
        assert_eq!(m.uses[0].side, Side::Left);
    }

    fn zoned_by_30(second: &[(&str, i32)]) -> Street {
        let mut s = street(&base());
        s.curb = vec![use_of(Side::Left, 24_000, 12_000)];
        s.length_mm = Some(LEN);
        s.zones = vec![
            Zone { from_mm: 0, segments: None, name: None, speed: crate::street::model::Speed::Undecided },
            Zone { from_mm: 30_000, segments: Some(section(second)), name: None, speed: crate::street::model::Speed::Undecided },
        ];
        s
    }

    #[test]
    fn a_use_is_cut_at_a_zone_boundary() {
        let wider = [("sidewalk", 3_000), ("parking", 3_500), ("travel", 3_500), ("travel", 3_500), ("parking", 2_500), ("sidewalk", 3_000)];
        let m = zoned_by_30(&wider).map_uses(first());
        assert_eq!(m.uses.len(), 2);
        assert_eq!((m.uses[0].from_mm, m.uses[0].to_mm, m.uses[0].lo_mm, m.uses[0].hi_mm), (24_000, 30_000, -6_000, -3_500));
        // Every section is laid from the row's edge (the street's 18 000): the parking piece lies -9 000 + 3 000 .. + 3 500.
        assert_eq!((m.uses[1].from_mm, m.uses[1].to_mm, m.uses[1].lo_mm, m.uses[1].hi_mm), (30_000, 36_000, -6_000, -2_500));
    }

    #[test]
    fn a_part_without_a_curbside_piece_draws_nothing() {
        let none = [("sidewalk", 3_000), ("travel", 3_500), ("travel", 3_500), ("sidewalk", 3_000)];
        let m = zoned_by_30(&none).map_uses(first());
        assert_eq!(m.uses.len(), 1);
        assert_eq!((m.uses[0].from_mm, m.uses[0].to_mm), (24_000, 30_000));
    }

    #[test]
    fn a_curb_stop_stands_on_the_sidewalk_and_a_bulb_on_the_parking_piece() {
        // 15 500 wide, no parking on the left: a curb stop fits there, a bulb on the right.
        let mut s = street(&[("sidewalk", 3_000), ("travel", 3_500), ("travel", 3_500), ("parking", 2_500), ("sidewalk", 3_000)]);
        s.length_mm = Some(LEN);
        s.stops = vec![stop(Side::Left, 10_000, 12_000, StopKind::Curb), stop(Side::Right, 30_000, 12_000, StopKind::Bulb)];
        let m = s.map_uses(first());
        assert_eq!(m.stops.len(), 2);
        // Curb: the left sidewalk, -7 750 .. -4 750; bulb: the right parking piece, 2 250 .. 4 750.
        assert_eq!((m.stops[0].kind, m.stops[0].lo_mm, m.stops[0].hi_mm), (StopKind::Curb, -7_750, -4_750));
        assert_eq!((m.stops[1].kind, m.stops[1].lo_mm, m.stops[1].hi_mm), (StopKind::Bulb, 2_250, 4_750));
        assert_eq!((m.stops[0].from_mm, m.stops[0].to_mm, m.stops[0].side), (10_000, 22_000, Side::Left));
    }

    #[test]
    fn an_island_spans_its_raised_pieces() {
        let mut s =
            street(&[("sidewalk", 3_000), ("bike", 1_800), ("buffer", 700), ("parking", 2_500), ("travel", 3_500), ("travel", 3_500), ("sidewalk", 3_000)]);
        s.length_mm = Some(LEN);
        s.stops = vec![stop(Side::Left, 5_000, 10_000, StopKind::Island)];
        let m = s.map_uses(first());
        // The left half of the section runs toward you: the nearest bus lane is the first travel lane. The island is
        // the buffer and the parking piece between it and the bike lane (outward).
        assert_eq!(m.stops.len(), 1);
        assert_eq!((m.stops[0].lo_mm, m.stops[0].hi_mm), (-9_000 + 3_000 + 1_800, -9_000 + 3_000 + 1_800 + 700 + 2_500));
    }

    #[test]
    fn a_stop_whose_kind_does_not_fit_is_not_drawn() {
        let mut s = street(&[("sidewalk", 3_000), ("travel", 3_500), ("travel", 3_500), ("sidewalk", 3_000)]);
        s.length_mm = Some(LEN);
        s.stops = vec![stop(Side::Right, 10_000, 12_000, StopKind::Bulb)];
        assert!(s.map_uses(first()).stops.is_empty());
    }

    #[test]
    fn a_street_without_a_programme_has_none() {
        let s = street(&base());
        assert_eq!(s.map_uses(first()), MapUses::default());
    }

    #[test]
    fn a_narrower_section_stays_where_its_pieces_are_drawn() {
        // 16 000 wide on the street's 18 000 row: laid from the row's edge, so left-aligned, not centred.
        let narrower = [("sidewalk", 2_000), ("parking", 2_500), ("travel", 3_500), ("travel", 3_500), ("parking", 2_500), ("sidewalk", 2_000)];
        let mut s = zoned_by_30(&narrower);
        s.curb = vec![use_of(Side::Left, 24_000, 12_000), use_of(Side::Right, 24_000, 12_000)];
        let m = s.map_uses(first());
        let at = |side, from| m.uses.iter().find(|u| u.side == side && u.from_mm == from).map(|u| (u.lo_mm, u.hi_mm)).unwrap();
        assert_eq!(at(Side::Left, 24_000), (-6_000, -3_500));
        assert_eq!(at(Side::Left, 30_000), (-7_000, -4_500));
        assert_eq!(at(Side::Right, 24_000), (3_500, 6_000));
        assert_eq!(at(Side::Right, 30_000), (2_500, 5_000));
    }

    #[test]
    fn a_single_zone_under_filled_street_is_left_aligned() {
        let mut s = street(&[("sidewalk", 2_000), ("parking", 2_500), ("travel", 3_500), ("travel", 3_500), ("parking", 2_500), ("sidewalk", 2_000)]);
        s.row_mm = 18_000;
        s.curb = vec![use_of(Side::Left, 0, 6_000)];
        s.length_mm = Some(LEN);
        let m = s.map_uses(first());
        assert_eq!((m.uses[0].lo_mm, m.uses[0].hi_mm), (-7_000, -4_500));
    }

    #[test]
    fn anchored_at_the_last_end_a_zone_cut_is_turned_round_too() {
        let wider = [("sidewalk", 3_000), ("parking", 3_500), ("travel", 3_500), ("travel", 3_500), ("parking", 2_500), ("sidewalk", 3_000)];
        let mut s = zoned_by_30(&wider);
        s.from_end = ZoneEnd::Last;
        let m = s.map_uses(ZoneFrame { length_mm: LEN, from_end: ZoneEnd::Last });
        // Anchored 24 000..30 000 (zone 1) is 30 000..36 000 from node a; 30 000..36 000 (zone 2) is 24 000..30 000.
        let parts: Vec<_> = m.uses.iter().map(|u| (u.from_mm, u.to_mm, u.lo_mm, u.hi_mm)).collect();
        assert_eq!(parts, vec![(24_000, 30_000, -6_000, -2_500), (30_000, 36_000, -6_000, -3_500)]);
    }

    /// A street of these pieces alone, with no driving lane to set going either way.
    fn plain(pieces: &[(&str, i32)]) -> Street {
        let mut s = Street::sample(0, Side::Right);
        s.segments = section(pieces);
        s.row_mm = pieces.iter().map(|p| p.1).sum();
        s
    }

    fn element(kind: CalmingKind, from_mm: i32, length_mm: i32) -> Calming {
        Calming { from_mm, length_mm, kind, first: None }
    }

    /// Each part of the calming drawn: element, kind, along, across.
    fn calming_parts(m: &MapUses) -> Vec<(usize, CalmingKind, (i32, i32), (i32, i32))> {
        m.calming.iter().map(|c| (c.element, c.kind, (c.from_mm, c.to_mm), (c.lo_mm, c.hi_mm))).collect()
    }

    #[test]
    fn a_raised_table_or_crossing_spans_the_roadway_between_the_sidewalks() {
        let mut s = street(&base());
        s.length_mm = Some(LEN);
        s.calming = vec![element(CalmingKind::Table, 10_000, 7_000), element(CalmingKind::Crossing, 30_000, 7_000)];
        let m = s.map_uses(first());
        // the parking pieces and the driving lanes: the 18 000 row less a 3 000 sidewalk each side
        assert_eq!(
            calming_parts(&m),
            [(0, CalmingKind::Table, (10_000, 17_000), (-6_000, 6_000)), (1, CalmingKind::Crossing, (30_000, 37_000), (-6_000, 6_000))]
        );
        // the plateau lies between the ramps, the profile's length each
        let ramp = crate::standards::model::figure_mm(crate::standards::model::Field::Ramp);
        assert_eq!(m.calming[0].plateau_mm, (10_000 + ramp, 17_000 - ramp));
        assert_eq!(m.calming[0].element_mm, (10_000, 17_000));
    }

    #[test]
    fn a_buffer_is_raised_with_the_roadway_and_a_planted_median_is_not() {
        let mut s = street(&[("sidewalk", 3_000), ("buffer", 1_000), ("travel", 3_500), ("median", 2_000), ("travel", 3_500), ("sidewalk", 3_000)]);
        s.length_mm = Some(LEN);
        s.calming = vec![element(CalmingKind::Table, 10_000, 7_000)];
        // 16 000 wide: the buffer from -5 000 to the far driving lane's edge at 5 000, the median between them included
        assert_eq!(calming_parts(&s.map_uses(first())), [(0, CalmingKind::Table, (10_000, 17_000), (-5_000, 5_000))]);
    }

    #[test]
    fn the_pieces_a_table_lifts_are_the_flat_ones() {
        use cityloom_util_text_model::catalogue::KINDS;
        let lifted: Vec<&str> = (0..KINDS.len()).filter(|&k| calming_lifts(k)).map(|k| KINDS[k].id).collect();
        assert_eq!(lifted, ["bike", "travel", "bus", "parking", "loading", "shoulder", "buffer"]);
    }

    #[test]
    fn anchored_at_the_last_end_an_element_and_its_plateau_are_turned_round() {
        let mut s = street(&base());
        s.length_mm = Some(LEN);
        s.from_end = ZoneEnd::Last;
        s.calming = vec![element(CalmingKind::Table, 10_000, 7_000)];
        let m = s.map_uses(ZoneFrame { length_mm: LEN, from_end: ZoneEnd::Last });
        let ramp = crate::standards::model::figure_mm(crate::standards::model::Field::Ramp);
        assert_eq!((m.calming[0].from_mm, m.calming[0].to_mm), (43_000, 50_000));
        assert_eq!((m.calming[0].element_mm, m.calming[0].plateau_mm), ((43_000, 50_000), (43_000 + ramp, 50_000 - ramp)));
    }

    #[test]
    fn an_element_is_cut_at_a_zone_boundary_each_part_across_its_zones_roadway() {
        let narrower = [("sidewalk", 4_000), ("travel", 3_500), ("travel", 3_500), ("sidewalk", 4_000)];
        let mut s = zoned_by_30(&narrower);
        s.curb.clear();
        s.calming = vec![element(CalmingKind::Table, 27_000, 7_000)];
        let m = s.map_uses(first());
        assert_eq!(calming_parts(&m), [(0, CalmingKind::Table, (27_000, 30_000), (-6_000, 6_000)), (0, CalmingKind::Table, (30_000, 34_000), (-5_000, 2_000))]);
        assert!(m.calming.iter().all(|c| c.element_mm == (27_000, 34_000)), "both parts say the whole element");
    }

    #[test]
    fn a_chicane_saved_far_longer_than_its_road_is_laid_only_as_far_as_the_road() {
        use super::super::calming::CalmingExt;
        // a record no page makes (the soundness test asks only for a positive length), as from a share link or a sync
        let huge = element(CalmingKind::Chicane, 10_000, i32::MAX - 10_000);
        let outs = buildouts_within(&huge, LEN);
        assert!(!outs.is_empty() && outs.iter().all(|&(from, ..)| from < LEN), "{outs:?}");
        // each the build-out the whole element has there
        assert_eq!(outs, huge.buildouts()[..outs.len()]);
        // with the built-in figures one every 10 m from 10 m: five start before 60 m, the sixth at it
        assert_eq!((outs.len(), buildouts_within(&huge, LEN + 1).len()), (5, 6));
        // one that ends inside the road keeps every build-out
        let short = element(CalmingKind::Chicane, 10_000, 3 * 4_000 + 2 * 6_000);
        assert_eq!(buildouts_within(&short, LEN), short.buildouts());
        let mut s = street(&base());
        s.length_mm = Some(LEN);
        s.calming = vec![huge];
        assert!(s.map_uses(first()).calming.iter().all(|c| c.to_mm <= LEN));
    }

    #[test]
    fn a_chicanes_build_outs_stand_in_from_alternate_edges_of_the_roadway() {
        use super::super::calming::CalmingExt;
        let mut s = street(&base());
        s.length_mm = Some(LEN);
        let chicane = element(CalmingKind::Chicane, 10_000, 3 * 4_000 + 2 * 6_000);
        s.calming = vec![chicane];
        let m = s.map_uses(first());
        let outs = chicane.buildouts();
        assert_eq!(outs.len(), 3);
        // the right first, then the left, then the right again: 2 000 in from the roadway's edge each
        let wanted: Vec<_> = outs
            .iter()
            .map(|&(from, to, side)| (0, CalmingKind::Chicane, (from, to), if side == Side::Left { (-6_000, -4_000) } else { (4_000, 6_000) }))
            .collect();
        assert_eq!(calming_parts(&m), wanted);
        assert_eq!(wanted[0].3, (4_000, 6_000), "the right side by default");
        assert!(m.calming.iter().all(|c| c.element_mm == (10_000, 34_000) && c.plateau_mm == c.element_mm));
        // starting on the left, and never more than half a narrow roadway
        let mut s = street(&[("sidewalk", 3_000), ("travel", 1_500), ("travel", 1_500), ("sidewalk", 3_000)]);
        s.length_mm = Some(LEN);
        s.calming = vec![Calming { first: Some(Side::Left), ..chicane }];
        let m = s.map_uses(first());
        assert_eq!((m.calming[0].lo_mm, m.calming[0].hi_mm, m.calming[1].lo_mm, m.calming[1].hi_mm), (-1_500, 0, 0, 1_500));
    }

    #[test]
    fn a_modal_filter_stands_across_the_motor_pieces_and_leaves_a_bike_lane_clear() {
        let mut s = street(&[("sidewalk", 3_000), ("bike", 1_500), ("travel", 3_500), ("travel", 3_500), ("bike", 1_500), ("sidewalk", 3_000)]);
        s.length_mm = Some(LEN);
        s.calming = vec![element(CalmingKind::ModalFilter, 20_000, 2_000)];
        let m = s.map_uses(first());
        assert_eq!(calming_parts(&m), [(0, CalmingKind::ModalFilter, (20_000, 22_000), (-3_500, 3_500))]);
        assert_eq!(m.calming[0].plateau_mm, (20_000, 22_000));
        // a stretch with no motor piece: nothing to stand across
        let mut s = plain(&[("sidewalk", 3_000), ("bike", 1_500), ("bike", 1_500), ("sidewalk", 3_000)]);
        s.length_mm = Some(LEN);
        s.calming = vec![element(CalmingKind::ModalFilter, 20_000, 2_000)];
        assert!(s.map_uses(first()).calming.is_empty());
    }

    #[test]
    fn an_element_past_the_road_or_where_there_is_no_roadway_draws_nothing() {
        let mut s = street(&base());
        s.length_mm = Some(LEN);
        s.calming = vec![element(CalmingKind::Table, 55_000, 7_000), element(CalmingKind::Table, LEN + 1_000, 7_000)];
        let m = s.map_uses(first());
        assert_eq!(calming_parts(&m), [(0, CalmingKind::Table, (55_000, LEN), (-6_000, 6_000))], "cut at the end, the one beyond gone");
        assert_eq!(m.calming[0].element_mm, (55_000, LEN));
        let mut s = plain(&[("sidewalk", 3_000), ("planting", 2_000), ("sidewalk", 3_000)]);
        s.length_mm = Some(LEN);
        s.calming = vec![element(CalmingKind::Crossing, 10_000, 7_000)];
        assert!(s.map_uses(first()).calming.is_empty());
    }

    #[test]
    fn an_instance_counts_once_if_it_draws_and_not_if_it_draws_nothing() {
        let wider = [("sidewalk", 3_000), ("parking", 3_500), ("travel", 3_500), ("travel", 3_500), ("parking", 2_500), ("sidewalk", 3_000)];
        // Cut into two parts by the zone boundary, it counts once.
        let m = zoned_by_30(&wider).map_uses(first());
        assert_eq!((m.uses.len(), m.drawn_uses), (2, 1));
        // The second zone has no parking: the use draws one part.
        let none = [("sidewalk", 3_000), ("travel", 3_500), ("travel", 3_500), ("sidewalk", 3_000)];
        let mut s = zoned_by_30(&none);
        s.curb.push(use_of(Side::Left, 40_000, 6_000));
        let m = s.map_uses(first());
        assert_eq!((m.uses.len(), m.drawn_uses), (1, 1));
        // A stop whose kind does not fit counts for nothing.
        let mut s = street(&[("sidewalk", 3_000), ("travel", 3_500), ("travel", 3_500), ("sidewalk", 3_000)]);
        s.stops = vec![stop(Side::Right, 10_000, 12_000, StopKind::Bulb)];
        assert_eq!(s.map_uses(first()).drawn_stops, 0);
    }
}
