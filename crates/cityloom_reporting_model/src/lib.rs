//! The design review report without a browser: what it is made of, and the building of it from stored documents, in
//! the module `reporting`, which `cityloom_reporting` re-exports.

#![recursion_limit = "1024"]

use cityloom_city_model::city;
use cityloom_junction_model::junction;
use cityloom_map_model::map;
use cityloom_restriction_model::restriction;
use cityloom_shared_model::shared;
use cityloom_standards_model::standards;
use cityloom_street_model::street;

pub mod reporting {
    pub mod from_documents;
    pub mod report;
    pub mod review;
    mod words;

    pub use words::RESOURCES;
}
