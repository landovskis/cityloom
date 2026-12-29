//! The design review report, a plugin of the output kind: the crate's one module, `reporting`, which the editor re-exports
//! as its own.

#![recursion_limit = "1024"]

use cityloom_city::city;
use cityloom_junction::junction;
use cityloom_map::map;
use cityloom_restriction::restriction;
use cityloom_shared::shared;
use cityloom_standards::standards;
use cityloom_street::street;

pub mod reporting;
