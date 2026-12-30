//! The signs layer as shapes: the stop signs of the 2.5D, symbols painted over everything but the outline.

use crate::street::draw::iso::order::Bx;
use cityloom_util_draw_model::diagram::{Layer, LayerKind, Shape};

/// The layer of `signs`; the box each takes matters only to signs painted among the objects.
pub(in crate::street::draw::iso) fn signs(signs: Vec<(Bx, Shape)>) -> Layer {
    Layer { kind: LayerKind::Signs, shapes: signs.into_iter().map(|(_, shape)| shape).collect() }
}
