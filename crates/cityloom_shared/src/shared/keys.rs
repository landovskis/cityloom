//! Keys of browser storage that more than one slice reads or writes.

/// The region the person chose, for every page.
pub const REGION_KEY: &str = "cityloom-region";
/// The transit facts kept for an area (the transit slice's cache); the area's key follows. Deleting the one project of
/// an area blanks them with its streets.
pub const TRANSIT_KEY: &str = "cityloom-transit";
/// The map's Transit layer, whether it is shown and for which period: the person's preference, kept when the project is
/// shown read-only.
pub const MAP_TRANSIT_KEY: &str = "cityloom-map-transit";
