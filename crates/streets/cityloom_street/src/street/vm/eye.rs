//! The street at eye level (CLM-117) as the page offers it: the designs seen, where the person stands, and what they see
//! in words, from the same `Walk`s the pictures are drawn from.

use std::rc::Rc;

use crate::street::model::{Ahead, EyePoint, Walk};
use crate::street::vm::StreetVm;
use cityloom_util_text_model::catalogue::{KINDS, Side, kind_key};
use cityloom_util_text_model::i18n::{Args, I18n};
use cityloom_util_text_model::units::Units;

/// How far one step of the keyboard, or of the slider, moves the person, in millimetres.
pub const STEP_MM: i32 = 1_000;
/// How much of the street is left ahead of a person at the end of their walk, in millimetres, so that there is some to see.
const LEFT_MM: i32 = 10_000;

/// How far along the street a person may stand to see every one of `designs`: whole steps, 0 on a street too short to walk.
pub fn farthest_mm(designs: &[Rc<Walk>]) -> i32 {
    let length = designs.iter().map(|w| w.length_mm).min().unwrap_or(0);
    ((length - LEFT_MM).max(0) / STEP_MM) * STEP_MM
}

/// Where the person stands: the place asked for, kept on the street.
pub fn eye_point(designs: &[Rc<Walk>], along_mm: i32, side: Side) -> EyePoint {
    EyePoint::on(designs, f64::from(along_mm.clamp(0, farthest_mm(designs))), side)
}

/// What a picture is, for a screen reader: whose street it is, and where it is seen from.
pub fn picture_label(design: &str, eye: &EyePoint, i18n: &I18n, units: Units) -> String {
    let args = Args::new()
        .str("design", design)
        .str("side", if eye.side == Side::Left { "left" } else { "right" })
        .str("along", units.length_whole_in(eye.along_mm as i32, i18n.locale()));
    i18n.tr("eye-street-label", &args)
}

/// What the picture shows, in words: the pieces across the street where the person stands, how they change farther on, and
/// what stands ahead.
pub fn picture_words(walk: &Walk, eye: &EyePoint, i18n: &I18n, units: Units) -> Vec<String> {
    let Ahead { sections, things } = walk.ahead(eye.along_mm);
    let far = |mm: i32| units.length_whole_in(mm, i18n.locale());
    let pieces = |of: &[(usize, i32)]| {
        let piece = |&(kind, width_mm): &(usize, i32)| {
            let args = Args::new().str("kind", i18n.tr(&kind_key(KINDS[kind].id), &Args::new())).str("width", units.length_in(width_mm, i18n.locale()));
            i18n.tr("eye-street-piece", &args)
        };
        of.iter().map(piece).collect::<Vec<_>>().join("; ")
    };
    let mut said: Vec<String> = sections
        .iter()
        .map(|(ahead_mm, of)| match ahead_mm {
            0 => i18n.tr("eye-street-pieces", &Args::new().str("pieces", pieces(of))),
            mm => i18n.tr("eye-street-pieces-ahead", &Args::new().str("ahead", far(*mm)).str("pieces", pieces(of))),
        })
        .collect();
    if !things.is_empty() {
        let thing = |t: &crate::street::model::Thing| {
            let args = Args::new().str("name", i18n.tr(t.name_key, &Args::new())).num("count", t.count as i64).str("nearest", far(t.nearest_mm));
            i18n.tr("eye-street-thing", &args)
        };
        said.push(i18n.tr("eye-street-things", &Args::new().str("things", things.iter().map(thing).collect::<Vec<_>>().join("; "))));
    }
    said
}

impl StreetVm {
    /// The designs the eye-level view shows, drawing again when the street is edited: the street as imported (Before), at the
    /// time of day the page shows, and the design; the design alone for a street that is not of the city.
    pub fn eye_designs(&self) -> Vec<Rc<Walk>> {
        let time_min = self.view().time_min;
        let before = self.today_editor.as_ref().map(|today| {
            let mut today = today.clone();
            today.set_time(time_min);
            Rc::new(today.walk())
        });
        before.into_iter().chain([Rc::new(self.read(|e| e.walk()))]).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::street::model::{Editor, Street, StreetExt, Use, ZoneEnd, ZoneFrame};
    use cityloom_util_text_model::i18n::Locale;
    use cityloom_util_text_model::word_testing::i18n_for as i18n;

    fn editor(length_mm: i32) -> Editor {
        let s = Street::sample(0, Side::Right);
        Editor::from_street(&s, &s, 0).with_frame(Some(ZoneFrame { length_mm, from_end: ZoneEnd::First }))
    }

    fn walk(length_mm: i32) -> Rc<Walk> {
        Rc::new(editor(length_mm).walk())
    }

    #[test]
    fn a_person_walks_in_whole_steps_and_stays_on_the_street_with_some_of_it_ahead() {
        let w = [walk(63_400)];
        assert_eq!(farthest_mm(&w), 53_000);
        for (asked, stands) in [(-4_000, 0.0), (12_000, 12_000.0), (90_000, 53_000.0)] {
            assert_eq!(eye_point(&w, asked, Side::Left).along_mm, stands);
        }
        assert_eq!(farthest_mm(&[walk(6_000)]), 0);
    }

    #[test]
    fn a_picture_is_named_by_its_design_and_where_it_is_seen_from() {
        let w = [walk(80_000)];
        let eye = eye_point(&w, 25_000, Side::Right);
        assert_eq!(picture_label("Before", &eye, &i18n(Locale::En), Units::Metres), "Before, the street seen from its right side, 25 m from its start.");
        let fr = picture_label("Avant", &eye, &i18n(Locale::FrCa), Units::Metres);
        assert!(fr.contains("côté droit") && fr.contains("25\u{a0}m"), "{fr}");
    }

    #[test]
    fn its_words_list_the_pieces_across_and_what_is_ahead() {
        let mut e = editor(80_000);
        for at in [30_000, 50_000] {
            e.add_curb(Side::Right, at, 6_000, Use::BikeParking).unwrap();
        }
        let w = [Rc::new(e.walk())];
        let words = |along| picture_words(&w[0], &eye_point(&w, along, Side::Left), &i18n(Locale::En), Units::Metres);
        let start = words(0);
        assert_eq!(start.len(), 2);
        assert!(start[0].starts_with("From left to right: Sidewalk, "), "{}", start[0]);
        assert_eq!(start[0].matches(';').count() + 1, e.view().segments.len());
        assert!(start[1].contains("2") && start[1].contains("30 m"), "{}", start[1]);
        assert!(words(45_000)[1].contains("5 m"), "{:?}", words(45_000));
        assert_eq!(words(60_000).len(), 1, "nothing is left ahead");
    }

    #[test]
    fn a_change_of_section_is_said_with_how_far_ahead_it_is() {
        let mut e = editor(120_000);
        e.split_zone(Some(50_000)).unwrap();
        e.select_zone(1);
        e.add(cityloom_util_text_model::catalogue::kind_index("bike").unwrap(), 2);
        let w = [Rc::new(e.walk())];
        let said = picture_words(&w[0], &eye_point(&w, 10_000, Side::Left), &i18n(Locale::En), Units::Metres);
        assert!(said[1].contains("40 m") && said[1].contains("Bike lane"), "{said:?}");
    }
}
