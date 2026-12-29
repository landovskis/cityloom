//! Presentation mode (the panel on the map and the present page), the crate's one module, `presentation`, which the editor's crates over it re-export as their own.

#![recursion_limit = "1024"]

use cityloom_city::city;
use cityloom_junction::junction;
use cityloom_project::project;
use cityloom_shared::shared;
use cityloom_street::street;
use cityloom_sync::sync;

pub mod presentation;
