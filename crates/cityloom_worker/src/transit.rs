//! The transit feeds: the weekly run of `cityloom_transitmodel_builder`'s refresh, and the purge after it, as a
//! Temporal workflow, which `TransitJob` has scheduled for Monday 04:00 in Toronto.
//! What is kept is `cityloom_store`'s `db/transit.rs`; nothing reads a feed here.
use std::sync::Arc;
use std::time::Duration;

use cityloom_transitmodel::{Feed, retention_cutoff};
use cityloom_transitmodel_builder::{TransitRepo, TransitlandApi, refresh_feed};
use serde::{Deserialize, Serialize};
use temporalio_client::schedules::ScheduleAction;
use temporalio_common::RetryPolicy;
use temporalio_macros::{activities, workflow, workflow_methods};
use temporalio_sdk::activities::{ActivityContext, ActivityError};
use temporalio_sdk::{ActivityOptions, ApplicationFailure, WorkerOptionsBuilder, WorkflowContext, WorkflowRegistrationError, WorkflowResult};
use time::OffsetDateTime;

use crate::jobs::{Job, JobSpec, Schedule};

pub struct TransitActivities {
    pub repo: Arc<dyn TransitRepo>,
    /// `None` without a Transitland key: transit data is off.
    pub api: Option<Arc<dyn TransitlandApi>>,
    pub feeds: Vec<Feed>,
}

// What these take, return and fail with is kept in the workflow's history: feed ids, times, counts and the fixed
// kinds of `TransitError`, never a key or an address.
#[activities]
impl TransitActivities {
    /// The feeds to refresh: none without a key.
    #[activity]
    pub async fn feed_ids(self: Arc<Self>, _ctx: ActivityContext) -> Result<Vec<String>, ActivityError> {
        let feeds: &[Feed] = if self.api.is_some() { &self.feeds } else { &[] };
        Ok(feeds.iter().map(|feed| feed.id.clone()).collect())
    }

    /// Refreshes one feed as of `now_unix`; whether a new version was kept.
    #[activity]
    pub async fn refresh_feed_by_id(self: Arc<Self>, _ctx: ActivityContext, (id, now_unix): (String, i64)) -> Result<bool, ActivityError> {
        // Neither can come right on another attempt: the key and the list change only with a deploy.
        let api = self.api.as_ref().ok_or_else(|| ActivityError::application(ApplicationFailure::non_retryable("transit data is off")))?;
        let feed = self
            .feeds
            .iter()
            .find(|feed| feed.id == id)
            .ok_or_else(|| ActivityError::application(ApplicationFailure::non_retryable("no such transit feed")))?;
        refresh_feed(api.as_ref(), self.repo.as_ref(), feed, OffsetDateTime::from_unix_timestamp(now_unix)?).await.map_err(|error| {
            tracing::warn!(feed = %feed.id, %error, "a transit feed could not be fetched; the version before it stays");
            ActivityError::application(ApplicationFailure::new(error))
        })
    }

    /// Drops the versions past retention at `now_unix`; how many.
    #[activity]
    pub async fn purge_versions(self: Arc<Self>, _ctx: ActivityContext, now_unix: i64) -> Result<u64, ActivityError> {
        match self.repo.purge(retention_cutoff(OffsetDateTime::from_unix_timestamp(now_unix)?)).await {
            Ok(dropped) => {
                tracing::info!(dropped, "old transit feed versions purged");
                Ok(dropped as u64)
            }
            Err(error) => {
                tracing::warn!(%error, "old transit feed versions could not be purged");
                Err(ActivityError::application(ApplicationFailure::new(error)))
            }
        }
    }
}

pub struct TransitJob {
    pub repo: Arc<dyn TransitRepo>,
    pub api: Option<Arc<dyn TransitlandApi>>,
    pub feeds: Vec<Feed>,
}

impl Job for TransitJob {
    fn spec(&self) -> JobSpec {
        JobSpec {
            id: "transit-refresh",
            schedule: Schedule::Cron { expression: "0 4 * * MON", timezone: "America/Toronto" },
            run_timeout: Duration::from_secs(48 * 60 * 60),
            run_at_start: false,
        }
    }

