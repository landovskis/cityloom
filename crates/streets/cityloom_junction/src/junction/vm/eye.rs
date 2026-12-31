//! The junction at eye level (CLM-118) as the page offers it: the designs seen, the corners and crossings there are to choose,
//! and what the person sees in words, from the same `JView`s the pictures are drawn from.

use std::rc::Rc;

use crate::junction::model::control_key;
use crate::junction::model::eye::{Across, Corner, corners};
use crate::junction::model::read_model::{ArmView, JView};
use crate::junction::vm::JunctionVm;
use crate::street::model::StopKindExt;
use cityloom_util_text_model::catalogue::{KINDS, kind_key};
use cityloom_util_text_model::i18n::{Args, I18n};
use cityloom_util_text_model::said::say;
use cityloom_util_text_model::units::Units;

/// Where the person stands and what they look across. A choice an edit has taken away gives way to the first there is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chosen {
    pub corner: Corner,
    pub across: u32,
}

/// The place asked for, where the designs still have it; else the nearest there is to it: the same corner's other crossing,
/// then the first corner's first. None where no design has a crossing.
pub fn chosen(designs: &[Rc<JView>], corner: Option<Corner>, across: Option<u32>) -> Option<Chosen> {
    let all = corners(designs);
    let corner = corner.filter(|c| all.contains(c)).or_else(|| all.first().copied())?;
    let crossings = corner.crossings(designs);
    let across = across.filter(|a| crossings.contains(a)).or_else(|| crossings.first().copied())?;
    Some(Chosen { corner, across })
}

/// The street `uid` as the first of `designs` that has it calls it.
pub fn street_name(designs: &[Rc<JView>], uid: u32, i18n: &I18n, units: Units) -> String {
    let arm = designs.iter().flat_map(|v| &v.arms).find(|a| a.uid == uid);
    arm.map_or_else(String::new, |a| say(i18n, units, &a.label))
}

/// "Between Main Street (north) and Oak Street (east)".
pub fn corner_name(designs: &[Rc<JView>], corner: Corner, i18n: &I18n, units: Units) -> String {
    let name = |uid| street_name(designs, uid, i18n, units);
    i18n.tr("eye-jn-corner-name", &Args::new().str("a", name(corner.after)).str("b", name(corner.before)))
}

/// What a picture is, for a screen reader: whose junction it is, and where it is seen from.
pub fn picture_label(design: &str, designs: &[Rc<JView>], at: Chosen, i18n: &I18n, units: Units) -> String {
    let args = Args::new()
        .str("design", design)
        .str("corner", corner_name(designs, at.corner, i18n, units))
        .str("street", street_name(designs, at.across, i18n, units));
    i18n.tr("eye-jn-label", &args)
}

/// How the traffic of a street is told to stop, as the crossing meets it.
fn role_key(role: &str) -> &'static str {
    match role {
        "signal" => "eye-jn-role-signal",
        "stop" => "eye-jn-role-stop",
        "yield" => "eye-jn-role-yield",
        _ => "eye-jn-role-free",
    }
}

/// The crossing of `a` in words, or that there is none.
fn crossing_words(a: &ArmView, street: &str, i18n: &I18n, units: Units) -> String {
    let length = |mm: i32| units.length_in(mm, i18n.locale());
    let Some(c) = &a.crossing else { return i18n.tr("eye-jn-no-crossing", &Args::new().str("street", street)) };
    let args = Args::new().str("street", street).str("length", length(c.distance_mm)).num("stages", i64::from(c.stages)).str("stage", length(c.stage_mm));
    i18n.tr(if c.continuous { "eye-jn-crossing-continuous" } else { "eye-jn-crossing" }, &args)
}

