//! The whole street as somebody walking along it meets it (CLM-117): its runs in order, each with its pieces and what
//! stands on them, placed in millimetres from the street's first end. The 2.5D shows a stretch of 40 m of one zone; the
//! eye-level view shows what lies ahead of a person anywhere along the street, from the same pieces.

use super::curb_shown::Stretch;
use super::joint::{SHOWN_MM, from_host};
use super::zones::stretch_between;
use super::{Change, Editor, Said, SegView, ShownCalming, ShownGreen, ShownInstance, ShownStop, title_of};
use crate::shared::catalogue::{KINDS, Side, is_roadway};

/// A street along its whole length.
#[derive(Clone)]
pub struct Walk {
    pub name: Said,
    /// How long the street is; the stretch the 2.5D shows when its length is not known.
    pub length_mm: i32,
    /// The street's width, or its widest section's where that runs over it.
    pub width_mm: i32,
    /// Its runs from the first end to the last, each beginning where the one before ends. Never empty.
    pub runs: Vec<WalkRun>,
}

/// One run of the street with one section, or with the transition to the next.
#[derive(Clone)]
pub struct WalkRun {
    /// Where it begins and ends, in millimetres from the street's first end.
    pub along: (f64, f64),
    /// The stretch of the zone it belongs to, as the page names it ("from 49 m to 82 m").
    pub stretch: Said,
    /// The zone the run belongs to: a transition's run has that of the run beside it.
    pub zone: usize,
    pub segments: Vec<SegView>,
    /// What stands in the run's zone, in the same coordinates: the whole zone's, so a thing may lie outside the run.
    pub curb: Vec<ShownInstance>,
    pub stops: Vec<ShownStop>,
    pub green: Vec<ShownGreen>,
    pub calming: Vec<ShownCalming>,
    pub taper: Option<WalkTaper>,
}

/// The transition a run holds, over its whole length.
#[derive(Clone, Debug, PartialEq)]
pub struct WalkTaper {
    /// The run meets the other section at its far end.
    pub seam_far: bool,
    /// Every piece of both sections: `before` the run's own, `after` the other's.
    pub changes: Vec<Change>,
}

impl Walk {
    /// The run `at_mm` along the street; the first or the last when it is off the street's ends.
    pub fn at(&self, at_mm: f64) -> &WalkRun {
        self.runs.iter().find(|r| at_mm < r.along.1).unwrap_or(&self.runs[self.runs.len() - 1])
    }

    /// Where the sidewalk on `side` lies across the street `at_mm` along it, or none where that side has no sidewalk.
    fn sidewalk(&self, at_mm: f64, side: Side) -> Option<(i32, i32)> {
        let is_sidewalk = |s: &&SegView| KINDS[s.kind].id == "sidewalk";
        let segs = &self.at(at_mm).segments;
        let off_road = |s: &&SegView| !is_roadway(s.kind);
        let found = match side {
            Side::Left => segs.iter().take_while(off_road).find(is_sidewalk),
            Side::Right => segs.iter().rev().take_while(off_road).find(is_sidewalk),
        };
        found.map(|s| (s.x_mm, s.x_mm + s.width_mm))
    }
}

/// How far in from the street's edge a person stands where neither design has a sidewalk, in millimetres.
const EDGE_MM: i32 = 500;

/// Where across the street, from its left edge, a person stands `at_mm` along it on `side` to see both designs from the
/// one place: the middle of what the two sidewalks share. Where they share nothing, the first's sidewalk, or else
/// the second's; where there is none, just inside the street's edge.
pub fn standing_mm(before: &Walk, after: &Walk, at_mm: f64, side: Side) -> f64 {
    let (a, b) = (before.sidewalk(at_mm, side), after.sidewalk(at_mm, side));
    let shared = a.zip(b).map(|(a, b)| (a.0.max(b.0), a.1.min(b.1))).filter(|(lo, hi)| lo < hi);
    match shared.or(a).or(b) {
        Some((lo, hi)) => f64::from(lo + hi) / 2.0,
        None if side == Side::Left => f64::from(EDGE_MM),
        None => f64::from(before.width_mm - EDGE_MM),
    }
}

