//! The guards: tests about the code of the editor's crates, which they read as it is written (`guard_sources`). Nothing
//! is built from this crate, and nothing depends on it.

#[cfg(test)]
use cityloom_junction_model::junction;
#[cfg(test)]
use cityloom_shared_model::shared;
#[cfg(test)]
use cityloom_standards_model::standards;
#[cfg(test)]
use cityloom_street_model::street;

#[cfg(test)]
mod layer_guard;

#[cfg(test)]
mod figures_guard;

#[cfg(test)]
mod guard_sources;

#[cfg(test)]
mod i18n_guard;

#[cfg(test)]
mod layout_guard;

#[cfg(test)]
mod plugin_guard;

#[cfg(test)]
mod ui_guard;