/// What the picture of `v` shows, in words: the crossing in front, the street it crosses from this side to the other, and how
/// the junction is run.
pub fn picture_words(v: &JView, at: Chosen, i18n: &I18n, units: Units) -> Vec<String> {
    let mut said = Vec::new();
    if let Some(a) = v.arms.iter().find(|a| a.uid == at.across) {
        said.push(crossing_words(a, &say(i18n, units, &a.label), i18n, units));
        let pieces = Across::of(v, at.corner, at.across).map(|a| a.pieces).unwrap_or_default();
        let piece = |(kind, width_mm): (usize, i32)| {
            let args = Args::new().str("kind", i18n.tr(&kind_key(KINDS[kind].id), &Args::new())).str("width", units.length_in(width_mm, i18n.locale()));
            i18n.tr("eye-jn-piece", &args)
        };
        let pieces = pieces.into_iter().map(piece).collect::<Vec<_>>().join("; ");
        said.push(i18n.tr("eye-jn-pieces", &Args::new().str("pieces", pieces)));
        // Which side of the street, looking out along it, the person is on.
        let here = usize::from(at.across == at.corner.after);
        for (side, key) in [(here, "eye-jn-bulb-here"), (1 - here, "eye-jn-bulb-there")] {
            if a.bulbs[side].is_some() {
                said.push(i18n.tr(key, &Args::new()));
            }
        }
        let control = i18n.tr(control_key(v.control_index), &Args::new());
        let role = if a.enters { role_key(a.role) } else { "eye-jn-role-none" };
        said.push(i18n.tr("eye-jn-control", &Args::new().str("control", control).str("role", i18n.tr(role, &Args::new()))));
        if a.bike_box.is_some() {
            said.push(i18n.tr("eye-jn-bike-box", &Args::new()));
        }
        for stop in a.stops.iter().filter(|s| s.post.is_some() || s.pad.is_some()) {
            let args = Args::new().str("kind", i18n.tr(stop.kind.name_key(), &Args::new())).str("length", units.length_in(stop.near_mm, i18n.locale()));
            said.push(i18n.tr("eye-jn-stop", &args));
        }
    }
    if v.corners.iter().any(|c| c.uid == at.corner.after && c.next_uid == at.corner.before && c.protected.is_some()) {
        said.push(i18n.tr("eye-jn-protected", &Args::new()));
    }
    if v.raised {
        said.push(i18n.tr("eye-jn-raised", &Args::new()));
    }
    said
}

