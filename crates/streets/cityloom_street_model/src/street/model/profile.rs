//! The street's checks read against the standards profile in force (`crate::standards::model`): which standard a
//! check's threshold came from, and the check a profile adds, the speed target of the street's class. With no profile
//! in force nothing here adds anything, and the checks are the built-in ones.

use super::{Check, Editor, StreetClass};
use crate::standards::model::{self as standards, Field, Standards};
use cityloom_util_text_model::catalogue::class_key;
use cityloom_util_text_model::said::{Arg, Said};

/// The figures a check's thresholds are, for the checks a profile can change; none for any other check.
fn fields_of(id: &str) -> &'static [Field] {
    match id {
        "access" => &[Field::AccessLane],
        "curb-crossing" => &[Field::CrossingClearance],
        "curb-bike" => &[Field::DoorBuffer],
        "curb-sidewalk" => &[Field::PatioWalk],
        "stop-length" => &[Field::StopMin],
        "calming-length" => &[Field::TableMin, Field::PlateauMin, Field::Ramp, Field::ChicaneBuildout, Field::ChicaneGap, Field::FilterMin],
        "calming-speed" => &[Field::TableSpeed, Field::ChicaneSpeed],
        "calming-stop" => &[Field::CalmingStopClear],
        "calming-junction" => &[Field::CalmingJunctionClear],
        "green-clear-path" => &[Field::ClearPath],
        "green-sightline" => &[Field::Sightline],
        "green-continuity" => &[Field::BioswaleMin],
        "green-spacing" => &[Field::TreeSpacingS, Field::TreeSpacingM, Field::TreeSpacingL],
        "green-soil" => &[Field::TreeSoilS, Field::TreeSoilM, Field::TreeSoilL],
        "stop-width" => &[Field::Boarding],
        "stop-bike" => &[Field::IslandBike],
        "stop-shelter" => &[Field::ShelterDepth, Field::Boarding],
        "stop-junction" => &[Field::StopJunctionClear],
        "transition-room" => &[Field::TransitionSpeed],
        _ => &[],
    }
}

/// The figure a check names as its standard: of the figures it reads, the first the profile in force sets apart from
/// the built-in one, else the first of them.
fn field_of(id: &str, s: &Standards) -> Option<Field> {
    let fields = fields_of(id);
    fields.iter().copied().find(|&f| s.figure(f) != f.builtin()).or_else(|| fields.first().copied())
}

/// The ids of the figures the check reads that the profile in force sets to a value other than the built-in one. The
/// target speed has no built-in value, so the check that reads it, which only a profile adds, always names it.
fn profile_figures(id: &str, s: &Standards) -> Vec<&'static str> {
    if id == "speed-target" {
        return vec![Field::TargetSpeed.figure_id()];
    }
    fields_of(id).iter().filter(|&&f| s.figure(f) != f.builtin()).map(|f| f.figure_id()).collect()
}

impl Editor {
    /// Says, on each check that reads a figure a profile can set, which standard it used, and which of its
    /// figures the profile sets (see `Check::standard`, `Check::profile_figures`).
    pub(super) fn name_standards(&self, checks: &mut [Check]) {
        let s = standards::standards();
        for c in checks {
            c.profile_figures = profile_figures(c.id, &s);
            c.standard =
                field_of(c.id, &s).and_then(standards::note).or_else(|| (c.id == "speed-target").then(|| standards::note_target(self.class())).flatten());
        }
    }

