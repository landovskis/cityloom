//! What cloud edits are without a browser or a view-model: the marks of what waits to be sent, the rules of merging, and
//! the hub the stores and editors report to, in the module `sync`, which `cityloom_storage` re-exports.

use cityloom_shared_model::shared;

pub mod sync {
    pub mod hub;
    pub mod local;
    pub mod model;
    pub mod source;
}
