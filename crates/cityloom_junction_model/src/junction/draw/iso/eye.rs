//! The junction at eye level (CLM-118): what a person on one of its corners sees across a crossing, drawn from the scene the
//! 2.5D is drawn from (`build::scene`), so that the two cannot show different things. Heights are true here, and what only
//! the drawing says (names, lengths, marks, places to press) is left out, as are the materials' textures: a pattern cannot be
//! laid in perspective in one piece, and a junction's surfaces are of any shape.
//!
//! There is no depth buffer. Everything raised is as high as a curb, below the eye, so the ground goes first, then the
//! curbs' faces far to near, then the raised tops, which hide what is behind them and never each other, then what stands on
//! posts, far to near.

use super::build::scene;
use super::scene::{Post, Scene, Seen, pt};
use super::{IsoFrame, content_points};
use crate::junction::model::eye::EyePoint;
use crate::junction::model::geometry::{dir, right};
use crate::junction::model::read_model::JView;
use cityloom_util_draw_model::diagram::render::render;
use cityloom_util_draw_model::diagram::{Diagram, Layer, LayerKind, Projection, Pt, Section, Shape};
use cityloom_util_draw_model::iso::paint::{Paint, class};
use cityloom_util_draw_model::iso::person::{EYE_MM, FOCAL_PX, HEIGHT, HORIZON, VANISH, WIDTH, sky_and_ground};
use cityloom_util_draw_model::iso::shading::shade_filters;
use cityloom_util_text_model::i18n::I18n;
use cityloom_util_text_model::units::Units;

type P = (f64, f64);

/// How far in front of the eye things are drawn from, in millimetres.
const NEAR_MM: f64 = 300.0;
/// How wide the line of an arrow painted on a lane is, in millimetres.
const ARROW_LINE_MM: f64 = 150.0;
/// How thick posts and bollards are, in millimetres.
const POST_MM: f64 = 100.0;
const BOLLARD_MM: f64 = 200.0;
/// A signal's head: how wide, deep and high, and the radius of its lenses, in millimetres.
const HEAD_MM: (f64, f64, f64) = (350.0, 250.0, 1_050.0);
const LENS_MM: f64 = 120.0;
/// How wide a stop sign, a yield sign and a bus stop's sign are, in millimetres.
const STOP_MM: f64 = 600.0;
const YIELD_MM: f64 = 750.0;
const BUS_SIGN_MM: (f64, f64) = (450.0, 600.0);
/// How far in front of its post's middle a sign is, in millimetres.
const PROUD_MM: f64 = 60.0;

/// A person's eye: a pinhole camera level with the ground. A point of the diagram is the plan's x, the height, the plan's y.
struct Camera {
    at: P,
    look: P,
    /// Where what is looked straight at lies across the picture, in pixels.
    centre_px: f64,
}

impl Camera {
    fn new(eye: &EyePoint) -> Camera {
        let mut camera = Camera { at: eye.at, look: eye.look, centre_px: 0.0 };
        // The picture reaches further to the side the middle of the junction is on.
        let middle_is_right = camera.beside((0.0, 0.0)) > 0.0;
        camera.centre_px = WIDTH * if middle_is_right { VANISH } else { 1.0 - VANISH };
        camera
    }

    /// How far in front of the eye the plan point is.
    fn ahead(&self, p: P) -> f64 {
        (p.0 - self.at.0) * self.look.0 + (p.1 - self.at.1) * self.look.1
    }

    /// How far to the right of the way it looks: the plan's y grows down, so right is a quarter turn clockwise.
    fn beside(&self, p: P) -> f64 {
        (p.1 - self.at.1) * self.look.0 - (p.0 - self.at.0) * self.look.1
    }