    fn action(&self, task_queue: &str) -> ScheduleAction {
        ScheduleAction::start_workflow(TransitRefreshWorkflow::run, (), task_queue, self.spec().id)
    }

    fn register(&self, options: WorkerOptionsBuilder) -> Result<WorkerOptionsBuilder, WorkflowRegistrationError> {
        options
            .register_activities(TransitActivities { repo: self.repo.clone(), api: self.api.clone(), feeds: self.feeds.clone() })
            .register_workflow::<TransitRefreshWorkflow>()
    }
}

/// How a feed's activity runs: half an hour an attempt, three attempts.
fn feed_options() -> ActivityOptions {
    ActivityOptions::with_start_to_close_timeout(Duration::from_secs(1800)).retry_policy(RetryPolicy::builder().maximum_attempts(3).build()).build()
}

/// What one run of the workflow did with the feeds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    pub stored: u32,
    pub skipped: u32,
    pub failed: u32,
}

#[workflow]
#[derive(Default)]
pub struct TransitRefreshWorkflow;

#[workflow_methods]
impl TransitRefreshWorkflow {
    #[run]
    pub async fn run(ctx: &mut WorkflowContext<Self>) -> WorkflowResult<Summary> {
        // One time for the whole run: the versions' date and the purge's cutoff.
        let now = crate::unix_seconds(ctx.workflow_time());
        let mut summary = Summary::default();
        // The list comes from an activity, so a deploy during a run cannot change what its history asks for.
        let ids = ctx.execute_activity(TransitActivities::feed_ids, (), crate::purge_options()).await?;
        if ids.is_empty() {
            if !ctx.is_replaying() {
                tracing::info!("transit data is off: there are no feeds to fetch");
            }
            return Ok(summary);
        }
        // One after the other, never together: each feed may be `MAX_FEED_BYTES` in memory.
        for id in ids {
            match ctx.execute_activity(TransitActivities::refresh_feed_by_id, (id, now), feed_options()).await {
                Ok(true) => summary.stored += 1,
                Ok(false) => summary.skipped += 1,
                Err(_) => summary.failed += 1,
            }
        }
        if !ctx.is_replaying() {
            tracing::info!(stored = summary.stored, skipped = summary.skipped, failed = summary.failed, "transit feeds refreshed");
        }
        ctx.execute_activity(TransitActivities::purge_versions, now, crate::purge_options()).await?;
        // A revoked key fails them all: a run that fetched nothing must not look healthy.
        if summary.stored == 0 && summary.skipped == 0 {
            return Err(ApplicationFailure::non_retryable("every transit feed failed").into());
        }
        Ok(summary)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use async_trait::async_trait;
    use cityloom_transitmodel::{LatestVersion, NewVersion, VersionMeta};
    use cityloom_transitmodel_builder::TransitError;
    use cityloom_transitmodel_builder::spool::{Download, Spool};
    use temporalio_sdk::ApplicationFailure;
    use temporalio_sdk::activities::ActivityError;
    use temporalio_sdk::testing::{ActivityEnvironment, ActivityEnvironmentError};

    use super::*;

    const T0: i64 = 1_800_000_000;

    /// A Transitland with one version of every feed, whose downloads may fail.
    #[derive(Default)]
    struct Recorded {
        downloads: AtomicUsize,
        down: bool,
    }

    #[async_trait]
    impl TransitlandApi for Recorded {
        async fn latest_version(&self, _: &str) -> Result<LatestVersion, TransitError> {
            Ok(LatestVersion { sha1: "v1".into(), fetched_at: None })
        }
        async fn download(&self, _: &str) -> Result<Download, TransitError> {
            self.downloads.fetch_add(1, Ordering::SeqCst);
            if self.down {
                return Err(TransitError::Network);
            }
            let mut spool = Spool::new(64)?;
            spool.push(b"PK a tiny feed")?;
            spool.finish()
        }
    }

    #[derive(Default)]
    struct Memory {
        kept: Mutex<Vec<NewVersion>>,
        purges: Mutex<Vec<OffsetDateTime>>,
    }

    #[async_trait]
    impl TransitRepo for Memory {
        async fn has_version(&self, feed_id: &str, _: &str) -> Result<bool, TransitError> {
            Ok(self.kept.lock().unwrap().iter().any(|kept| kept.feed_id == feed_id))
        }
        async fn store(&self, version: NewVersion) -> Result<(), TransitError> {
            self.kept.lock().unwrap().push(version);
            Ok(())
        }
        async fn purge(&self, cutoff: OffsetDateTime) -> Result<usize, TransitError> {
            self.purges.lock().unwrap().push(cutoff);
            Ok(3)
        }
        async fn list(&self, _: &str) -> Result<Vec<VersionMeta>, TransitError> {
            Ok(Vec::new())
        }
    }

    fn feed() -> Feed {
        Feed { id: "f-test1".into(), url: "https://agency1.example/gtfs.zip".into() }
    }

    fn environment(repo: Arc<Memory>, api: Option<Arc<Recorded>>) -> ActivityEnvironment {
        let api = api.map(|api| api as Arc<dyn TransitlandApi>);
        ActivityEnvironment::builder_with_default().register_activities(TransitActivities { repo, api, feeds: vec![feed()] }).build()
    }

    fn failure(error: ActivityEnvironmentError) -> Box<ApplicationFailure> {
        let ActivityEnvironmentError::Activity(ActivityError::Application(failure)) = error else {
            panic!("not an application failure: {error:?}");
        };
        failure
    }

    #[tokio::test]
    async fn without_a_key_there_are_no_feeds() {
        let with = environment(Arc::default(), Some(Arc::default())).run(TransitActivities::feed_ids, ()).await.unwrap();
        assert_eq!(with, vec!["f-test1".to_string()]);
        let without = environment(Arc::default(), None).run(TransitActivities::feed_ids, ()).await.unwrap();
        assert!(without.is_empty(), "{without:?}");
    }

    #[tokio::test]
    async fn a_feed_is_fetched_and_kept_once() {
        let repo = Arc::new(Memory::default());
        let api = Arc::new(Recorded::default());
        let environment = environment(repo.clone(), Some(api.clone()));
        let input = ("f-test1".to_string(), T0);
        assert!(environment.run(TransitActivities::refresh_feed_by_id, input.clone()).await.unwrap());
        assert!(!environment.run(TransitActivities::refresh_feed_by_id, input).await.unwrap());
        assert_eq!(api.downloads.load(Ordering::SeqCst), 1);
        let kept = repo.kept.lock().unwrap();
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].fetched_at, OffsetDateTime::from_unix_timestamp(T0).unwrap());
    }

    #[tokio::test]
    async fn an_unknown_feed_id_is_not_retried() {
        let environment = environment(Arc::default(), Some(Arc::default()));
        let error = environment.run(TransitActivities::refresh_feed_by_id, ("f-gone".to_string(), T0)).await.unwrap_err();
        assert!(failure(error).is_non_retryable());
    }

    #[tokio::test]
    async fn a_failed_download_reports_its_kind_only() {
        let environment = environment(Arc::default(), Some(Arc::new(Recorded { down: true, ..Recorded::default() })));
        let error = environment.run(TransitActivities::refresh_feed_by_id, ("f-test1".to_string(), T0)).await.unwrap_err();
        let failure = failure(error);
        assert!(!failure.is_non_retryable());
        // Nothing but the kind, so no address.
        assert_eq!(failure.to_string(), "the network failed");
    }

    #[tokio::test]
    async fn purge_uses_the_retention_cutoff_of_the_given_time() {
        let repo = Arc::new(Memory::default());
        let dropped = environment(repo.clone(), None).run(TransitActivities::purge_versions, T0).await.unwrap();
        assert_eq!(dropped, 3);
        assert_eq!(*repo.purges.lock().unwrap(), vec![retention_cutoff(OffsetDateTime::from_unix_timestamp(T0).unwrap())]);
    }
}
