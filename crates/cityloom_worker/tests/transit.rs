//! The weekly run of the transit feeds' refresh: when it runs and that the purge follows. The refresh itself is tested
//! in `cityloom_transitmodel_builder`.
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use cityloom_storage::clock::FixedClock;
use cityloom_transitmodel::{Feed, LatestVersion, NewVersion, TransitNetwork, VersionMeta, retention_cutoff};
use cityloom_transitmodel_builder::spool::{Download, Spool};
use cityloom_transitmodel_builder::{TransitError, TransitRepo, TransitlandApi};
use cityloom_worker::transit::{AfterRefresh, spawn_refresh};
use time::OffsetDateTime;
use time::macros::datetime;

/// A Transitland with one version of every feed, which counts its calls.
#[derive(Default)]
struct Recorded {
    api_calls: AtomicUsize,
}

impl Recorded {
    fn api_calls(&self) -> usize {
        self.api_calls.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl TransitlandApi for Recorded {
    async fn latest_version(&self, _: &str) -> Result<LatestVersion, TransitError> {
        self.api_calls.fetch_add(1, Ordering::SeqCst);
        Ok(LatestVersion { sha1: "v1".into(), fetched_at: None })
    }
    async fn download(&self, _: &str) -> Result<Download, TransitError> {
        let mut spool = Spool::new(64)?;
        spool.push(b"PK a tiny feed")?;
        spool.finish()
    }
}

/// Counts the refreshes it follows.
#[derive(Default)]
struct Followed(AtomicUsize, Arc<tokio::sync::Mutex<()>>);

#[async_trait]
impl AfterRefresh for Followed {
    async fn after_refresh(&self, _: OffsetDateTime) {
        // as the facts' run does: the refresh must have let go
        let _turn = self.1.lock().await;
        self.0.fetch_add(1, Ordering::SeqCst);
    }
    fn turns(&self) -> Arc<tokio::sync::Mutex<()>> {
        self.1.clone()
    }
}

#[derive(Default)]
struct Memory {
    kept: Mutex<Vec<String>>,
    purges: Mutex<Vec<OffsetDateTime>>,
}

#[async_trait]
impl TransitRepo for Memory {
    async fn has_version(&self, feed_id: &str, _: &str) -> Result<bool, TransitError> {
        Ok(self.kept.lock().unwrap().iter().any(|kept| kept == feed_id))
    }
    async fn store(&self, version: NewVersion) -> Result<(), TransitError> {
        self.kept.lock().unwrap().push(version.feed_id);
        Ok(())
    }
    async fn purge(&self, cutoff: OffsetDateTime) -> Result<usize, TransitError> {
        self.purges.lock().unwrap().push(cutoff);
        Ok(0)
    }
    async fn list(&self, _: &str) -> Result<Vec<VersionMeta>, TransitError> {
        Ok(Vec::new())
    }
    async fn to_load(&self, _: &str, _: i32) -> Result<Option<String>, TransitError> {
        Ok(None)
    }
    async fn read(&self, _: &str, _: &str, _: &Path) -> Result<(), TransitError> {
        unimplemented!("nothing is to load")
    }
    async fn save_schedule(&self, _: &str, _: &str, _: i32, _: OffsetDateTime, _: &TransitNetwork) -> Result<(), TransitError> {
        unimplemented!("nothing is to load")
    }
    async fn save_refusal(&self, _: &str, _: &str, _: i32, _: OffsetDateTime, _: &str) -> Result<(), TransitError> {
        unimplemented!("nothing is to load")
    }
    async fn begin_load(&self, _: &str, _: &str, _: i32, _: i32) -> Result<bool, TransitError> {
        unimplemented!("nothing is to load")
    }
    async fn undo_load(&self, _: &str, _: &str, _: i32) -> Result<(), TransitError> {
        unimplemented!("nothing is to load")
    }
}

async fn settle() {
    for _ in 0..20 {
        tokio::task::yield_now().await;
    }
}

#[tokio::test(start_paused = true)]
async fn the_refresh_task_waits_for_ready_then_runs_on_the_next_monday() {
    let f = Feed {
        id: "f-test1".into(),
        url: "https://agency1.example/gtfs.zip".into(),
        agency: "Agency".into(),
        licence: "CC BY 4.0".into(),
        licence_url: "https://agency.example/licence".into(),
        credit: None,
    };
    let api = Arc::new(Recorded::default());
    let repo = Arc::new(Memory::default());
    let friday = datetime!(2026-12-25 12:00 UTC);
    let clock = Arc::new(FixedClock::new(friday));
    let ready = Arc::new(AtomicBool::new(false));
    let followed = Arc::new(Followed::default());
    let handle = spawn_refresh(repo.clone(), api.clone(), clock.clone(), ready.clone(), vec![f.clone()], followed.clone());
    let hours = |h: u64| std::time::Duration::from_secs(h * 3600);

    tokio::time::advance(hours(100)).await;
    settle().await;
    assert_eq!(api.api_calls(), 0, "nothing before the migrations have run");

    ready.store(true, Ordering::Release);
    tokio::time::advance(std::time::Duration::from_secs(5)).await;
    settle().await;
    assert_eq!(api.api_calls(), 0, "no start-up pass: a deploy does not refresh");

    // Monday 2026-12-28 09:00 UTC is 69 hours after the clock's Friday noon.
    tokio::time::advance(hours(60)).await;
    settle().await;
    assert_eq!(api.api_calls(), 0, "not before Monday");

    clock.set(datetime!(2026-12-28 09:00:01 UTC));
    let computing = followed.1.clone().lock_owned().await;
    tokio::time::advance(hours(10)).await;
    settle().await;
    assert_eq!(api.api_calls(), 0, "not while facts are being computed");
    drop(computing);
    settle().await;
    assert_eq!(api.api_calls(), 1, "Monday 04:00 Toronto");
    assert_eq!(*repo.kept.lock().unwrap(), vec![f.id.clone()]);
    assert_eq!(*repo.purges.lock().unwrap(), vec![retention_cutoff(datetime!(2026-12-28 09:00:01 UTC))], "the purge follows each refresh");
    assert_eq!(followed.0.load(Ordering::SeqCst), 1, "and what follows it");

    tokio::time::advance(hours(24 * 5)).await;
    settle().await;
    assert_eq!(api.api_calls(), 1, "once a week");
    tokio::time::advance(hours(24 * 3)).await;
    settle().await;
    assert_eq!(api.api_calls(), 2, "and the week after");
    handle.abort();
}
