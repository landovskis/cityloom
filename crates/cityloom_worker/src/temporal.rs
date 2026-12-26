//! The worker's side of the Temporal server: the connection, its namespace, its schedules and what they last did.

use std::future::Future;
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use temporalio_client::errors::ClientConnectError;
use temporalio_client::grpc::WorkflowService;
use temporalio_client::schedules::{CreateScheduleOptions, ScheduleAction, ScheduleDescription, ScheduleError, ScheduleOverlapPolicy, ScheduleSpec};
use temporalio_client::tonic::{Code, IntoRequest};
use temporalio_client::{Client, ClientOptions, Connection, ConnectionOptions, NamespacedClient, WorkflowExecutionStatus};
use temporalio_common::protos::temporal::api::common::v1::{WorkflowExecution, WorkflowType};
use temporalio_common::protos::temporal::api::enums::v1::WorkflowExecutionStatus as ProtoStatus;
use temporalio_common::protos::temporal::api::schedule::v1::ScheduleAction as ActionProto;
use temporalio_common::protos::temporal::api::schedule::v1::schedule_action::Action;
use temporalio_common::protos::temporal::api::taskqueue::v1::TaskQueue;
use temporalio_common::protos::temporal::api::workflowservice::v1::{DescribeWorkflowExecutionRequest, RegisterNamespaceRequest, UpdateScheduleRequest};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use tokio::time::Instant;
use url::Url;

use crate::session_cleanup::SessionCleanupWorkflow;
use crate::share_purge::SharePurgeWorkflow;
use crate::transit::TransitRefreshWorkflow;

pub const NAMESPACE: &str = "cityloom";
pub const TASK_QUEUE: &str = "cityloom-jobs";

/// Who the server records as having asked.
const IDENTITY: &str = "cityloom_worker";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const HOUR: Duration = Duration::from_secs(60 * 60);
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
const RETENTION: Duration = Duration::from_secs(30 * 24 * 60 * 60);
/// A run missed while the server was down is still started when it comes back this soon.
const CATCHUP_WINDOW: Duration = DAY;
/// How long a namespace may take to be known, and how the waits between asking grow.
const KNOWN_WITHIN: Duration = Duration::from_secs(60);
const FIRST_WAIT: Duration = Duration::from_millis(500);
const LONGEST_WAIT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectErrorKind {
    Connect,
    Namespace,
    Schedule,
    Status,
}

