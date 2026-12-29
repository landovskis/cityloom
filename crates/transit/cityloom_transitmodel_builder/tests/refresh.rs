//! A refresh of the transit feeds, against recorded Transitland and agency answers: no network, no database.
mod support;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use async_trait::async_trait;
use cityloom_transitmodel::{Feed, LatestVersion, NewVersion, TransitNetwork, VersionMeta, retention_cutoff};
use cityloom_transitmodel_builder::spool::{Download, Spool};
use cityloom_transitmodel_builder::{LOADER_VERSION, TransitError, TransitRepo, TransitlandApi, feeds, refresh};
use sha2::{Digest, Sha256};
use support::{Files, H};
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
    /// What each version of a feed, by feed and sha1, was last loaded or refused with, and by which loader.
    loads: Mutex<HashMap<(String, String), (i32, OffsetDateTime, Load)>>,
    /// Every refusal handed in.
    refusals: Mutex<Vec<String>>,
    /// Where each version's file was asked to be written.
    reads: Mutex<Vec<PathBuf>>,
    /// Whether `save_schedule` fails.
    saves_fail: AtomicBool,
    /// Whether `read` fails as the database would.
    reads_fail: bool,
    /// Whether `read` leaves no file, as a disk that lost it would.
    reads_lose_the_file: bool,
    /// Whether `read` panics, which leaves a load unfinished as a killed process does.
    reads_panic: AtomicBool,
    /// Whether `save_refusal` fails.
    refusals_fail: AtomicBool,
    /// The unfinished tries of each version, by feed and sha1: the loader that made them and how many.
    tries: Mutex<HashMap<(String, String), (i32, i32)>>,
    /// The stores, purges and reads, in order.
    events: Mutex<Vec<String>>,
}

#[derive(Debug, Clone)]
enum Load {
    Schedule(Box<TransitNetwork>),
    Refusal,
}

impl Memory {
    fn kept(&self, feed: &str) -> Vec<(NewVersion, Vec<u8>)> {
        self.rows.lock().unwrap().iter().filter(|(v, _)| v.feed_id == feed).cloned().collect()
    }
    fn load(&self, feed: &str, sha1: &str) -> Option<(i32, OffsetDateTime, Load)> {
        self.loads.lock().unwrap().get(&(feed.to_string(), sha1.to_string())).cloned()
    }
    fn schedule(&self, feed: &str, sha1: &str) -> TransitNetwork {
        match self.load(feed, sha1) {
            Some((_, _, Load::Schedule(network))) => *network,
            other => panic!("no schedule of {feed} {sha1}: {other:?}"),
        }
    }
    /// Keeps a version as a run before this one would have.
    fn keeps(&self, feed: &Feed, sha1: &str, body: &[u8]) {
        let version = NewVersion {
            feed_id: feed.id.clone(),
            transitland_sha1: sha1.into(),
            sha256: sha256_hex(body),
            fetched_at: datetime!(2026-12-21 09:00 UTC),
            source_url: feed.url.clone(),
            body: PathBuf::new(),
            byte_size: body.len() as i64,
        };
        self.rows.lock().unwrap().push((version, body.to_vec()));
    }
}

