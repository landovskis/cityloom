//! The street page, the crate's one module, `street`, which the editor's crates over it re-export as their own.

#![recursion_limit = "1024"]

use cityloom_shared::shared;
use cityloom_shell::shell;
use cityloom_standards::standards;
use cityloom_storage::sync;

pub mod street;