impl Editor {
    /// The street along its whole length, at the time of day shown.
    pub fn walk(&self) -> Walk {
        let content = &self.states[self.cursor].content;
        let widest = (0..content.zone_count()).map(|z| content.section(z).iter().map(|s| s.width_mm).sum::<i32>()).max().unwrap_or(0);
        let walk = |length_mm, runs| Walk { name: title_of(self.street_name.as_deref(), self.class()), length_mm, width_mm: self.row_mm().max(widest), runs };
        let Some(length_mm) = self.street_length_mm().filter(|&l| l > 0) else {
            // A street of no known length has no place to put anything: its section alone, as the 2.5D shows it.
            let run = WalkRun {
                along: (0.0, f64::from(SHOWN_MM)),
                stretch: stretch_between(0, SHOWN_MM),
                zone: self.zone,
                segments: self.seg_views(self.current()),
                curb: Vec::new(),
                stops: Vec::new(),
                green: Vec::new(),
                calming: Vec::new(),
                taper: None,
            };
            return walk(SHOWN_MM, vec![run]);
        };
        let transitions: Vec<_> = self.transitions().into_iter().map(|(b, t)| (b, t.length_mm, from_host(b, t))).collect();
        let mut runs = Vec::new();
        for z in 0..content.zone_count() {
            let (from, ends_at) = content.span(z, length_mm);
            let to = ends_at.min(length_mm);
            if from >= to {
                // The road is shorter than the one the zones were drawn on: this one is off its end.
                continue;
            }
            // The transitions the zone holds: at its start (the boundary before it) and at its end. Two that would
            // overlap share the zone.
            let held = |boundary: Option<usize>| {
                let b = boundary?;
                transitions.iter().find(|(at, _, (host, _))| *at == b && *host == z).map(|(_, length, (_, changes))| (*length, changes.clone()))
            };
            // A boundary past the road's end has no transition on this road.
            let (first, last) = (held(z.checked_sub(1)), held(Some(z).filter(|_| ends_at <= length_mm)));
            let room = if first.is_some() && last.is_some() { (to - from) / 2 } else { to - from };
            let starts = from + first.as_ref().map_or(0, |(l, _)| (*l).min(room));
            let ends = to - last.as_ref().map_or(0, |(l, _)| (*l).min(room));
            let whole = Stretch::of_street((from, to), length_mm, content.from_end);
            let segs = content.section(z);
            let is_first = content.from_end.is_first();
            let parts = [((from, starts), first.map(|(_, c)| (!is_first, c))), ((starts, ends), None), ((ends, to), last.map(|(_, c)| (is_first, c)))];
            for (part, taper) in parts.into_iter().filter(|((a, b), _)| a < b) {
                runs.push(WalkRun {
                    along: Stretch::of_street(part, length_mm, content.from_end).reach(),
                    stretch: stretch_between(whole.reach().0 as i32, whole.reach().1 as i32),
                    zone: z,
                    segments: self.seg_views(segs),
                    curb: self.curb_on(segs, &whole),
                    stops: self.stops_on(segs, &whole),
                    green: self.green_on(segs, &whole),
                    calming: self.calming_on(&whole),
                    taper: taper.map(|(seam_far, changes)| WalkTaper { seam_far, changes }),
                });
            }
        }
        runs.sort_by(|a, b| a.along.0.total_cmp(&b.along.0));
        walk(length_mm, runs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::street::model::{CalmingKind, Street, StreetExt, Use, ZoneEnd, ZoneFrame, kind_index};

    const LEN: i32 = 120_000;

    fn editor(from_end: ZoneEnd) -> Editor {
        let s = Street::sample(0, Side::Right);
        Editor::from_street(&s, &s, 0).with_frame(Some(ZoneFrame { length_mm: LEN, from_end }))
    }

    /// Two zones, 0 to 50 m and 50 m to the end (anchored), the second with one more bike lane.
    fn zoned(from_end: ZoneEnd) -> Editor {
        let mut e = editor(from_end);
        assert!(e.split_zone(Some(50_000)).is_ok());
        e.select_zone(1);
        e.add(kind_index("bike").unwrap(), 2);
        e
    }

    #[test]
    fn a_street_of_one_section_is_one_run_over_its_whole_length_with_the_pieces_its_view_has() {
        let e = editor(ZoneEnd::First);
        let w = e.walk();
        assert_eq!((w.length_mm, w.runs.len(), w.runs[0].along), (LEN, 1, (0.0, 120_000.0)));
        let of = |s: &[SegView]| s.iter().map(|s| (s.uid, s.kind, s.x_mm, s.width_mm, s.material)).collect::<Vec<_>>();
        assert_eq!(of(&w.runs[0].segments), of(&e.view().segments));
        assert_eq!(w.name, e.view().name);
    }

    #[test]
    fn a_street_of_no_known_length_is_the_stretch_the_2_5d_shows() {
        let s = Street::sample(0, Side::Right);
        let w = Editor::from_street(&s, &s, 0).walk();
        assert_eq!((w.length_mm, w.runs.len(), w.runs[0].along), (SHOWN_MM, 1, (0.0, 40_000.0)));
    }

    #[test]
    fn what_stands_past_the_2_5d_s_stretch_is_in_the_walk_from_the_first_end_whatever_end_it_is_measured_from() {
        for (from_end, along) in [(ZoneEnd::First, (90_000.0, 96_000.0)), (ZoneEnd::Last, (24_000.0, 30_000.0))] {
            let mut e = editor(from_end);
            e.add_curb(Side::Right, 90_000, 6_000, Use::Parking).unwrap();
            e.add_calming(CalmingKind::Table, 90_000, 6_000).unwrap();
            let run = &e.walk().runs[0];
            assert_eq!((run.curb[0].along, run.curb[0].full), (along, along));
            assert_eq!(run.calming[0].full, along);
            assert!(run.calming[0].drawn());
        }
    }

    #[test]
    fn the_runs_follow_each_other_from_end_to_end_and_the_transition_has_its_own_at_its_true_length() {
        for from_end in [ZoneEnd::First, ZoneEnd::Last] {
            let e = zoned(from_end);
            let w = e.walk();
            assert_eq!((w.runs[0].along.0, w.runs[w.runs.len() - 1].along.1), (0.0, f64::from(LEN)));
            assert!(w.runs.windows(2).all(|r| r[0].along.1 == r[1].along.0), "{:?}", w.runs.iter().map(|r| r.along).collect::<Vec<_>>());
            let (_, t) = e.transitions().remove(0);
            let tapers: Vec<&WalkRun> = w.runs.iter().filter(|r| r.taper.is_some()).collect();
            assert_eq!(tapers.len(), 1);
            let run = tapers[0];
            assert_eq!(run.along.1 - run.along.0, f64::from(t.length_mm));
            // Its seam is at the boundary, 50 m from the anchored end.
            let boundary = if from_end.is_first() { 50_000.0 } else { 70_000.0 };
            assert_eq!(if run.taper.as_ref().unwrap().seam_far { run.along.1 } else { run.along.0 }, boundary, "{from_end:?}");
            // The run's own pieces are the changes' first side.
            let own: Vec<(i32, i32)> = run.segments.iter().map(|s| (s.x_mm, s.x_mm + s.width_mm)).collect();
            assert!(run.taper.as_ref().unwrap().changes.iter().filter_map(|c| c.before).all(|b| own.contains(&b)));
        }
    }

    #[test]
    fn a_zoning_drawn_on_a_longer_road_keeps_only_the_runs_that_are_on_this_one() {
        let s = zoned(ZoneEnd::First).snapshot();
        let mut s = s;
        s.length_mm = Some(40_000);
        let w = Editor::from_street(&s, &s, 0).with_frame(Some(ZoneFrame { length_mm: 40_000, from_end: ZoneEnd::First })).walk();
        assert_eq!((w.runs.len(), w.runs[0].along), (1, (0.0, 40_000.0)));
    }

    #[test]
    fn the_run_somewhere_along_the_street_is_the_one_that_holds_it_and_off_the_ends_the_nearest() {
        let w = zoned(ZoneEnd::First).walk();
        assert_eq!(w.at(-5.0).along.0, 0.0);
        assert_eq!(w.at(119_000.0).zone, 1);
        assert_eq!(w.at(500_000.0).along.1, 120_000.0);
    }

    #[test]
    fn a_person_stands_in_the_middle_of_what_the_two_sidewalks_share() {
        let before = editor(ZoneEnd::First);
        let mut after = before.clone();
        let segs = before.view().segments;
        let (left, right) = (&segs[0], &segs[segs.len() - 1]);
        assert_eq!((KINDS[left.kind].id, KINDS[right.kind].id), ("sidewalk", "sidewalk"));
        let (b, a) = (before.walk(), before.walk());
        assert_eq!(standing_mm(&b, &a, 0.0, Side::Left), f64::from(left.width_mm) / 2.0);
        assert_eq!(standing_mm(&b, &a, 0.0, Side::Right), f64::from(right.x_mm) + f64::from(right.width_mm) / 2.0);
        // The left sidewalk widened: the person still stands on the first design's, which both share.
        assert!(after.set_width(left.uid, left.width_mm + 1_000));
        assert_eq!(standing_mm(&b, &after.walk(), 0.0, Side::Left), f64::from(left.width_mm) / 2.0);
        // It is the same place whichever design is given first.
        assert_eq!(standing_mm(&after.walk(), &b, 0.0, Side::Left), f64::from(left.width_mm) / 2.0);
    }

    #[test]
    fn a_street_with_no_sidewalk_is_seen_from_just_inside_its_edge() {
        let mut e = editor(ZoneEnd::First);
        for uid in e.view().segments.iter().filter(|s| KINDS[s.kind].id == "sidewalk").map(|s| s.uid).collect::<Vec<_>>() {
            assert!(e.remove(uid));
        }
        let w = e.walk();
        assert_eq!(standing_mm(&w, &w, 0.0, Side::Left), 500.0);
        assert_eq!(standing_mm(&w, &w, 0.0, Side::Right), f64::from(w.width_mm - 500));
    }
}
