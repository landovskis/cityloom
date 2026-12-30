//! The raised layer as shapes: every strip standing above the roadway with its faces, and the curbside uses lifted into
//! strips of their own, in the order the eye needs among themselves.

use crate::street::model::GreenKind;
use crate::street::model::GreenKindExt;
use crate::street::model::SegView;
use cityloom_util_draw_model::diagram::{Face, Layer, LayerKind, Pt, Shape};
use cityloom_util_text_model::catalogue::{KINDS, kind_key};
use cityloom_util_text_model::i18n::{Args, I18n};

use super::surface::top;
use super::tables;
use crate::street::draw::iso::calming::{Buildout, Filter, Laid};
use crate::street::draw::iso::curbside::{self, Lift};
use crate::street::draw::iso::green::{PLANTING, Patch};
use crate::street::draw::iso::order::{self, Bx};
use crate::street::draw::iso::projection::{Projection, Reach};
use crate::street::draw::iso::raised::{Strip, beside, curb_span, curb_top_mm, height_mm, inner_face, strip_box};
use crate::street::draw::iso::taper::Draw;

/// A face of a piece: a quadrilateral given by its corners, in the tint of the kind `kind`, or of a curb when there is
/// none, with the hatch `hatch` over it.
fn plane(corners: [(f64, f64, f64); 4], kind: Option<&str>, face: Face, hatch: &str) -> Shape {
    let name = match face {
        Face::Top => "top",
        Face::Front => "front",
        Face::Side => "side",
        Face::Ramp => "ramp",
    };
    Shape::Plane {
        pts: corners.map(|(x, y, z)| Pt::new(x, y, z)).to_vec(),
        class: match kind {
            Some(k) => format!("iso-{name} k-{k}"),
            None => "iso-curb".to_string(),
        },
        face,
        labelled: kind.is_none(),
        hatch: Some(hatch.to_string()),
    }
}

/// The piece at `i` as a strip of kind `id` and material `m` over `along` of the reach: its front, the side face the eye
/// sees where the piece beside it is lower, and its top. `edge` gives the piece's edges across where a transition moves
/// them.
fn slab(p: &Projection, segs: &[SegView], i: usize, id: &str, m: &str, along: (f64, f64), edge: Option<&dyn Fn(f64) -> (f64, f64)>) -> Vec<Shape> {
    let s = &segs[i];
    let (n, l) = along;
    let (x0, x1) = edge.map_or((s.x_mm as f64, (s.x_mm + s.width_mm) as f64), |e| e(n));
    let h = p.drawn_mm(height_mm(id));
    let hatch = format!("h-{id}");
    let mut out = Vec::new();
    if h > 0.0 {
        out.push(plane([(x0, 0.0, n), (x1, 0.0, n), (x1, h, n), (x0, h, n)], Some(id), Face::Front, &hatch));
        if let Some(right) = inner_face(p, x0, x1) {
            let (far_x0, far_x1) = edge.map_or((x0, x1), |e| e(l));
            let (x, xl, low) = if right { (x1, far_x1, beside(p, segs, i, right)) } else { (x0, far_x0, beside(p, segs, i, right)) };
            if low < h {
                out.push(plane([(x, low, n), (xl, low, l), (xl, h, l), (x, h, n)], Some(id), Face::Side, &hatch));
            }
        }
    }
    let sub = p.over(Reach { near: n, far: l });
    match edge {
        Some(edge) => out.extend(top(&sub, id, m, h, edge, false)),
        None => out.extend(top(&sub, id, m, h, &|_| (x0, x1), true)),
    }
    out
}

