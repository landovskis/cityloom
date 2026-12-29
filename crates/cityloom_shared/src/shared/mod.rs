//! What every slice uses: the catalogue and its units, the ports a view-model
//! reaches the browser through (and the browser's side of them), the reactive
//! core a view-model is built on, and the helpers a view binds with.

pub use cityloom_shared_model::shared::{
    area, atlas, catalogue, diagram, ends, flat, goal_terms, i18n, iso, keeper, keys, photo_plan, place_facts, ports, presents, project_id, said,
    scenario_terms, scoped, search, shortcut, sources, symbols, tiles, time, units,
};
pub mod bind;
pub mod check_fold;
pub mod claims_page;
pub mod claims_view;
#[cfg(target_arch = "wasm32")]
pub mod column_room;
pub mod compare;
pub mod compare_view;
#[cfg(any(test, feature = "testing"))]
pub use cityloom_shared_model::shared::contrast;
pub mod core;
pub mod eye_view;
pub mod focus;
pub mod goals;
pub mod goals_view;
pub mod live;
pub mod locked;
pub mod offline;
pub mod platform;
pub mod provenance_view;
pub mod random;
pub mod scenarios;
pub mod scenarios_view;
pub mod sources_view;
pub mod store;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
pub mod tick;
#[cfg(test)]
mod vendored_guard;

/// What a street or a junction claims to do better, and the port of the panel that shows it.
pub mod claims {
    pub use super::claims_page::ClaimsHost;
    pub use cityloom_shared_model::shared::claims::*;
}

/// Where a street or a junction came from, and its links.
pub mod provenance {
    pub use super::provenance_view::Sources;
    pub use cityloom_shared_model::shared::provenance::*;
}

/// `v` as the JSON a page script reads.
pub fn json<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_string(v).expect("view serialises")
}
