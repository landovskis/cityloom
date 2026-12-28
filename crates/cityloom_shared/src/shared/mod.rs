//! What every slice uses: the catalogue and its units, the ports a view-model
//! reaches the browser through (and the browser's side of them), the reactive
//! core a view-model is built on, and the helpers a view binds with.

pub mod area;
pub mod atlas;
pub mod bind;
pub mod catalogue;
pub mod check_fold;
pub mod claims;
pub mod claims_page;
pub mod claims_view;
#[cfg(target_arch = "wasm32")]
pub mod column_room;
pub mod compare;
pub mod compare_view;
#[cfg(any(test, feature = "testing"))]
pub mod contrast;
pub mod core;
pub mod diagram;
pub mod ends;
pub mod eye_view;
pub mod flat;
pub mod focus;
pub mod goals;
pub mod goals_view;
pub mod i18n;
pub mod iso;
pub mod keeper;
pub mod keys;
pub mod live;
pub mod locked;
pub mod offline;
pub mod photo_plan;
pub mod place_facts;
pub mod platform;
pub mod ports;
pub mod project_id;
pub mod provenance;
pub mod random;
pub mod said;
pub mod scenarios;
pub mod scenarios_view;
pub mod scoped;
pub mod search;
pub mod shortcut;
pub mod sources;
pub mod sources_view;
pub mod store;
pub mod symbols;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
pub mod tick;
pub mod tiles;
pub mod time;
pub mod units;

/// `v` as the JSON a page script reads.
pub fn json<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_string(v).expect("view serialises")
}
