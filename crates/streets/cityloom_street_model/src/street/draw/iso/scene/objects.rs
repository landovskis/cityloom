//! The objects layer as shapes: what stands on the pieces (trees, shelters, posts, racks), a group per box with the faces
//! the eye sees, in the order the eye needs among themselves.

use crate::street::model::{SegView, ShownGreen, ShownInstance, ShownStop};
use cityloom_util_draw_model::diagram::{Face, Layer, LayerKind, Pt, Shape};

use crate::street::draw::iso::curbside;
use crate::street::draw::iso::green;
use crate::street::draw::iso::order::{self, Bx};
use crate::street::draw::iso::projection::Projection;
use crate::street::draw::iso::raised::inner_face;
use crate::street::draw::iso::solids::{Block, Solid, blocks_among};
use crate::street::draw::iso::stops;

fn face(corners: [(f64, f64, f64); 4], class: &str, face: Face) -> Shape {
    Shape::Plane { pts: corners.map(|(x, y, z)| Pt::new(x, y, z)).to_vec(), class: class.into(), face, labelled: false, hatch: None }
}

/// How many corners a round crown is drawn with.
const CROWN_CORNERS: usize = 48;

/// A tree's crown as a person sees it: the round shape its box holds, facing the eye at the middle of the box.
fn crown(b: &Block) -> Shape {
    let ((x0, x1), (y0, y1), z) = (b.x, b.y, (b.z.0 + b.z.1) / 2.0);
    let ((cx, rx), (cy, ry)) = (((x0 + x1) / 2.0, (x1 - x0) / 2.0), ((y0 + y1) / 2.0, (y1 - y0) / 2.0));
    let corner = |i: usize| {
        let (sin, cos) = (std::f64::consts::TAU * i as f64 / CROWN_CORNERS as f64).sin_cos();
        Pt::new(cx + rx * cos, cy + ry * sin, z)
    };
    Shape::Plane { pts: (0..CROWN_CORNERS).map(corner).collect(), class: "o-front".into(), face: Face::Front, labelled: false, hatch: None }
}

/// A box's faces the eye sees: its front, its side on the middle of the street's side (none when it is over the eye)
/// and its top, unless the eye is under it. A lifelike picture draws a tree's crown round.
pub(in crate::street::draw::iso) fn block(p: &Projection, b: &Block) -> Shape {
    let ((x0, x1), (y0, y1), (z0, z1)) = (b.x, b.y, b.z);
    let group = |shapes| Shape::Group { class: format!("iso-solid s-{}", b.solid.name()), uid: None, data: None, hidden: false, title: None, shapes };
    if p.eye.lifelike && b.solid == Solid::Crown {
        return group(vec![crown(b)]);
    }
    let mut shapes = vec![face([(x0, y0, z0), (x1, y0, z0), (x1, y1, z0), (x0, y1, z0)], "o-front", Face::Front)];
    if let Some(right) = inner_face(p, x0, x1) {
        let x = if right { x1 } else { x0 };
        shapes.push(face([(x, y0, z0), (x, y0, z1), (x, y1, z1), (x, y1, z0)], "o-side", Face::Side));
    }
    if y1 < p.eye.up {
        shapes.push(face([(x0, y1, z0), (x1, y1, z0), (x1, y1, z1), (x0, y1, z1)], "o-top", Face::Top));
    }
    group(shapes)
}

