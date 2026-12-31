//! The junction page's views: the Leptos components, and the pure renderers that draw the junction as SVG.

pub mod compare;
pub mod drawing;
pub mod eye;
pub mod inspector;
pub mod notes;
pub mod notes_tray;
pub mod page;
pub mod signal_folds;
#[cfg(test)]
pub(in crate::junction) mod tests;
pub mod transit_view;
pub mod turns;