    /// The part of a closed shape that is in front of the eye; empty when none is.
    fn in_front(&self, points: &[Pt]) -> Vec<Pt> {
        let depth = |p: &Pt| self.ahead((p.x, p.z)) - NEAR_MM;
        let mut kept = Vec::with_capacity(points.len() + 2);
        for (i, a) in points.iter().enumerate() {
            let b = &points[(i + 1) % points.len()];
            let (da, db) = (depth(a), depth(b));
            if da >= 0.0 {
                kept.push(*a);
            }
            if (da >= 0.0) != (db >= 0.0) {
                let t = da / (da - db);
                kept.push(Pt::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t, a.z + (b.z - a.z) * t));
            }
        }
        kept
    }

    /// A closed shape of `class`, or nothing when it is all behind the eye.
    fn shape(&self, class: impl Into<String>, attrs: &str, points: &[Pt]) -> Option<Shape> {
        let run = self.in_front(points);
        (run.len() >= 3).then(|| Shape::Path { runs: vec![run], closed: true, class: class.into(), attrs: attrs.into(), title: None })
    }
}

impl Projection for Camera {
    fn at(&self, p: Pt) -> (f64, f64) {
        let k = FOCAL_PX / self.ahead((p.x, p.z)).max(NEAR_MM);
        (self.centre_px + self.beside((p.x, p.z)) * k, HEIGHT * HORIZON + (EYE_MM - p.y) * k)
    }

    fn size(&self) -> (f64, f64) {
        (WIDTH, HEIGHT)
    }

    fn affine(&self) -> bool {
        false
    }
}

/// An upright plane that faces `faces` (a bearing) at `at`, `mm` in front of it: its points are given to the right as seen
/// from the front, and up.
fn upright(at: P, faces: f64, mm: f64, points: &[P]) -> Vec<Pt> {
    let (out, r) = (dir(faces), right(faces));
    // Seen from the front, right is the left of the way it faces.
    points.iter().map(|&(x, up)| pt((at.0 + out.0 * mm - r.0 * x, at.1 + out.1 * mm - r.1 * x), up)).collect()
}

/// `n` points round `(0, up)`, `r` away, the first `turn` of a step past the right.
fn round(up: f64, r: f64, n: usize, turn: f64) -> Vec<P> {
    (0..n).map(|i| ((i as f64 + turn) * std::f64::consts::TAU / n as f64).sin_cos()).map(|(s, c)| (r * c, up + r * s)).collect()
}

fn box_of(w: f64, low: f64, high: f64) -> [P; 4] {
    [(-w / 2.0, low), (w / 2.0, low), (w / 2.0, high), (-w / 2.0, high)]
}

