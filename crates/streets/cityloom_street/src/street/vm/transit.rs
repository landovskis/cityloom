//! The street page's transit section (CLM-143): what the timetable says of the street, read through a port the page is
//! handed once the facts are in, and the Add of a stop the street is missing.

use std::rc::Rc;

use leptos::prelude::*;

use crate::street::model::{CurbRefusal, StopMatch, Subject, TransitRoute, TransitStop, TransitStreet, TransitTravel};
use crate::street::vm::StreetVm;
use crate::street::vm::level::Level;

/// Where the street page learns what the timetable says of its street. A slice above `street` implements it; every
/// read is tracked, so the section follows the facts.
pub trait StreetTransitSource {
    /// Whether any feed gives a timetable for the area; none while there are no facts.
    fn timetable(&self) -> Option<bool>;
    /// What is said of the street; none while there are no facts.
    fn street(&self) -> Option<TransitStreet>;
}

/// A timetable stop, and how the street stands with it.
#[derive(Clone, Debug, PartialEq)]
pub struct TimetableStop {
    pub stop: TransitStop,
    /// None where the street's stops cannot be compared (`TransitSection::blocked`).
    pub status: Option<StopMatch>,
    /// The Add the page offers for it: whether it would go through, or why not. None where no Add is offered.
    pub add: Option<Result<(), CurbRefusal>>,
}

/// What the section shows.
#[derive(Clone, Debug, PartialEq)]
pub struct TransitSection {
    pub timetable: bool,
    pub routes: Vec<TransitRoute>,
    pub travel: Vec<TransitTravel>,
    pub stops: Vec<TimetableStop>,
    /// Why no stop is matched or offered, where there are stops.
    pub blocked: Option<CurbRefusal>,
    /// Each feed's agency (none where no route or stop names it) and the day it was fetched.
    pub feeds: Vec<(Option<String>, String)>,
}

impl StreetVm {
    /// Hands the page the timetable's facts, which may come after it is drawn.
    pub fn set_transit(&self, source: Rc<dyn StreetTransitSource>) {
        *self.timetable.borrow_mut() = Some(source);
        self.timetable_set.update(|n| *n += 1);
    }

    fn timetable_source(&self) -> Option<Rc<dyn StreetTransitSource>> {
        self.timetable.borrow().clone()
    }

    /// The transit section, none while there are no facts. Watched.
    pub fn transit_section(&self) -> Option<TransitSection> {
        self.timetable_set.track();
        let source = self.timetable_source()?;
        let timetable = source.timetable()?;
        let TransitStreet { routes, travel, stops } = source.street()?;
        // The view is read whatever follows, so the section is drawn again when the street changes, read-only too.
        // Add is offered where the Add a piece menu offers a stop, and never read-only.
        let has_stops_row = !self.view().stops.sides.is_empty();
        let offered = has_stops_row && !self.read_only();
        let feeds = feeds(&routes, &travel, &stops);
        let (stops, blocked) = self.read(|e| {
            let blocked = e.timetable_blocked().filter(|_| !stops.is_empty());
            let stops = stops
                .into_iter()
                .map(|stop| {
                    let status = e.timetable_match(&stop);
                    let add = match status {
                        Some(StopMatch::Missing { side, at_mm }) if offered => Some(e.timetable_refusal(side, at_mm).map_or(Ok(()), Err)),
                        _ => None,
                    };
                    TimetableStop { stop, status, add }
                })
                .collect();
            (stops, blocked)
        });
        Some(TransitSection { timetable, routes, travel, stops, blocked, feeds })
    }

