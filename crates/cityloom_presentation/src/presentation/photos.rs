//! A step's photos, as far as they are decided without a browser: how one is made small enough (`shared::photo_plan`,
//! which the browser's picker follows) and what it is called.

#[cfg(test)]
pub use crate::shared::photo_plan::{ATTEMPTS, Attempt, LONG_SIDE, MAX_PHOTO_BYTES, SMALL_LONG_SIDE, encode_plan, fits, scaled};

/// A new photo's id, `p-` and 12 hexadecimal digits of `random` (`Storage::random_hex`); None where it has fewer.
pub fn photo_id(random: &str) -> Option<String> {
    random.get(..12).map(|hex| format!("p-{hex}"))
}
