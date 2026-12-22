//! How a chosen photo is made small enough to keep: the sizes and qualities tried, in order. Pure; the browser's
//! `PhotoPicker` (`platform.rs`) only draws and encodes what this says.

/// The long side of a photo, in pixels, is at most this.
pub const LONG_SIDE: u32 = 1600;
/// The long side of the last try.
pub const SMALL_LONG_SIDE: u32 = 1200;
/// The most bytes a photo's JPEG may be.
pub const MAX_PHOTO_BYTES: usize = 300_000;

/// One encoding of a photo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Attempt {
    pub long_side: u32,
    /// The JPEG quality, from 0 to 1.
    pub quality: f64,
}

/// The encodings tried in order, until one `fits`; a photo none makes fit is refused.
pub const ATTEMPTS: [Attempt; 3] =
    [Attempt { long_side: LONG_SIDE, quality: 0.8 }, Attempt { long_side: LONG_SIDE, quality: 0.6 }, Attempt { long_side: SMALL_LONG_SIDE, quality: 0.6 }];

/// The size to draw a `width` × `height` picture at so that neither side is over `long_side`: its own where it already
/// fits (never enlarged), else scaled to it. A side is at least one pixel.
pub fn scaled(width: u32, height: u32, long_side: u32) -> (u32, u32) {
    let longest = width.max(height);
    let side = |s: u32| {
        let s = if longest <= long_side { s } else { (f64::from(s) * f64::from(long_side) / f64::from(longest)).round() as u32 };
        s.max(1)
    };
    (side(width), side(height))
}

/// The size of the first try.
pub fn encode_plan(width: u32, height: u32) -> (u32, u32) {
    scaled(width, height, LONG_SIDE)
}

/// Whether a photo of `bytes` bytes is small enough to keep.
pub fn fits(bytes: usize) -> bool {
    bytes <= MAX_PHOTO_BYTES
}
