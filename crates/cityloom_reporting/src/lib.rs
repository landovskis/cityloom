//! The design review report, a plugin of the output kind: the crate's one module, `reporting`, which the editor re-exports
//! as its own.

#![recursion_limit = "1024"]

#[cfg(test)]
use cityloom_city::city;
#[cfg(test)]
use cityloom_junction::junction;
use cityloom_map::map;
#[cfg(test)]
use cityloom_restriction::restriction;
use cityloom_shared::shared;
#[cfg(test)]
use cityloom_standards::standards;
#[cfg(test)]
use cityloom_street::street;

pub mod reporting;
