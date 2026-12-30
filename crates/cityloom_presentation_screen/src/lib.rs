//! Full screen, the way a presentation is delivered: the present page and what keeps it running offline. A plugin of
//! the presentation: the crate's one module, `presentation_screen`, which the editor re-exports as its own.

#![recursion_limit = "1024"]

use cityloom_city::city;
use cityloom_presentation::presentation;
use cityloom_shared::shared;
use cityloom_storage::sync;

pub mod presentation_screen;
