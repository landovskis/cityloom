//! The markings layer as shapes: paint quads and symbols on the surface.

use crate::street::model::SegView;
use cityloom_util_draw_model::diagram::{Layer, LayerKind, Pt, Shape};
use cityloom_util_draw_model::iso::paint::{Paint, class, quads};

use crate::street::draw::iso::calming::outside;
use crate::street::draw::iso::markings::{Mark, markings as inferred};
use crate::street::draw::iso::paint::symbol_fits;
use crate::street::draw::iso::projection::{ARROW_AT_MM, Projection, STRETCH_MM};
use crate::street::draw::iso::symbols::shapes;
use crate::street::draw::iso::taper::Draw;

fn polygon(class: &str, corners: impl Iterator<Item = (f64, f64, f64)>) -> Shape {
    Shape::Polygon { pts: corners.map(|(x, y, z)| Pt::new(x, y, z)).collect(), class: class.to_string(), face: None, texture: None }
}

/// How far a symbol reaches along the lane on either side of where it is laid, at most (`symbols.rs`).
const SYMBOL_HALF_MM: f64 = 2_500.0;

/// A symbol lies on its lane where the lane is `at` along the street: where the transition (`draw`) has moved the piece
/// there. A lane too narrow on the screen has none.
fn symbol(p: &Projection, segs: &[SegView], mark: &Mark, draw: Option<&Draw>, at: f64) -> Option<Shape> {
    let s = segs.iter().find(|s| s.uid == mark.uid)?;
    let (x0, x1) = match draw.and_then(|d| d.shape_of(s).map(|shape| d.edges(shape, p.whole(), at))) {
        Some(edges) => edges,
        None => (s.x_mm as f64, (s.x_mm + s.width_mm) as f64),
    };
    let w = x1 - x0;
    if !symbol_fits(p, w, at) {
        return None;
    }
    let cx = x0 + w / 2.0;
    let white = class(Paint::White);
    let shapes = shapes(mark.symbol, w).iter().map(|shape| polygon(white, shape.iter().map(|&(across, along)| (cx + across, 0.0, at + along)))).collect();
    Some(Shape::Group { class: "iso-mark".into(), uid: None, data: Some(("data-mark", mark.uid)), hidden: false, title: None, shapes })
}

/// Where along the run the lanes' symbols are laid: `ARROW_AT_MM` from its near end, and in a run longer than the
/// stretch the 2.5D shows, again in each such stretch of it. None that the eye of a lifelike picture is on or past.
fn symbols_at(p: &Projection) -> Vec<f64> {
    let Some(run) = p.run else { return vec![p.reach.near + ARROW_AT_MM] };
    (0..)
        .map(|n| run.near + ARROW_AT_MM + f64::from(n) * STRETCH_MM)
        .take_while(|at| at + SYMBOL_HALF_MM <= run.far)
        .filter(|at| at - SYMBOL_HALF_MM >= p.reach.near)
        .collect()
}

/// The lines and symbols of the street, drawn flat on the ground over the reach of `p`. A line is the shared paint
/// quads of the path `[(x, 0), (x, STRETCH_MM)]` (across, along) cut to the reach, following the transition (`draw`)
/// where it moves an edge; a symbol is its polygons laid on its lane at `ARROW_AT_MM` from the reach's near end.
#[cfg(test)]
pub(in crate::street::draw::iso) fn markings(p: &Projection, segs: &[SegView], draw: Option<&Draw>) -> Layer {
    markings_cut(p, segs, draw, &[])
}

/// `markings` with the stretches `cuts` (along the street) left unpainted: where a raised table stands, the lines stop
/// at the ramp feet and no symbol lies on it.
pub(in crate::street::draw::iso) fn markings_cut(p: &Projection, segs: &[SegView], draw: Option<&Draw>, cuts: &[(f64, f64)]) -> Layer {
    let m = inferred(segs);
    let length = p.run.map_or(STRETCH_MM, |run| run.far);
    let mut shapes = Vec::new();
    for line in &m.lines {
        let x = line.x_mm as f64;
        for (paint, quad) in quads(&[(x, 0.0), (x, length)], line.style) {
            let (lo, hi) = quad.iter().fold((f64::MAX, f64::MIN), |(lo, hi), c| (lo.min(c.1), hi.max(c.1)));
            if hi.min(p.reach.far) - lo.max(p.reach.near) < 1e-9 {
                continue;
            }
            for (from, to) in outside((lo.max(p.reach.near), hi.min(p.reach.far)), cuts) {
                let corners = quad.iter().map(|&(across, along)| {
                    let along = along.clamp(from, to);
                    let moved = draw.map_or(0.0, |d| d.line_at(line.x_mm, p.whole(), along) - x);
                    (across + moved, 0.0, along)
                });
                shapes.push(polygon(class(paint), corners));
            }
        }
    }
    // A symbol lies at `ARROW_AT_MM`: none where a table stands there.
    for at in symbols_at(p).into_iter().filter(|at| !cuts.iter().any(|&(a, b)| a <= *at && *at <= b)) {
        shapes.extend(m.marks.iter().filter_map(|mark| symbol(p, segs, mark, draw, at)));
    }
    Layer { kind: LayerKind::Markings, shapes }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::street::draw::iso::projection::Reach;
    use crate::street::draw::iso::scene::testing::each_run;
    use crate::street::model::Editor;
    use cityloom_util_draw_model::diagram::render::layer_markup;

    #[test]
    fn the_markings_layer_is_paint_and_symbols_only_on_every_sample() {
        let (mut runs, mut marks) = (0, 0);
        each_run(|name, p, segs, _, draw, _| {
            let l = markings(p, segs, draw);
            assert_eq!(l.kind, LayerKind::Markings, "{name}");
            let m = layer_markup(&l, p);
            assert!(!m.contains("iso-top") && !m.contains("iso-piece"), "{name}");
            marks += m.matches("class=\"iso-mark\"").count();
            runs += 1;
        });
        assert!(runs >= 30, "{runs} runs");
        assert!(marks > 0, "some sample carries a symbol");
    }

    #[test]
    fn paint_stays_inside_the_drawing_when_the_design_is_wider_than_the_street() {
        let v = crate::street::draw::iso::scene::testing::wide();
        for width in [600.0, 1050.0, 1800.0] {
            let p = Projection::fit(width, v.row_mm.max(v.total_mm)).over(Reach::STRETCH);
            let l = markings(&p, &v.segments, None);
            let m = cityloom_util_draw_model::diagram::render::layer_markup(&l, &p);
            assert!(!m.contains("NaN") && !m.contains("inf"), "{width}");
            let all = crate::street::draw::iso::testing::xs(&m);
            assert!(!all.is_empty());
            assert!(all.iter().all(|x| *x >= 0.0 && *x <= p.width), "{width}: {all:?}");
        }
    }

    #[test]
    fn an_empty_street_gives_an_empty_markings_layer() {
        let mut e = Editor::new(0);
        while let Some(uid) = e.view().segments.first().map(|s| s.uid) {
            assert!(e.remove(uid));
        }
        let v = e.view();
        let p = Projection::fit(1050.0, v.row_mm.max(v.total_mm)).over(Reach::STRETCH);
        let l = markings(&p, &v.segments, None);
        assert!(l.shapes.is_empty());
        assert_eq!(layer_markup(&l, &p), "<g class=\"iso-markings\"></g>");
    }
}
