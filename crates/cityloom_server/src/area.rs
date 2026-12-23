//! The streets of a place, kept for good once made: what is kept and the store it is kept in. `db/area.rs` is the
//! Postgres one.

use async_trait::async_trait;
use citymodel_builder::places::Position;
use time::{Date, OffsetDateTime};

use crate::accounts::RepoError;

/// What is kept of an area.
pub struct Kept {
    /// The roads it was made from: gzipped OSM XML.
    pub osm: Vec<u8>,
    /// Its streets: a gzipped `NetworkTile` in JSON.
    pub tile: Vec<u8>,
    /// The version of the importer that made `tile`.
    pub importer: u32,
}

/// The areas, each found by its position and the date of its data.
#[async_trait]
pub trait AreaRepo: Send + Sync {
    /// None when the area is not kept.
    async fn find(&self, at: Position, data: Date) -> Result<Option<Kept>, RepoError>;

    /// Keeps the area. The first one kept wins: a later one changes nothing.
    async fn keep(&self, at: Position, data: Date, kept: &Kept, now: OffsetDateTime) -> Result<(), RepoError>;

    /// Replaces the tile of a kept area that an older importer made, and records `importer`. Otherwise, and when the
    /// area is not kept, nothing changes.
    async fn remake(&self, at: Position, data: Date, tile: &[u8], importer: u32) -> Result<(), RepoError>;
}
