//! The standards profiles without a browser or a view: the figures, what is active, the browser's profiles and their
//! words, in the module `standards`, which `cityloom_standards` re-exports.

use cityloom_shared_model::shared;
use cityloom_storage_model::sync;

pub mod standards {
    pub mod model;
    pub mod per_project;
    pub mod records;
    pub mod shipped;
    pub mod store;
    pub mod text;
    mod words;

    pub use words::RESOURCES;
}