/// What failed and the server's gRPC code, never its words: they can hold its address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConnectError {
    pub kind: ConnectErrorKind,
    pub code: Option<Code>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Run {
    /// RFC 3339.
    pub at: String,
    /// `None` while it runs.
    pub succeeded: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct JobStatus {
    pub id: &'static str,
    pub last_run: Option<Run>,
    /// RFC 3339; `None` for a paused job.
    pub next_run: Option<String>,
}

pub async fn connect(address: &Url) -> Result<Client, ConnectError> {
    connect_to(address, NAMESPACE).await
}

/// [`connect`] to another namespace: a test's own.
#[doc(hidden)]
pub async fn connect_to(address: &Url, namespace: &str) -> Result<Client, ConnectError> {
    let options = ConnectionOptions::new(address.clone()).identity(IDENTITY).connect_timeout(CONNECT_TIMEOUT).build();
    let failed = |code| ConnectError { kind: ConnectErrorKind::Connect, code };
    let connection = Connection::connect(options).await.map_err(|error| {
        failed(match error {
            ClientConnectError::SystemInfoCallError(status) => Some(status.code()),
            _ => None,
        })
    })?;
    Client::new(connection, ClientOptions::new(namespace).build()).map_err(|_| failed(None))
}

/// Registers the client's namespace; one that is there already is left as it is.
pub async fn ensure_namespace(client: &Client) -> Result<(), ConnectError> {
    let request = RegisterNamespaceRequest {
        namespace: client.namespace(),
        workflow_execution_retention_period: Some(RETENTION.try_into().expect("30 days fits")),
        ..Default::default()
    };
    match WorkflowService::register_namespace(&mut client.clone(), request.into_request()).await {
        Ok(_) => Ok(()),
        Err(status) if status.code() == Code::AlreadyExists => Ok(()),
        Err(status) => Err(ConnectError { kind: ConnectErrorKind::Namespace, code: Some(status.code()) }),
    }
}

#[derive(Clone, Copy)]
enum Job {
    TransitRefresh,
    SharePurge,
    SessionCleanup,
}

const JOBS: [Job; 3] = [Job::TransitRefresh, Job::SharePurge, Job::SessionCleanup];

impl Job {
    /// The schedule's id, and the id its runs' ids start with.
    fn id(self) -> &'static str {
        match self {
            Job::TransitRefresh => "transit-refresh",
            Job::SharePurge => "share-purge",
            Job::SessionCleanup => "session-cleanup",
        }
    }

    fn action(self) -> ScheduleAction {
        let id = self.id();
        match self {
            Job::TransitRefresh => ScheduleAction::start_workflow(TransitRefreshWorkflow::run, (), TASK_QUEUE, id),
            Job::SharePurge => ScheduleAction::start_workflow(SharePurgeWorkflow::run, (), TASK_QUEUE, id),
            Job::SessionCleanup => ScheduleAction::start_workflow(SessionCleanupWorkflow::run, (), TASK_QUEUE, id),
        }
    }

    fn spec(self) -> ScheduleSpec {
        match self {
            // Monday 04:00 in Toronto: the server knows its daylight time.
            Job::TransitRefresh => ScheduleSpec::builder().cron_strings(vec!["0 4 * * MON".to_string()]).timezone_name("America/Toronto").build(),
            Job::SharePurge | Job::SessionCleanup => ScheduleSpec::from_interval(DAY),
        }
    }

    /// How long one run may take before the server ends it as failed. A run that never ends (a workflow task that
    /// fails is tried for ever) would otherwise have every later one skipped, with nothing reported.
    fn run_timeout(self) -> Duration {
        match self {
            // Every feed, one at a time, each with its retries; well inside the week to the next.
            Job::TransitRefresh => 2 * DAY,
            Job::SharePurge | Job::SessionCleanup => 2 * HOUR,
        }
    }

    /// Creates the schedule, then updates it in either case: a release may change one that is there already, and
    /// only an update can set its catch-up window. Whether it is paused stays as the operator left it.
    async fn ensure(self, client: &Client) -> Result<(), ScheduleError> {
        let options = CreateScheduleOptions::builder().action(self.action()).spec(self.spec()).overlap_policy(ScheduleOverlapPolicy::Skip).build();
        match client.create_schedule(self.id(), options).await {
            Ok(_) => {}
            Err(ScheduleError::Rpc(status)) if status.code() == Code::AlreadyExists => {}
            Err(error) => return Err(error),
        }
        self.update(client).await
    }

    /// Writes the raw schedule: the SDK's action cannot say a run timeout, and its own update would drop one. The rest
    /// of the action stays as it was created.
    async fn update(self, client: &Client) -> Result<(), ScheduleError> {
        let description = client.get_schedule_handle(self.id()).describe(Default::default()).await?;
        let mut update = description.into_update();
        update.set_spec(self.spec()).set_overlap_policy(ScheduleOverlapPolicy::Skip).set_catchup_window(CATCHUP_WINDOW);
        let mut schedule = update.into_raw();
        let ScheduleAction::StartWorkflow { workflow_type, task_queue, workflow_id, .. } = self.action() else { unreachable!("every job starts a workflow") };
        let mut start = match schedule.action.take().and_then(|action| action.action) {
            Some(Action::StartWorkflow(start)) => start,
            None => Default::default(),
        };
        start.workflow_type = Some(WorkflowType { name: workflow_type });
        start.task_queue = Some(TaskQueue { name: task_queue, ..Default::default() });
        start.workflow_id = workflow_id;
        start.workflow_run_timeout = Some(self.run_timeout().try_into().expect("days fit"));
        schedule.action = Some(ActionProto { action: Some(Action::StartWorkflow(start)) });
        // No conflict token, as in the SDK's own update: the server drops a write with a stale one without saying so.
        // So a pause made between the describe and this write is lost.
        let request = UpdateScheduleRequest {
            namespace: client.namespace(),
            schedule_id: self.id().to_string(),
            schedule: Some(schedule),
            identity: IDENTITY.to_string(),
            ..Default::default()
        };
        WorkflowService::update_schedule(&mut client.clone(), request.into_request()).await.map_err(ScheduleError::Rpc)?;
        Ok(())
    }
}

