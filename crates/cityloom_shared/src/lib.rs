// TEMPORARY: a change under every editor crate, to time presubmit.
//! What every part of the CityLoom editor uses: the crate's one module, `shared`, which the editor's crates re-export as
//! their own (`pub use cityloom_shared::shared;`), so `crate::shared::…` names it in each of them.

#![recursion_limit = "1024"]

pub mod shared;
