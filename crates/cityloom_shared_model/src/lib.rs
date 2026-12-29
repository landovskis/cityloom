//! What every part of the CityLoom editor uses and runs without a browser: the module `shared`, which `cityloom_shared`
//! re-exports as its own, so `crate::shared::…` names it in every editor crate.

pub mod shared {
    pub mod area;
    pub mod atlas;
    pub mod catalogue;
    pub mod claims;
    #[cfg(any(test, feature = "testing"))]
    pub mod contrast;
    pub mod diagram;
    pub mod ends;
    pub mod flat;
    pub mod goal_terms;
    pub mod i18n;
    pub mod iso;
    pub mod keeper;
    pub mod keys;
    pub mod photo_plan;
    pub mod place_facts;
    pub mod ports;
    pub mod presents;
    pub mod project_id;
    pub mod provenance;
    pub mod said;
    pub mod scenario_terms;
    pub mod scoped;
    pub mod search;
    pub mod shortcut;
    pub mod sources;
    pub mod symbols;
    pub mod tiles;
    pub mod time;
    pub mod units;
    #[cfg(any(test, feature = "testing"))]
    pub mod word_testing;

    /// The part of `shared::testing` that needs no browser.
    #[cfg(any(test, feature = "testing"))]
    pub mod testing {
        pub use super::word_testing::*;
    }
}
