//! The street at eye level (CLM-117): what a person standing on the street sees along it, drawn from the 2.5D's own
//! layers (`section`) for another eye (`Eye`), so that the two cannot show different things. The eye is a person's height
//! above the ground, the rises are drawn as high as they stand, and the runs of the whole street (`Walk`) are drawn as
//! far as they can be told apart, the farthest first, over a ground that reaches the horizon and under a sky.
//!
//! The horizon is level and the eye looks straight along the street. Where the street is mostly to one side of the
//! person, the picture reaches further to that side (as a shift lens's does), which keeps every line across the street
//! level.

use crate::street::model::{EyePoint, SEEN_MM, ShownGreen, ShownInstance, ShownStop, Walk, WalkRun};
use cityloom_util_draw_model::diagram::render::render;
use cityloom_util_draw_model::diagram::{Diagram, Layer, LayerKind, Pt, Shape};
use cityloom_util_draw_model::iso::person::{EYE_MM, FOCAL_PX, HEIGHT, HORIZON, VANISH, WIDTH};
use cityloom_util_text_model::catalogue::Side;
use cityloom_util_text_model::i18n::I18n;

use super::projection::{EYE_BACK_MM, Eye, Projection, Reach};
use super::{IsoSvg, Run, Standing, defs, has_ramps, section, taper};

/// How far ahead of the person the street is drawn from, in millimetres: from what is under the picture's foot.
const NEAR_MM: f64 = 2_000.0;
/// How far the ground beside and beyond the street runs, in millimetres.
const GROUND_MM: f64 = 10_000_000.0;

/// The projection for the person at `eye`, its reach the part of the street the picture shows.
fn projection(eye: &EyePoint) -> Projection {
    Projection {
        scale: FOCAL_PX / EYE_BACK_MM,
        centre_mm: eye.x_mm,
        centre_px: WIDTH * if eye.side == Side::Left { VANISH } else { 1.0 - VANISH },
        horizon: HEIGHT * HORIZON,
        width: WIDTH,
        height: HEIGHT,
        reach: Reach { near: eye.along_mm + NEAR_MM, far: eye.along_mm + SEEN_MM },
        run: None,
        eye: Eye { up: EYE_MM, back: -eye.along_mm, rise: 1.0, lifelike: true },
    }
}

/// The part of `along` in `reach`, or none.
fn cut(along: (f64, f64), reach: Reach) -> Option<(f64, f64)> {
    let part = (along.0.max(reach.near), along.1.min(reach.far));
    (part.1 > part.0).then_some(part)
}

/// The street as the person at `eye` sees it. Two designs seen from one eye point are drawn at one scale.
pub fn eye_svg(walk: &Walk, i18n: &I18n, eye: &EyePoint) -> IsoSvg {
    let p = projection(eye);
    IsoSvg { markup: render(&diagram(walk, i18n, &p), &p), width: p.width, height: p.height }
}

fn diagram(walk: &Walk, i18n: &I18n, p: &Projection) -> Diagram {
    let empty = |kind| Layer { kind, shapes: Vec::new() };
    let runs: Vec<(&WalkRun, Reach)> = walk.runs.iter().rev().filter_map(|run| cut(run.along, p.reach).map(|(near, far)| (run, Reach { near, far }))).collect();
    let mut diagram = Diagram {
        defs: String::new(),
        ground: Layer { kind: LayerKind::Ground, shapes: around(p) },
        sections: runs.iter().map(|&(run, reach)| part(p, i18n, run, reach)).collect(),
        outline: empty(LayerKind::Outline),
        hits: empty(LayerKind::Hit),
    };
    diagram.defs = defs(&diagram, runs.iter().any(|(run, _)| has_ramps(&run.calming)));
    diagram
}

