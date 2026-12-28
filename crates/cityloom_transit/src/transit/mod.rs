//! Which buses use the streets and junctions of a project's area, how often and since when.

pub mod model;
mod on_place;
mod store;
mod vm;

#[cfg(test)]
mod tests;

pub use on_place::PlaceOnCity;
pub use store::TRANSIT_KEY;
pub use vm::TransitVm;

use crate::shared::i18n::Resources;

/// What the slice says, in both languages.
pub const RESOURCES: Resources = Resources { en: include_str!("i18n/en.ftl"), fr: include_str!("i18n/fr.ftl") };
