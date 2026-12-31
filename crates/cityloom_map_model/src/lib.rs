//! The city map without a browser: the network checks, what a report takes from a city and the rest of the map's
//! model, in the module `map`, which `cityloom_map` re-exports.

#![recursion_limit = "1024"]

use cityloom_city_model::city;
use cityloom_restriction_model::restriction;
#[cfg(test)]
use cityloom_standards_model::standards;
use cityloom_street_model::street;

mod maps;

pub mod map {
    pub mod model;
    mod words;

    pub use words::RESOURCES;
}
