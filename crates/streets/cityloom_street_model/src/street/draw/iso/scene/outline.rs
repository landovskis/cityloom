//! The outline of the selected piece as shapes: a dark casing under a light line, round everything drawn for it.

use crate::street::model::SegView;
use crate::street::model::pieces::curb_edges;
use cityloom_util_draw_model::diagram::{Layer, LayerKind, Pt, Shape};
use cityloom_util_text_model::catalogue::KINDS;

use crate::street::draw::iso::projection::Projection;
use crate::street::draw::iso::raised::{beside, curb_top_mm, height_mm, inner_face};

/// The outline of the selected piece at `i`, as one shape round everything drawn for it (its strip and its curbs): its
/// near face, the side the eye sees where there is one, and its top, at the height of its highest part. `p` is the
/// projection over the selected run's reach.
pub(in crate::street::draw::iso) fn outline(p: &Projection, segs: &[SegView], i: usize) -> Layer {
    let pts = silhouette(p, segs, i);
    // A dark casing under the light line: one of the two is seen on any material, in either theme.
    let line = |class: &str| Shape::Polygon { pts: pts.clone(), class: class.into(), face: None, texture: None };
    Layer { kind: LayerKind::Outline, shapes: vec![line("iso-sel-casing"), line("iso-sel")] }
}

/// The corners round everything drawn for the piece at `i` (see `outline`), which the press targets share.
pub(in crate::street::draw::iso) fn silhouette(p: &Projection, segs: &[SegView], i: usize) -> Vec<Pt> {
    let s = &segs[i];
    let id = KINDS[s.kind].id;
    let top = s.curb.filter(|_| !curb_edges(segs, i).is_empty()).map_or(p.drawn_mm(height_mm(id)), |c| curb_top_mm(p, c, id));
    let (x0, x1, l) = (s.x_mm as f64, (s.x_mm + s.width_mm) as f64, p.reach.far);
    let n = p.reach.near;
    let corners = match inner_face(p, x0, x1) {
        // Left of the eye: its right face is seen, so the outline climbs it and comes back along the top.
        Some(true) => {
            let low = beside(p, segs, i, true).min(top);
            vec![(x0, 0.0, n), (x1, 0.0, n), (x1, low, n), (x1, low, l), (x1, top, l), (x0, top, l), (x0, top, n)]
        }
        Some(false) => {
            let low = beside(p, segs, i, false).min(top);
            vec![(x1, 0.0, n), (x0, 0.0, n), (x0, low, n), (x0, low, l), (x0, top, l), (x1, top, l), (x1, top, n)]
        }
        None => vec![(x0, 0.0, n), (x1, 0.0, n), (x1, top, n), (x1, top, l), (x0, top, l), (x0, top, n)],
    };
    corners.into_iter().map(|(x, y, z)| Pt::new(x, y, z)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::street::model::Editor;
    use cityloom_util_text_model::catalogue::kind_index;

    #[test]
    fn the_outline_of_a_bike_lane_behind_a_buffer_reaches_the_top_of_its_curb() {
        let mut e = Editor::new(0);
        let bike = e.add(kind_index("bike").unwrap(), 1);
        e.add(kind_index("buffer").unwrap(), 2);
        let highest = |e: &Editor| {
            let v = e.view();
            let p = Projection::fit(1050.0, v.row_mm.max(v.total_mm));
            let curb = v.segments[1].curb.map(|c| curb_top_mm(&p, c, "bike"));
            (silhouette(&p, &v.segments, 1).iter().map(|q| q.y).fold(0.0, f64::max), curb)
        };
        let (top, curb) = highest(&e);
        assert_eq!(Some(top), curb);
        assert!(top > 0.0);
        assert!(e.set_curb(bike, None));
        assert_eq!(highest(&e), (0.0, None));
    }
}
