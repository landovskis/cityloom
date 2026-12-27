//! The purge of expired shares as a Temporal workflow: it runs one activity, which drops the bodies and then the old
//! markers. A link to an expired share is refused on read anyway, so a missed run serves nothing it should not.

use std::sync::Arc;
use std::time::Duration;

use cityloom_store::share::{Purged, SharePurge};
use temporalio_client::schedules::ScheduleAction;
use temporalio_macros::{activities, workflow, workflow_methods};
use temporalio_sdk::activities::{ActivityContext, ActivityError};
use temporalio_sdk::{ApplicationFailure, WorkerOptionsBuilder, WorkflowContext, WorkflowRegistrationError, WorkflowResult};
use time::OffsetDateTime;

use crate::jobs::{Job, JobSpec, Schedule};

pub struct ShareActivities {
    pub repo: Arc<dyn SharePurge>,
}

#[activities]
impl ShareActivities {
    /// Purges what has expired at `now_unix` and says how many bodies and markers went.
    #[activity]
    pub async fn purge_shares(self: Arc<Self>, _ctx: ActivityContext, now_unix: i64) -> Result<(u64, u64), ActivityError> {
        match self.repo.purge(OffsetDateTime::from_unix_timestamp(now_unix)?).await {
            Ok(Purged { bodies, markers }) => {
                tracing::info!(bodies, markers, "expired shares purged");
                Ok((bodies, markers))
            }
            // The cause goes to the log only: an activity's error is kept in the workflow's history.
            Err(e) => {
                tracing::warn!(%e, "expired shares could not be purged");
                Err(ActivityError::application(ApplicationFailure::new("expired shares could not be purged")))
            }
        }
    }
}

#[workflow]
#[derive(Default)]
pub struct SharePurgeWorkflow;

#[workflow_methods]
impl SharePurgeWorkflow {
    #[run]
    pub async fn run(ctx: &mut WorkflowContext<Self>) -> WorkflowResult<()> {
        let now = crate::unix_seconds(ctx.workflow_time());
        ctx.execute_activity(ShareActivities::purge_shares, now, crate::purge_options()).await?;
        Ok(())
    }
}

pub struct ShareJob {
    pub repo: Arc<dyn SharePurge>,
}

impl Job for ShareJob {
    fn spec(&self) -> JobSpec {
        JobSpec { id: "share-purge", schedule: Schedule::Daily, run_timeout: Duration::from_secs(2 * 60 * 60), run_at_start: true }
    }

    fn action(&self, task_queue: &str) -> ScheduleAction {
        ScheduleAction::start_workflow(SharePurgeWorkflow::run, (), task_queue, self.spec().id)
    }

    fn register(&self, options: WorkerOptionsBuilder) -> Result<WorkerOptionsBuilder, WorkflowRegistrationError> {
        options.register_activities(ShareActivities { repo: self.repo.clone() }).register_workflow::<SharePurgeWorkflow>()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use async_trait::async_trait;
    use cityloom_store::share::{Purged, ShareError, SharePurge};
    use temporalio_sdk::activities::ActivityError;
    use temporalio_sdk::testing::{ActivityEnvironment, ActivityEnvironmentError};
    use time::OffsetDateTime;

    use super::*;

    const T0: i64 = 1_800_000_000;

    /// A `SharePurge` that counts its purges and keeps the time of the last one.
    #[derive(Default)]
    struct Counting {
        calls: AtomicUsize,
        at: std::sync::Mutex<Option<OffsetDateTime>>,
    }

    #[async_trait]
    impl SharePurge for Counting {
        async fn purge(&self, now: OffsetDateTime) -> Result<Purged, ShareError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            *self.at.lock().unwrap() = Some(now);
            Ok(Purged { bodies: 1, markers: 2 })
        }
    }

    struct Down;

    #[async_trait]
    impl SharePurge for Down {
        async fn purge(&self, _: OffsetDateTime) -> Result<Purged, ShareError> {
            Err(ShareError::Unavailable)
        }
    }

    fn environment(repo: Arc<dyn SharePurge>) -> ActivityEnvironment {
        ActivityEnvironment::builder_with_default().register_activities(ShareActivities { repo }).build()
    }

    #[tokio::test]
    async fn purge_shares_returns_what_was_purged() {
        let repo = Arc::new(Counting::default());
        let purged = environment(repo.clone()).run(ShareActivities::purge_shares, T0).await.unwrap();
        assert_eq!(purged, (1, 2));
        assert_eq!(repo.calls.load(Ordering::SeqCst), 1);
        assert_eq!(*repo.at.lock().unwrap(), Some(OffsetDateTime::from_unix_timestamp(T0).unwrap()));
    }

    #[tokio::test]
    async fn a_failed_purge_is_retryable_and_names_no_address() {
        let error = environment(Arc::new(Down)).run(ShareActivities::purge_shares, T0).await.unwrap_err();
        let ActivityEnvironmentError::Activity(ActivityError::Application(failure)) = error else {
            panic!("not an application failure: {error:?}");
        };
        assert!(!failure.is_non_retryable());
        // Nothing of the cause, so no address it could name.
        assert_eq!(failure.to_string(), "expired shares could not be purged");
    }
}
