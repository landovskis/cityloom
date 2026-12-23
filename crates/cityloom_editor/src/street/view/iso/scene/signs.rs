//! The signs layer as shapes: the signs of the stops the run shows.

use crate::shared::diagram::{Layer, LayerKind};
use crate::street::model::{SegView, ShownStop};

use crate::street::view::iso::projection::Projection;
use crate::street::view::iso::stops;

/// The signs of the run `segs`, over everything but the outline.
pub(in crate::street::view::iso) fn signs(segs: &[SegView], shown: &[ShownStop], p: &Projection) -> Layer {
    Layer { kind: LayerKind::Signs, shapes: stops::signs(segs, shown, p) }
}
