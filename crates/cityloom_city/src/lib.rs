//! The city the street, junction and map pages share, the crate's one module, `city`, which the editor's crates over
//! it re-export as their own.

#![recursion_limit = "1024"]

use cityloom_junction::junction;
use cityloom_shared::shared;
use cityloom_storage::sync;
use cityloom_street::street;

pub mod city;