/// The curb of the piece at `i` along one edge (`right`): a stripe on the piece's top when as high as it, else a block
/// with its own front, side and top.
fn curb(p: &Projection, segs: &[SegView], i: usize, right: bool) -> Vec<Shape> {
    let s = &segs[i];
    let Some(c) = s.curb else { return Vec::new() };
    let id = KINDS[s.kind].id;
    let (h, n, l) = (p.drawn_mm(height_mm(id)), p.reach.near, p.reach.far);
    let top = curb_top_mm(p, c, id);
    let (x0, x1) = curb_span(s, c, right);
    let hatch = format!("c-{c}");
    let mut out = Vec::new();
    if top > h {
        out.push(plane([(x0, 0.0, n), (x1, 0.0, n), (x1, top, n), (x0, top, n)], None, Face::Front, &hatch));
        if let Some(face_right) = inner_face(p, x0, x1) {
            // A block's face on the piece's own side stands on the piece; its other face stands on what is beside it.
            let (x, low) = (if face_right { x1 } else { x0 }, if face_right == right { beside(p, segs, i, right) } else { h });
            out.push(plane([(x, low, n), (x, low, l), (x, top, l), (x, top, n)], None, Face::Side, &hatch));
        }
    }
    out.push(plane([(x0, top, n), (x1, top, n), (x1, top, l), (x0, top, l)], None, Face::Top, &hatch));
    out
}

fn group(class: &str, uid: Option<u32>, name: String, shapes: Vec<Shape>) -> Shape {
    Shape::Group { class: class.into(), uid, data: None, hidden: false, title: Some(name), shapes }
}

/// A strip of the street as a group of its own with the piece's name for hovering: its slab, or one of its curbs. A
/// piece of the section across the boundary (`across`) carries no uid.
fn strip(p: &Projection, segs: &[SegView], i18n: &I18n, (_, i, edge): Strip, across: bool) -> Shape {
    let s = &segs[i];
    let name = i18n.tr(&kind_key(KINDS[s.kind].id), &Args::new());
    let shapes = match edge {
        None => slab(p, segs, i, KINDS[s.kind].id, s.material, (p.reach.near, p.reach.far), None),
        Some(right) => curb(p, segs, i, right),
    };
    group(if across { "iso-piece iso-across" } else { "iso-piece" }, if across { None } else { Some(s.uid) }, name, shapes)
}

/// A curbside use lifted into a strip of its own, hovered by its name; on a tapering piece it follows the piece's edges.
fn lift(p: &Projection, segs: &[SegView], i18n: &I18n, l: &Lift, taper: Option<&Draw>) -> Shape {
    let name = i18n.tr(l.name_key, &Args::new());
    let edge = curbside::edges(segs, l, p, taper);
    let shapes = slab(p, segs, l.piece, KINDS[l.kind].id, l.material, l.along, edge.as_ref().map(|e| e as &dyn Fn(f64) -> (f64, f64)));
    group("iso-piece", Some(segs[l.piece].uid), name, shapes)
}

/// A green element's patch of ground as a group of its own, hovered by the element's name: a tree's pit, a bed's slab
/// (front, the side the eye sees, top) or a rain garden's or bioswale's flush top with its outline.
fn patch(p: &Projection, i18n: &I18n, g: &Patch) -> Shape {
    let name = i18n.tr(g.kind.name_key(), &Args::new());
    let (x0, x1) = g.across;
    let (n, l) = g.along;
    let sub = p.over(Reach { near: n, far: l });
    let (base, top_y) = (g.base, g.base + g.rise);
    let shapes = match g.kind {
        GreenKind::Tree => top(&sub, PLANTING, "trees", base, &|_| (x0, x1), true),
        GreenKind::Bed => {
            let hatch = format!("h-{PLANTING}");
            let mut out = vec![plane([(x0, base, n), (x1, base, n), (x1, top_y, n), (x0, top_y, n)], Some(PLANTING), Face::Front, &hatch)];
            if let Some(right) = inner_face(&sub, x0, x1) {
                let x = if right { x1 } else { x0 };
                out.push(plane([(x, base, n), (x, base, l), (x, top_y, l), (x, top_y, n)], Some(PLANTING), Face::Side, &hatch));
            }
            out.extend(top(&sub, PLANTING, "planted", top_y, &|_| (x0, x1), true));
            out
        }
        GreenKind::RainGarden | GreenKind::Bioswale => {
            let mut out = top(&sub, PLANTING, "rain_garden", base, &|_| (x0, x1), true);
            out.push(Shape::Polygon {
                pts: [(x0, n), (x1, n), (x1, l), (x0, l)].iter().map(|&(x, z)| Pt::new(x, base, z)).collect(),
                class: "iso-green-edge".into(),
                face: None,
                texture: None,
            });
            out
        }
    };
    group("iso-green", None, name, shapes)
}

