//! The junction page, the crate's one module, `junction`, which the editor's crates over it re-export as their own.

#![recursion_limit = "1024"]

use cityloom_shared::shared;
use cityloom_shell::shell;
use cityloom_standards::standards;
use cityloom_storage::sync;
use cityloom_street::street;

pub mod junction;
