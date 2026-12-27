//! The transit facts of a project's area, the crate's one module, `transit`, which the editor's crates over it
//! re-export as their own.

#![recursion_limit = "1024"]

use cityloom_city::city;
use cityloom_shared::shared;

pub mod transit;
