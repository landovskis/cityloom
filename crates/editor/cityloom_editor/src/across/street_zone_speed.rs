//! A zone's speed (`street::model`) judged by an area's rule.

use crate::street::model::StreetExt;
use crate::street::model::{Editor, ZoneEnd, ZoneFrame};
use crate::street::model::{Speed, Street};
use cityloom_util_text_model::catalogue::Side;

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
fn an_areas_speed_rule_judges_the_fastest_zone() {
    use crate::restriction::model::{Conflict, Rule, conflicts, speed_unknown};
    let mut e = split(Speed::Kmh(50));
    assert!(e.set_speed(Some(30)));
    let s = e.snapshot();
    assert_eq!(conflicts(Rule::SpeedLimit { kmh: 40 }, &s), [Conflict::Speed { kmh: 50 }]);
    assert!(conflicts(Rule::SpeedLimit { kmh: 50 }, &s).is_empty());
    assert!(!speed_unknown(Rule::SpeedLimit { kmh: 40 }, &s));
}
