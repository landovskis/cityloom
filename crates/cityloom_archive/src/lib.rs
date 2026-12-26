//! The portable design archive, the crate's one module, `archive`, which the editor's crates over it re-export as their own.

#![recursion_limit = "1024"]

use cityloom_city::city;
use cityloom_presentation::presentation;
use cityloom_project::project;
use cityloom_restriction::restriction;
use cityloom_shared::shared;
use cityloom_shell::shell;
use cityloom_standards::standards;
use cityloom_sync::sync;

pub mod archive;