/// The boxes that stand on the pieces, on the shown curbside uses, on the shown stops and on the shown trees, in the
/// order they are painted in among themselves (`order::paint_order`): a crown nearer the middle of the street covers a
/// shelter beyond it. `signs` are painted among them, each with the box it takes. The automatic trees of a strip are left out where an explicit tree stands.
pub(in crate::street::draw::iso) fn objects(
    p: &Projection,
    segs: &[SegView],
    uses: &[ShownInstance],
    stops: &[ShownStop],
    trees: &[ShownGreen],
    signs: Vec<(Bx, Shape)>,
) -> Layer {
    let on_pieces = (0..segs.len()).flat_map(|i| {
        blocks_among(segs, i, p, &green::tree_stands(segs, trees, i, p)).into_iter().filter(move |b| b.solid != Solid::Post || !stops::crosses(stops, i, b.z))
    });
    let solids = on_pieces
        .chain(curbside::blocks(segs, uses, p))
        .chain(stops::blocks(segs, stops, p))
        .chain(green::blocks(segs, trees, p))
        .map(|b| (b.bounds(), block(p, &b)));
    let mut things: Vec<(Bx, Shape)> = solids.chain(signs).collect();
    let far = |b: &Bx| b.distance_from_eye(p.centre_mm, p.eye);
    things.sort_by(|(a, _), (b, _)| far(b).total_cmp(&far(a)).then(a.y.0.total_cmp(&b.y.0)));
    let boxes: Vec<(Bx, bool)> = things.iter().map(|(b, _)| (*b, false)).collect();
    let mut shapes: Vec<Option<Shape>> = things.into_iter().map(|(_, s)| Some(s)).collect();
    let painted = order::paint_order(&boxes, p.centre_mm, p.eye).into_iter().filter_map(|k| shapes[k].take()).collect();
    Layer { kind: LayerKind::Objects, shapes: painted }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::street::draw::iso::scene::testing::each_object_run;
    use crate::street::draw::iso::solids::{Solid, blocks};
    use cityloom_util_draw_model::diagram::render::layer_markup;

    #[test]
    fn the_objects_layer_holds_one_group_per_box_of_every_kind_on_every_sample() {
        let (mut runs, mut with) = (0, std::collections::BTreeSet::new());
        each_object_run(|name, p, segs, uses, stops| {
            let layer = objects(p, segs, uses, stops, &[], Vec::new());
            assert_eq!(layer.kind, LayerKind::Objects, "{name}");
            let m = layer_markup(&layer, p);
            assert_eq!(m.matches("<g class=\"iso-solid ").count(), layer.shapes.len(), "{name}");
            assert!(!m.contains("iso-piece"), "{name}");
            for s in ["trunk", "crown", "shelter", "post"] {
                if m.contains(&format!("iso-solid s-{s}\"")) {
                    with.insert(s);
                }
            }
            runs += 1;
        });
        assert!(runs >= 40, "{runs} runs");
        assert_eq!(with.len(), 4, "every kind of solid is exercised: {with:?}");
    }

    #[test]
    fn a_far_lower_object_is_painted_over_a_nearer_taller_strip() {
        // The spec's accepted exception: objects are a layer over every raised strip, so a post beyond a median that
        // stands nearer the middle of the street and higher is still painted over it. Checked on the real assembly.
        use crate::street::draw::iso::iso_svg;
        use crate::street::draw::iso::projection::Reach;
        use crate::street::draw::iso::projection::drawn_mm;
        use crate::street::draw::iso::raised::height_mm;
        use crate::street::draw::iso::testing::en;
        use crate::street::model::Editor;
        use cityloom_util_text_model::catalogue::kind_index;
        let mut e = Editor::new(0);
        let bike = e.add(kind_index("bike").unwrap(), 1);
        let median = e.add(kind_index("median").unwrap(), 3);
        let v = e.view();
        let p = Projection::fit(1050.0, v.row_mm.max(v.total_mm)).over(Reach::STRETCH);
        let seg = |uid| v.segments.iter().position(|s| s.uid == uid).unwrap();
        let (bi, mi) = (seg(bike), seg(median));
        let m = &v.segments[mi];
        let (m_x0, m_top) = (m.x_mm as f64, drawn_mm(height_mm("median")));
        assert!(m_x0 < p.centre_mm, "the median is left of the eye");
        let post = blocks(&v.segments, bi, &p).into_iter().find(|b| b.solid == Solid::Post).expect("the bike lane has posts");
        assert!(post.x.1 <= m_x0, "the post is farther from the middle of the street than the median");
        assert!(post.y.0 < m_top, "the post stands lower than the median's top");
        let svg = crate::street::draw::iso::testing::seen(&iso_svg(&v, &en(), 1050.0).markup);
        let median_last = svg.rfind(&format!("data-uid=\"{median}\"")).unwrap();
        let post_first = svg.find("iso-solid s-post").unwrap();
        assert!(post_first > median_last, "every post is painted after every raised strip");
    }
}