/// The faces of a block standing on `foot` from `low` to `high` that the eye can see, each with how far it is.
fn faces(c: &Camera, foot: &[P], (low, high): (f64, f64), skip: impl Fn(P, P) -> bool) -> Vec<(f64, [Pt; 4])> {
    let n = foot.len();
    let area: f64 = (0..n).map(|i| foot[i].0 * foot[(i + 1) % n].1 - foot[(i + 1) % n].0 * foot[i].1).sum();
    let edges = (0..n).map(|i| (foot[i], foot[(i + 1) % n]));
    edges
        .filter(|&(a, b)| {
            let to_eye = (c.at.0 - a.0, c.at.1 - a.1);
            // The outward side of an edge is on the right of it where the footprint runs one way round, on the left where the other.
            let turn = (b.0 - a.0) * to_eye.1 - (b.1 - a.1) * to_eye.0;
            turn * area < 0.0 && !skip(a, b)
        })
        .map(|(a, b)| (c.ahead(((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0)), [pt(a, low), pt(b, low), pt(b, high), pt(a, high)]))
        .collect()
}

/// A post with what is on it, as things of their real size.
fn post(c: &Camera, p: &Post) -> Vec<Shape> {
    let thick = if p.head == "bollard" { BOLLARD_MM } else { POST_MM };
    // The post is round: seen from anywhere it is as wide.
    let toward = (c.look.0.atan2(-c.look.1)).to_degrees() + 180.0;
    let mut shapes: Vec<Option<Shape>> = vec![c.shape("eye-post", "", &upright(p.at, toward, 0.0, &box_of(thick, p.foot_mm, p.h_mm)))];
    let out = dir(p.faces);
    let from_front = (c.at.0 - p.at.0) * out.0 + (c.at.1 - p.at.1) * out.1 > 0.0;
    let mut sign = |class: &str, points: &[P]| {
        // From behind, a sign is its bare back, and the post is in front of it.
        let shape = c.shape(if from_front { class } else { "eye-sign-back" }, "", &upright(p.at, p.faces, PROUD_MM, points));
        if from_front { shapes.push(shape) } else { shapes.insert(0, shape) }
    };
    match p.head {
        // An octagon stands on a side.
        "stop" => sign("eye-stop", &round(p.h_mm, STOP_MM / 2.0 / (std::f64::consts::PI / 8.0).cos(), 8, 0.5)),
        "yield" => sign("eye-yield", &[(-YIELD_MM / 2.0, p.h_mm + 300.0), (YIELD_MM / 2.0, p.h_mm + 300.0), (0.0, p.h_mm + 300.0 - YIELD_MM * 0.866)]),
        "bus" => sign("eye-bus", &box_of(BUS_SIGN_MM.0, p.h_mm - BUS_SIGN_MM.1, p.h_mm)),
        "signal" => {
            let (w, deep, high) = HEAD_MM;
            let corners = [(-w / 2.0, -deep / 2.0), (w / 2.0, -deep / 2.0), (w / 2.0, deep / 2.0), (-w / 2.0, deep / 2.0)];
            let r = right(p.faces);
            let foot = corners.map(|(x, y)| (p.at.0 + r.0 * x + out.0 * y, p.at.1 + r.1 * x + out.1 * y));
            let sides = faces(c, &foot, (p.h_mm, p.h_mm + high), |_, _| false);
            shapes.extend(sides.iter().map(|(_, face)| c.shape("eye-signal", "", face)));
            if from_front {
                for (i, lens) in ["eye-lens red", "eye-lens amber", "eye-lens green"].into_iter().enumerate() {
                    let up = p.h_mm + high * (5.0 - 2.0 * i as f64) / 6.0;
                    shapes.push(c.shape(lens, "", &upright(p.at, p.faces, deep / 2.0, &round(up, LENS_MM, 16, 0.0))));
                }
            }
        }
        _ => {}
    }
    shapes.into_iter().flatten().collect()
}

/// The lines of an arrow painted on the road, each as a strip as wide as it is painted.
fn arrow(c: &Camera, lines: &Shape) -> Vec<Shape> {
    let Shape::Elem { shapes, .. } = lines else { return Vec::new() };
    // A glyph is its lines twice, a halo under them: the last is the lines.
    let Some(Shape::Path { runs, .. }) = shapes.last() else { return Vec::new() };
    let strip = |a: Pt, b: Pt| {
        let (dx, dz) = (b.x - a.x, b.z - a.z);
        let k = ARROW_LINE_MM / 2.0 / dx.hypot(dz).max(1.0);
        let (nx, nz) = (-dz * k, dx * k);
        [Pt::new(a.x + nx, a.y, a.z + nz), Pt::new(b.x + nx, b.y, b.z + nz), Pt::new(b.x - nx, b.y, b.z - nz), Pt::new(a.x - nx, a.y, a.z - nz)]
    };
    runs.iter().flat_map(|run| run.windows(2)).filter_map(|w| c.shape(format!("{} eye-arrow", class(Paint::White)), "", &strip(w[0], w[1]))).collect()
}

/// The layers of the scene as the eye sees them.
fn diagram(c: &Camera, scene: &Scene) -> Diagram {
    let (mut ground, mut tops) = (Vec::new(), Vec::new());
    for (seen, shape) in &scene.flat {
        match (seen, shape) {
            (Seen::Lies, Shape::Path { runs, class, attrs, .. }) => {
                // Only the shade of a ramp is an attribute of the surface; the rest are for the pointer.
                let attrs = if class.contains("iso-ramp") { attrs.as_str() } else { "" };
                for run in runs {
                    let raised = run.iter().any(|p| p.y > 0.0);
                    if raised { &mut tops } else { &mut ground }.extend(c.shape(class.as_str(), attrs, run));
                }
            }
            (Seen::Arrow, lines) => {
                let raised = matches!(lines, Shape::Elem { shapes, .. } if shapes.iter().any(|s| matches!(s, Shape::Path { runs, .. } if runs.iter().flatten().any(|p| p.y > 0.0))));
                if raised { &mut tops } else { &mut ground }.extend(arrow(c, lines));
            }
            _ => {}
        }
    }
    let mut walls: Vec<(f64, String, [Pt; 4])> = Vec::new();
    for (i, s) in scene.solids.iter().enumerate() {
        let seen = faces(c, &s.foot, (0.0, s.h_mm), |a, b| scene.meets_level(i, a, b));
        walls.extend(seen.into_iter().map(|(far, face)| (far, format!("iso-side k-{}", s.kind_id), face)));
        let foot: Vec<Pt> = s.foot.iter().map(|&p| pt(p, s.h_mm)).collect();
        tops.extend(c.shape(format!("iso-top k-{} mat-{}", s.kind_id, s.material), "", &foot));
    }
    walls.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut raised: Vec<Shape> = walls.iter().filter_map(|(_, class, face)| c.shape(class.as_str(), " filter=\"url(#iso-shade-side)\"", face)).collect();
    raised.extend(tops);
    let mut posts: Vec<&Post> = scene.standing.iter().collect();
    posts.sort_by(|a, b| c.ahead(b.at).total_cmp(&c.ahead(a.at)));
    let layer = |kind, shapes| Layer { kind, shapes };
    Diagram {
        defs: format!("<defs>{}</defs>", shade_filters(&[("iso-shade-ramp", "0.9"), ("iso-shade-side", "0.78")])),
        ground: layer(LayerKind::Ground, sky_and_ground()),
        sections: vec![Section {
            class: None,
            layers: vec![
                layer(LayerKind::Surface, ground),
                layer(LayerKind::Raised, raised),
                layer(LayerKind::Objects, posts.into_iter().flat_map(|p| post(c, p)).collect()),
            ],
        }],
        outline: layer(LayerKind::Outline, Vec::new()),
        hits: layer(LayerKind::Hit, Vec::new()),
    }
}

/// The junction as the person at `eye` sees it, in a picture `WIDTH` by `HEIGHT`. Every picture is
/// drawn at one scale.
pub fn eye_svg(v: &JView, i18n: &I18n, units: Units, eye: &EyePoint) -> String {
    let c = Camera::new(eye);
    // The frame is the 2.5D's, for the words it places; none of them is drawn here.
    let scene = scene(v, i18n, IsoFrame::fit(&content_points(v), WIDTH, HEIGHT), false, units);
    render(&diagram(&c, &scene), &c)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::junction::model::eye::{Corner, corners};
    use crate::junction::model::{CONTROLS, Junction};
    use cityloom_util_draw_model::iso::person::SIDEWALK_MM;
    use cityloom_util_text_model::i18n::Locale;
    use cityloom_util_text_model::word_testing::i18n_for;
    use std::rc::Rc;

    fn count(markup: &str, what: &str) -> usize {
        markup.matches(what).count()
    }

    fn run(id: &str) -> Junction {
        let mut j = Junction::new(0);
        j.set_control(CONTROLS.iter().position(|c| c.id == id).unwrap());
        j
    }

    /// Every place there is to look at `j` from.
    fn places(j: &Junction) -> Vec<(Corner, u32, EyePoint)> {
        let v = [Rc::new(j.view())];
        corners(&v).into_iter().flat_map(|c| c.crossings(&v).into_iter().map(|a| (c, a, c.eye_points(a, &v).unwrap()[0])).collect::<Vec<_>>()).collect()
    }

    fn drawn(j: &Junction, eye: &EyePoint) -> String {
        eye_svg(&j.view(), &i18n_for(Locale::En), Units::Metres, eye)
    }

    #[test]
    fn a_thing_is_as_big_as_it_is_far_and_right_is_to_the_right() {
        // Looking north from the origin: the plan's y grows down, so north is up it.
        let c = Camera { at: (0.0, 0.0), look: (0.0, -1.0), centre_px: 400.0 };
        let at = |x: f64, up: f64, y: f64| c.at(pt((x, y), up));
        let (near, far) = (at(1_000.0, 0.0, -5_000.0), at(1_000.0, 0.0, -10_000.0));
        assert!(near.0 > far.0 && far.0 > 400.0, "east is on the right");
        assert!(((near.0 - 400.0) - 2.0 * (far.0 - 400.0)).abs() < 1e-9);
        assert!(near.1 > far.1 && far.1 > HEIGHT * HORIZON, "the ground rises to the horizon");
        assert!((at(0.0, EYE_MM, -7_000.0).1 - HEIGHT * HORIZON).abs() < 1e-9, "a thing as high as the eye is on the horizon");
    }

    #[test]
    fn what_is_behind_the_eye_is_cut_off_and_what_is_across_it_is_kept_in_part() {
        let c = Camera { at: (0.0, 0.0), look: (0.0, -1.0), centre_px: 400.0 };
        let square = |y0: f64, y1: f64| [(-1.0, y0), (1.0, y0), (1.0, y1), (-1.0, y1)].map(|p| pt(p, 0.0));
        assert!(c.shape("x", "", &square(1_000.0, 2_000.0)).is_none());
        assert_eq!(c.in_front(&square(-1_000.0, -2_000.0)).len(), 4);
        let cut = c.in_front(&square(1_000.0, -2_000.0));
        assert!(cut.len() == 4 && cut.iter().all(|p| -p.z >= NEAR_MM - 1e-6), "{cut:?}");
    }

    #[test]
    fn a_block_shows_the_faces_turned_to_the_eye_whichever_way_its_foot_runs() {
        let c = Camera { at: (0.0, 0.0), look: (0.0, -1.0), centre_px: 400.0 };
        let mut foot = vec![(1_000.0, -2_000.0), (2_000.0, -2_000.0), (2_000.0, -3_000.0), (1_000.0, -3_000.0)];
        for _ in 0..2 {
            let mut seen: Vec<f64> = faces(&c, &foot, (0.0, 150.0), |_, _| false).iter().map(|f| f.0.round()).collect();
            seen.sort_by(f64::total_cmp);
            assert_eq!(seen, [2_000.0, 2_500.0], "the near face and the one on the eye's side");
            foot.reverse();
        }
    }

    #[test]
    fn every_place_shows_the_crossing_in_front_and_every_number_is_one() {
        for control in CONTROLS.iter().map(|c| c.id) {
            let j = run(control);
            assert!(!places(&j).is_empty());
            for (_, _, eye) in places(&j) {
                let m = drawn(&j, &eye);
                assert!(!m.contains("NaN") && !m.contains("inf"), "{control}");
                assert_eq!(count(&m, "eye-sky"), 1);
                assert!(m.contains("iso-zebra") && m.contains("iso-top k-sidewalk"), "{control}");
            }
        }
    }

    #[test]
    fn a_sign_shows_its_face_to_who_comes_toward_it_and_its_back_to_who_has_passed() {
        // Looking north at a sign ahead: one that faces south faces the eye.
        let c = Camera { at: (0.0, 0.0), look: (0.0, -1.0), centre_px: 400.0 };
        for (head, face) in [("stop", "eye-stop"), ("yield", "eye-yield"), ("bus", "eye-bus"), ("signal", "eye-lens green")] {
            let drawn = |faces: f64| format!("{:?}", post(&c, &Post { at: (0.0, -8_000.0), foot_mm: 0.0, h_mm: 2_000.0, head, faces }));
            assert!(drawn(180.0).contains(face) && !drawn(0.0).contains(face), "{head}");
        }
    }

    /// A person on a corner is past the stop line, so what they see of a sign is its back: its shape says which it is.
    #[test]
    fn the_junction_s_control_stands_on_its_posts() {
        for (control, has, has_not) in [
            ("signal", "eye-signal", "eye-stop"),
            ("stop", "eye-sign-back", "eye-signal"),
            ("roundabout", "eye-sign-back", "eye-signal"),
            ("uncontrolled", "iso-zebra", "eye-post"),
        ] {
            let j = run(control);
            let all: String = places(&j).iter().map(|(_, _, eye)| drawn(&j, eye)).collect();
            assert!(all.contains(has) && !all.contains(has_not), "{control}");
        }
    }

    #[test]
    fn a_roundabout_s_ring_and_island_are_seen() {
        let j = run("roundabout");
        assert!(places(&j).iter().any(|(_, _, eye)| drawn(&j, eye).contains("iso-top k-median")));
    }

    #[test]
    fn what_only_the_drawing_says_is_not_in_the_street() {
        let j = run("signal");
        for (_, _, eye) in places(&j) {
            let m = drawn(&j, &eye);
            for not in ["<text", "iso-casing", "class=\"dim", "data-role", "class=\"hatch\"", "iso-sel"] {
                assert!(!m.contains(not), "{not}");
            }
        }
    }

    #[test]
    fn it_has_the_surfaces_of_the_2_5d_and_no_others() {
        let j = run("stop");
        let classes = |m: &str| {
            let mut found: Vec<String> = m.split("class=\"").skip(1).map(|c| c[..c.find('"').unwrap()].to_string()).filter(|c| c.contains(" mat-")).collect();
            found.sort();
            found.dedup();
            found
        };
        let v = j.view();
        let flat = classes(&super::super::iso_svg(&v, &i18n_for(Locale::En), 800.0, 600.0, Units::Metres).markup);
        let mut seen: Vec<String> = places(&j).iter().flat_map(|(_, _, eye)| classes(&drawn(&j, eye))).collect();
        seen.sort();
        seen.dedup();
        assert_eq!(seen, flat);
    }

    #[test]
    fn the_arrows_painted_on_the_lanes_are_seen() {
        let j = run("signal");
        assert!(places(&j).iter().any(|(_, _, eye)| drawn(&j, eye).contains("eye-arrow")));
    }

    #[test]
    fn a_raised_junction_shows_its_ramps_and_its_crossing_at_the_sidewalk_s_height() {
        let mut j = run("signal");
        assert!(j.set_raised(true));
        for (_, _, eye) in places(&j) {
            let m = drawn(&j, &eye);
            assert!(m.contains("iso-ramp") && m.contains("iso-zebra"));
        }
    }

    /// How far out along its street each control's post stands, and how far to the right looking out.
    fn posts(j: &Junction) -> Vec<(&'static str, f64, f64)> {
        let v = j.view();
        let s = scene(&v, &i18n_for(Locale::En), IsoFrame::fit(&content_points(&v), WIDTH, HEIGHT), false, Units::Metres);
        let place = |p: &Post| {
            let (out, r) = (dir(p.faces), right(p.faces));
            (p.head, p.at.0 * out.0 + p.at.1 * out.1, p.at.0 * r.0 + p.at.1 * r.1)
        };
        s.standing
            .iter()
            .filter(|p| p.head != "bollard" && p.head != "bus")
            .inspect(|p| assert_eq!(p.foot_mm, SIDEWALK_MM, "on the sidewalk"))
            .map(place)
            .collect()
    }

    #[test]
    fn a_control_stands_behind_the_curb_on_the_drivers_own_side_in_either_traffic() {
        use cityloom_util_text_model::catalogue::{REGIONS, Side};
        for side in [Side::Right, Side::Left] {
            let region = REGIONS.iter().position(|r| r.drive_side == side).unwrap();
            let mut j = crate::junction::model::junction_two_way(1, 1, region);
            for control in ["stop", "signal", "roundabout"] {
                j.set_control(CONTROLS.iter().position(|c| c.id == control).unwrap());
                let found = posts(&j);
                assert_eq!(found.len(), 4, "{control}");
                for (_, out, across) in found {
                    // Two lanes of 3.5 m: the curbs are 3.5 m from the middle.
                    let driver_s_side = if side == Side::Right { -across } else { across };
                    assert!(driver_s_side > 3_500.0 && driver_s_side < 6_500.0 && out > 0.0, "{control}: {across}");
                }
            }
        }
    }

    #[test]
    fn a_street_with_no_crossing_keeps_its_sign_and_a_free_one_has_none() {
        let mut j = run("stop");
        let with = posts(&j).len();
        assert!(with > 0);
        for uid in j.view().arms.iter().map(|a| a.uid).collect::<Vec<_>>() {
            j.set_crossing(uid, false);
        }
        assert_eq!(posts(&j).len(), with);
        let entering = |j: &Junction| j.view().arms.iter().filter(|a| a.enters && a.role != "free").count();
        let j = run("priority");
        assert_eq!(posts(&j).len(), entering(&j));
    }
}