impl JunctionVm {
    /// The designs the eye-level view shows, drawing again when the junction is edited: the junction as imported (Before) and
    /// the design; the design alone for a junction that is not of the city.
    pub fn eye_designs(&self) -> Vec<Rc<JView>> {
        self.today.iter().cloned().chain([self.view()]).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::junction::model::{CONTROLS, Junction};
    use cityloom_util_text_model::i18n::Locale;
    use cityloom_util_text_model::word_testing::i18n_for;

    fn control(id: &str) -> usize {
        CONTROLS.iter().position(|c| c.id == id).unwrap()
    }

    fn words(j: &Junction, locale: Locale) -> String {
        let v = [Rc::new(j.view())];
        picture_words(&v[0], chosen(&v, None, None).unwrap(), &i18n_for(locale), Units::Metres).join("\n")
    }

    #[test]
    fn a_choice_that_is_gone_gives_way_to_one_there_is() {
        let v = [Rc::new(Junction::new(0).view())];
        let first = chosen(&v, None, None).unwrap();
        assert_eq!((first.corner, first.across), (corners(&v)[0], corners(&v)[0].after));
        let second = corners(&v)[1];
        assert_eq!(chosen(&v, Some(second), Some(second.before)), Some(Chosen { corner: second, across: second.before }));
        assert_eq!(chosen(&v, Some(second), Some(9_999)), Some(Chosen { corner: second, across: second.after }));
        assert_eq!(chosen(&v, Some(Corner { after: 8_888, before: 9_999 }), None), Some(first));
        assert_eq!(chosen(&[], None, None), None);
    }

    #[test]
    fn the_words_say_the_crossing_the_street_and_how_the_junction_is_run() {
        let mut j = Junction::new(0);
        for (id, says) in [("signal", "wait for the signal"), ("stop", "stop sign")] {
            j.set_control(control(id));
            let said = words(&j, Locale::En);
            assert!(said.contains(says), "{said}");
            assert!(said.contains("From this side to the other: Sidewalk, "), "{said}");
        }
        assert!(words(&j, Locale::FrCa).contains("De ce côté à l’autre"));
        j.set_raised(true);
        assert!(words(&j, Locale::En).contains("raised"));
    }

    #[test]
    fn a_design_with_no_crossing_there_says_so() {
        let with = Rc::new(Junction::new(0).view());
        let at = chosen(std::slice::from_ref(&with), None, None).unwrap();
        let mut j = Junction::new(0);
        assert!(j.set_crossing(at.across, false));
        let said = picture_words(&j.view(), at, &i18n_for(Locale::En), Units::Metres);
        assert!(said[0].starts_with("No crossing of "), "{said:?}");
    }

    #[test]
    fn a_picture_is_named_by_its_design_its_corner_and_the_street_across() {
        let v = [Rc::new(Junction::new(0).view())];
        let at = chosen(&v, None, None).unwrap();
        let (i18n, across) = (i18n_for(Locale::En), street_name(&v, at.across, &i18n_for(Locale::En), Units::Metres));
        let label = picture_label("Before", &v, at, &i18n, Units::Metres);
        assert!(label.starts_with("Before, the junction seen from the corner between ") && label.ends_with(&format!("across {across}.")), "{label}");
    }

    #[test]
    fn the_words_say_an_island_a_continuous_sidewalk_and_a_protected_corner() {
        let en = i18n_for(Locale::En);
        let mut v = Junction::new(0).view();
        let at = chosen(&[Rc::new(Junction::new(0).view())], None, None).unwrap();
        let first = |v: &JView| picture_words(v, at, &en, Units::Metres)[0].clone();
        let arm = v.arms.iter().position(|a| a.uid == at.across).unwrap();
        v.arms[arm].crossing.as_mut().unwrap().stages = 2;
        assert!(first(&v).contains("in 2 parts with an island between them"), "{}", first(&v));
        v.arms[arm].crossing.as_mut().unwrap().continuous = true;
        assert!(first(&v).starts_with("The sidewalk goes on across "), "{}", first(&v));

        let mut j = crate::junction::model::junction_biked();
        let v = Rc::new(j.view());
        let at = chosen(std::slice::from_ref(&v), None, None).unwrap();
        let says = |j: &Junction| picture_words(&j.view(), at, &en, Units::Metres).iter().any(|s| s.contains("turning traffic"));
        for uid in v.arms.iter().map(|a| a.uid) {
            j.set_protected(uid, false);
        }
        assert!(!says(&j));
        assert!(j.set_protected(at.corner.after, true));
        assert!(says(&j));
    }

    #[test]
    fn the_words_say_how_the_street_s_traffic_is_held() {
        let en = i18n_for(Locale::En);
        let mut v = Junction::new(0).view();
        let at = chosen(&[Rc::new(Junction::new(0).view())], None, None).unwrap();
        let arm = v.arms.iter().position(|a| a.uid == at.across).unwrap();
        for (enters, role, says) in [(true, "yield", "has to yield"), (true, "free", "does not have to stop"), (false, "free", "no traffic comes in")] {
            (v.arms[arm].enters, v.arms[arm].role) = (enters, role);
            let said = picture_words(&v, at, &en, Units::Metres)[2].clone();
            assert!(said.contains(says), "{said}");
        }
    }

    #[test]
    fn the_words_say_which_side_a_curb_comes_out_on() {
        let en = i18n_for(Locale::En);
        let v = Junction::new(0).view();
        let a = v.arms.iter().find(|a| a.can_bulb[0] || a.can_bulb[1]).expect("a street with parking");
        let side = usize::from(!a.can_bulb[0]);
        let mut j = Junction::new(0);
        assert!(j.set_bulb(a.uid, side, true));
        let v = Rc::new(j.view());
        // The corner on the bulb's side, and the one across the street.
        for (on, says) in [(side, "on this side"), (1 - side, "on the other side")] {
            let corner = corners(std::slice::from_ref(&v)).into_iter().find(|c| if on == 1 { c.after == a.uid } else { c.before == a.uid }).unwrap();
            let said = picture_words(&v, Chosen { corner, across: a.uid }, &en, Units::Metres).join(" ");
            assert!(said.contains(&format!("over the parking {says}")), "{said}");
        }
    }

    #[test]
    fn the_words_say_a_bike_box_and_a_bus_stop() {
        use crate::junction::model::stops::StopView;
        use crate::street::model::StopKind;
        let en = i18n_for(Locale::En);
        let mut j = crate::junction::model::junction_biked();
        let v = [Rc::new(j.view())];
        let a = v[0].arms.iter().find(|a| a.can_bike_box && a.crossing.is_some()).expect("a street that can have a box");
        let corner = corners(&v).into_iter().find(|c| c.after == a.uid).unwrap();
        let at = Chosen { corner, across: a.uid };
        let said = |v: &JView| picture_words(v, at, &en, Units::Metres).join(" ");
        assert!(!said(&v[0]).contains("bike box") && !said(&v[0]).contains("Bus stop"));
        j.set_bike_box(a.uid, true);
        let mut v = j.view();
        let stop = StopView {
            index: 0,
            kind: StopKind::Curb,
            side: cityloom_util_text_model::catalogue::Side::Left,
            shelter: false,
            name: None,
            enters: true,
            lane: None,
            in_bus_lane: false,
            near_mm: 20_000,
            gap_mm: 0,
            pad: None,
            dwell: None,
            run: None,
            post: Some((0.0, 0.0)),
            bad: false,
        };
        v.arms.iter_mut().find(|b| b.uid == at.across).unwrap().stops.push(stop);
        assert!(said(&v).contains("A bike box lies ahead"), "{}", said(&v));
        assert!(said(&v).contains("Bus stop on this street (Curb stop), 20.0 m from the middle"), "{}", said(&v));
    }
}