/// The sky and the ground the street lies on.
fn around(p: &Projection) -> Vec<Shape> {
    let sky = Shape::Elem { tag: "rect", class: "eye-sky".into(), attrs: format!(" width=\"{}\" height=\"{}\"", p.width, p.horizon), shapes: Vec::new() };
    let (x0, x1, far) = (p.centre_mm - GROUND_MM, p.centre_mm + GROUND_MM, p.reach.near + GROUND_MM);
    let corners = [(x0, p.reach.near), (x1, p.reach.near), (x1, far), (x0, far)];
    let ground = Shape::Polygon { pts: corners.map(|(x, z)| Pt::new(x, 0.0, z)).to_vec(), class: "iso-ground".into(), face: None, texture: None };
    vec![sky, ground]
}

/// The part `reach` of one run of the street, with what stands in it.
fn part(p: &Projection, i18n: &I18n, run: &WalkRun, reach: Reach) -> cityloom_util_draw_model::diagram::Section {
    let base = Projection { run: Some(Reach { near: run.along.0, far: run.along.1 }), ..*p };
    let uses: Vec<ShownInstance> = run.curb.iter().filter_map(|u| cut(u.along, reach).map(|along| ShownInstance { along, ..*u })).collect();
    let stops: Vec<ShownStop> = run.stops.iter().filter_map(|s| cut(s.along, reach).map(|along| ShownStop { along, ..s.clone() })).collect();
    let green: Vec<ShownGreen> = run.green.iter().filter_map(|g| cut(g.along, reach).map(|along| ShownGreen { along, ..*g })).collect();
    let drawn = Run { segs: &run.segments, reach, across: false, taper: run.taper.as_ref().map(|t| taper::Draw::new(&t.changes, t.seam_far)) };
    section(&base, i18n, &drawn, &Standing { uses: &uses, stops: &stops, green: &green, calming: &run.calming }, Some("iso-section"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::street::draw::iso::iso_svg;
    use crate::street::draw::iso::testing::{count, en};
    use crate::street::model::{CalmingKind, Editor, Green, GreenKind, StopKind, Street, StreetExt, TreeSize, TreeSizeExt, Use, ZoneEnd, ZoneFrame};
    use cityloom_util_text_model::catalogue::kind_index;

    const LEN: i32 = 180_000;

    fn street() -> Editor {
        let s = Street::sample(0, Side::Right);
        Editor::from_street(&s, &s, 0).with_frame(Some(ZoneFrame { length_mm: LEN, from_end: ZoneEnd::First }))
    }

    /// A street with one of everything that stands on or is laid over the pieces, in two zones.
    fn busy(from_end: ZoneEnd) -> Editor {
        let s = Street::sample(0, Side::Right);
        let mut e = Editor::from_street(&s, &s, 0).with_frame(Some(ZoneFrame { length_mm: LEN, from_end }));
        e.add(kind_index("planting").unwrap(), 1);
        for (at, use_) in [(20_000, Use::Tree), (40_000, Use::BikeParking), (55_000, Use::Parking)] {
            e.add_curb(Side::Right, at, 8_000, use_).unwrap();
        }
        e.add_stop(Side::Right, 65_000, 12_000, StopKind::Bulb).unwrap();
        e.set_stop_shelter(0, true).unwrap();
        for (at, len, kind) in [(30_000, 7_000, CalmingKind::Crossing), (85_000, 7_000, CalmingKind::Table)] {
            e.add_calming(kind, at, len).unwrap();
        }
        e.split_zone(Some(100_000)).unwrap();
        e.select_zone(1);
        e.add(kind_index("bike").unwrap(), 2);
        e
    }

    fn eye(walk: &Walk, along_mm: f64, side: Side) -> EyePoint {
        EyePoint::on(&[std::rc::Rc::new(walk.clone())], along_mm, side)
    }

    fn seen(walk: &Walk, along_mm: f64, side: Side) -> String {
        eye_svg(walk, &en(), &eye(walk, along_mm, side)).markup
    }

    /// The `y`s of every polygon of `class` in the markup, one list each.
    fn ys(markup: &str, class: &str) -> Vec<Vec<f64>> {
        markup
            .split("<polygon class=\"")
            .skip(1)
            .filter(|p| p.starts_with(class))
            .map(|p| {
                let at = p.find("points=\"").unwrap() + 8;
                p[at..at + p[at..].find('"').unwrap()].split(' ').map(|pt| pt.split(',').nth(1).unwrap().parse().unwrap()).collect()
            })
            .collect()
    }

    #[test]
    fn the_eye_is_a_persons_on_the_horizon_and_a_thing_is_as_big_as_it_is_far() {
        let p = projection(&EyePoint { x_mm: 1_500.0, along_mm: 30_000.0, side: Side::Left });
        for along in [33_000.0, 60_000.0, 200_000.0] {
            assert_eq!(p.at(0.0, EYE_MM, along).1, HEIGHT * HORIZON, "what is as high as the eye is on the horizon");
        }
        // 10 m away, a metre is a tenth of the focal length; straight ahead is where the street vanishes.
        assert!((p.scale_at(40_000.0) * 1_000.0 - FOCAL_PX / 10.0).abs() < 1e-9);
        assert_eq!(p.at(1_500.0, 0.0, 200_000.0).0, WIDTH * VANISH);
        assert_eq!(p.drawn_mm(150), 150.0, "a curb is as high as it stands");
    }

    #[test]
    fn the_street_fills_the_side_of_the_picture_it_is_on() {
        let at = |side| projection(&EyePoint { x_mm: 0.0, along_mm: 0.0, side }).centre_px;
        assert!(at(Side::Left) < WIDTH / 2.0 && at(Side::Right) > WIDTH / 2.0);
        assert_eq!(at(Side::Left) + at(Side::Right), WIDTH);
    }

    #[test]
    fn it_shows_the_pieces_the_2_5d_shows_in_the_same_materials() {
        let e = street();
        let (iso, eye) = (iso_svg(&e.view(), &en(), 1050.0).markup, seen(&e.walk(), 0.0, Side::Right));
        for s in &e.view().segments {
            let (piece, top) = (format!("data-uid=\"{}\"", s.uid), format!("mat-{}\"", s.material));
            assert!(iso.contains(&piece) && eye.contains(&piece), "{piece}");
            assert!(iso.contains(&top) && eye.contains(&top), "{top}");
        }
        assert_eq!(count(&eye, "class=\"iso-top "), count(&iso, "class=\"iso-top "));
        assert_eq!((count(&eye, "class=\"eye-sky\""), count(&eye, "iso-hit-area"), count(&eye, "iso-sel")), (1, 0, 0));
    }

    #[test]
    fn two_designs_seen_from_one_point_draw_what_they_share_in_the_same_place() {
        let before = street();
        let mut after = before.clone();
        let last = after.view().segments.last().unwrap().uid;
        assert!(after.set_material(last, 3));
        let (b, a) = (before.walk(), after.walk());
        let at = eye(&b, 20_000.0, Side::Left);
        let (b, a) = (eye_svg(&b, &en(), &at), eye_svg(&a, &en(), &at));
        assert_eq!((b.width, b.height), (a.width, a.height));
        assert_ne!(b.markup, a.markup);
        let first = format!("<g class=\"iso-piece\" data-uid=\"{}\">", before.view().segments[0].uid);
        let group = |m: &str| m.split(&first).nth(1).unwrap().split("<g class=\"iso-piece\"").next().unwrap().to_string();
        assert_eq!(group(&b.markup), group(&a.markup));
    }

    #[test]
    fn walking_along_the_street_leaves_behind_what_the_person_has_passed() {
        let mut e = street();
        e.add_curb(Side::Right, 40_000, 8_000, Use::BikeParking).unwrap();
        let w = e.walk();
        let racks = |along| count(&seen(&w, along, Side::Left), "s-post");
        assert_eq!(racks(0.0), 8);
        let part = racks(42_000.0);
        assert!(part > 0 && part < 8, "{part}");
        assert_eq!(racks(60_000.0), 0);
    }

    #[test]
    fn a_tree_is_drawn_as_wide_as_its_canopy_and_the_person_sees_it_from_below() {
        let mut e = street();
        let sidewalk = e.view().segments[0].width_mm;
        e.add_green(Green { kind: GreenKind::Tree, from_mm: 40_000, length_mm: 1_900, offset_mm: sidewalk / 2, width_mm: 1_900, size: Some(TreeSize::L) })
            .unwrap();
        let w = e.walk();
        let p = projection(&eye(&w, 0.0, Side::Right));
        let m = seen(&w, 0.0, Side::Right);
        let crown = m.split("s-crown").nth(1).expect("a crown");
        let at = crown.find("points=\"").unwrap() + 8;
        let xs: Vec<f64> = crown[at..at + crown[at..].find('"').unwrap()].split(' ').map(|pt| pt.split(',').next().unwrap().parse().unwrap()).collect();
        let wide = xs.iter().cloned().fold(f64::MIN, f64::max) - xs.iter().cloned().fold(f64::MAX, f64::min);
        let expected = f64::from(TreeSize::L.canopy_mm()) * p.scale_at(40_950.0);
        assert!((wide - expected).abs() < 0.1, "{wide} {expected}");
        assert_eq!(count(&m, "class=\"o-top\""), 0, "nothing taller than the person shows its top");
    }

    #[test]
    fn a_tree_over_the_person_is_still_seen_and_one_behind_is_not() {
        let mut e = street();
        e.add_curb(Side::Right, 40_000, 6_000, Use::Tree).unwrap();
        let w = e.walk();
        // The trunk is at 43 m; a crown of 8 m reaches back over a person at 40 m.
        assert_eq!(count(&seen(&w, 40_000.0, Side::Right), "s-crown"), 1);
        assert_eq!(count(&seen(&w, 44_000.0, Side::Right), "s-crown"), 0);
    }

    #[test]
    fn the_far_runs_are_painted_before_the_near_ones() {
        let e = busy(ZoneEnd::First);
        let w = e.walk();
        let p = projection(&eye(&w, 0.0, Side::Right));
        let d = diagram(&w, &en(), &p);
        assert_eq!(d.sections.len(), w.runs.len());
        // The nearest point of each section's first top, down the picture: each lower than the one before it.
        let near: Vec<f64> =
            d.sections.iter().map(|s| ys(&cityloom_util_draw_model::diagram::render::layer_markup(&s.layers[0], &p), "iso-top")[0][0]).collect();
        assert!(near.windows(2).all(|w| w[0] < w[1]), "{near:?}");
    }

    #[test]
    fn the_things_laid_on_the_street_are_all_there_far_past_the_2_5d_s_stretch() {
        let m = seen(&busy(ZoneEnd::First).walk(), 0.0, Side::Right);
        for class in ["iso-table", "iso-zebra", "iso-stop-sign", "s-shelter", "s-crown", "s-post", "iso-shade-ramp"] {
            assert!(m.contains(class), "{class}");
        }
        assert_eq!(count(&m, "class=\"iso-table\""), 2);
        // No table, no ramp's shade in the defs.
        assert!(!seen(&street().walk(), 0.0, Side::Right).contains("iso-shade-ramp"));
    }

    #[test]
    fn a_table_the_person_stands_on_goes_on_ahead_of_them() {
        let mut e = street();
        e.add_calming(CalmingKind::Table, 50_000, 9_000).unwrap();
        let w = e.walk();
        assert_eq!(count(&seen(&w, 53_000.0, Side::Right), "class=\"iso-table\""), 1);
        assert_eq!(count(&seen(&w, 58_000.0, Side::Right), "class=\"iso-table\""), 0);
    }

    #[test]
    fn every_point_of_the_picture_is_a_number_wherever_the_person_stands() {
        for from_end in [ZoneEnd::First, ZoneEnd::Last] {
            let w = busy(from_end).walk();
            for side in [Side::Left, Side::Right] {
                for along in (0..=LEN).step_by(2_300) {
                    let m = seen(&w, f64::from(along), side);
                    assert!(!m.contains("NaN") && !m.contains("inf"), "{from_end:?} {side:?} {along}");
                }
            }
        }
    }

    #[test]
    fn a_transition_ahead_is_drawn_as_its_taper_and_one_passed_is_not() {
        let mut e = street();
        e.split_zone(Some(60_000)).unwrap();
        e.select_zone(1);
        assert!(e.add(kind_index("bike").unwrap(), 2) > 0);
        let w = e.walk();
        assert!(w.runs.iter().any(|r| r.taper.is_some()));
        assert!(seen(&w, 0.0, Side::Right).contains("iso-taper"));
        assert!(!seen(&w, 100_000.0, Side::Right).contains("iso-taper"));
    }

    #[test]
    fn a_street_of_no_known_length_is_seen_too() {
        let s = Street::sample(0, Side::Right);
        assert!(seen(&Editor::from_street(&s, &s, 0).walk(), 0.0, Side::Left).contains("iso-top"));
    }

    #[test]
    fn a_tree_before_a_stop_sign_hides_it() {
        use crate::street::model::Piece;
        // The curb beside the bus's lane, so that the stop stands on the sidewalk the tree is on.
        let pieces = [("sidewalk", 3_000, None), ("travel", 3_300, Some(1)), ("travel", 3_300, Some(0)), ("sidewalk", 3_000, None)]
            .map(|(id, width_mm, direction)| Piece { kind: kind_index(id).unwrap(), width_mm, direction, variants: Vec::new() });
        let s = Street::imported(cityloom_util_text_model::catalogue::StreetClass::Local, Side::Right, &pieces);
        let mut e = Editor::from_street(&s, &s, 0).with_frame(Some(ZoneFrame { length_mm: LEN, from_end: ZoneEnd::First }));
        e.add_stop(Side::Right, 60_000, 12_000, StopKind::Curb).unwrap();
        let side = |e: &Editor| EyePoint::on(&[std::rc::Rc::new(e.walk())], 30_000.0, Side::Right);
        let at = |m: &str, what: &str| m.find(what).unwrap_or_else(|| panic!("{what}"));
        let sidewalk = e.view().segments.iter().rposition(|s| cityloom_util_text_model::catalogue::KINDS[s.kind].id == "sidewalk").unwrap();
        let s = &e.view().segments[sidewalk];
        let centre = s.x_mm + s.width_mm / 2;
        e.add_green(Green {
            kind: GreenKind::Tree,
            from_mm: 40_000,
            length_mm: TreeSize::S.default_pit_mm(),
            offset_mm: centre,
            width_mm: TreeSize::S.default_pit_mm(),
            size: Some(TreeSize::S),
        })
        .unwrap();
        let m = eye_svg(&e.walk(), &en(), &side(&e)).markup;
        assert!(at(&m, "iso-stop-sign") < m.rfind("s-trunk").unwrap(), "the nearer trunk is painted after the sign");
    }

    #[test]
    fn at_eye_level_too_a_stop_has_no_posts_where_its_riders_cross() {
        use crate::street::model::Piece;
        let pieces = [("sidewalk", 3_000, None), ("travel", 3_300, Some(1)), ("travel", 3_300, Some(0)), ("bike", 1_800, Some(0)), ("sidewalk", 3_000, None)]
            .map(|(id, width_mm, direction)| Piece { kind: kind_index(id).unwrap(), width_mm, direction, variants: Vec::new() });
        let s = Street::imported(cityloom_util_text_model::catalogue::StreetClass::Local, Side::Right, &pieces);
        let mut e = Editor::from_street(&s, &s, 0).with_frame(Some(ZoneFrame { length_mm: LEN, from_end: ZoneEnd::First }));
        let posts = |e: &Editor| {
            let m = seen(&e.walk(), 30_000.0, Side::Right);
            assert!(!m.contains("NaN"));
            count(&m, "s-post\"")
        };
        let before = posts(&e);
        e.add_stop(Side::Right, 60_000, 12_000, StopKind::Curb).unwrap();
        // Those at 62, 66 and 70 m are gone; the stop's sign has a post of its own.
        assert_eq!(posts(&e), before - 3 + 1);
    }
}
