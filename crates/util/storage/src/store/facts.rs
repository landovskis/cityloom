//! The transit facts of each unit, and the areas they are computed for: `FactsRepo` is the store, `db/facts.rs` the
//! Postgres one.
use async_trait::async_trait;
use time::{Date, OffsetDateTime};

use crate::accounts::RepoError;

/// What is kept of a unit's facts.
pub struct KeptFacts {
    /// Changes when the facts do.
    pub stamp: String,
    /// The `FACTS_VERSION` the facts were computed by.
    pub version: u32,
    /// Gzipped `UnitFacts` JSON.
    pub facts: Vec<u8>,
}

/// A kept area (`area::AreaRepo`), as facts are computed for it.
pub struct AreaUnit {
    pub lat_e4: i32,
    pub lon_e4: i32,
    /// The date of the area's data.
    pub date: Date,
}

/// The `area` the facts of a kept area are kept under; its `tile` is the data date, as `2026-12-01`.
pub fn area_key(lat_e4: i32, lon_e4: i32) -> String {
    format!("at:{lat_e4},{lon_e4}")
}

/// The facts, each found by its unit: an `area` and a `tile` of it.
#[async_trait]
pub trait FactsRepo: Send + Sync {
    /// None when the unit has no facts.
    async fn facts(&self, area: &str, tile: &str) -> Result<Option<KeptFacts>, RepoError>;

    /// The stamp of the unit's facts, without reading them.
    async fn stamp(&self, area: &str, tile: &str) -> Result<Option<String>, RepoError>;

    /// Keeps the facts of the unit, in place of any it had.
    async fn keep_facts(&self, area: &str, tile: &str, kept: &KeptFacts, now: OffsetDateTime) -> Result<(), RepoError>;

    /// Removes the facts of the unit, if it has any.
    async fn remove_facts(&self, area: &str, tile: &str) -> Result<(), RepoError>;

    /// Whether any unit's facts were computed by a version before `version`.
    async fn has_older(&self, version: u32) -> Result<bool, RepoError>;

    /// The kept areas, or only those that have no facts, in order of position and date.
    async fn areas(&self, only_without_facts: bool) -> Result<Vec<AreaUnit>, RepoError>;

    /// The streets of one kept area, a gzipped `NetworkTile` in JSON; None when the area is gone. Apart from `areas`,
    /// so that the tiles of every area, which grow for ever, are never held at once.
    async fn area_tile(&self, lat_e4: i32, lon_e4: i32, date: Date) -> Result<Option<Vec<u8>>, RepoError>;
}
