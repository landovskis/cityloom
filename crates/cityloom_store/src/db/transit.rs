//! `TransitRepo` over Postgres (`transit_feed_versions`, migration `0010_transit_feeds.sql`).
use async_trait::async_trait;
use cityloom_transitmodel::{NewVersion, VersionMeta};
use cityloom_transitmodel_builder::{TransitError, TransitRepo};
use sqlx::Row;
use time::OffsetDateTime;

use super::{PgJobs, unavailable};

/// Logs the database's error by its kind, and says only that the feed could not be stored.
fn store_error(e: sqlx::Error) -> TransitError {
    let _ = unavailable(e);
    TransitError::Store
}

#[async_trait]
impl TransitRepo for PgJobs {
    async fn has_version(&self, feed_id: &str, transitland_sha1: &str) -> Result<bool, TransitError> {
        sqlx::query_scalar("select exists (select 1 from transit_feed_versions where feed_id = $1 and transitland_sha1 = $2)")
            .bind(feed_id)
            .bind(transitland_sha1)
            .fetch_one(&self.pool)
            .await
            .map_err(store_error)
    }

    async fn store(&self, version: NewVersion) -> Result<(), TransitError> {
        let body = tokio::fs::read(&version.body).await.map_err(|_| TransitError::Store)?;
        sqlx::query(
            "insert into transit_feed_versions (id, feed_id, transitland_sha1, sha256, fetched_at, source_url, byte_size, body) \
             values ($1, $2, $3, $4, $5, $6, $7, $8) on conflict (feed_id, transitland_sha1) do nothing",
        )
        .bind(uuid::Uuid::new_v4())
        .bind(&version.feed_id)
        .bind(&version.transitland_sha1)
        .bind(&version.sha256)
        .bind(version.fetched_at)
        .bind(&version.source_url)
        .bind(version.byte_size)
        .bind(&body)
        .execute(&self.pool)
        .await
        .map(|_| ())
        .map_err(store_error)
    }

    async fn purge(&self, cutoff: OffsetDateTime) -> Result<usize, TransitError> {
        sqlx::query(
            "delete from transit_feed_versions where fetched_at < $1 and id not in \
             (select distinct on (feed_id) id from transit_feed_versions order by feed_id, fetched_at desc)",
        )
        .bind(cutoff)
        .execute(&self.pool)
        .await
        .map(|done| done.rows_affected() as usize)
        .map_err(store_error)
    }

    async fn list(&self, feed_id: &str) -> Result<Vec<VersionMeta>, TransitError> {
        let rows = sqlx::query(
            "select feed_id, transitland_sha1, sha256, fetched_at, source_url, byte_size from transit_feed_versions \
             where feed_id = $1 order by fetched_at desc",
        )
        .bind(feed_id)
        .fetch_all(&self.pool)
        .await
        .map_err(store_error)?;
        rows.iter()
            .map(|row| {
                Ok(VersionMeta {
                    feed_id: row.try_get("feed_id").map_err(store_error)?,
                    transitland_sha1: row.try_get("transitland_sha1").map_err(store_error)?,
                    sha256: row.try_get("sha256").map_err(store_error)?,
                    fetched_at: row.try_get("fetched_at").map_err(store_error)?,
                    source_url: row.try_get("source_url").map_err(store_error)?,
                    byte_size: row.try_get("byte_size").map_err(store_error)?,
                })
            })
            .collect()
    }
}