    /// The speed target of the street's class, when a profile names one: the highest speed limit of any zone must not
    /// be over it. A street with no speed limit set has nothing to exceed.
    pub(super) fn speed_target_check(&self) -> Option<Check> {
        let class: StreetClass = self.class();
        let target = standards::target_kmh(class)?;
        let content = &self.states[self.cursor].content;
        let highest = cityloom_streetsmodel::street::max_kmh(content.speed, &content.zones);
        let over = highest.filter(|&kmh| kmh > target);
        let class = Arg::Msg(class_key(class));
        let detail = match (highest, over) {
            (Some(kmh), Some(_)) => {
                Said::new("check-detail-speed-target-over").with("kmh", Arg::Num(kmh.into())).with("target", Arg::Num(target.into())).with("class", class)
            }
            (Some(kmh), None) => {
                Said::new("check-detail-speed-target-ok").with("kmh", Arg::Num(kmh.into())).with("target", Arg::Num(target.into())).with("class", class)
            }
            (None, _) => Said::new("check-detail-speed-target-none").with("target", Arg::Num(target.into())).with("class", class),
        };
        Some(Check {
            id: "speed-target",
            ok: over.is_none(),
            label: Said::new("check-label-speed-target"),
            detail,
            zone: None,
            standard: None,
            profile_figures: Vec::new(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Editor, Speed, Street};
    use crate::standards::model::{self as standards, Field, Standards, WidthRange, activate_for_test};
    use crate::street::model::StreetExt;
    use cityloom_util_text_model::catalogue::{KINDS, Side, StreetClass, kind_index};

    fn editor() -> Editor {
        Editor::new(0)
    }

    fn check(e: &Editor, id: &str) -> crate::street::model::Check {
        e.view().checks.into_iter().find(|c| c.id == id).unwrap_or_else(|| panic!("no check {id}"))
    }

    #[test]
    fn with_no_profile_no_check_names_a_standard_and_there_is_no_target_check() {
        let v = editor().view();
        assert!(v.checks.iter().all(|c| c.standard.is_none()));
        assert!(v.checks.iter().all(|c| c.id != "speed-target"));
    }

    #[test]
    fn the_access_check_reads_the_profile_and_names_it_with_both_figures() {
        let e = editor();
        let access = check(&e, "access");
        assert!(access.ok, "the sample street has 3.3 m lanes");
        assert_eq!(access.detail.args, vec![("amount", cityloom_util_text_model::said::Arg::Length(3000))]);
        let _p = activate_for_test("City of X", Standards { access_lane_mm: 3500, ..Standards::default() });
        let access = check(&e, "access");
        assert!(!access.ok, "3.3 m lanes are under the profile's 3.5 m");
        assert_eq!(access.detail.args, vec![("amount", cityloom_util_text_model::said::Arg::Length(3500))]);
        assert_eq!(access.standard, standards::note(Field::AccessLane));
        let note = access.standard.unwrap();
        assert_eq!(note.key, "standards-note-length");
    }

    #[test]
    fn a_looser_profile_passes_what_the_built_in_standard_fails() {
        let mut s = Street::sample(2, Side::Right);
        s.class = StreetClass::Local;
        let e = Editor::from_street(&s, &s, 0);
        let built_in = check(&e, "access").ok;
        let _p = activate_for_test("Lanes", Standards { access_lane_mm: 2000, ..Standards::default() });
        assert!(check(&e, "access").ok);
        // the built-in answer is what it was, whatever it is, with the profile gone again
        drop(_p);
        assert_eq!(check(&e, "access").ok, built_in);
    }

    #[test]
    fn a_profile_changes_the_widths_a_piece_may_take() {
        let travel = kind_index("travel").unwrap();
        let mut e = editor();
        let lane = e.current().iter().find(|s| s.kind == travel).unwrap().uid;
        let (min, max) = (KINDS[travel].min_mm, KINDS[travel].max_mm);
        let view = e.view();
        let seg = view.segments.iter().find(|s| s.uid == lane).unwrap();
        assert_eq!((seg.min_mm, seg.max_mm), (min, max));
        let mut s = Standards::default();
        s.kind_widths.insert("travel".into(), WidthRange { min_mm: 3000, max_mm: 3400 });
        let _p = activate_for_test("Narrow", s);
        let view = e.view();
        let seg = view.segments.iter().find(|s| s.uid == lane).unwrap();
        assert_eq!((seg.min_mm, seg.max_mm), (3000, 3400));
        // a width over the profile's maximum is brought inside it
        e.set_width(lane, 3700);
        let width = e.view().segments.iter().find(|s| s.uid == lane).unwrap().width_mm;
        assert!(width <= 3400, "{width}");
    }

    #[test]
    fn a_piece_added_under_a_profile_whose_narrowest_is_over_the_usual_width_is_at_least_that_narrowest() {
        let parking = kind_index("parking").unwrap();
        let mut s = Standards::default();
        let narrowest = KINDS[parking].default_mm + 100;
        s.kind_widths.insert("parking".into(), WidthRange { min_mm: narrowest, max_mm: 3000 });
        let _p = activate_for_test("Wide parking", s);
        let mut e = editor();
        let uid = e.add(parking, 0);
        let width = e.current().iter().find(|g| g.uid == uid).unwrap().width_mm;
        assert!(width >= narrowest, "{width}");
    }

    #[test]
    fn the_speed_limits_offered_are_the_profiles() {
        let mut e = editor();
        assert!(e.set_speed(Some(40)));
        assert!(!e.set_speed(Some(35)));
        let _p = activate_for_test("Slow", Standards { speed_choices: vec![25, 35, 45], ..Standards::default() });
        assert!(e.set_speed(Some(35)));
        assert!(!e.set_speed(Some(40)), "40 is not one of the profile's speeds");
    }

    #[test]
    fn a_class_with_a_target_speed_gets_a_check_that_names_the_standard() {
        let mut s = Street::sample(0, Side::Right);
        s.class = StreetClass::Local;
        s.speed = Speed::Kmh(50);
        let e = Editor::from_street(&s, &s, 0);
        let mut st = Standards::default();
        st.target_kmh.insert("local".into(), 30);
        let _p = activate_for_test("Slow streets", st.clone());
        let c = check(&e, "speed-target");
        assert!(!c.ok);
        assert_eq!(c.detail.key, "check-detail-speed-target-over");
        assert_eq!(c.standard, standards::note_target(StreetClass::Local));
        assert_eq!(c.standard.as_ref().unwrap().key, "standards-note-target");
        s.speed = Speed::Kmh(30);
        assert!(check(&Editor::from_street(&s, &s, 0), "speed-target").ok);
        s.speed = Speed::NotSet;
        let none = check(&Editor::from_street(&s, &s, 0), "speed-target");
        assert!(none.ok);
        assert_eq!(none.detail.key, "check-detail-speed-target-none");
        // a class the profile names no target for is not checked
        let mut other = Standards::default();
        other.target_kmh.insert("arterial".into(), 50);
        let _q = activate_for_test("Other", other);
        assert!(editor().view().checks.iter().all(|c| c.id != "speed-target"));
    }

    #[test]
    fn the_curb_and_stop_checks_name_the_figures_they_read() {
        for (id, field) in [
            ("curb-crossing", Field::CrossingClearance),
            ("curb-bike", Field::DoorBuffer),
            ("curb-sidewalk", Field::PatioWalk),
            ("stop-length", Field::StopMin),
        ] {
            assert_eq!(super::field_of(id, &Standards::default()), Some(field), "{id}");
        }
        assert_eq!(super::field_of("fits", &Standards::default()), None);
    }

    // ---- every check with no profile, and the checks that read the new figures (CLM-109) ----

    use super::super::{CalmingKind, Check, EndInfo, Green, GreenKind, Piece, StopKind, TreeSize, ZoneEnd, ZoneFrame, zoned};
    use cityloom_util_text_model::said::{Arg, Said};

    const LEN: i32 = 60_000;

    fn framed(today: &Street, now: &Street) -> Editor {
        Editor::from_street(today, now, 0).with_frame(Some(ZoneFrame { length_mm: LEN, from_end: ZoneEnd::First }))
    }

    fn reach(crossing: bool, reach_mm: i32) -> EndInfo {
        EndInfo { crossing, reach_mm, ..Default::default() }
    }

    fn shorten(e: &mut Editor, i: usize, length_mm: i32) {
        e.edit_content(Said::new("test"), |c| {
            c.calming[i].length_mm = length_mm;
            true
        });
    }

    fn profile(figures: &[(Field, i64)]) -> Standards {
        let mut s = Standards::default();
        for &(field, value) in figures {
            assert!(s.set_figure(field, value), "{field:?}");
        }
        s
    }

    /// A 60 km/h street with a 5 m raised table 3 m from a crossing's reach and 3 m from a curb stop.
    fn calming_street() -> Editor {
        let mut s = Street::sample(0, Side::Right);
        s.speed = Speed::Kmh(60);
        let mut e = framed(&s, &s).with_ends([reach(true, 9_000), EndInfo::default()]);
        e.add_stop(Side::Right, 20_000, 9_000, StopKind::Curb).unwrap();
        e.add_calming(CalmingKind::Table, 12_000, 7_000).unwrap();
        shorten(&mut e, 0, 5_000);
        e
    }

    /// A 50 km/h street with a chicane 13 m long.
    fn chicane_street() -> Editor {
        let mut s = Street::sample(0, Side::Right);
        s.speed = Speed::Kmh(50);
        let mut e = framed(&s, &s);
        e.add_calming(CalmingKind::Chicane, 10_000, 14_000).unwrap();
        shorten(&mut e, 0, 13_000);
        e
    }

    /// A street with a modal filter 0.9 m long.
    fn filter_street() -> Editor {
        let s = Street::sample(0, Side::Right);
        let mut e = framed(&s, &s);
        e.add_calming(CalmingKind::ModalFilter, 20_000, 2_000).unwrap();
        shorten(&mut e, 0, 900);
        e
    }

    fn tree(size: TreeSize, from_mm: i32) -> Green {
        Green { kind: GreenKind::Tree, from_mm, length_mm: 1_500, offset_mm: 1_650, width_mm: 1_500, size: Some(size) }
    }

    /// Junctions at both ends; small trees in the middle of the sidewalk 3 m from the first and 4 m apart, a medium tree
    /// in a small tree's pit and an 8 m bioswale.
    fn green_street() -> Editor {
        let s = Street::sample(0, Side::Right);
        let both = EndInfo { junction: true, ..Default::default() };
        let mut e = framed(&s, &s).with_ends([both, both]);
        for g in [
            tree(TreeSize::S, 3_000),
            tree(TreeSize::S, 10_000),
            tree(TreeSize::S, 14_000),
            tree(TreeSize::M, 30_000),
            Green { kind: GreenKind::Bioswale, from_mm: 40_000, length_mm: 8_000, offset_mm: 1_600, width_mm: 3_200, size: None },
        ] {
            e.add_green(g).unwrap();
        }
        e
    }

    /// An island stop with a shelter, 3 m from a crossing's reach, on a 2.1 m island with a 1.4 m bike lane behind it.
    fn stop_street() -> Editor {
        let piece = |id: &str, width_mm: i32, direction: Option<usize>| Piece { kind: kind_index(id).unwrap(), width_mm, direction, variants: Vec::new() };
        let pieces = [
            piece("sidewalk", 3_000, None),
            piece("travel", 3_300, Some(1)),
            piece("bus", 3_300, Some(0)),
            piece("parking", 2_100, None),
            piece("bike", 1_400, None),
            piece("sidewalk", 3_000, None),
        ];
        let s = Street::imported(StreetClass::Local, Side::Right, &pieces);
        let mut e = framed(&s, &s).with_ends([reach(true, 9_000), EndInfo::default()]);
        e.add_stop(Side::Right, 12_000, 12_000, StopKind::Island).unwrap();
        e.set_stop_shelter(0, true).unwrap();
        e
    }

    /// A street with no speed in two zones, the second with a travel lane more: a transition 20 m from the first end.
    fn transition_street() -> Editor {
        let mut today = Street::sample(0, Side::Right);
        today.speed = Speed::NotSet;
        let now = zoned(today.clone(), &[0, 20_000], LEN);
        let mut e = framed(&today, &now);
        assert!(e.select_zone(1));
        let end = e.snapshot().segments.len();
        assert_ne!(e.add(kind_index("travel").unwrap(), end), 0);
        e
    }

    fn results(e: &Editor) -> Vec<(&'static str, bool, Said)> {
        e.view().checks.into_iter().map(|c| (c.id, c.ok, c.detail)).collect()
    }

    fn arg(c: &Check, name: &str) -> Option<Arg> {
        c.detail.args.iter().find_map(|(n, a)| (*n == name).then(|| a.clone()))
    }

    #[test]
    fn with_no_profile_every_street_check_is_as_built_in() {
        let (a, b, c, d, e, f) = (calming_street(), chicane_street(), filter_street(), green_street(), stop_street(), transition_street());
        let fixtures = [&a, &b, &c, &d, &e, &f];
        let plain: Vec<_> = fixtures.iter().map(|e| results(e)).collect();
        {
            let _p = activate_for_test("Built-in", Standards::default());
            for (k, e) in fixtures.iter().enumerate() {
                assert_eq!(results(e), plain[k], "fixture {k}: a profile of the built-in figures checks as no profile does");
            }
        }
        assert!(fixtures.iter().all(|e| e.view().checks.iter().all(|c| c.standard.is_none())), "with no profile, no check names a standard");
        // Each threshold a failing check reports is today's built-in figure.
        let thresholds: [(&Editor, &str, &str, Arg); 17] = [
            (&a, "calming-length", "min", Arg::Length(6_000)),
            (&a, "calming-length", "ramp", Arg::Length(1_200)),
            (&a, "calming-speed", "max", Arg::Num(50)),
            (&a, "calming-stop", "need", Arg::Length(5_000)),
            (&a, "calming-junction", "need", Arg::Length(5_000)),
            (&b, "calming-length", "min", Arg::Length(14_000)),
            (&b, "calming-speed", "max", Arg::Num(40)),
            (&c, "calming-length", "min", Arg::Length(1_000)),
            (&d, "green-clear-path", "need", Arg::Length(1_800)),
            (&d, "green-sightline", "need", Arg::Length(5_000)),
            (&d, "green-spacing", "need", Arg::Length(6_000)),
            (&d, "green-continuity", "min", Arg::Length(10_000)),
            (&e, "stop-width", "need", Arg::Length(2_400)),
            (&e, "stop-bike", "need", Arg::Length(1_500)),
            (&e, "stop-shelter", "need", Arg::Length(3_900)),
            (&e, "stop-junction", "need", Arg::Length(5_000)),
            (&f, "transition-room", "need", Arg::Length(49_500)),
        ];
        for (fixture, id, name, want) in thresholds {
            let c = check(fixture, id);
            assert!(!c.ok, "{id} fails in its fixture");
            assert_eq!(arg(&c, name), Some(want), "{id}'s {name}");
        }
        assert!(!check(&d, "green-soil").ok, "a medium tree in a small tree's pit");
        // And those are the figures the street reads when no profile is in force.
        for (field, value) in [
            (Field::Ramp, 1_200),
            (Field::TableMin, 6_000),
            (Field::PlateauMin, 3_000),
            (Field::CalmingStopClear, 5_000),
            (Field::CalmingJunctionClear, 5_000),
            (Field::ChicaneBuildout, 4_000),
            (Field::ChicaneGap, 6_000),
            (Field::FilterMin, 1_000),
            (Field::ClearPath, 1_800),
            (Field::Sightline, 5_000),
            (Field::BioswaleMin, 10_000),
            (Field::TreeSpacingS, 6_000),
            (Field::Boarding, 2_400),
            (Field::ShelterDepth, 1_500),
            (Field::IslandBike, 1_500),
            (Field::StopJunctionClear, 5_000),
        ] {
            assert_eq!(standards::figure_mm(field), value, "{field:?}");
        }
        assert_eq!(
            (standards::figure_kmh(Field::TableSpeed), standards::figure_kmh(Field::ChicaneSpeed), standards::figure_kmh(Field::TransitionSpeed)),
            (50, 40, 50)
        );
        assert_eq!(standards::figure_mm2(Field::TreeSoilM), 3_500_000);
    }

    #[test]
    fn a_check_that_reads_a_new_figure_names_the_standard() {
        let s = Street::sample(0, Side::Right);
        let mut e = framed(&s, &s);
        e.add_calming(CalmingKind::Table, 20_000, 7_000).unwrap();
        {
            let _p = activate_for_test("Long tables", profile(&[(Field::TableMin, 9_000)]));
            let c = check(&e, "calming-length");
            assert!(!c.ok, "7 m is under the profile's 9 m");
            assert_eq!(c.standard, standards::note(Field::TableMin));
            assert_eq!(
                c.standard,
                Some(
                    Said::new("standards-note-length")
                        .with("name", Arg::Text("Long tables".into()))
                        .with("value", Arg::Length(9_000))
                        .with("builtin", Arg::Length(6_000))
                )
            );
        }
        {
            // A profile that changes none of the figures the check reads names the first of them.
            let _p = activate_for_test("Same", Standards::default());
            let c = check(&e, "calming-length");
            assert!(c.ok);
            assert!(c.standard.is_some());
            assert_eq!(c.standard, standards::note(Field::TableMin));
        }
        let f = transition_street();
        let _p = activate_for_test("Fast", profile(&[(Field::TransitionSpeed, 70)]));
        let room = check(&f, "transition-room");
        assert_eq!(
            room.standard,
            Some(Said::new("standards-note-speed").with("name", Arg::Text("Fast".into())).with("value", Arg::Num(70)).with("builtin", Arg::Num(50)))
        );
    }

    #[test]
    fn a_check_lists_the_figures_the_profile_sets_apart_from_the_built_in_ones() {
        let e = calming_street();
        let figures = |id: &str| check(&e, id).profile_figures;
        assert!(e.view().checks.iter().all(|c| c.profile_figures.is_empty()), "no profile");
        {
            let _p = activate_for_test("Same", Standards::default());
            assert!(e.view().checks.iter().all(|c| c.profile_figures.is_empty()), "a profile of the built-in figures sets nothing apart");
        }
        let _p = activate_for_test("Mine", profile(&[(Field::TableMin, 9_000), (Field::Ramp, 1_500), (Field::TableSpeed, 40)]));
        assert_eq!(figures("calming-length"), ["table-min", "ramp"]);
        assert_eq!(figures("calming-speed"), ["table-speed"], "a check with no source names them too");
        assert!(figures("calming-stop").is_empty() && figures("fits").is_empty());
    }

    #[test]
    fn the_target_speed_check_reads_a_figure_only_the_profile_sets() {
        let mut st = Standards::default();
        st.target_kmh.insert(editor().class().id().into(), 30);
        let _p = activate_for_test("Slow", st);
        assert_eq!(check(&editor(), "speed-target").profile_figures, ["target-speed"]);
    }

    #[test]
    fn the_figures_a_profile_can_set_are_in_the_table_and_named_by_the_rules_that_read_them() {
        use cityloom_util_design_model::sources::{FIGURES, figures_of};
        for f in Field::FORM.into_iter().chain([Field::TargetSpeed]) {
            assert!(FIGURES.iter().any(|g| g.id == f.figure_id() && g.label == f.key()), "{f:?}");
        }
        for (rule, _) in cityloom_util_design_model::sources::cited() {
            for f in super::fields_of(rule) {
                assert!(figures_of(rule).contains(&f.figure_id()), "{rule} reads {f:?}, which its entry leaves out");
            }
        }
    }
}
