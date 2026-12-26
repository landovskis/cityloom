//! The Postgres `TransitRepo`: needs `DATABASE_URL`, like the other `*_db` tests.
use std::path::PathBuf;

use cityloom_store::db::PgJobs;
use cityloom_transitmodel::{NewVersion, retention_cutoff};
use cityloom_transitmodel_builder::spool::{Download, Spool};
use cityloom_transitmodel_builder::{TransitError, TransitRepo};
use sqlx::PgPool;
use time::{Duration, OffsetDateTime};

fn t0() -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap()
}

fn spooled(body: &[u8]) -> Download {
    let mut spool = Spool::new(body.len() as u64).unwrap();
    spool.push(body).unwrap();
    spool.finish().unwrap()
}

/// A version whose file is at `body`, of `byte_size` bytes.
fn version(feed: &str, sha1: &str, fetched_at: OffsetDateTime, body: PathBuf, byte_size: i64) -> NewVersion {
    NewVersion {
        feed_id: feed.into(),
        transitland_sha1: sha1.into(),
        sha256: format!("sha256-of-{sha1}"),
        fetched_at,
        source_url: format!("https://agency.example/{feed}.zip"),
        body,
        byte_size,
    }
}

/// Stores `body` as a version, from a file that lives as long as the call.
async fn store(r: &PgJobs, feed: &str, sha1: &str, fetched_at: OffsetDateTime, body: &[u8]) {
    let download = spooled(body);
    r.store(version(feed, sha1, fetched_at, download.file.to_path_buf(), body.len() as i64)).await.unwrap();
}

async fn kept(r: &PgJobs, feed: &str) -> Vec<String> {
    let mut found: Vec<String> = r.list(feed).await.unwrap().into_iter().map(|v| v.transitland_sha1).collect();
    found.sort();
    found
}

#[sqlx::test]
async fn a_stored_version_is_known_and_listed_with_its_metadata(pool: PgPool) {
    let r = PgJobs::new(pool);
    assert!(!r.has_version("f-a", "s1").await.unwrap());
    store(&r, "f-a", "s1", t0(), b"PK one").await;
    assert!(r.has_version("f-a", "s1").await.unwrap());
    assert!(!r.has_version("f-a", "s2").await.unwrap(), "another version of the feed");
    assert!(!r.has_version("f-b", "s1").await.unwrap(), "another feed");
    let listed = r.list("f-a").await.unwrap();
    assert_eq!(listed.len(), 1);
    let v = &listed[0];
    assert_eq!((v.feed_id.as_str(), v.transitland_sha1.as_str(), v.sha256.as_str()), ("f-a", "s1", "sha256-of-s1"));
    assert_eq!((v.fetched_at, v.byte_size, v.source_url.as_str()), (t0(), 6, "https://agency.example/f-a.zip"));
}

#[sqlx::test]
async fn storing_the_same_version_twice_keeps_one_row(pool: PgPool) {
    let r = PgJobs::new(pool);
    store(&r, "f-a", "s1", t0(), b"PK one").await;
    store(&r, "f-a", "s1", t0() + Duration::days(7), b"PK one").await;
    assert_eq!(r.list("f-a").await.unwrap().len(), 1);
    assert_eq!(r.list("f-a").await.unwrap()[0].fetched_at, t0(), "the first stays");
}

#[sqlx::test]
async fn purge_keeps_the_newest_version_of_a_feed_and_drops_old_ones(pool: PgPool) {
    let r = PgJobs::new(pool);
    let ago = |days: i64| t0() - Duration::days(days);
    for (feed, sha1, days) in [("f-a", "v1", 900), ("f-a", "v2", 780), ("f-a", "v3", 30), ("f-b", "w1", 900), ("f-b", "w2", 760), ("f-c", "x1", 30)] {
        store(&r, feed, sha1, ago(days), b"PK").await;
    }
    let dropped = r.purge(retention_cutoff(t0())).await.unwrap();
    assert_eq!(dropped, 3);
    assert_eq!(kept(&r, "f-a").await, ["v3"]);
    assert_eq!(kept(&r, "f-b").await, ["w2"], "a feed that has not changed for two years keeps its only, newest, file");
    assert_eq!(kept(&r, "f-c").await, ["x1"]);
    assert_eq!(r.purge(retention_cutoff(t0())).await.unwrap(), 0, "nothing more to drop");
}

#[sqlx::test]
async fn a_version_inside_24_months_is_not_purged_even_when_it_is_not_the_newest(pool: PgPool) {
    let r = PgJobs::new(pool);
    store(&r, "f-a", "old", t0() - Duration::days(400), b"PK").await;
    store(&r, "f-a", "new", t0() - Duration::days(10), b"PK").await;
    assert_eq!(r.purge(retention_cutoff(t0())).await.unwrap(), 0);
    assert_eq!(kept(&r, "f-a").await, ["new", "old"]);
}

#[sqlx::test]
async fn a_file_that_cannot_be_read_is_our_fault_and_nothing_is_kept(pool: PgPool) {
    let r = PgJobs::new(pool);
    let gone = spooled(b"PK").file.to_path_buf();
    assert_eq!(r.store(version("f-a", "s1", t0(), gone, 2)).await, Err(TransitError::Store));
    assert!(!r.has_version("f-a", "s1").await.unwrap());
}

#[sqlx::test]
async fn the_bytes_come_back_unchanged(pool: PgPool) {
    let r = PgJobs::new(pool.clone());
    let body: Vec<u8> = (0..=255u8).cycle().take(100_000).collect();
    store(&r, "f-a", "s1", t0(), &body).await;
    let (back, size): (Vec<u8>, i64) = sqlx::query_as("select body, byte_size from transit_feed_versions where feed_id = $1 and transitland_sha1 = $2")
        .bind("f-a")
        .bind("s1")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(back, body);
    assert_eq!(size, 100_000);
}
