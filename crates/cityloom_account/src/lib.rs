//! The Account page, the crate's one module, `account`, which the editor's crates over it re-export as their own.

#![recursion_limit = "1024"]

use cityloom_archive::archive;
use cityloom_project::project;
use cityloom_shared::shared;
use cityloom_shell::shell;
use cityloom_storage::sync;

pub mod account;
