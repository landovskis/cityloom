//! The daily purge of expired shares.
use cityloom_store::share::{Purged, SharePurge};

/// Purges once the database is ready (`ready`, set when the migrations have run: before, the table may not exist yet),
/// and then once a day. A link to an expired share is refused on read anyway, so a missed day keeps a sealed body a
/// little longer, never serves it.
pub fn spawn_purge(
    repo: std::sync::Arc<dyn SharePurge>,
    clock: std::sync::Arc<dyn cityloom_store::clock::Clock>,
    ready: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        while !ready.load(std::sync::atomic::Ordering::Acquire) {
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
        let mut every_day = tokio::time::interval(std::time::Duration::from_secs(24 * 3600));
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
    use super::*;
    use async_trait::async_trait;
    use cityloom_store::clock::FixedClock;
    use cityloom_store::share::ShareError;
    use time::OffsetDateTime;

    fn at(days: i64) -> OffsetDateTime {
        OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap() + time::Duration::days(days)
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
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};
        let repo = Arc::new(Counting::default());
        let ready = Arc::new(AtomicBool::new(false));
        let clock = Arc::new(FixedClock::new(at(0)));
        let handle = spawn_purge(repo.clone(), clock, ready.clone());
        tokio::time::advance(std::time::Duration::from_secs(30)).await;
        tokio::task::yield_now().await;
        assert_eq!(repo.0.load(Ordering::SeqCst), 0, "not before the migrations have run");
        ready.store(true, Ordering::Release);
        tokio::time::advance(std::time::Duration::from_secs(2)).await;
        tokio::task::yield_now().await;
        tokio::task::yield_now().await;
        assert_eq!(repo.0.load(Ordering::SeqCst), 1, "once ready, at once");
        tokio::time::advance(std::time::Duration::from_secs(24 * 3600 + 1)).await;
        tokio::task::yield_now().await;
        tokio::task::yield_now().await;
        assert_eq!(repo.0.load(Ordering::SeqCst), 2, "then a day later");
        handle.abort();
    }
}
