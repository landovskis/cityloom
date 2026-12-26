//! The removal of expired sessions as a Temporal workflow, which runs one activity. An expired session is refused on
//! read anyway, so a missed run serves nothing it should not.

use std::sync::Arc;
use std::time::Duration;

use cityloom_store::accounts::SessionPurge;
use temporalio_client::schedules::ScheduleAction;
use temporalio_macros::{activities, workflow, workflow_methods};
use temporalio_sdk::activities::{ActivityContext, ActivityError};
use temporalio_sdk::{ApplicationFailure, WorkerOptionsBuilder, WorkflowContext, WorkflowRegistrationError, WorkflowResult};
use time::OffsetDateTime;

use crate::jobs::{Job, JobSpec, Schedule};

pub struct SessionActivities {
    pub repo: Arc<dyn SessionPurge>,
}

#[activities]
impl SessionActivities {
    /// Removes the sessions expired at `now_unix` and says how many went.
    #[activity]
    pub async fn delete_expired(self: Arc<Self>, _ctx: ActivityContext, now_unix: i64) -> Result<u64, ActivityError> {
        match self.repo.delete_expired_sessions(OffsetDateTime::from_unix_timestamp(now_unix)?).await {
            Ok(deleted) => {
                tracing::info!(deleted, "expired sessions removed");
                Ok(deleted)
            }
            // The cause goes to the log only: an activity's error is kept in the workflow's history.
            Err(e) => {
                tracing::warn!(%e, "expired sessions could not be removed");
                Err(ActivityError::application(ApplicationFailure::new("expired sessions could not be removed")))
            }
        }
    }
}

#[workflow]
#[derive(Default)]
pub struct SessionCleanupWorkflow;

#[workflow_methods]
impl SessionCleanupWorkflow {
    #[run]
    pub async fn run(ctx: &mut WorkflowContext<Self>) -> WorkflowResult<()> {
        let now = crate::unix_seconds(ctx.workflow_time());
        ctx.execute_activity(SessionActivities::delete_expired, now, crate::purge_options()).await?;
        Ok(())
    }
}

pub struct SessionJob {
    pub repo: Arc<dyn SessionPurge>,
}

impl Job for SessionJob {
    fn spec(&self) -> JobSpec {
        JobSpec { id: "session-cleanup", schedule: Schedule::Daily, run_timeout: Duration::from_secs(2 * 60 * 60), run_at_start: true }
    }

    fn action(&self, task_queue: &str) -> ScheduleAction {
        ScheduleAction::start_workflow(SessionCleanupWorkflow::run, (), task_queue, self.spec().id)
    }

    fn register(&self, options: WorkerOptionsBuilder) -> Result<WorkerOptionsBuilder, WorkflowRegistrationError> {
        options.register_activities(SessionActivities { repo: self.repo.clone() }).register_workflow::<SessionCleanupWorkflow>()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use async_trait::async_trait;
    use cityloom_store::accounts::{IdentityInput, MemoryRepo, Repo, RepoError, SessionPurge};
    use cityloom_store::crypto::LookupKey;
    use temporalio_sdk::activities::ActivityError;
    use temporalio_sdk::testing::{ActivityEnvironment, ActivityEnvironmentError};
    use time::OffsetDateTime;

    use super::*;

    const T0: i64 = 1_800_000_000;

    struct Down;

    #[async_trait]
    impl SessionPurge for Down {
        async fn delete_expired_sessions(&self, _: OffsetDateTime) -> Result<u64, RepoError> {
            Err(RepoError::Unavailable)
        }
    }

    fn environment(repo: Arc<dyn SessionPurge>) -> ActivityEnvironment {
        ActivityEnvironment::builder_with_default().register_activities(SessionActivities { repo }).build()
    }

    #[tokio::test]
    async fn delete_expired_removes_only_sessions_expired_at_the_given_time() {
        let t0 = OffsetDateTime::from_unix_timestamp(T0).unwrap();
        let r = Arc::new(MemoryRepo::new(LookupKey::new([1u8; 32].into())));
        let u = r.create_user("Ada", &IdentityInput { provider: "p".into(), sub: "s".into(), label: None }).await.unwrap();
        r.create_session([1; 32], u, t0 - time::Duration::days(40), t0 - time::Duration::days(10)).await.unwrap();
        r.create_session([2; 32], u, t0, t0 + time::Duration::hours(23)).await.unwrap();
        let deleted = environment(r.clone()).run(SessionActivities::delete_expired, T0).await.unwrap();
        assert_eq!(deleted, 1);
        assert_eq!(r.session(&[1; 32]).await.unwrap(), None);
        assert!(r.session(&[2; 32]).await.unwrap().is_some());
    }

    #[tokio::test]
    async fn a_failed_purge_is_retryable_and_names_no_address() {
        let error = environment(Arc::new(Down)).run(SessionActivities::delete_expired, T0).await.unwrap_err();
        let ActivityEnvironmentError::Activity(ActivityError::Application(failure)) = error else {
            panic!("not an application failure: {error:?}");
        };
        assert!(!failure.is_non_retryable());
        // Nothing of the cause, so no address it could name.
        assert_eq!(failure.to_string(), "expired sessions could not be removed");
    }
}
