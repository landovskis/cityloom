//! What the map page judges and decides over the city, with no Leptos and no wording: the network checks, the
//! source-data quality findings, which places can be edited, a change made on several streets at once and how
//! the Transit layer draws a street.

pub mod corridor;
pub mod editable;
pub mod network;
pub mod report_input;
pub mod tools;
pub mod transit;
pub mod transit_routes;