    /// Adds the timetable's stop `id`, served `forward`, where the street is missing it: one step. Nothing where the
    /// street has it already or it lies beyond an end; a refusal is said.
    pub fn add_transit_stop(&self, id: &str, forward: bool) -> bool {
        if self.refuse_read_only() {
            return false;
        }
        let street = self.timetable_source().and_then(|s| s.street());
        let Some(stop) = street.and_then(|s| s.stops.into_iter().find(|s| s.id == id && s.forward == forward)) else { return false };
        match self.read(|e| e.timetable_match(&stop).ok_or_else(|| e.timetable_blocked())) {
            Ok(StopMatch::Missing { side, at_mm }) if !self.view_now().stops.sides.is_empty() => {
                let added = self.row_edit(Subject::Stop, |e| e.add_timetable_stop(side, at_mm, &stop.name));
                self.added(Level::Stop, added)
            }
            Ok(_) => false,
            Err(refusal) => {
                if let Some(refusal) = refusal {
                    self.say_refusal(Subject::Stop, refusal);
                }
                false
            }
        }
    }
}

/// Each feed named once, those with an agency first; a day only a travel time names has none.
fn feeds(routes: &[TransitRoute], travel: &[TransitTravel], stops: &[TransitStop]) -> Vec<(Option<String>, String)> {
    let mut feeds: Vec<(Option<String>, String)> = Vec::new();
    let named = |agency: &str| Some(agency.to_string()).filter(|a| !a.is_empty());
    for feed in routes.iter().filter_map(|r| Some((named(&r.agency), r.fetched.clone()?))) {
        if !feeds.contains(&feed) {
            feeds.push(feed);
        }
    }
    // A stop or travel time that no route's line names: its own, with no agency only where its day is not listed yet.
    let others = stops.iter().map(|s| (&s.agency, &s.fetched)).chain(travel.iter().map(|t| (&t.agency, &t.fetched)));
    for (agency, fetched) in others {
        let feed = (named(agency), fetched.clone());
        let listed = if agency.is_empty() { feeds.iter().any(|f| f.1 == *fetched) } else { feeds.contains(&feed) };
        if !listed {
            feeds.push(feed);
        }
    }
    feeds
}

#[cfg(test)]
pub(crate) mod fake {
    use std::cell::RefCell;

    use super::*;

    /// Facts a test sets.
    #[derive(Default)]
    pub struct FakeTimetable {
        pub timetable: Option<bool>,
        pub street: RefCell<Option<TransitStreet>>,
    }

    impl StreetTransitSource for FakeTimetable {
        fn timetable(&self) -> Option<bool> {
            self.timetable
        }
        fn street(&self) -> Option<TransitStreet> {
            self.street.borrow().clone()
        }
    }

    pub fn stop(id: &str, forward: bool, from_a_mm: i64) -> TransitStop {
        TransitStop {
            id: id.into(),
            name: "Mont-Royal".into(),
            forward,
            from_a_mm,
            routes: vec!["97".into()],
            agency: "STM".into(),
            fetched: "2026-12-01".into(),
        }
    }

    pub fn stops(stops: Vec<TransitStop>) -> Rc<FakeTimetable> {
        let street = TransitStreet { routes: Vec::new(), travel: Vec::new(), stops };
        Rc::new(FakeTimetable { timetable: Some(true), street: RefCell::new(Some(street)) })
    }
}

#[cfg(test)]
mod tests {
    use super::fake::{stop, stops};
    use super::*;
    use crate::street::model::{Editor, StopKind, Street, StreetExt, ZoneEnd, ZoneFrame};
    use crate::street::vm::areas::NoAreas;
    use crate::street::vm::level::Level;
    use cityloom_util_ports_model::ports::{RecordingAnnouncer, Storage, test_ports_with_time};
    use cityloom_util_ports_model::scoped::ScopedStorage;
    use cityloom_util_text_model::catalogue::Side;
    use cityloom_util_text_model::i18n::Locale;

    const LENGTH: i32 = 60_000;

    struct Rig {
        vm: Rc<StreetVm>,
        said: Rc<RecordingAnnouncer>,
    }

