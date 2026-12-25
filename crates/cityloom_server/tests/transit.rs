#![cfg(feature = "test-provider")]
//! The weekly refresh of the transit feeds, against recorded Transitland and agency answers: no network, no database.
mod support;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use cityloom_server::clock::FixedClock;
use cityloom_server::transit::{
    Feed, LatestVersion, MAX_FEED_BYTES, NewVersion, TransitError, TransitRepo, TransitlandApi, VersionMeta, feeds, refresh, retention_cutoff, spawn_refresh,
};
use sha2::{Digest, Sha256};
use time::OffsetDateTime;
use time::macros::datetime;

fn now() -> OffsetDateTime {
    datetime!(2026-12-28 09:00 UTC)
}

/// A Transitland and agencies that answer from what was recorded, and count what they are asked.
#[derive(Default)]
struct Recorded {
    versions: Mutex<HashMap<String, Result<LatestVersion, TransitError>>>,
    files: Mutex<HashMap<String, Result<Vec<u8>, TransitError>>>,
    api_calls: Mutex<Vec<String>>,
    downloads: Mutex<Vec<String>>,
}

impl Recorded {
    fn feed(&self, feed: &Feed, sha1: &str, body: &[u8]) {
        self.versions.lock().unwrap().insert(feed.id.clone(), Ok(LatestVersion { sha1: sha1.into(), fetched_at: Some(datetime!(2026-12-27 00:00 UTC)) }));
        self.files.lock().unwrap().insert(feed.url.clone(), Ok(body.to_vec()));
    }
    fn api_fails(&self, feed: &Feed) {
        self.versions.lock().unwrap().insert(feed.id.clone(), Err(TransitError::Status(500)));
    }
    fn download_is(&self, feed: &Feed, result: Result<Vec<u8>, TransitError>) {
        self.files.lock().unwrap().insert(feed.url.clone(), result);
    }
    fn api_calls(&self) -> Vec<String> {
        self.api_calls.lock().unwrap().clone()
    }
    fn downloads(&self) -> Vec<String> {
        self.downloads.lock().unwrap().clone()
    }
}

#[async_trait]
impl TransitlandApi for Recorded {
    async fn latest_version(&self, feed_id: &str) -> Result<LatestVersion, TransitError> {
        self.api_calls.lock().unwrap().push(feed_id.into());
        self.versions.lock().unwrap().get(feed_id).cloned().unwrap_or(Err(TransitError::Status(404)))
    }
    async fn download(&self, url: &str) -> Result<Vec<u8>, TransitError> {
        self.downloads.lock().unwrap().push(url.into());
        self.files.lock().unwrap().get(url).cloned().unwrap_or(Err(TransitError::Status(404)))
    }
}

#[derive(Default)]
struct Memory {
    rows: Mutex<Vec<(NewVersion, usize)>>,
    purges: Mutex<Vec<OffsetDateTime>>,
}

impl Memory {
    fn kept(&self, feed: &str) -> Vec<NewVersion> {
        self.rows.lock().unwrap().iter().filter(|(v, _)| v.feed_id == feed).map(|(v, _)| v.clone()).collect()
    }
    fn purges(&self) -> Vec<OffsetDateTime> {
        self.purges.lock().unwrap().clone()
    }
}

#[async_trait]
impl TransitRepo for Memory {
    async fn has_version(&self, feed_id: &str, sha1: &str) -> Result<bool, TransitError> {
        Ok(self.rows.lock().unwrap().iter().any(|(v, _)| v.feed_id == feed_id && v.transitland_sha1 == sha1))
    }
    async fn store(&self, version: NewVersion) -> Result<(), TransitError> {
        let mut rows = self.rows.lock().unwrap();
        if !rows.iter().any(|(v, _)| v.feed_id == version.feed_id && v.transitland_sha1 == version.transitland_sha1) {
            let at = rows.len();
            rows.push((version, at));
        }
        Ok(())
    }
    async fn purge(&self, cutoff: OffsetDateTime) -> Result<usize, TransitError> {
        self.purges.lock().unwrap().push(cutoff);
        Ok(0)
    }
    async fn list(&self, feed_id: &str) -> Result<Vec<VersionMeta>, TransitError> {
        let rows = self.rows.lock().unwrap();
        let mut found: Vec<VersionMeta> = rows
            .iter()
            .filter(|(v, _)| v.feed_id == feed_id)
            .map(|(v, _)| VersionMeta {
                feed_id: v.feed_id.clone(),
                transitland_sha1: v.transitland_sha1.clone(),
                sha256: v.sha256.clone(),
                fetched_at: v.fetched_at,
                source_url: v.source_url.clone(),
                byte_size: v.body.len() as i64,
            })
            .collect();
        found.sort_by_key(|v| std::cmp::Reverse(v.fetched_at));
        Ok(found)
    }
}