/// Makes the three schedules of the client's namespace what this release says they are.
pub async fn ensure_schedules(client: &Client) -> Result<(), ConnectError> {
    for job in JOBS {
        until_known(|| job.ensure(client)).await.map_err(|error| schedule_error(ConnectErrorKind::Schedule, error))?;
    }
    Ok(())
}

/// Runs both purges now, as each start does: a day's schedule fires at midnight UTC, whenever the program started.
/// One the operator paused is left alone (a trigger would run it all the same). The weekly refresh is left to its day, so a deploy fetches nothing.
pub async fn trigger_purges(client: &Client) -> Result<(), ConnectError> {
    for job in [Job::SharePurge, Job::SessionCleanup] {
        let handle = client.get_schedule_handle(job.id());
        let failed = |error| schedule_error(ConnectErrorKind::Schedule, error);
        if handle.describe(Default::default()).await.map_err(failed)?.paused() {
            tracing::info!(job = job.id(), "paused: not run at start");
            continue;
        }
        handle.trigger(Default::default(), Default::default()).await.map_err(failed)?;
    }
    Ok(())
}

fn schedule_error(kind: ConnectErrorKind, error: ScheduleError) -> ConnectError {
    let code = match error {
        ScheduleError::Rpc(status) => Some(status.code()),
        _ => None,
    };
    ConnectError { kind, code }
}

fn rfc3339(time: SystemTime) -> String {
    OffsetDateTime::from(time).format(&Rfc3339).expect("the server's times have four-digit years")
}

/// Each job's last run and next one.
pub async fn job_statuses(client: &Client) -> Result<Vec<JobStatus>, ConnectError> {
    let mut statuses = Vec::with_capacity(JOBS.len());
    for job in JOBS {
        let handle = client.get_schedule_handle(job.id());
        let description = handle.describe(Default::default()).await.map_err(|error| schedule_error(ConnectErrorKind::Status, error))?;
        let next_run = description.future_action_times().first().filter(|_| !description.paused()).copied().map(rfc3339);
        statuses.push(JobStatus { id: job.id(), last_run: last_run(client, &description).await?, next_run });
    }
    Ok(statuses)
}

/// The schedule keeps what it started, not how it ended: that is asked of the run. `None` when the schedule has
/// started none, or the server no longer keeps the last one.
async fn last_run(client: &Client, description: &ScheduleDescription) -> Result<Option<Run>, ConnectError> {
    let Some(action) = description.recent_actions().pop() else { return Ok(None) };
    let request = DescribeWorkflowExecutionRequest {
        namespace: client.namespace(),
        execution: Some(WorkflowExecution { workflow_id: action.workflow_id, run_id: action.run_id }),
    };
    let response = match WorkflowService::describe_workflow_execution(&mut client.clone(), request.into_request()).await {
        Ok(response) => response.into_inner(),
        Err(status) if status.code() == Code::NotFound => return Ok(None),
        Err(status) => return Err(ConnectError { kind: ConnectErrorKind::Status, code: Some(status.code()) }),
    };
    let status = response.workflow_execution_info.map_or(0, |info| info.status);
    let status = ProtoStatus::try_from(status).map_or(WorkflowExecutionStatus::Unknown, Into::into);
    let at = action.actual_time.or(action.schedule_time).map(rfc3339);
    Ok(at.map(|at| Run { at, succeeded: succeeded(status) }))
}

