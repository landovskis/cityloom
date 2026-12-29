//! A street without a browser or a view-model: its model, its drawings and its words, in the module `street`, which
//! `cityloom_street` re-exports.

#![recursion_limit = "1024"]

use cityloom_shared_model::shared;
use cityloom_standards_model::standards;

pub mod street {
    pub mod draw;
    pub mod model;
    mod words;

    pub use words::RESOURCES;
}
