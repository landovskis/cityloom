//! A refresh of the transit feeds, against recorded Transitland and agency answers: no network, no database.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use cityloom_transitmodel::{Feed, LatestVersion, NewVersion, TransitNetwork, VersionMeta};
use cityloom_transitmodel_builder::spool::{Download, Spool};
use cityloom_transitmodel_builder::{TransitError, TransitRepo, TransitlandApi, feeds, refresh};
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
    async fn download(&self, url: &str) -> Result<Download, TransitError> {
        self.downloads.lock().unwrap().push(url.into());
        let body = self.files.lock().unwrap().get(url).cloned().unwrap_or(Err(TransitError::Status(404)))?;
        let mut spool = Spool::new(body.len() as u64)?;
        spool.push(&body)?;
        spool.finish()
    }
}

#[derive(Default)]
struct Memory {
    /// Each version with the bytes its file held when it was stored.
    rows: Mutex<Vec<(NewVersion, Vec<u8>)>>,
    /// The file of every version handed to `store`.
    files: Mutex<Vec<PathBuf>>,
    /// Whether `store` fails.
    refuses: bool,
}

impl Memory {
    fn kept(&self, feed: &str) -> Vec<(NewVersion, Vec<u8>)> {
        self.rows.lock().unwrap().iter().filter(|(v, _)| v.feed_id == feed).cloned().collect()
    }
}

#[async_trait]
impl TransitRepo for Memory {
    async fn has_version(&self, feed_id: &str, sha1: &str) -> Result<bool, TransitError> {
        Ok(self.rows.lock().unwrap().iter().any(|(v, _)| v.feed_id == feed_id && v.transitland_sha1 == sha1))
    }
    async fn store(&self, version: NewVersion) -> Result<(), TransitError> {
        self.files.lock().unwrap().push(version.body.clone());
        let body = std::fs::read(&version.body).map_err(|_| TransitError::Store)?;
        if self.refuses {
            return Err(TransitError::Store);
        }
        let mut rows = self.rows.lock().unwrap();
        if !rows.iter().any(|(v, _)| v.feed_id == version.feed_id && v.transitland_sha1 == version.transitland_sha1) {
            rows.push((version, body));
        }
        Ok(())
    }
    async fn purge(&self, _: OffsetDateTime) -> Result<usize, TransitError> {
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
                byte_size: v.byte_size,
            })
            .collect();
        found.sort_by_key(|v| std::cmp::Reverse(v.fetched_at));
        Ok(found)
    }
    async fn to_load(&self, _: &str, _: i32) -> Result<Option<String>, TransitError> {
        unimplemented!("a refresh does not load")
    }
    async fn read(&self, _: &str, _: &str, _: &Path) -> Result<(), TransitError> {
        unimplemented!("a refresh does not load")
    }
    async fn save_schedule(&self, _: &str, _: &str, _: i32, _: OffsetDateTime, _: &TransitNetwork) -> Result<(), TransitError> {
        unimplemented!("a refresh does not load")
    }
    async fn save_refusal(&self, _: &str, _: &str, _: i32, _: OffsetDateTime, _: &str) -> Result<(), TransitError> {
        unimplemented!("a refresh does not load")
    }
}

fn feed(n: usize) -> Feed {
    Feed { id: format!("f-test{n}"), url: format!("https://agency{n}.example/gtfs.zip") }
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

const ZIP: &[u8] = b"PK\x03\x04 a tiny recorded feed";

/// Everything logged by this test binary, from the first call on.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Log {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// A global subscriber, not one of this thread's: tracing would otherwise remember that a test of another thread wanted
/// none of a line, and drop it here too.
fn capture_logs() -> Log {
    let log = Log::default();
    let sink = log.clone();
    tracing::subscriber::set_global_default(tracing_subscriber::fmt().with_writer(move || sink.clone()).with_ansi(false).finish()).unwrap();
    log
}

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
    let (v, body) = &kept[0];
    assert_eq!(v.feed_id, f.id);
    assert_eq!(v.transitland_sha1, "abc123sha1");
    assert_eq!(v.sha256, sha256_hex(ZIP));
    assert_eq!(v.fetched_at, now());
    assert_eq!(v.source_url, f.url);
    assert_eq!(v.byte_size, ZIP.len() as i64);
    assert_eq!(body, ZIP);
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
    api.download_is(&c, Err(TransitError::TooLarge));
    let report = refresh(&api, &repo, &[a.clone(), b.clone(), c.clone(), d.clone(), e.clone()], now()).await;
    assert_eq!((report.stored, report.failed), (2, 3), "{report:?}");
    for failing in [&a, &b, &c] {
        let kept = repo.kept(&failing.id);
        assert_eq!(kept.len(), 1, "{}: the version before it stays, and nothing partial is added", failing.id);
        assert_eq!(kept[0].0.transitland_sha1, "v1");
        assert_eq!(kept[0].1, ZIP);
    }
    for fine in [&d, &e] {
        assert_eq!(repo.kept(&fine.id).len(), 2, "{} still ran after the failures before it", fine.id);
    }
}

#[tokio::test]
async fn the_downloaded_file_is_removed_once_the_store_has_answered() {
    let f = feed(1);
    let api = Recorded::default();
    api.feed(&f, "v1", ZIP);
    for refuses in [false, true] {
        let repo = Memory { refuses, ..Memory::default() };
        let report = refresh(&api, &repo, std::slice::from_ref(&f), now()).await;
        assert_eq!((report.stored, report.failed), if refuses { (0, 1) } else { (1, 0) });
        let files = repo.files.lock().unwrap();
        assert_eq!(files.len(), 1);
        assert!(!files[0].exists(), "refuses: {refuses}");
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
    let log = capture_logs();
    let (a, b) = (feed(1), feed(2));
    let api = Recorded::default();
    api.api_fails(&a);
    api.feed(&b, "v1", ZIP);
    api.download_is(&b, Err(TransitError::Network));
    refresh(&api, &Memory::default(), &[a.clone(), b.clone()], now()).await;
    let text = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    assert!(text.contains(&a.id) && text.contains(&b.id), "each failure is logged with its feed: {text}");
    assert!(!text.contains("apikey") && !text.to_lowercase().contains("authorization"), "{text}");
    assert!(!text.contains("https://"), "no address in the log: {text}");
}
