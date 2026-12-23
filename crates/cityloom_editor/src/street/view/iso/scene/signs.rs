//! The signs layer as shapes: the stop signs of the 2.5D, symbols painted over everything but the outline.

use crate::shared::diagram::{Layer, LayerKind, Shape};
use crate::street::view::iso::order::Bx;

/// The layer of `signs`; the box each takes matters only to signs painted among the objects.
pub(in crate::street::view::iso) fn signs(signs: Vec<(Bx, Shape)>) -> Layer {
    Layer { kind: LayerKind::Signs, shapes: signs.into_iter().map(|(_, shape)| shape).collect() }
}
