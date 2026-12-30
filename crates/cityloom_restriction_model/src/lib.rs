//! Area restrictions without a browser: the rule over an outline and its document, in the module `restriction`, which
//! `cityloom_restriction` re-exports.

#![recursion_limit = "1024"]

use cityloom_city_model::city;
use cityloom_shared_model::shared;
use cityloom_storage_model::sync;
use cityloom_street_model::street;

pub mod restriction {
    #[cfg(any(test, feature = "testing"))]
    pub mod fixtures;
    pub mod model;
    pub mod records;
    pub mod store;
    mod words;

    pub use words::RESOURCES;
}
