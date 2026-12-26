//! `TransitRepo` over Postgres (`transit_feed_versions`, migration `0010_transit_feeds.sql`).
use async_trait::async_trait;
use cityloom_transitmodel::{NewVersion, VersionMeta};
use cityloom_transitmodel_builder::{TransitError, TransitRepo};
use sqlx::Row;
use sqlx::postgres::{PgConnection, PgCopyIn};
use time::OffsetDateTime;
use tokio::fs::File;
use tokio::io::AsyncReadExt;
use uuid::Uuid;

use super::copy::CopyBuf;
use super::{PgJobs, is_code, unavailable};

/// How much of a feed's file is in memory at a time.
const PIECE: usize = 1024 * 1024;

/// Logs the database's error by its kind, and says only that the feed could not be stored.
fn store_error(e: sqlx::Error) -> TransitError {
    let _ = unavailable(e);
    TransitError::Store
}

/// Logs why the feed's file could not be read, by the error's kind only (its message can carry the path).
fn file_error(feed: &str, step: &'static str, e: std::io::Error) -> TransitError {
    tracing::error!(feed, step, kind = ?e.kind(), "a transit feed's file could not be read");
    TransitError::Store
}

/// Logs that the file of `feed` is not the length it was said to be: `actual` is what was read when that showed.
fn length_error(feed: &str, check: &'static str, said: i64, actual: usize) -> TransitError {
    tracing::error!(feed, check, said, actual, "a transit feed's file is not the length said");
    TransitError::Store
}

/// Sends the row of `version`, its `length` bytes read from `file` a piece at a time, between the header and the
/// trailer of the `COPY`. A file that cannot be read, or holds another number of bytes, is an error before the trailer.
async fn send_row(copy: &mut PgCopyIn<&mut PgConnection>, version: &NewVersion, length: i32, mut file: File) -> Result<(), TransitError> {
    let mut start = CopyBuf(Vec::new());
    start.header();
    start.row(8);
    start.uuid(Uuid::new_v4());
    start.text(&version.feed_id);
    start.text(&version.transitland_sha1);
    start.text(&version.sha256);
    start.timestamptz(version.fetched_at);
    start.text(&version.source_url);
    start.int8(version.byte_size);
    start.bytes_len(length);
    copy.send(start.0.as_slice()).await.map_err(store_error)?;

    let mut piece = vec![0; PIECE];
    let mut sent = 0;
    let said = usize::try_from(length).map_err(|_| TransitError::Store)?;
    loop {
        let read = file.read(&mut piece).await.map_err(|e| file_error(&version.feed_id, "read", e))?;
        if read == 0 {
            break;
        }
        sent += read;
        if sent > said {
            return Err(length_error(&version.feed_id, "longer", version.byte_size, sent));
        }
        copy.send(&piece[..read]).await.map_err(store_error)?;
    }
    if sent != said {
        return Err(length_error(&version.feed_id, "shorter", version.byte_size, sent));
    }

    let mut end = CopyBuf(Vec::new());
    end.trailer();
    copy.send(end.0.as_slice()).await.map_err(store_error)?;
    Ok(())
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

    /// With `COPY`, so that the file is never whole in memory. The one statement keeps the whole row or nothing.
    async fn store(&self, version: NewVersion) -> Result<(), TransitError> {
        // A negative length would say the field is null.
        let Some(length) = i32::try_from(version.byte_size).ok().filter(|length| *length >= 0) else {
            tracing::error!(feed = %version.feed_id, said = version.byte_size, most = i32::MAX, "a transit feed's length fits no field");
            return Err(TransitError::Store);
        };
        let file = File::open(&version.body).await.map_err(|e| file_error(&version.feed_id, "open", e))?;
        let mut connection = self.pool.acquire().await.map_err(store_error)?;
        // Never back to the pool: a call dropped part way through a `COPY` leaves the connection in the middle of the
        // exchange, where the pool's test of a returned connection can wait for ever or leave an answer unread.
        connection.close_on_drop();
        let mut copy = connection
            .copy_in_raw(
                "copy transit_feed_versions (id, feed_id, transitland_sha1, sha256, fetched_at, source_url, byte_size, body) \
                 from stdin (format binary)",
            )
            .await
            .map_err(store_error)?;
        if let Err(error) = send_row(&mut copy, &version, length, file).await {
            if let Err(e) = copy.abort("the feed's file could not be sent").await {
                let _ = store_error(e);
            }
            return Err(error);
        }
        match copy.finish().await {
            Ok(_) => Ok(()),
            // The feed already has a version of this sha1, which stays.
            Err(e) if is_code(&e, "23505") => Ok(()),
            Err(e) => Err(store_error(e)),
        }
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