#[async_trait]
impl TransitRepo for Memory {
    async fn has_version(&self, feed_id: &str, sha1: &str) -> Result<bool, TransitError> {
        Ok(self.rows.lock().unwrap().iter().any(|(v, _)| v.feed_id == feed_id && v.transitland_sha1 == sha1))
    }
    async fn store(&self, version: NewVersion) -> Result<(), TransitError> {
        self.files.lock().unwrap().push(version.body.clone());
        self.events.lock().unwrap().push(format!("store {}", version.feed_id));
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
    async fn purge(&self, cutoff: OffsetDateTime) -> Result<usize, TransitError> {
        self.events.lock().unwrap().push(format!("purge {cutoff}"));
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
    async fn to_load(&self, feed_id: &str, loader_version: i32) -> Result<Option<String>, TransitError> {
        let newest = self.kept(feed_id).into_iter().max_by_key(|(v, _)| v.fetched_at).map(|(v, _)| v.transitland_sha1);
        Ok(newest.filter(|sha1| self.load(feed_id, sha1).is_none_or(|(by, _, _)| by < loader_version)))
    }
    async fn read(&self, feed_id: &str, sha1: &str, into: &Path) -> Result<(), TransitError> {
        self.reads.lock().unwrap().push(into.to_path_buf());
        self.events.lock().unwrap().push(format!("read {feed_id}"));
        assert!(!self.reads_panic.load(Ordering::SeqCst), "the process dies here");
        if self.reads_fail {
            return Err(TransitError::Store);
        }
        if self.reads_lose_the_file {
            return Ok(());
        }
        let body = self.kept(feed_id).into_iter().find(|(v, _)| v.transitland_sha1 == sha1).ok_or(TransitError::Store)?.1;
        std::fs::write(into, body).map_err(|_| TransitError::Store)
    }
    async fn save_schedule(&self, feed_id: &str, sha1: &str, loader_version: i32, at: OffsetDateTime, network: &TransitNetwork) -> Result<(), TransitError> {
        if self.saves_fail.load(Ordering::SeqCst) {
            return Err(TransitError::Store);
        }
        self.tries.lock().unwrap().remove(&(feed_id.into(), sha1.into()));
        let load = (loader_version, at, Load::Schedule(Box::new(network.clone())));
        self.loads.lock().unwrap().insert((feed_id.into(), sha1.into()), load);
        Ok(())
    }
    async fn save_refusal(&self, feed_id: &str, sha1: &str, loader_version: i32, at: OffsetDateTime, error: &str) -> Result<(), TransitError> {
        if self.refusals_fail.load(Ordering::SeqCst) {
            return Err(TransitError::Store);
        }
        self.tries.lock().unwrap().remove(&(feed_id.into(), sha1.into()));
        self.refusals.lock().unwrap().push(error.into());
        self.loads.lock().unwrap().insert((feed_id.into(), sha1.into()), (loader_version, at, Load::Refusal));
        Ok(())
    }
    async fn begin_load(&self, feed_id: &str, sha1: &str, loader_version: i32, most: i32) -> Result<bool, TransitError> {
        let mut tries = self.tries.lock().unwrap();
        let entry = tries.entry((feed_id.into(), sha1.into())).or_insert((loader_version, 0));
        if entry.0 != loader_version {
            *entry = (loader_version, 0);
        }
        if entry.1 >= most {
            return Ok(false);
        }
        entry.1 += 1;
        Ok(true)
    }
    async fn undo_load(&self, feed_id: &str, sha1: &str, loader_version: i32) -> Result<(), TransitError> {
        if let Some(entry) = self.tries.lock().unwrap().get_mut(&(feed_id.into(), sha1.into()))
            && entry.0 == loader_version
        {
            entry.1 -= 1;
        }
        Ok(())
    }
}

/// A feed the reader takes: one bus trip of route R1.
fn gtfs_zip() -> Vec<u8> {
    let mut files = Files::new();
    files.ab("WK", "T1", 8 * H);
    files.zip()
}

/// Each file a `read` was asked for is gone, with the directory made for it.
fn assert_scratch_removed(repo: &Memory) {
    let reads = repo.reads.lock().unwrap();
    assert!(!reads.is_empty());
    for path in reads.iter() {
        assert!(!path.parent().expect("a directory").exists(), "{}", path.display());
    }
}

fn feed(n: usize) -> Feed {
    Feed {
        id: format!("f-test{n}"),
        url: format!("https://agency{n}.example/gtfs.zip"),
        agency: "Agency".into(),
        licence: "CC BY 4.0".into(),
        licence_url: "https://agency.example/licence".into(),
        credit: None,
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

const ZIP: &[u8] = b"PK\x03\x04 a tiny recorded feed";

/// Everything logged by this test binary.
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
    static LOG: OnceLock<Log> = OnceLock::new();
    LOG.get_or_init(|| {
        let log = Log::default();
        let sink = log.clone();
        tracing::subscriber::set_global_default(tracing_subscriber::fmt().with_writer(move || sink.clone()).with_ansi(false).finish()).unwrap();
        log
    })
    .clone()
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
    let (a, b, c) = (feed(1), feed(2), feed(3));
    let api = Recorded::default();
    api.api_fails(&a);
    api.feed(&b, "v1", ZIP);
    api.download_is(&b, Err(TransitError::Network));
    api.feed(&c, "v1", ZIP);
    refresh(&api, &Memory::default(), &[a.clone(), b.clone(), c.clone()], now()).await;
    let text = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    assert!(text.contains(&a.id) && text.contains(&b.id), "each failure is logged with its feed: {text}");
    assert!(text.lines().any(|line| line.contains(&c.id) && line.contains("the file is not a zip")), "a refusal is logged with its feed: {text}");
    assert!(!text.contains("apikey") && !text.to_lowercase().contains("authorization"), "{text}");
    assert!(!text.contains("https://"), "no address in the log: {text}");
}

#[tokio::test]
async fn a_new_version_is_loaded() {
    let f = feed(1);
    let api = Recorded::default();
    api.feed(&f, "v1", &gtfs_zip());
    let repo = Memory::default();
    let report = refresh(&api, &repo, std::slice::from_ref(&f), now()).await;
    assert_eq!((report.stored, report.loaded, report.load_failed), (1, 1, 0));
    let network = repo.schedule(&f.id, "v1");
    assert_eq!(network.routes.iter().map(|route| route.id.as_str()).collect::<Vec<_>>(), ["R1"]);
    assert_eq!(network.feeds, std::slice::from_ref(&f));
    // The one Wednesday left from the day of the run, and the seven before it: the earliest of equals.
    assert_eq!(network.seasons[0].dates.weekday, Some(time::macros::date!(2026 - 11 - 11)), "counted from the day of the run");
    let (by, at, _) = repo.load(&f.id, "v1").unwrap();
    assert_eq!((by, at), (LOADER_VERSION, now()));
    assert_scratch_removed(&repo);
    let again = refresh(&api, &repo, std::slice::from_ref(&f), now()).await;
    assert_eq!((again.loaded, again.load_failed), (0, 0), "not loaded twice");
}

#[tokio::test]
async fn a_kept_version_without_a_schedule_is_loaded() {
    let f = feed(1);
    let api = Recorded::default();
    api.feed(&f, "v1", ZIP);
    let repo = Memory::default();
    repo.keeps(&f, "v1", &gtfs_zip());
    let report = refresh(&api, &repo, std::slice::from_ref(&f), now()).await;
    assert_eq!((report.skipped, report.loaded, report.load_failed), (1, 1, 0));
    assert_eq!(repo.schedule(&f.id, "v1").routes.len(), 1);
}

#[tokio::test]
async fn a_refused_feed_is_recorded_once() {
    let f = feed(1);
    let api = Recorded::default();
    api.feed(&f, "v1", ZIP);
    let repo = Memory::default();
    let report = refresh(&api, &repo, std::slice::from_ref(&f), now()).await;
    assert_eq!((report.stored, report.loaded, report.load_failed), (1, 0, 1));
    assert_eq!(*repo.refusals.lock().unwrap(), ["the file is not a zip"]);
    assert_scratch_removed(&repo);
    let again = refresh(&api, &repo, std::slice::from_ref(&f), now()).await;
    assert_eq!((again.loaded, again.load_failed), (0, 0));
    assert_eq!(repo.refusals.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_failed_fetch_still_loads_what_is_kept() {
    let f = feed(1);
    let api = Recorded::default();
    api.api_fails(&f);
    let repo = Memory::default();
    repo.keeps(&f, "v1", &gtfs_zip());
    let report = refresh(&api, &repo, std::slice::from_ref(&f), now()).await;
    assert_eq!((report.failed, report.loaded, report.load_failed), (1, 1, 0));
}

#[tokio::test]
async fn a_database_failure_records_no_refusal() {
    let f = feed(1);
    let api = Recorded::default();
    api.feed(&f, "v1", &gtfs_zip());
    let repo = Memory::default();
    repo.saves_fail.store(true, Ordering::SeqCst);
    // More runs than a version has tries: a failure of ours uses none.
    for _ in 0..3 {
        let report = refresh(&api, &repo, std::slice::from_ref(&f), now()).await;
        assert_eq!((report.loaded, report.load_failed), (0, 1));
    }
    assert!(repo.refusals.lock().unwrap().is_empty());
    assert_eq!(repo.reads.lock().unwrap().len(), 3, "tried each time");
    repo.saves_fail.store(false, Ordering::SeqCst);
    let report = refresh(&api, &repo, std::slice::from_ref(&f), now()).await;
    assert_eq!((report.loaded, report.load_failed), (1, 0), "tried again on the next run");
}

#[tokio::test]
async fn a_file_that_cannot_be_read_back_or_is_lost_from_our_disk_records_no_refusal() {
    let f = feed(1);
    let api = Recorded::default();
    api.feed(&f, "v1", &gtfs_zip());
    for repo in [Memory { reads_fail: true, ..Memory::default() }, Memory { reads_lose_the_file: true, ..Memory::default() }] {
        for _ in 0..3 {
            let report = refresh(&api, &repo, std::slice::from_ref(&f), now()).await;
            assert_eq!((report.loaded, report.load_failed), (0, 1));
        }
        assert_eq!(repo.reads.lock().unwrap().len(), 3, "tried each time");
        assert!(repo.refusals.lock().unwrap().is_empty());
        assert!(repo.load(&f.id, "v1").is_none());
        assert_scratch_removed(&repo);
    }
}

#[tokio::test]
async fn every_feed_is_fetched_and_the_old_versions_purged_before_any_schedule_is_loaded() {
    let (a, b) = (feed(1), feed(2));
    let api = Recorded::default();
    api.feed(&a, "v1", &gtfs_zip());
    api.feed(&b, "v1", &gtfs_zip());
    let repo = Memory::default();
    let report = refresh(&api, &repo, &[a.clone(), b.clone()], now()).await;
    assert_eq!((report.stored, report.loaded), (2, 2));
    let purge = format!("purge {}", retention_cutoff(now()));
    let expected = [format!("store {}", a.id), format!("store {}", b.id), purge, format!("read {}", a.id), format!("read {}", b.id)];
    assert_eq!(*repo.events.lock().unwrap(), expected);
}

#[tokio::test]
async fn a_version_whose_load_twice_did_not_finish_is_not_tried_again() {
    let log = capture_logs();
    let (a, b) = (feed(61), feed(62));
    let api = Arc::new(Recorded::default());
    api.api_fails(&a);
    api.api_fails(&b);
    let repo = Arc::new(Memory::default());
    repo.keeps(&a, "v1", &gtfs_zip());
    // The process dies in the load, twice.
    repo.reads_panic.store(true, Ordering::SeqCst);
    for _ in 0..2 {
        let (api, repo, a) = (api.clone(), repo.clone(), a.clone());
        let died = tokio::spawn(async move { refresh(api.as_ref(), repo.as_ref(), &[a], now()).await }).await;
        assert!(died.is_err());
    }
    repo.reads_panic.store(false, Ordering::SeqCst);
    repo.keeps(&b, "v1", &gtfs_zip());
    let report = refresh(api.as_ref(), repo.as_ref(), &[a.clone(), b.clone()], now()).await;
    assert_eq!((report.loaded, report.load_failed), (1, 1), "the feed after it is loaded");
    assert_eq!(repo.reads.lock().unwrap().len(), 3, "not read a third time");
    assert!(repo.load(&a.id, "v1").is_none());
    let text = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    assert!(text.lines().any(|line| line.contains(&a.id) && line.contains("not tried again")), "{text}");
}

#[tokio::test]
async fn a_refusal_that_cannot_be_saved_is_still_logged_and_uses_no_try() {
    let log = capture_logs();
    let f = feed(71);
    let api = Recorded::default();
    api.feed(&f, "v1", ZIP);
    let repo = Memory::default();
    repo.refusals_fail.store(true, Ordering::SeqCst);
    for _ in 0..3 {
        let report = refresh(&api, &repo, std::slice::from_ref(&f), now()).await;
        assert_eq!((report.loaded, report.load_failed), (0, 1));
    }
    assert_eq!(repo.reads.lock().unwrap().len(), 3);
    let text = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    assert!(text.lines().any(|line| line.contains(&f.id) && line.contains("the file is not a zip")), "{text}");
    repo.refusals_fail.store(false, Ordering::SeqCst);
    refresh(&api, &repo, std::slice::from_ref(&f), now()).await;
    assert_eq!(*repo.refusals.lock().unwrap(), ["the file is not a zip"]);
}