/// A chicane's build-out as a group of its own, hovered by the chicane's name: a block of planting reaching into the roadway
/// from its curb, drawn as a bed is (front, the side the eye sees, top).
fn buildout(p: &Projection, segs: &[SegView], i18n: &I18n, laid: &Laid, b: &Buildout) -> Shape {
    let name = i18n.tr("calming-kind-chicane", &Args::new());
    let (x0, x1) = laid.buildout_across(segs, b);
    let (n, l) = b.along;
    let sub = p.over(Reach { near: n, far: l });
    let top_y = Buildout::height(p);
    let hatch = format!("h-{PLANTING}");
    let mut shapes = vec![plane([(x0, 0.0, n), (x1, 0.0, n), (x1, top_y, n), (x0, top_y, n)], Some(PLANTING), Face::Front, &hatch)];
    if let Some(right) = inner_face(&sub, x0, x1) {
        let x = if right { x1 } else { x0 };
        shapes.push(plane([(x, 0.0, n), (x, 0.0, l), (x, top_y, l), (x, top_y, n)], Some(PLANTING), Face::Side, &hatch));
    }
    shapes.extend(top(&sub, PLANTING, "planted", top_y, &|_| (x0, x1), true));
    group("iso-chicane", None, name, shapes)
}

/// A modal filter as a group of its own, hovered by its name: a planter-high block across the motor pieces, drawn as a
/// chicane's build-out is (front, the side the eye sees, top). Nothing where the section has no motor piece.
fn filter(p: &Projection, segs: &[SegView], i18n: &I18n, laid: &Laid, f: &Filter) -> Shape {
    let name = i18n.tr("calming-kind-modal-filter", &Args::new());
    let mut shapes = Vec::new();
    if let Some((x0, x1)) = laid.filter_across(segs) {
        let (n, l) = f.along;
        let sub = p.over(Reach { near: n, far: l });
        let top_y = Filter::height(p);
        let hatch = format!("h-{PLANTING}");
        shapes.push(plane([(x0, 0.0, n), (x1, 0.0, n), (x1, top_y, n), (x0, top_y, n)], Some(PLANTING), Face::Front, &hatch));
        if let Some(right) = inner_face(&sub, x0, x1) {
            let x = if right { x1 } else { x0 };
            shapes.push(plane([(x, 0.0, n), (x, 0.0, l), (x, top_y, l), (x, top_y, n)], Some(PLANTING), Face::Side, &hatch));
        }
        shapes.extend(top(&sub, PLANTING, "planted", top_y, &|_| (x0, x1), true));
    }
    group("iso-filter", None, name, shapes)
}

