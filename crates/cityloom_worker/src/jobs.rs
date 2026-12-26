//! What a job is: when it runs, what its schedule starts and what it adds to the worker.

use std::sync::Arc;
use std::time::Duration;

use cityloom_store::accounts::SessionPurge;
use cityloom_store::share::SharePurge;
use cityloom_transitmodel::Feed;
use cityloom_transitmodel_builder::{TransitRepo, TransitlandApi};
use temporalio_client::schedules::ScheduleAction;
use temporalio_sdk::{WorkerOptionsBuilder, WorkflowRegistrationError};

use crate::session_cleanup::SessionJob;
use crate::share_purge::ShareJob;
use crate::transit::TransitJob;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Schedule {
    /// Every 24 hours.
    Daily,
    /// At the times of a cron expression in a named time zone.
    Cron { expression: &'static str, timezone: &'static str },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobSpec {
    /// The schedule's id, and the id its runs' ids start with.
    pub id: &'static str,
    pub schedule: Schedule,
    /// How long one run may take before the server ends it as failed. A run that never ends (a workflow task that
    /// fails is tried for ever) would otherwise have every later one skipped, with nothing reported.
    pub run_timeout: Duration,
    /// Triggered once at each start of the program, unless paused.
    pub run_at_start: bool,
}

pub trait Job: Send + Sync {
    fn spec(&self) -> JobSpec;

    /// What the job's schedule starts.
    fn action(&self, task_queue: &str) -> ScheduleAction;

    /// Adds the job's workflow and activities to the worker.
    fn register(&self, options: WorkerOptionsBuilder) -> Result<WorkerOptionsBuilder, WorkflowRegistrationError>;
}

/// Every job, over one store.
pub fn all<R>(repo: Arc<R>, api: Option<Arc<dyn TransitlandApi>>, feeds: Vec<Feed>) -> Vec<Box<dyn Job>>
where
    R: TransitRepo + SharePurge + SessionPurge + 'static,
{
    vec![Box::new(TransitJob { repo: repo.clone(), api, feeds }), Box::new(ShareJob { repo: repo.clone() }), Box::new(SessionJob { repo })]
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use cityloom_store::accounts::RepoError;
    use cityloom_store::share::{Purged, ShareError};
    use cityloom_transitmodel::{NewVersion, VersionMeta};
    use cityloom_transitmodel_builder::TransitError;
    use temporalio_sdk::WorkerOptions;
    use time::OffsetDateTime;

    use super::*;

    /// A store with nothing in it.
    struct Nothing;

    #[async_trait]
    impl TransitRepo for Nothing {
        async fn has_version(&self, _: &str, _: &str) -> Result<bool, TransitError> {
            Ok(false)
        }
        async fn store(&self, _: NewVersion) -> Result<(), TransitError> {
            Ok(())
        }
        async fn purge(&self, _: OffsetDateTime) -> Result<usize, TransitError> {
            Ok(0)
        }
        async fn list(&self, _: &str) -> Result<Vec<VersionMeta>, TransitError> {
            Ok(Vec::new())
        }
    }

    #[async_trait]
    impl SharePurge for Nothing {
        async fn purge(&self, _: OffsetDateTime) -> Result<Purged, ShareError> {
            Ok(Purged { bodies: 0, markers: 0 })
        }
    }

    #[async_trait]
    impl SessionPurge for Nothing {
        async fn delete_expired_sessions(&self, _: OffsetDateTime) -> Result<u64, RepoError> {
            Ok(0)
        }
    }

    fn jobs() -> Vec<Box<dyn Job>> {
        all(Arc::new(Nothing), None, Vec::new())
    }

    #[test]
    fn the_specs_are_the_three_schedules_in_order() {
        let specs: Vec<JobSpec> = jobs().iter().map(|job| job.spec()).collect();
        let hours = |n: u64| Duration::from_secs(n * 3600);
        let weekly = Schedule::Cron { expression: "0 4 * * MON", timezone: "America/Toronto" };
        // Equality with this list also shows that the ids are unique.
        assert_eq!(
            specs,
            [
                JobSpec { id: "transit-refresh", schedule: weekly, run_timeout: hours(48), run_at_start: false },
                JobSpec { id: "share-purge", schedule: Schedule::Daily, run_timeout: hours(2), run_at_start: true },
                JobSpec { id: "session-cleanup", schedule: Schedule::Daily, run_timeout: hours(2), run_at_start: true },
            ]
        );
    }

    #[test]
    fn each_job_starts_its_workflow_under_its_own_id() {
        let types = ["TransitRefreshWorkflow", "SharePurgeWorkflow", "SessionCleanupWorkflow"];
        for (job, expected) in jobs().iter().zip(types) {
            let ScheduleAction::StartWorkflow { workflow_type, task_queue, workflow_id, .. } = job.action("queue") else {
                panic!("{} starts no workflow", job.spec().id)
            };
            assert_eq!((workflow_type.as_str(), task_queue.as_str(), workflow_id.as_str()), (expected, "queue", job.spec().id));
        }
    }

    #[test]
    fn the_jobs_can_be_registered_again() {
        let jobs = jobs();
        for _ in 0..2 {
            let registered = jobs.iter().try_fold(WorkerOptions::new("queue"), |options, job| job.register(options));
            assert!(registered.is_ok());
        }
    }
}
