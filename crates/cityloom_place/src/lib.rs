//! A place and the roads in it, the crate's one module, `place`, which the editor's crates over it re-export as their own.

#![recursion_limit = "1024"]

use cityloom_city::city;
use cityloom_shared::shared;

pub mod place;
