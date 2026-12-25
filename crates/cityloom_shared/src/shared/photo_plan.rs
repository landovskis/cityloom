//! What is decided about photos without a browser: the sizes and qualities tried to make one small enough to keep, which
//! try is taken, and what a failed write means. The browser's side (`platform.rs`) only draws, encodes and stores.

use std::future::Future;

use crate::shared::ports::PhotoError;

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

/// The JPEG of the first of `ATTEMPTS` that `fits`, encoding them one by one and no further; `TooLarge` where none does.
pub async fn first_fit<E: Future<Output = Result<Vec<u8>, PhotoError>>>(mut encode: impl FnMut(Attempt) -> E) -> Result<Vec<u8>, PhotoError> {
    for attempt in ATTEMPTS {
        let jpeg = encode(attempt).await?;
        if fits(jpeg.len()) {
            return Ok(jpeg);
        }
    }
    Err(PhotoError::TooLarge)
}

/// Why a photo could not be written, from the name of the browser's `DOMException`.
pub fn write_error(name: Option<&str>) -> PhotoError {
    match name {
        Some("QuotaExceededError") => PhotoError::Full,
        _ => PhotoError::Unavailable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::{Ready, ready};
    use std::task::{Context, Poll, Waker};

    #[test]
    fn a_full_quota_is_full_and_any_other_failure_unavailable() {
        assert_eq!(write_error(Some("QuotaExceededError")), PhotoError::Full);
        for name in [Some("UnknownError"), Some("DataError"), None] {
            assert_eq!(write_error(name), PhotoError::Unavailable, "{name:?}");
        }
    }

    /// What `first_fit` answers, and the attempts it asked for, where the n-th encoding is `made[n]`.
    fn choose(made: &[Result<usize, PhotoError>]) -> (Result<usize, PhotoError>, Vec<Attempt>) {
        let mut asked = Vec::new();
        let encode = |attempt| -> Ready<Result<Vec<u8>, PhotoError>> {
            asked.push(attempt);
            ready(made[asked.len() - 1].map(|bytes| vec![0; bytes]))
        };
        let answer = match std::pin::pin!(first_fit(encode)).poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(answer) => answer.map(|jpeg| jpeg.len()),
            Poll::Pending => panic!("the encodings were ready"),
        };
        (answer, asked)
    }

    #[test]
    fn the_first_attempt_that_fits_is_taken_and_no_later_one_made() {
        assert_eq!(choose(&[Ok(MAX_PHOTO_BYTES)]), (Ok(MAX_PHOTO_BYTES), ATTEMPTS[..1].to_vec()));
        assert_eq!(choose(&[Ok(MAX_PHOTO_BYTES + 1), Ok(10)]), (Ok(10), ATTEMPTS[..2].to_vec()));
        let big = Ok(MAX_PHOTO_BYTES + 1);
        assert_eq!(choose(&[big, big, Ok(20)]), (Ok(20), ATTEMPTS.to_vec()));
    }

    #[test]
    fn a_photo_no_attempt_makes_fit_is_too_large_and_a_failed_encoding_ends_the_tries() {
        let big = Ok(MAX_PHOTO_BYTES + 1);
        assert_eq!(choose(&[big, big, big]), (Err(PhotoError::TooLarge), ATTEMPTS.to_vec()));
        assert_eq!(choose(&[big, Err(PhotoError::Unavailable)]), (Err(PhotoError::Unavailable), ATTEMPTS[..2].to_vec()));
    }
}