fn feed(n: usize) -> Feed {
    Feed { id: format!("f-test{n}"), url: format!("https://agency{n}.example/gtfs.zip") }
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

const ZIP: &[u8] = b"PK\x03\x04 a tiny recorded feed";

#[tokio::test]
async fn a_full_refresh_of_the_committed_list_makes_one_transitland_call_per_feed() {
    let list = feeds();
    assert_eq!(list.len(), 25);
    let api = Recorded::default();
    for f in &list {
        api.feed(f, &format!("sha1-{}", f.id), f.url.as_bytes());
    }
    let repo = Memory::default();
    let report = refresh(&api, &repo, &list, now()).await;
    assert_eq!(api.api_calls().len(), 25, "the free tier is far larger than 25 calls a week");
    assert_eq!((report.calls, report.stored, report.skipped, report.failed), (25, 25, 0, 0));
    let mut asked = api.api_calls();
    asked.sort();
    let mut ids: Vec<String> = list.iter().map(|f| f.id.clone()).collect();
    ids.sort();
    assert_eq!(asked, ids, "each feed once");
    // A second week with nothing new is the same 25 calls and no download.
    let again = refresh(&api, &repo, &list, now()).await;
    assert_eq!((again.calls, again.stored, again.skipped, again.failed), (25, 0, 25, 0));
    assert_eq!(api.api_calls().len(), 50);
    assert_eq!(api.downloads().len(), 25);
}

#[tokio::test]
async fn a_new_version_is_kept_with_its_ids_our_hash_and_the_date_fetched() {
    let f = feed(1);
    let api = Recorded::default();
    api.feed(&f, "abc123sha1", ZIP);
    let repo = Memory::default();
    let report = refresh(&api, &repo, std::slice::from_ref(&f), now()).await;
    assert_eq!((report.stored, report.failed), (1, 0));
    let kept = repo.kept(&f.id);
    assert_eq!(kept.len(), 1);
    let v = &kept[0];
    assert_eq!(v.feed_id, f.id);
    assert_eq!(v.transitland_sha1, "abc123sha1");
    assert_eq!(v.sha256, sha256_hex(ZIP));
    assert_eq!(v.fetched_at, now());
    assert_eq!(v.source_url, f.url);
    assert_eq!(v.body, ZIP);
}

#[tokio::test]
async fn a_version_already_kept_is_skipped_and_not_downloaded() {
    let f = feed(1);
    let api = Recorded::default();
    api.feed(&f, "same", ZIP);
    let repo = Memory::default();
    refresh(&api, &repo, std::slice::from_ref(&f), now()).await;
    let downloads = api.downloads().len();
    let report = refresh(&api, &repo, std::slice::from_ref(&f), now()).await;
    assert_eq!((report.calls, report.stored, report.skipped, report.failed), (1, 0, 1, 0));
    assert_eq!(api.downloads().len(), downloads, "no second download");
    assert_eq!(repo.kept(&f.id).len(), 1);
    // A new version of the feed is kept beside the old one.
    api.feed(&f, "newer", b"PK another version");
    let report = refresh(&api, &repo, std::slice::from_ref(&f), now()).await;
    assert_eq!(report.stored, 1);
    assert_eq!(repo.kept(&f.id).len(), 2);
}

#[tokio::test]
async fn one_failing_feed_keeps_the_previous_version_and_the_others_run() {
    let (a, b, c, d, e) = (feed(1), feed(2), feed(3), feed(4), feed(5));
    let api = Recorded::default();
    let repo = Memory::default();
    for f in [&a, &b, &c, &d, &e] {
        api.feed(f, "v1", ZIP);
    }
    refresh(&api, &repo, &[a.clone(), b.clone(), c.clone(), d.clone(), e.clone()], now()).await;
    for f in [&a, &b, &c, &d, &e] {
        api.feed(f, "v2", b"PK the second version");
    }
    api.api_fails(&a);
    api.download_is(&b, Err(TransitError::Network));
    api.download_is(&c, Ok(vec![0u8; MAX_FEED_BYTES + 1]));
    let report = refresh(&api, &repo, &[a.clone(), b.clone(), c.clone(), d.clone(), e.clone()], now()).await;
    assert_eq!((report.stored, report.failed), (2, 3), "{report:?}");
    for failing in [&a, &b, &c] {
        let kept = repo.kept(&failing.id);
        assert_eq!(kept.len(), 1, "{}: the version before it stays, and nothing partial is added", failing.id);
        assert_eq!(kept[0].transitland_sha1, "v1");
        assert_eq!(kept[0].body, ZIP);
    }
    for fine in [&d, &e] {
        assert_eq!(repo.kept(&fine.id).len(), 2, "{} still ran after the failures before it", fine.id);
    }
}

#[tokio::test]
async fn downloads_go_to_the_agency_urls_and_never_to_transit_land() {
    let list = [feed(1), feed(2), feed(3)];
    let api = Recorded::default();
    for f in &list {
        api.feed(f, "v1", ZIP);
    }
    refresh(&api, &Memory::default(), &list, now()).await;
    let mut downloaded = api.downloads();
    downloaded.sort();
    let mut expected: Vec<String> = list.iter().map(|f| f.url.clone()).collect();
    expected.sort();
    assert_eq!(downloaded, expected);
    assert!(api.downloads().iter().all(|u| !u.contains("transit.land")));
}

#[tokio::test]
async fn the_log_of_a_failed_refresh_names_the_feed_and_holds_no_key_or_address() {
    let log = support::capture_logs();
    let (a, b) = (feed(1), feed(2));
    let api = Recorded::default();
    api.api_fails(&a);
    api.feed(&b, "v1", ZIP);
    api.download_is(&b, Err(TransitError::Network));
    refresh(&api, &Memory::default(), &[a.clone(), b.clone()], now()).await;
    let text = log.text();
    assert!(text.contains(&a.id) && text.contains(&b.id), "each failure is logged with its feed: {text}");
    assert!(!text.contains("apikey") && !text.to_lowercase().contains("authorization"), "{text}");
    assert!(!text.contains("https://"), "no address in the log: {text}");
}

async fn settle() {
    for _ in 0..20 {
        tokio::task::yield_now().await;
    }
}

#[tokio::test(start_paused = true)]
async fn the_refresh_task_waits_for_ready_then_runs_on_the_next_monday() {
    let f = feed(1);
    let api = Arc::new(Recorded::default());
    api.feed(&f, "v1", ZIP);
    let repo = Arc::new(Memory::default());
    let friday = datetime!(2026-12-25 12:00 UTC);
    let clock = Arc::new(FixedClock::new(friday));
    let ready = Arc::new(AtomicBool::new(false));
    let handle = spawn_refresh(repo.clone(), api.clone(), clock.clone(), ready.clone(), vec![f.clone()]);
    let hours = |h: u64| std::time::Duration::from_secs(h * 3600);

    tokio::time::advance(hours(100)).await;
    settle().await;
    assert!(api.api_calls().is_empty(), "nothing before the migrations have run");

    ready.store(true, Ordering::Release);
    tokio::time::advance(std::time::Duration::from_secs(5)).await;
    settle().await;
    assert!(api.api_calls().is_empty(), "no start-up pass: a deploy does not refresh");

    // Monday 2026-12-28 09:00 UTC is 69 hours after the clock's Friday noon.
    tokio::time::advance(hours(60)).await;
    settle().await;
    assert!(api.api_calls().is_empty(), "not before Monday");

    clock.set(datetime!(2026-12-28 09:00:01 UTC));
    tokio::time::advance(hours(10)).await;
    settle().await;
    assert_eq!(api.api_calls().len(), 1, "Monday 04:00 Toronto");
    assert_eq!(repo.kept(&f.id).len(), 1);
    assert_eq!(repo.purges(), vec![retention_cutoff(datetime!(2026-12-28 09:00:01 UTC))], "the purge follows each refresh");

    tokio::time::advance(hours(24 * 5)).await;
    settle().await;
    assert_eq!(api.api_calls().len(), 1, "once a week");
    tokio::time::advance(hours(24 * 3)).await;
    settle().await;
    assert_eq!(api.api_calls().len(), 2, "and the week after");
    handle.abort();
}
