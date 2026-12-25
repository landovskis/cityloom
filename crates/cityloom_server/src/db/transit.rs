//! `TransitRepo` over Postgres (`transit_feed_versions`, migration `0010_transit_feeds.sql`).
use async_trait::async_trait;
use time::OffsetDateTime;

use super::PgRepo;
use crate::transit::{NewVersion, TransitError, TransitRepo, VersionMeta};

#[async_trait]
impl TransitRepo for PgRepo {
    async fn has_version(&self, _feed_id: &str, _transitland_sha1: &str) -> Result<bool, TransitError> {
        todo!()
    }
    async fn store(&self, _version: NewVersion) -> Result<(), TransitError> {
        todo!()
    }
    async fn purge(&self, _cutoff: OffsetDateTime) -> Result<usize, TransitError> {
        todo!()
    }
    async fn list(&self, _feed_id: &str) -> Result<Vec<VersionMeta>, TransitError> {
        todo!()
    }
}