/// The strips `standing` above the roadway, the curbside uses `lifted` into strips and the green patches, in the order
/// they are painted in among themselves (`order::paint_order`): a strip nearer the middle of the street covers the one
/// beyond it. The raised tables `laid` are each a group of their own ordered among the strips as a box over the roadway.
#[allow(clippy::too_many_arguments)]
pub(in crate::street::draw::iso) fn raised(
    p: &Projection,
    segs: &[SegView],
    i18n: &I18n,
    standing: &[Strip],
    lifted: &[Lift],
    patches: &[Patch],
    across: bool,
    taper: Option<&Draw>,
    laid: &Laid,
) -> Layer {
    let boxes: Vec<(Bx, bool)> = standing
        .iter()
        .map(|&s| (strip_box(segs, s, p.reach), true))
        .chain(lifted.iter().map(|l| (curbside::lift_box(segs, l, p, taper), false)))
        .chain(patches.iter().map(|g| (g.bounds(), false)))
        .chain(laid.tables.iter().map(|t| (laid.bx(p, segs, t), false)))
        .chain(laid.buildouts.iter().map(|b| (laid.buildout_bx(p, segs, b), false)))
        .chain(laid.filters.iter().map(|f| (laid.filter_bx(p, segs, f), false)))
        .collect();
    let lifts = standing.len() + lifted.len();
    let greens = lifts + patches.len();
    let tables_end = greens + laid.tables.len();
    let buildouts_end = tables_end + laid.buildouts.len();
    let shapes = order::paint_order(&boxes, p.centre_mm, p.eye)
        .into_iter()
        .map(|k| match standing.get(k) {
            Some(&s) => strip(p, segs, i18n, s, across),
            None if k < lifts => lift(p, segs, i18n, &lifted[k - standing.len()], taper),
            None if k < greens => patch(p, i18n, &patches[k - lifts]),
            None if k < tables_end => tables::table(p, segs, i18n, laid, &laid.tables[k - greens]),
            None if k < buildouts_end => buildout(p, segs, i18n, laid, &laid.buildouts[k - tables_end]),
            None => filter(p, segs, i18n, laid, &laid.filters[k - buildouts_end]),
        })
        .collect();
    Layer { kind: LayerKind::Raised, shapes }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::street::draw::iso::raised::strips;
    use crate::street::draw::iso::scene::testing::each_run;
    use crate::street::draw::iso::surface::split;
    use crate::street::draw::iso::testing::en;
    use crate::street::model::UseExt;

    #[test]
    fn the_raised_layer_holds_a_group_per_standing_strip_and_per_lifted_use() {
        let i18n = en();
        let (mut runs, mut lifts) = (0, 0);
        each_run(|name, p, segs, across, draw, shown| {
            let (_, standing) = split(strips(segs, p));
            let lifted = curbside::lifted(shown);
            lifts += lifted.len();
            let layer = raised(p, segs, &i18n, &standing, &lifted, &[], across, draw, &Laid::default());
            assert_eq!(layer.kind, LayerKind::Raised, "{name}");
            assert_eq!(layer.shapes.len(), standing.len() + lifted.len(), "{name}");
            assert!(layer.shapes.iter().all(|s| matches!(s, Shape::Group { title: Some(_), .. })), "{name}: every strip is named for hovering");
            runs += 1;
        });
        assert!(runs >= 30, "{runs} runs");
        assert!(lifts > 0, "no sample lifts a use");
    }

    #[test]
    fn a_joint_with_a_taper_draws_the_taper_in_the_host_sections_raised_layer_as_before() {
        use crate::street::draw::iso::span_mm;
        use crate::street::draw::iso::testing::{joined, joined_from_last};
        use crate::street::model::Use;
        use cityloom_util_draw_model::diagram::render::layer_markup;
        use cityloom_util_text_model::catalogue::kind_index;
        let i18n = en();
        let mut tapered = 0;
        for v in [joined(true, 0), joined(true, 1), joined_from_last(true, 0), joined_from_last(true, 1)] {
            let j = v.zones.joint.as_ref().expect("a joint");
            let t = j.taper.as_ref().expect("a transition");
            let l = crate::street::draw::iso::projection::STRETCH_MM;
            let (near, far) = (Reach { near: 0.0, far: l / 2.0 }, Reach { near: l / 2.0, far: l });
            let (own, across) = if j.far { (near, far) } else { (far, near) };
            // The host's run holds the transition: the selected zone's when it is the host, else the neighbour's.
            let (segs, reach, is_across, draw) = if t.host_is_selected {
                (&v.segments, own, false, Draw::new(&t.changes, j.far))
            } else {
                (&j.segments, across, true, Draw::new(&t.changes, !j.far))
            };
            let p = Projection::fit(1050.0, span_mm(&v)).over(reach);
            let i = segs.iter().position(|s| draw.shape_of(s).is_some()).expect("a piece that tapers");
            let on = curbside::Over {
                piece: i,
                along: (reach.near + 1_000.0, reach.far - 1_000.0),
                raised: true,
                kind: kind_index("planting").unwrap(),
                material: "grass",
                name_key: Use::Planting.name_key(),
            };
            let (_, standing) = split(strips(segs, &p));
            let lifted = curbside::lifted(&[on]);
            let layer = raised(&p, segs, &i18n, &standing, &lifted, &[], is_across, Some(&draw), &Laid::default());
            // The lifted strip follows the tapering piece: without the transition it is drawn differently.
            let plain = layer_markup(&raised(&p, segs, &i18n, &standing, &lifted, &[], is_across, None, &Laid::default()), &p);
            assert_ne!(layer_markup(&layer, &p), plain);
            tapered += 1;
        }
        assert_eq!(tapered, 4);
    }
}
