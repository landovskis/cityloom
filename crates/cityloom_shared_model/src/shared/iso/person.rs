//! The picture a person standing in the street sees (CLM-114): its size, the height of their eyes and how wide they look,
//! the same for the street's eye-level view and the junction's, with the sky and the ground both are drawn over.

use crate::shared::diagram::Shape;
use crate::shared::iso::format::f1;

/// The picture's size, in pixels of the drawing.
pub const WIDTH: f64 = 800.0;
pub const HEIGHT: f64 = 500.0;
/// A person's eyes above what they stand on, how high the sidewalk they stand on is, and so their eyes above the roadway, in
/// millimetres.
const PERSON_MM: f64 = 1_600.0;
pub const SIDEWALK_MM: f64 = 150.0;
pub const EYE_MM: f64 = PERSON_MM + SIDEWALK_MM;
/// How many pixels a thing as wide as it is far takes: the picture spans 60 degrees across.
pub const FOCAL_PX: f64 = WIDTH * 0.866;
/// Where the horizon lies, as a share of the height from the top.
pub const HORIZON: f64 = 0.45;
/// Where what is looked straight at lies, as a share of the width from the side with less to see: the picture reaches
/// further to the other, as a shift lens's does, which keeps what is level across the view level.
pub const VANISH: f64 = 0.35;

/// The sky down to the horizon and the bare ground up to it, for a picture whose ground is not drawn as a surface.
pub fn sky_and_ground() -> Vec<Shape> {
    let band = |class: &str, y: f64, height: f64| Shape::Elem {
        tag: "rect",
        class: class.into(),
        attrs: format!(" x=\"0\" y=\"{}\" width=\"{}\" height=\"{}\"", f1(y), f1(WIDTH), f1(height)),
        shapes: Vec::new(),
    };
    vec![band("eye-sky", 0.0, HEIGHT * HORIZON), band("iso-ground", HEIGHT * HORIZON, HEIGHT * (1.0 - HORIZON))]
}
