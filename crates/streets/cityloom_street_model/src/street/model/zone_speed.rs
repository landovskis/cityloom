//! A zone's own speed limit (#148). `Zone.speed` is `Undecided` when the zone follows the street's `speed`, the
//! base the way `segments: None` is the base section; a street of one zone has no zone to hold one.

use super::{Speed, Street, Zone};
use cityloom_streetsmodel::street::speed_in;

/// The speed a transition between zones `b` and `b + 1` is sized by: the higher of the two, since the taper must
/// serve the faster traffic.
pub(super) fn taper_kmh(base: Speed, zones: &[Zone], b: usize) -> Option<u16> {
    [speed_in(base, zones, b).kmh(), speed_in(base, zones, b + 1).kmh()].into_iter().flatten().max()
}

/// The speed the transition at boundary `b` (between zones `b` and `b + 1`) is sized by.
pub(super) fn taper_speed_kmh(street: &Street, b: usize) -> Option<u16> {
    taper_kmh(street.speed, &street.zones, b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::street::model::StreetExt;
    use crate::street::model::{Side, zoned};

    fn two(base: Speed, second: Speed) -> Street {
        let mut s = zoned(Street::sample(0, Side::Right), &[0, 20_000], 40_000);
        s.speed = base;
        s.zones[1].speed = second;
        s
    }

    #[test]
    fn a_zone_follows_the_street_unless_it_has_a_speed() {
        let s = two(Speed::Kmh(50), Speed::Kmh(30));
        assert_eq!((s.zone_speed_kmh(0), s.zone_speed_kmh(1)), (Some(50), Some(30)));
        let s = two(Speed::Kmh(50), Speed::Undecided);
        assert_eq!(s.zone_speed_kmh(1), Some(50));
        assert_eq!(two(Speed::NotSet, Speed::Undecided).zone_speed_kmh(1), None);
    }

    #[test]
    fn a_zone_may_have_no_limit_where_the_street_has_one() {
        let s = two(Speed::Kmh(50), Speed::NotSet);
        assert_eq!((s.zone_speed_kmh(1), s.max_speed_kmh()), (None, Some(50)));
    }

    #[test]
    fn the_highest_zone_speed_judges_the_street_and_sizes_a_taper() {
        let s = two(Speed::Kmh(30), Speed::Kmh(50));
        assert_eq!((s.max_speed_kmh(), s.taper_speed_kmh(0)), (Some(50), Some(50)));
        let s = two(Speed::NotSet, Speed::NotSet);
        assert_eq!((s.max_speed_kmh(), s.taper_speed_kmh(0)), (None, None));
    }

    #[test]
    fn a_street_with_no_zones_has_its_own_speed() {
        let mut s = Street::sample(0, Side::Right);
        s.speed = Speed::Kmh(40);
        assert_eq!((s.zone_speed_kmh(0), s.max_speed_kmh()), (Some(40), Some(40)));
    }

    #[test]
    fn the_zone_speed_is_saved_as_speed_kmh_and_left_out_when_it_follows() {
        let s = two(Speed::Kmh(50), Speed::Kmh(30));
        let json = serde_json::to_value(&s.zones).unwrap();
        assert_eq!(json[1]["speed_kmh"], 30);
        assert!(json[0].get("speed_kmh").is_none());
        let none = serde_json::to_value(&two(Speed::Kmh(50), Speed::NotSet).zones).unwrap();
        assert!(none[1]["speed_kmh"].is_null() && none[1].as_object().unwrap().contains_key("speed_kmh"));
        let back: Vec<Zone> = serde_json::from_value(json).unwrap();
        assert_eq!(back, s.zones);
    }

    use crate::street::model::{Editor, ZoneEnd, ZoneFrame};
    use cityloom_util_text_model::said::Said;

    const LEN: i32 = 60_000;

    /// A street of 50 km/h split in two at 30 m, anchored at its first end; the second zone is selected.
    fn split(speed: Speed) -> Editor {
        let mut s = Street::sample(0, Side::Right);
        s.speed = speed;
        let mut e = Editor::from_street(&s, &s, 0).with_frame(Some(ZoneFrame { length_mm: LEN, from_end: ZoneEnd::First }));
        e.split_zone(Some(30_000)).unwrap();
        e
    }

    #[test]
    fn the_speed_of_a_split_street_is_set_for_the_selected_zone_only() {
        let mut e = split(Speed::Kmh(50));
        assert_eq!(e.zone(), 1);
        assert!(e.set_speed(Some(30)));
        let s = e.snapshot();
        assert_eq!((s.speed, s.zones[0].speed, s.zones[1].speed), (Speed::Kmh(50), Speed::Undecided, Speed::Kmh(30)));
        assert_eq!(e.view().speed_kmh, Some(30));
        assert_eq!(e.view().street_speed_kmh, Some(50));
        assert!(!e.view().speed_follows);
        let stretch = crate::street::model::stretch_between(30_000, LEN);
        assert_eq!(
            e.view().revisions.last().unwrap().label,
            Said::new("rev-stretch-speed")
                .with("stretch", cityloom_util_text_model::said::Arg::Said(Box::new(stretch)))
                .with("kmh", cityloom_util_text_model::said::Arg::Num(30))
        );
        e.select_zone(0);
        assert_eq!((e.view().speed_kmh, e.view().speed_follows), (Some(50), true));
    }

    #[test]
    fn a_zone_speed_is_one_undoable_step() {
        let mut e = split(Speed::Kmh(50));
        assert!(e.set_speed(Some(30)));
        assert!(e.undo());
        assert_eq!(e.snapshot().zones[1].speed, Speed::Undecided);
        assert!(e.redo());
        assert_eq!(e.snapshot().zones[1].speed, Speed::Kmh(30));
        assert!(e.reset());
        assert_eq!(e.snapshot().zones.len(), 0, "Start over restores the one-zone street, speed included");
    }

    #[test]
    fn a_zone_may_be_given_no_limit_and_may_follow_the_street_again() {
        let mut e = split(Speed::Kmh(50));
        // The first zone has a speed of its own, so that the second, following the street again, stays apart from it.
        assert!(e.select_zone(0));
        assert!(e.set_speed(Some(40)));
        assert!(e.select_zone(1));
        assert!(e.set_speed(None));
        assert_eq!(e.snapshot().zones[1].speed, Speed::NotSet);
        assert_eq!(e.view().speed_kmh, None);
        assert!(!e.set_speed(None), "already so");
        assert!(e.follow_street_speed());
        assert_eq!(e.snapshot().zones[1].speed, Speed::Undecided);
        assert!(!e.follow_street_speed(), "already follows");
    }

    #[test]
    fn a_speed_equal_to_the_streets_is_the_streets() {
        let mut e = split(Speed::Kmh(50));
        assert!(e.set_speed(Some(30)));
        assert!(e.set_speed(Some(50)));
        let s = e.snapshot();
        assert!(s.zones.is_empty(), "the street's speed again, the zone joins the one before it");
        assert_eq!(s.speed, Speed::Kmh(50));
    }

    #[test]
    fn a_street_of_one_zone_sets_the_streets_speed() {
        let mut s = Street::sample(0, Side::Right);
        s.speed = Speed::Kmh(50);
        let mut e = Editor::from_street(&s, &s, 0);
        assert!(!e.follow_street_speed());
        assert!(e.set_speed(Some(30)));
        assert_eq!(e.snapshot().speed, Speed::Kmh(30));
    }

    #[test]
    fn splitting_keeps_the_speed_in_both_halves() {
        let mut e = split(Speed::Kmh(50));
        assert!(e.set_speed(Some(30)));
        e.split_zone(Some(45_000)).unwrap();
        let s = e.snapshot();
        assert_eq!((s.zones[1].speed, s.zones[2].speed), (Speed::Kmh(30), Speed::Kmh(30)));
    }

    #[test]
    fn the_street_speed_check_of_a_table_is_the_speed_of_the_zone_it_lies_in() {
        let mut e = split(Speed::Kmh(60));
        assert!(e.set_speed(Some(30)));
        e.add_calming(crate::street::model::CalmingKind::Table, 40_000, 7_000).unwrap();
        let speed = |e: &Editor| e.view().checks.into_iter().find(|c| c.id == "calming-speed").unwrap();
        assert!(speed(&e).ok, "the table is in the 30 km/h zone");
        let mut e = split(Speed::Kmh(60));
        assert!(e.set_speed(Some(30)));
        e.add_calming(crate::street::model::CalmingKind::Table, 10_000, 7_000).unwrap();
        let c = speed(&e);
        assert!(!c.ok, "the table is in the 60 km/h zone");
        assert!(c.zone.is_some(), "and the check names it");
    }

    #[test]
    fn the_end_zone_a_junction_reads_has_the_zones_speed() {
        let mut e = split(Speed::Kmh(50));
        assert!(e.set_speed(Some(30)));
        let s = e.snapshot();
        assert_eq!(s.at_end(true).speed, Speed::Kmh(50));
        assert_eq!(s.at_end(false).speed, Speed::Kmh(30));
    }
}
