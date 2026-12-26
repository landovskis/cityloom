//! Area restrictions, the crate's one module, `restriction`, which the editor's crates over it re-export as their own.

#![recursion_limit = "1024"]

use cityloom_city::city;
use cityloom_shared::shared;
use cityloom_street::street;
use cityloom_sync::sync;

pub mod restriction;
