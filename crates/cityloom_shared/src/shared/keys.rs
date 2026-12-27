//! Keys of browser storage that more than one slice reads or writes.

/// The region the person chose, for every page.
pub const REGION_KEY: &str = "cityloom-region";
/// The transit facts kept for an area (the transit slice's cache); the area's key follows. Deleting the one project of
/// an area blanks them with its streets.
pub const TRANSIT_KEY: &str = "cityloom-transit";
