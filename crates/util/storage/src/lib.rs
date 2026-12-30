//! Cloud edits on the app side, the crate's one module, `sync`, which the editor's crates over it re-export as their own.

#![recursion_limit = "1024"]

use cityloom_shared::shared;

pub mod sync;
