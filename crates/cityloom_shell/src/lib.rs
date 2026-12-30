//! What every page shares, the crate's one module, `shell`, which the editor's crates over it re-export as their own.

#![recursion_limit = "1024"]

use cityloom_shared::shared;
use cityloom_storage::sync;

pub mod shell;
