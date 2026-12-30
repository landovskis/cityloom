//! The city without a browser: its network, what the editors keep in it and how it is kept in storage, in the module
//! `city`, which `cityloom_city` re-exports.

#![recursion_limit = "1024"]

use cityloom_junction_model::junction;
use cityloom_shared_model::shared;
use cityloom_standards_model::standards;
use cityloom_storage_model::sync;
use cityloom_street_model::street;

pub mod city {
    pub mod edits;
    pub mod ids;
    pub mod import;
    pub mod keys;
    pub mod model;
    pub mod projection;
    pub mod records;
    pub mod scenario;
    pub mod store;
    mod words;

    pub use words::RESOURCES;
}