    /// The sample street (parking on both sides, a driving lane each way), `length` long.
    fn rig_with(frame: Option<ZoneFrame>, read_only: bool) -> Rig {
        let street = Street::sample(0, Side::Right);
        let (mut ports, said, _, _) = test_ports_with_time();
        if read_only {
            let root = ports.storage.clone();
            ports.storage = Rc::new(ScopedStorage::new(root, "p1").only_to_read()) as Rc<dyn Storage>;
        }
        let editor = Editor::from_street(&street, &street, 0).with_frame(frame);
        Rig { vm: StreetVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En), editor, None, Rc::new(NoAreas)), said }
    }

    fn rig(length_mm: i32, from_end: ZoneEnd) -> Rig {
        rig_with(Some(ZoneFrame { length_mm, from_end }), false)
    }

    fn placed(r: &Rig) -> Vec<(Side, i32, i32, Option<String>)> {
        r.vm.read(|e| e.snapshot()).stops.iter().map(|s| (s.side, s.from_mm, s.length_mm, s.name.clone())).collect()
    }

    fn statuses(r: &Rig) -> Vec<Option<StopMatch>> {
        r.vm.transit_section().unwrap().stops.iter().map(|s| s.status).collect()
    }

    #[test]
    fn nothing_is_shown_before_facts() {
        let r = rig(LENGTH, ZoneEnd::First);
        assert_eq!(r.vm.transit_section(), None);
        r.vm.set_transit(Rc::new(fake::FakeTimetable::default()));
        assert_eq!(r.vm.transit_section(), None);
    }

    #[test]
    fn adding_a_timetable_stop_is_one_step_that_undo_takes_back() {
        let r = rig(LENGTH, ZoneEnd::First);
        r.vm.set_transit(stops(vec![stop("s", true, 30_000)]));
        assert_eq!(statuses(&r), [Some(StopMatch::Missing { side: Side::Right, at_mm: 30_000 })]);
        assert_eq!(r.vm.transit_section().unwrap().stops[0].add, Some(Ok(())));
        assert!(r.vm.add_transit_stop("s", true));
        assert_eq!(placed(&r), [(Side::Right, 26_000, 8_000, Some("Mont-Royal".into()))]);
        assert_eq!(r.vm.view_now().revisions.len(), 1);
        assert_eq!(r.vm.level(), Level::Stop);
        assert_eq!(r.said.take().len(), 1);
        assert!(r.vm.undo());
        assert!(placed(&r).is_empty());
    }

    #[test]
    fn an_added_stop_shows_matched_and_cannot_be_added_twice() {
        let r = rig(LENGTH, ZoneEnd::First);
        r.vm.set_transit(stops(vec![stop("s", true, 30_000)]));
        assert!(r.vm.add_transit_stop("s", true));
        assert_eq!(statuses(&r), [Some(StopMatch::Matched)]);
        assert_eq!(r.vm.transit_section().unwrap().stops[0].add, None);
        assert!(!r.vm.add_transit_stop("s", true));
        // facts fetched again, the stop a few metres off
        r.vm.set_transit(stops(vec![stop("s", true, 33_000)]));
        assert_eq!(statuses(&r), [Some(StopMatch::Matched)]);
        assert!(!r.vm.add_transit_stop("s", true));
        assert_eq!(placed(&r).len(), 1);
        assert_eq!(r.vm.view_now().revisions.len(), 1);
    }

    #[test]
    fn a_stop_near_an_end_is_kept_inside_the_street() {
        for (length, at, from_end, from_mm) in [
            (LENGTH, 1_000, ZoneEnd::First, 0),
            (LENGTH, 59_000, ZoneEnd::First, 52_000),
            (LENGTH, 59_000, ZoneEnd::Last, 0),
            // the far end falls between the 100 mm steps: rounding must not push the stop past it
            (60_060, 60_060, ZoneEnd::First, 52_000),
        ] {
            let r = rig(length, from_end);
            r.vm.set_transit(stops(vec![stop("s", true, at)]));
            assert!(r.vm.add_transit_stop("s", true), "{length} {at}");
            assert_eq!(placed(&r)[0].1, from_mm, "{length} {at}");
            assert_eq!(statuses(&r), [Some(StopMatch::Matched)], "{length} {at}");
        }
    }

    #[test]
    fn a_profile_s_longer_minimum_is_the_length_of_the_stop_added() {
        use crate::standards::model::{Field, Standards, activate_for_test};
        // off the 100 mm grid, the length is rounded up so the stop is not short of it
        for (min, length, at, from_mm) in [(12_000, 12_000, 30_000, 24_000), (12_000, 12_000, 59_000, 48_000), (12_020, 12_100, 30_000, 24_000)] {
            let mut s = Standards::default();
            assert!(s.set_figure(Field::StopMin, min));
            let _p = activate_for_test("Long stops", s);
            let r = rig(LENGTH, ZoneEnd::First);
            r.vm.set_transit(stops(vec![stop("s", true, at)]));
            assert!(r.vm.add_transit_stop("s", true), "{min} {at}");
            assert_eq!((placed(&r)[0].1, placed(&r)[0].2), (from_mm, length), "{min} {at}");
            let check = r.vm.view_now().checks.iter().find(|c| c.id == "stop-length").map(|c| c.ok);
            assert_eq!(check, Some(true), "{min} {at}");
        }
    }

    #[test]
    fn a_street_shorter_than_the_profile_s_minimum_stop_says_why() {
        use crate::standards::model::{Field, Standards, activate_for_test};
        let mut s = Standards::default();
        assert!(s.set_figure(Field::StopMin, 12_000));
        let _p = activate_for_test("Long stops", s);
        let r = rig(10_000, ZoneEnd::First);
        r.vm.set_transit(stops(vec![stop("s", true, 5_000)]));
        assert_eq!(r.vm.transit_section().unwrap().stops[0].add, Some(Err(CurbRefusal::TooLong)));
        assert!(!r.vm.add_transit_stop("s", true));
        assert!(placed(&r).is_empty());
    }

    #[test]
    fn a_street_too_short_for_a_stop_says_why() {
        let r = rig(6_000, ZoneEnd::First);
        r.vm.set_transit(stops(vec![stop("s", true, 3_000)]));
        assert_eq!(r.vm.transit_section().unwrap().stops[0].add, Some(Err(CurbRefusal::TooLong)));
        assert!(!r.vm.add_transit_stop("s", true));
        assert_eq!(r.said.take(), ["That would run past the end of the street."]);
        assert!(placed(&r).is_empty());
    }

    #[test]
    fn a_side_without_a_bus_lane_still_gets_the_stop_and_its_check_fails() {
        let r = rig(LENGTH, ZoneEnd::First);
        // the sample's driving lanes go one way each: on a street with none on the stop's half nothing is refused
        r.vm.apply(|e| {
            let right = e.snapshot().segments.iter().rev().find(|s| s.direction.is_some()).map(|s| s.uid);
            right.is_some_and(|uid| e.remove(uid))
        });
        r.said.take();
        r.vm.set_transit(stops(vec![stop("s", true, 30_000)]));
        assert!(r.vm.add_transit_stop("s", true));
        assert_eq!(placed(&r).len(), 1);
        let failing = r.vm.view_now().checks.iter().any(|c| c.id == "stop-lane" && !c.ok);
        assert!(failing, "the stop-lane check says so");
    }

    #[test]
    fn a_stop_already_there_across_a_one_way_street_is_matched() {
        let r = rig(LENGTH, ZoneEnd::First);
        r.vm.apply(|e| {
            let uids: Vec<u32> = e.snapshot().segments.iter().filter(|s| s.direction == Some(1)).map(|s| s.uid).collect();
            uids.into_iter().all(|uid| e.set_direction(uid, Some(0)))
        });
        assert!(r.vm.edit(|e| e.add_stop(Side::Left, 26_000, 8_000, StopKind::Curb).is_ok()));
        r.vm.set_transit(stops(vec![stop("s", true, 30_000)]));
        assert_eq!(statuses(&r), [Some(StopMatch::Matched)]);
    }

    // A two-way busway has no direction: beside one-way lanes, the street still runs both ways.
    #[test]
    fn a_two_way_busway_beside_one_way_lanes_leaves_the_street_two_way() {
        let r = rig(LENGTH, ZoneEnd::First);
        r.vm.apply(|e| {
            let uids: Vec<u32> = e.snapshot().segments.iter().filter(|s| s.direction == Some(1)).map(|s| s.uid).collect();
            uids.into_iter().all(|uid| e.set_direction(uid, Some(0)))
        });
        assert!(r.vm.apply(|e| {
            let uid = e.add(cityloom_util_text_model::catalogue::kind_index("bus").unwrap(), 0);
            e.set_direction(uid, None);
            uid != 0
        }));
        assert!(r.vm.edit(|e| e.add_stop(Side::Left, 26_000, 8_000, StopKind::Curb).is_ok()));
        r.vm.set_transit(stops(vec![stop("s", true, 30_000)]));
        assert_eq!(statuses(&r), [Some(StopMatch::Missing { side: Side::Right, at_mm: 30_000 })]);
    }

    #[test]
    fn a_stop_beyond_the_street_is_not_added() {
        let r = rig(LENGTH, ZoneEnd::First);
        r.vm.set_transit(stops(vec![stop("s", true, 61_000)]));
        assert_eq!(statuses(&r), [Some(StopMatch::Beyond)]);
        assert_eq!(r.vm.transit_section().unwrap().stops[0].add, None);
        assert!(!r.vm.add_transit_stop("s", true));
        assert!(placed(&r).is_empty());
    }

    #[test]
    fn a_street_with_no_end_to_measure_from_matches_nothing_and_says_why() {
        let r = rig_with(None, false);
        r.vm.set_transit(stops(vec![stop("s", true, 30_000)]));
        let section = r.vm.transit_section().unwrap();
        assert_eq!((section.stops[0].status, section.stops[0].add, section.blocked), (None, None, Some(CurbRefusal::NoAnchor)));
        assert!(!r.vm.add_transit_stop("s", true));
        assert_eq!(r.said.take().len(), 1);
    }

    #[test]
    fn stops_drawn_on_a_road_of_another_length_are_not_compared() {
        let street = Street::sample(0, Side::Right);
        let mut drawn = Editor::from_street(&street, &street, 0).with_frame(Some(ZoneFrame { length_mm: 40_000, from_end: ZoneEnd::First }));
        drawn.add_stop(Side::Right, 0, 8_000, StopKind::Curb).unwrap();
        let (ports, _, _, _) = test_ports_with_time();
        let editor = Editor::from_street(&street, &drawn.snapshot(), 0).with_frame(Some(ZoneFrame { length_mm: LENGTH, from_end: ZoneEnd::First }));
        let vm = StreetVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En), editor, None, Rc::new(NoAreas));
        vm.set_transit(stops(vec![stop("s", true, 30_000)]));
        let section = vm.transit_section().unwrap();
        assert_eq!((section.stops[0].status, section.stops[0].add, section.blocked), (None, None, Some(CurbRefusal::Elsewhere)));
        let before = vm.view_now().revisions.len();
        assert!(!vm.add_transit_stop("s", true));
        assert_eq!(vm.view_now().revisions.len(), before);
    }

    #[test]
    fn nothing_is_added_read_only() {
        let r = rig_with(Some(ZoneFrame { length_mm: LENGTH, from_end: ZoneEnd::First }), true);
        r.vm.set_transit(stops(vec![stop("s", true, 30_000)]));
        let section = r.vm.transit_section().unwrap();
        assert_eq!(section.stops[0].add, None);
        assert!(!r.vm.add_transit_stop("s", true));
        assert!(placed(&r).is_empty());
        assert_eq!(r.said.take().len(), 1);
    }

    #[test]
    fn each_feed_is_listed_once_with_its_agency() {
        let r = rig(LENGTH, ZoneEnd::First);
        let source = stops(vec![stop("s", true, 30_000), stop("t", false, 30_000)]);
        source.street.borrow_mut().as_mut().unwrap().travel.push(TransitTravel {
            forward: true,
            seconds: [None; 6],
            agency: "RTL".into(),
            fetched: "2026-11-01".into(),
        });
        r.vm.set_transit(source);
        let feeds = r.vm.transit_section().unwrap().feeds;
        assert_eq!(feeds, [(Some("STM".to_string()), "2026-12-01".to_string()), (Some("RTL".to_string()), "2026-11-01".to_string())]);
    }
}