/// Asks again, ever less often, while the server does not know the namespace: one registered a moment ago takes some
/// seconds to be known everywhere.
async fn until_known<T, F: Future<Output = Result<T, ScheduleError>>>(mut ask: impl FnMut() -> F) -> Result<T, ScheduleError> {
    let deadline = Instant::now() + KNOWN_WITHIN;
    let mut wait = FIRST_WAIT;
    loop {
        match ask().await {
            Err(ScheduleError::Rpc(status)) if status.code() == Code::NotFound && Instant::now() + wait < deadline => {
                tracing::debug!(wait_ms = wait.as_millis() as u64, "the namespace is not known yet");
                tokio::time::sleep(wait).await;
                wait = (wait * 2).min(LONGEST_WAIT);
            }
            answer => return answer,
        }
    }
}

fn succeeded(status: WorkflowExecutionStatus) -> Option<bool> {
    use WorkflowExecutionStatus as Status;
    match status {
        Status::Completed => Some(true),
        Status::Failed | Status::Canceled | Status::Terminated | Status::TimedOut => Some(false),
        _ => None,
    }
}

impl std::fmt::Display for ConnectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let what = match self.kind {
            ConnectErrorKind::Connect => "connect to Temporal",
            ConnectErrorKind::Namespace => "register the namespace",
            ConnectErrorKind::Schedule => "set up the schedules",
            ConnectErrorKind::Status => "read the jobs' state",
        };
        write!(f, "could not {what}")?;
        match self.code {
            Some(code) => write!(f, " ({code:?})"),
            None => Ok(()),
        }
    }
}

impl std::error::Error for ConnectError {}

#[cfg(test)]
mod tests {
    use temporalio_client::tonic::Status;

    use super::*;

    /// How often the server was asked, and the answer, when it first knows the namespace after `refusals` refusals.
    async fn asked(refusals: u32, refusal: Code) -> (u32, Result<(), ScheduleError>) {
        let mut asked = 0;
        let answer = until_known(|| {
            asked += 1;
            let known = asked > refusals;
            async move { if known { Ok(()) } else { Err(ScheduleError::Rpc(Status::new(refusal, "no"))) } }
        })
        .await;
        (asked, answer)
    }

    #[tokio::test(start_paused = true)]
    async fn a_namespace_not_yet_known_is_asked_again_for_a_minute() {
        let (times, answer) = asked(3, Code::NotFound).await;
        assert_eq!((times, answer.is_ok()), (4, true));
        let started = Instant::now();
        let (_, answer) = asked(u32::MAX, Code::NotFound).await;
        assert!(answer.is_err());
        let waited = started.elapsed().as_secs();
        assert!((55..=60).contains(&waited), "{waited} s");
    }

    #[tokio::test(start_paused = true)]
    async fn another_refusal_is_not_asked_again() {
        let (times, answer) = asked(3, Code::PermissionDenied).await;
        assert_eq!((times, answer.is_err()), (1, true));
    }

    #[test]
    fn a_run_succeeded_failed_or_has_not_ended() {
        use WorkflowExecutionStatus::*;
        assert_eq!(succeeded(Completed), Some(true));
        for status in [Failed, Canceled, Terminated, TimedOut] {
            assert_eq!(succeeded(status), Some(false), "{status:?}");
        }
        for status in [Running, Paused, ContinuedAsNew, Unspecified, Unknown] {
            assert_eq!(succeeded(status), None, "{status:?}");
        }
    }

    #[test]
    fn an_error_says_what_failed_and_the_code_only() {
        let error = ConnectError { kind: ConnectErrorKind::Schedule, code: Some(Code::Unavailable) };
        assert_eq!(error.to_string(), "could not set up the schedules (Unavailable)");
        let error = ConnectError { kind: ConnectErrorKind::Connect, code: None };
        assert_eq!(error.to_string(), "could not connect to Temporal");
    }
}
