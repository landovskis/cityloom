//! Project-specific design standards, the crate's one module, `standards`, which the editor's crates over it re-export as
//! their own.

#![recursion_limit = "1024"]

use cityloom_shared::shared;
use cityloom_sync::sync;

pub mod standards;
