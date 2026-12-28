//! `TransitRepo` over Postgres: the feeds' files (`transit_feed_versions`, migration `0010_transit_feeds.sql`) and the
//! schedule read from them (`schedule.rs`, migration `0011_transit_schedule.sql`).
use std::path::Path;

use async_trait::async_trait;
use cityloom_transitmodel::{NewVersion, TransitNetwork, VersionMeta};
use cityloom_transitmodel_builder::{TransitError, TransitRepo};
use sqlx::Row;
use sqlx::postgres::{PgConnection, PgCopyIn};
use time::OffsetDateTime;
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tracing::{Instrument, Span};
use uuid::Uuid;

use super::copy::CopyBuf;
use super::{PgJobs, is_code, unavailable};

mod read_schedule;
mod schedule;

/// How much of a feed's file is in memory at a time.
const PIECE: usize = 1024 * 1024;

/// What is logged while a version's schedule or refusal is saved names the feed; at the level of errors, so that no
/// filter that shows one drops the name.
fn saving(feed: &str) -> Span {
    tracing::error_span!("transit_schedule", feed)
}

/// Logs the database's error by its kind, and says only that the feed could not be stored.
fn store_error(e: sqlx::Error) -> TransitError {
    let _ = unavailable(e);
    TransitError::Store
}

/// Logs why the feed's file could not be read or written, by the error's kind only (its message can carry the path).
fn file_error(feed: &str, step: &'static str, e: std::io::Error) -> TransitError {
    tracing::error!(feed, step, kind = ?e.kind(), "a transit feed's file could not be read or written");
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

    async fn to_load(&self, feed_id: &str, loader_version: i32) -> Result<Option<String>, TransitError> {
        sqlx::query_scalar(
            "select v.transitland_sha1 from \
             (select id, transitland_sha1 from transit_feed_versions where feed_id = $1 order by fetched_at desc limit 1) v \
             left join transit_loads l on l.version_id = v.id where l.loader_version is null or l.loader_version < $2",
        )
        .bind(feed_id)
        .bind(loader_version)
        .fetch_optional(&self.pool)
        .await
        .map_err(store_error)
    }

    async fn begin_load(&self, feed_id: &str, sha1: &str, loader_version: i32, most: i32) -> Result<bool, TransitError> {
        // One statement, committed before the call returns.
        sqlx::query(
            "insert into transit_loads (version_id, attempt_loader_version, attempts) \
             select id, $3, 1 from transit_feed_versions where feed_id = $1 and transitland_sha1 = $2 \
             on conflict (version_id) do update set attempt_loader_version = excluded.attempt_loader_version, attempts = case \
             when transit_loads.attempt_loader_version = excluded.attempt_loader_version then transit_loads.attempts + 1 else 1 end \
             where transit_loads.attempt_loader_version is distinct from excluded.attempt_loader_version or transit_loads.attempts < $4",
        )
        .bind(feed_id)
        .bind(sha1)
        .bind(loader_version)
        .bind(most)
        .execute(&self.pool)
        .await
        .map(|done| done.rows_affected() > 0)
        .map_err(store_error)
    }

    async fn undo_load(&self, feed_id: &str, sha1: &str, loader_version: i32) -> Result<(), TransitError> {
        sqlx::query(
            "update transit_loads set attempts = attempts - 1 where attempt_loader_version = $3 and attempts > 0 and version_id = \
             (select id from transit_feed_versions where feed_id = $1 and transitland_sha1 = $2)",
        )
        .bind(feed_id)
        .bind(sha1)
        .bind(loader_version)
        .execute(&self.pool)
        .await
        .map(|_| ())
        .map_err(store_error)
    }

    async fn read(&self, feed_id: &str, sha1: &str, into: &Path) -> Result<(), TransitError> {
        let mut file = File::create(into).await.map_err(|e| file_error(feed_id, "create", e))?;
        // Where the next piece starts, counted from 1 as `substring` counts.
        let mut from = 1;
        loop {
            let piece: Vec<u8> =
                sqlx::query_scalar("select substring(body from $3 for $4) from transit_feed_versions where feed_id = $1 and transitland_sha1 = $2")
                    .bind(feed_id)
                    .bind(sha1)
                    .bind(from)
                    .bind(PIECE as i32)
                    .fetch_one(&self.pool)
                    .await
                    .map_err(store_error)?;
            file.write_all(&piece).await.map_err(|e| file_error(feed_id, "write", e))?;
            if piece.len() < PIECE {
                break;
            }
            from += PIECE as i32;
        }
        // A `tokio` file writes behind the call; a failure shows here.
        file.flush().await.map_err(|e| file_error(feed_id, "flush", e))
    }

    async fn save_schedule(&self, feed_id: &str, sha1: &str, loader_version: i32, at: OffsetDateTime, network: &TransitNetwork) -> Result<(), TransitError> {
        schedule::save(&self.pool, feed_id, sha1, loader_version, at, network).instrument(saving(feed_id)).await
    }

    async fn save_refusal(&self, feed_id: &str, sha1: &str, loader_version: i32, at: OffsetDateTime, error: &str) -> Result<(), TransitError> {
        let done = sqlx::query(
            "insert into transit_loads (version_id, loader_version, failed_at, error) \
             select id, $3, $4, $5 from transit_feed_versions where feed_id = $1 and transitland_sha1 = $2 \
             on conflict (version_id) do update set loader_version = excluded.loader_version, failed_at = excluded.failed_at, \
             error = excluded.error, attempt_loader_version = null, attempts = 0",
        )
        .bind(feed_id)
        .bind(sha1)
        .bind(loader_version)
        .bind(at)
        // The reason may quote the feed, and Postgres takes a NUL in no text.
        .bind(error.replace('\0', ""))
        .execute(&self.pool)
        .await
        .map_err(|e| saving(feed_id).in_scope(|| store_error(e)))?;
        if done.rows_affected() == 0 {
            tracing::error!(feed = feed_id, "there is no version to record a refusal of");
            return Err(TransitError::Store);
        }
        Ok(())
    }
}
