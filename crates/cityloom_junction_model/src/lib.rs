//! A junction without a browser or a view-model: its model, its drawings and its words, in the module `junction`, which
//! `cityloom_junction` re-exports.

#![recursion_limit = "1024"]

use cityloom_shared_model::shared;
use cityloom_standards_model::standards;
use cityloom_street_model::street;

pub mod junction {
    pub mod draw;
    pub mod model;
    mod words;

    pub use words::RESOURCES;
}
