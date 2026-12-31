//! The daily purges. Each waits for the migrations (`ready`), which make the tables it purges, runs at once and then
//! once a day. What has expired is refused on read anyway, so a missed day serves nothing it should not.
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use cityloom_storage::accounts::SessionPurge;
use cityloom_storage::clock::Clock;
use cityloom_storage::share::{Purged, SharePurge};
use tokio::task::JoinHandle;

/// Waits for `ready`, looking once a second.
async fn until(ready: &AtomicBool) {
    while !ready.load(Ordering::Acquire) {
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

/// The purge of expired sessions, once the database is ready and then daily.
pub fn spawn_session_cleanup(repo: Arc<dyn SessionPurge>, clock: Arc<dyn Clock>, ready: Arc<AtomicBool>) -> JoinHandle<()> {
    tokio::spawn(async move {
        until(&ready).await;
        let mut every_day = tokio::time::interval(Duration::from_secs(24 * 3600));
        loop {
            every_day.tick().await; // the first tick is at once: that is the start-up pass
            match repo.delete_expired_sessions(clock.now()).await {
                Ok(n) => tracing::info!(deleted = n, "expired sessions removed"),
                Err(e) => tracing::warn!(%e, "expired sessions could not be removed"),
            }
        }
    })
}

/// Purges once the database is ready (`ready`, set when the migrations have run: before, the table may not exist yet),
/// and then once a day. A link to an expired share is refused on read anyway, so a missed day keeps a sealed body a
/// little longer, never serves it.
pub fn spawn_share_purge(repo: Arc<dyn SharePurge>, clock: Arc<dyn Clock>, ready: Arc<AtomicBool>) -> JoinHandle<()> {
    tokio::spawn(async move {
        until(&ready).await;
        let mut every_day = tokio::time::interval(Duration::from_secs(24 * 3600));
        loop {
            every_day.tick().await; // the first tick is at once: that is the start-up pass
            match repo.purge(clock.now()).await {
                Ok(Purged { bodies, markers }) => tracing::info!(bodies, markers, "expired shares purged"),
                Err(e) => tracing::warn!(%e, "expired shares could not be purged"),
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use cityloom_storage::accounts::{IdentityInput, MemoryRepo, Repo};
    use cityloom_storage::clock::FixedClock;
    use cityloom_storage::crypto::LookupKey;
    use cityloom_storage::share::ShareError;
    use time::OffsetDateTime;

    use super::*;

    fn t0() -> OffsetDateTime {
        OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap()
    }

    async fn run_for(seconds: u64) {
        tokio::time::advance(Duration::from_secs(seconds)).await;
        tokio::task::yield_now().await;
        tokio::task::yield_now().await;
    }

    #[tokio::test(start_paused = true)]
    async fn expired_sessions_are_deleted_once_the_database_is_ready_and_then_daily() {
        let r = Arc::new(MemoryRepo::new(LookupKey::new([1u8; 32].into())));
        let u = r.create_user("Ada", &IdentityInput { provider: "p".into(), sub: "s".into(), label: None }).await.unwrap();
        r.create_session([1; 32], u, t0() - time::Duration::days(40), t0() - time::Duration::days(10)).await.unwrap();
        r.create_session([2; 32], u, t0(), t0() + time::Duration::hours(23)).await.unwrap();
        let clock = Arc::new(FixedClock::new(t0()));
        let ready = Arc::new(AtomicBool::new(false));
        let handle = spawn_session_cleanup(r.clone(), clock.clone(), ready.clone());
        run_for(30).await;
        assert!(r.session(&[1; 32]).await.unwrap().is_some(), "not before the migrations have run");
        ready.store(true, Ordering::Release);
        run_for(2).await;
        assert_eq!(r.session(&[1; 32]).await.unwrap(), None, "once ready, at once");
        assert!(r.session(&[2; 32]).await.unwrap().is_some());
        clock.advance(time::Duration::days(1));
        run_for(24 * 3600 + 1).await;
        assert_eq!(r.session(&[2; 32]).await.unwrap(), None, "a day later");
        handle.abort();
    }

    /// A `SharePurge` that counts its purges.
    #[derive(Default)]
    struct Counting(std::sync::atomic::AtomicUsize);

    #[async_trait]
    impl SharePurge for Counting {
        async fn purge(&self, _: OffsetDateTime) -> Result<Purged, ShareError> {
            self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(Purged { bodies: 1, markers: 2 })
        }
    }

    #[tokio::test(start_paused = true)]
    async fn the_first_purge_waits_for_the_database_to_be_ready_then_one_runs_each_day() {
        let repo = Arc::new(Counting::default());
        let ready = Arc::new(AtomicBool::new(false));
        let clock = Arc::new(FixedClock::new(t0()));
        let handle = spawn_share_purge(repo.clone(), clock, ready.clone());
        tokio::time::advance(Duration::from_secs(30)).await;
        tokio::task::yield_now().await;
        assert_eq!(repo.0.load(Ordering::SeqCst), 0, "not before the migrations have run");
        ready.store(true, Ordering::Release);
        tokio::time::advance(Duration::from_secs(2)).await;
        tokio::task::yield_now().await;
        tokio::task::yield_now().await;
        assert_eq!(repo.0.load(Ordering::SeqCst), 1, "once ready, at once");
        tokio::time::advance(Duration::from_secs(24 * 3600 + 1)).await;
        tokio::task::yield_now().await;
        tokio::task::yield_now().await;
        assert_eq!(repo.0.load(Ordering::SeqCst), 2, "then a day later");
        handle.abort();
    }
}
