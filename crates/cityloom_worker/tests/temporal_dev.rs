//! Against a running Temporal server, named by `TEMPORAL_ADDRESS` (`temporal server start-dev`). Without it each test
//! says so and passes: no test starts or downloads a server. A server that already holds the schedules will do.

use std::collections::BTreeSet;
use std::future::Future;
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use cityloom_store::accounts::{RepoError, SessionPurge};
use cityloom_store::share::{Purged, ShareError, SharePurge};
use cityloom_transitmodel::{Feed, LatestVersion, NewVersion, VersionMeta};
use cityloom_transitmodel_builder::spool::{Download, Spool};
use cityloom_transitmodel_builder::{TransitError, TransitRepo, TransitlandApi};
use cityloom_worker::Settings;
use cityloom_worker::session_cleanup::{SessionActivities, SessionCleanupWorkflow};
use cityloom_worker::share_purge::{ShareActivities, SharePurgeWorkflow};
use cityloom_worker::temporal::{self, JobStatus, NAMESPACE, TASK_QUEUE};
use cityloom_worker::transit::{Summary, TransitActivities, TransitRefreshWorkflow};
use futures::StreamExt;
use temporalio_client::grpc::WorkflowService;
use temporalio_client::schedules::ScheduleDescription;
use temporalio_client::tonic::IntoRequest;
use temporalio_client::{Client, NamespacedClient, UntypedWorkflow, WorkflowStartOptions};
use temporalio_common::protos::temporal::api::common::v1::WorkflowExecution;
use temporalio_common::protos::temporal::api::schedule::v1::schedule_action::Action;
use temporalio_common::protos::temporal::api::workflowservice::v1::DescribeWorkflowExecutionRequest;
use temporalio_macros::{workflow, workflow_methods};
use temporalio_sdk::{Runtime, Worker, WorkerOptions, WorkflowContext, WorkflowResult};
use time::OffsetDateTime;
use uuid::Uuid;

const SCHEDULES: [(&str, &str); 3] =
    [("transit-refresh", "TransitRefreshWorkflow"), ("share-purge", "SharePurgeWorkflow"), ("session-cleanup", "SessionCleanupWorkflow")];

/// `SCHEDULE_OVERLAP_POLICY_SKIP`.
const SKIP: i32 = 1;

fn address() -> Option<url::Url> {
    let address = Settings::from_lookup(&|k| std::env::var(k).ok()).temporal_address;
    if address.is_none() {
        // Not `eprintln!`, which the test runner keeps to itself when a test passes.
        let _ = writeln!(std::io::stderr(), "skipped: TEMPORAL_ADDRESS is not set (start a server with `temporal server start-dev`)");
    }
    address
}

/// A client of `namespace`, with the namespace and its schedules there.
async fn ensured(address: &url::Url, namespace: &str) -> Client {
    let client = temporal::connect_to(address, namespace).await.expect("a connection");
    temporal::ensure_namespace(&client).await.expect("the namespace");
    temporal::ensure_schedules(&client).await.expect("the schedules");
    client
}

async fn describe(client: &Client, id: &str) -> ScheduleDescription {
    client.get_schedule_handle(id).describe(Default::default()).await.expect("a description")
}

/// What `look` gives once it gives something: the server's lists and histories lag behind its writes.
async fn eventually<T, F: Future<Output = Option<T>>>(mut look: impl FnMut() -> F) -> T {
    for _ in 0..300 {
        if let Some(found) = look().await {
            return found;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("not seen within 30 s");
}

async fn status(client: &Client, id: &str) -> JobStatus {
    let jobs = temporal::job_statuses(client).await.expect("the statuses");
    jobs.into_iter().find(|job| job.id == id).expect("the job")
}

#[tokio::test]
async fn ensuring_twice_leaves_three_schedules() {
    let Some(address) = address() else { return };
    let client = temporal::connect(&address).await.expect("a connection");
    assert_eq!(client.namespace(), NAMESPACE);
    for _ in 0..2 {
        temporal::ensure_namespace(&client).await.expect("the namespace");
        temporal::ensure_schedules(&client).await.expect("the schedules");
    }
    let expected: BTreeSet<String> = SCHEDULES.iter().map(|(id, _)| id.to_string()).collect();
    eventually(|| async {
        let listed: BTreeSet<String> =
            client.list_schedules(Default::default()).map(|schedule| schedule.expect("a schedule").schedule_id().to_string()).collect().await;
        (listed == expected).then_some(())
    })
    .await;
    for (id, workflow_type) in SCHEDULES {
        let description = describe(&client, id).await;
        let schedule = description.raw().schedule.clone().expect("a schedule");
        let policies = schedule.policies.expect("policies");
        assert_eq!(policies.overlap_policy, SKIP, "{id}");
        assert_eq!(policies.catchup_window.expect("a window").seconds, 86_400, "{id}");
        let temporalio_client::schedules::ScheduleDescriptionAction::StartWorkflow(action) = description.action() else {
            panic!("{id} starts no workflow");
        };
        assert_eq!((action.workflow_type(), action.task_queue(), action.workflow_id()), (workflow_type, TASK_QUEUE, id));
        if id != "transit-refresh" {
            let intervals = schedule.spec.expect("a spec").interval;
            assert_eq!(intervals.len(), 1, "{id}");
            assert_eq!(intervals[0].interval.as_ref().expect("an interval").seconds, 86_400, "{id}");
        }
    }
}

#[tokio::test]
async fn a_paused_schedule_stays_paused() {
    let Some(address) = address() else { return };
    let client = ensured(&address, "cityloom-test-paused").await;
    let handle = client.get_schedule_handle("share-purge");
    handle.pause(Some("by the operator"), Default::default()).await.expect("paused");
    // What an earlier release may have left: the next start puts it right.
    handle
        .update(
            |schedule| {
                schedule.set_catchup_window(Duration::from_secs(60));
            },
            Default::default(),
        )
        .await
        .expect("drifted");

    temporal::ensure_schedules(&client).await.expect("the schedules");

    let description = describe(&client, "share-purge").await;
    assert!(description.paused(), "the operator's pause was lost");
    assert_eq!(description.note(), Some("by the operator"));
    let policies = description.raw().schedule.as_ref().and_then(|s| s.policies.as_ref()).expect("policies");
    assert_eq!(policies.catchup_window.as_ref().expect("a window").seconds, 86_400, "not updated");
    assert_eq!(status(&client, "share-purge").await.next_run, None, "a paused job has no next run");
}

#[tokio::test]
async fn the_weekly_schedule_is_next_on_a_monday_0400_toronto() {
    let Some(address) = address() else { return };
    let client = ensured(&address, NAMESPACE).await;
    let next = eventually(|| async { describe(&client, "transit-refresh").await.future_action_times().first().copied() }).await;
    let next = OffsetDateTime::from(next);
    assert_eq!(next.weekday(), time::Weekday::Monday, "{next}");
    // 04:00 in Toronto, in daylight time or not.
    assert!(matches!(next.hour(), 8 | 9), "{next}");
    assert_eq!((next.minute(), next.second()), (0, 0), "{next}");
}

#[tokio::test]
async fn a_fresh_namespace_gets_its_schedules() {
    let Some(address) = address() else { return };
    let client = ensured(&address, &format!("cityloom-test-{}", Uuid::new_v4())).await;
    for (id, _) in SCHEDULES {
        let job = eventually(|| async { Some(status(&client, id).await).filter(|job| job.next_run.is_some()) }).await;
        assert!(job.last_run.is_none(), "{id}");
    }
}

// Asked about a namespace before it is registered, a server goes on saying it is not there for a moment after.
#[tokio::test]
async fn schedules_asked_for_before_the_namespace_is_known_are_asked_for_again() {
    let Some(address) = address() else { return };
    let client = temporal::connect_to(&address, &format!("cityloom-test-{}", Uuid::new_v4())).await.expect("a connection");
    let schedules = tokio::spawn({
        let client = client.clone();
        async move { temporal::ensure_schedules(&client).await }
    });
    tokio::time::sleep(Duration::from_secs(1)).await;
    temporal::ensure_namespace(&client).await.expect("the namespace");

    schedules.await.expect("the task").expect("the schedules");

    for (id, _) in SCHEDULES {
        describe(&client, id).await;
    }
}

// No worker runs in this namespace, so a run stays running until it is ended.
#[tokio::test]
async fn the_status_follows_the_last_run() {
    let Some(address) = address() else { return };
    let client = ensured(&address, "cityloom-test-runs").await;
    client.get_schedule_handle("session-cleanup").trigger(Default::default(), Default::default()).await.expect("triggered");

    let running = eventually(|| async { status(&client, "session-cleanup").await.last_run.filter(|run| run.succeeded.is_none()) }).await;
    OffsetDateTime::parse(&running.at, &time::format_description::well_known::Rfc3339).expect("RFC 3339");

    let action = describe(&client, "session-cleanup").await.recent_actions().pop().expect("an action");
    client.get_workflow_handle::<UntypedWorkflow>(action.workflow_id).terminate(Default::default()).await.expect("ended");

    let ended = eventually(|| async { status(&client, "session-cleanup").await.last_run.filter(|run| run.succeeded.is_some()) }).await;
    assert_eq!((ended.at, ended.succeeded), (running.at, Some(false)));
}

#[tokio::test]
async fn an_unreachable_server_is_an_error_that_names_no_address() {
    // Port 1 answers nothing: this one needs no server.
    let address = url::Url::parse("http://127.0.0.1:1").expect("a URL");
    let error = temporal::connect(&address).await.expect_err("no server");
    let said = format!("{error} {error:?}");
    assert!(!said.contains("127.0.0.1"), "{said}");
}

#[tokio::test]
async fn each_scheduled_workflow_has_a_run_timeout() {
    let Some(address) = address() else { return };
    let client = ensured(&address, &format!("cityloom-test-{}", Uuid::new_v4())).await;
    // As at the next start, when the schedules are there already.
    temporal::ensure_schedules(&client).await.expect("the schedules");

    for ((id, workflow), seconds) in SCHEDULES.into_iter().zip([172_800, 7200, 7200]) {
        let description = describe(&client, id).await;
        let action = description.raw().schedule.as_ref().and_then(|s| s.action.as_ref()).and_then(|a| a.action.as_ref());
        let Some(Action::StartWorkflow(start)) = action else { panic!("{id} starts nothing") };
        assert_eq!(start.workflow_run_timeout.as_ref().map(|t| t.seconds), Some(seconds), "{id}");
        assert_eq!(start.workflow_type.as_ref().map(|t| t.name.as_str()), Some(workflow), "{id}");
        assert_eq!((start.workflow_id.as_str(), start.task_queue.as_ref().map(|q| q.name.as_str())), (id, Some(TASK_QUEUE)));
    }

    // And a run it starts gets it.
    client.get_schedule_handle("share-purge").trigger(Default::default(), Default::default()).await.expect("triggered");
    let action = eventually(|| async { describe(&client, "share-purge").await.recent_actions().pop() }).await;
    let request = DescribeWorkflowExecutionRequest {
        namespace: client.namespace(),
        execution: Some(WorkflowExecution { workflow_id: action.workflow_id, run_id: action.run_id }),
    };
    let response = WorkflowService::describe_workflow_execution(&mut client.clone(), request.into_request()).await.expect("the run");
    let config = response.into_inner().execution_config.expect("a configuration");
    assert_eq!(config.workflow_run_timeout.map(|t| t.seconds), Some(7200));
}

#[tokio::test]
async fn a_paused_purge_is_not_run_at_start() {
    let Some(address) = address() else { return };
    let client = ensured(&address, &format!("cityloom-test-{}", Uuid::new_v4())).await;
    client.get_schedule_handle("share-purge").pause(Some("by the operator"), Default::default()).await.expect("paused");

    temporal::trigger_purges(&client).await.expect("triggered");

    eventually(|| async { describe(&client, "session-cleanup").await.recent_actions().pop() }).await;
    // The paused one was asked first: by now it would have run.
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(describe(&client, "share-purge").await.recent_actions().is_empty(), "the paused purge ran");
}

/// Set after a workflow's first task, so that its replay does something else.
static CHANGED: AtomicBool = AtomicBool::new(false);

#[workflow]
#[derive(Default)]
struct ChangingWorkflow;

#[workflow_methods]
impl ChangingWorkflow {
    #[run]
    pub async fn run(ctx: &mut WorkflowContext<Self>) -> WorkflowResult<()> {
        if !CHANGED.swap(true, Ordering::SeqCst) {
            ctx.timer(Duration::from_millis(500)).await;
        }
        Ok(())
    }
}

#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Write for Captured {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

// On one thread, so the thread's subscriber hears everything the worker says.
#[tokio::test(flavor = "current_thread")]
async fn a_workflow_that_no_longer_matches_its_history_is_logged() {
    let Some(address) = address() else { return };
    let captured = Captured::default();
    let writer = captured.clone();
    let _logging = tracing::subscriber::set_default(cityloom_worker::logging::subscriber(None, Some(&address), move || writer.clone()));
    let client = ensured(&address, NAMESPACE).await;
    let queue = format!("cityloom-test-{}", Uuid::new_v4());
    let runtime = Runtime::from_current_tokio(Default::default()).expect("a runtime");
    // No cache: each task replays the history from its start.
    let options = WorkerOptions::new(queue.clone()).max_cached_workflows(0).register_workflow::<ChangingWorkflow>().expect("registered").build();
    let worker = Worker::new(&runtime, client.clone(), options).expect("a worker");
    let options = WorkflowStartOptions::new(queue.clone(), queue).run_timeout(Duration::from_secs(60)).build();
    let handle = client.start_workflow(ChangingWorkflow::run, (), options).await.expect("started");

    worker
        .run_until(eventually(|| async { String::from_utf8_lossy(&captured.0.lock().unwrap()).contains("ondeterminism").then_some(()) }))
        .await
        .expect("the worker");

    handle.terminate(Default::default()).await.expect("ended");
    let log = String::from_utf8_lossy(&captured.0.lock().unwrap()).into_owned();
    assert!(log.contains("Failing workflow"), "{log}");
    assert!(!log.contains(address.host_str().expect("a host")), "{log}");
}

/// What the fakes were asked, in order, and how many Transitland calls and downloads ran at once.
#[derive(Default)]
struct Asked {
    calls: Mutex<Vec<String>>,
    in_flight: AtomicUsize,
    most_at_once: AtomicUsize,
}

impl Asked {
    fn note(&self, call: String) {
        self.calls.lock().unwrap().push(call);
    }

    /// A call that takes a moment, so that one made beside it would be seen.
    async fn take(&self, call: String) {
        let now = self.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
        self.most_at_once.fetch_max(now, Ordering::SeqCst);
        self.note(call);
        tokio::time::sleep(Duration::from_millis(50)).await;
        self.in_flight.fetch_sub(1, Ordering::SeqCst);
    }
}

/// A Transitland, the store of the feeds and the purges, all in memory. The downloads of the second feed fail.
struct Fakes(Arc<Asked>);

#[async_trait]
impl TransitlandApi for Fakes {
    async fn latest_version(&self, feed_id: &str) -> Result<LatestVersion, TransitError> {
        self.0.take(format!("latest {feed_id}")).await;
        Ok(LatestVersion { sha1: "v1".into(), fetched_at: None })
    }
    async fn download(&self, url: &str) -> Result<Download, TransitError> {
        self.0.take(format!("download {url}")).await;
        if url == "two" {
            return Err(TransitError::Network);
        }
        let mut spool = Spool::new(64)?;
        spool.push(b"PK a tiny feed")?;
        spool.finish()
    }
}

#[async_trait]
impl TransitRepo for Fakes {
    async fn has_version(&self, _: &str, _: &str) -> Result<bool, TransitError> {
        Ok(false)
    }
    async fn store(&self, version: NewVersion) -> Result<(), TransitError> {
        self.0.note(format!("store {}", version.feed_id));
        Ok(())
    }
    async fn purge(&self, _: OffsetDateTime) -> Result<usize, TransitError> {
        self.0.note("purge feeds".into());
        Ok(0)
    }
    async fn list(&self, _: &str) -> Result<Vec<VersionMeta>, TransitError> {
        Ok(Vec::new())
    }
}

#[async_trait]
impl SharePurge for Fakes {
    async fn purge(&self, _: OffsetDateTime) -> Result<Purged, ShareError> {
        self.0.note("purge shares".into());
        Ok(Purged { bodies: 1, markers: 2 })
    }
}

#[async_trait]
impl SessionPurge for Fakes {
    async fn delete_expired_sessions(&self, _: OffsetDateTime) -> Result<u64, RepoError> {
        self.0.note("delete sessions".into());
        Ok(3)
    }
}

#[tokio::test]
async fn the_workflows_run_on_a_dev_server() {
    let Some(address) = address() else { return };
    let client = temporal::connect(&address).await.expect("a connection");
    temporal::ensure_namespace(&client).await.expect("the namespace");
    let queue = format!("cityloom-test-{}", Uuid::new_v4());
    let asked = Arc::new(Asked::default());
    let fakes = Arc::new(Fakes(asked.clone()));
    let feeds = ["one", "two", "three"].map(|name| Feed { id: format!("f-{name}"), url: name.into() }).to_vec();
    let options = WorkerOptions::new(queue.clone())
        .register_activities(TransitActivities { repo: fakes.clone(), api: Some(fakes.clone()), feeds })
        .register_activities(ShareActivities { repo: fakes.clone() })
        .register_activities(SessionActivities { repo: fakes })
        .register_workflow::<TransitRefreshWorkflow>()
        .and_then(|options| options.register_workflow::<SharePurgeWorkflow>())
        .and_then(|options| options.register_workflow::<SessionCleanupWorkflow>())
        .expect("registered")
        .build();
    let runtime = Runtime::from_current_tokio(Default::default()).expect("a runtime");
    let worker = Worker::new(&runtime, client.clone(), options).expect("a worker");
    let start = |name: &str| WorkflowStartOptions::new(queue.clone(), format!("{queue}-{name}")).run_timeout(Duration::from_secs(60)).build();

    let mut summary = Summary::default();
    worker
        .run_until(async {
            let transit = client.start_workflow(TransitRefreshWorkflow::run, (), start("transit")).await.expect("started");
            summary = transit.get_result(Default::default()).await.expect("the transit refresh");
            let shares = client.start_workflow(SharePurgeWorkflow::run, (), start("shares")).await.expect("started");
            shares.get_result(Default::default()).await.expect("the share purge");
            let sessions = client.start_workflow(SessionCleanupWorkflow::run, (), start("sessions")).await.expect("started");
            sessions.get_result(Default::default()).await.expect("the session cleanup");
        })
        .await
        .expect("the worker");

    assert_eq!(summary, Summary { stored: 2, skipped: 0, failed: 1 });
    assert_eq!(asked.most_at_once.load(Ordering::SeqCst), 1, "two feeds were fetched at once");
    let expected = [
        "latest f-one",
        "download one",
        "store f-one",
        // Three attempts, then the next feed.
        "latest f-two",
        "download two",
        "latest f-two",
        "download two",
        "latest f-two",
        "download two",
        "latest f-three",
        "download three",
        "store f-three",
        "purge feeds",
        "purge shares",
        "delete sessions",
    ];
    assert_eq!(*asked.calls.lock().unwrap(), expected);
}

// A revoked key fails every feed: the run must not look healthy.
#[tokio::test]
async fn a_refresh_in_which_every_feed_fails_is_a_failed_run_after_the_purge() {
    let Some(address) = address() else { return };
    let client = temporal::connect(&address).await.expect("a connection");
    temporal::ensure_namespace(&client).await.expect("the namespace");
    let queue = format!("cityloom-test-{}", Uuid::new_v4());
    let asked = Arc::new(Asked::default());
    let fakes = Arc::new(Fakes(asked.clone()));
    let feeds = ["f-one", "f-two"].map(|id| Feed { id: id.into(), url: "two".into() }).to_vec();
    let options = WorkerOptions::new(queue.clone())
        .register_activities(TransitActivities { repo: fakes.clone(), api: Some(fakes), feeds })
        .register_workflow::<TransitRefreshWorkflow>()
        .expect("registered")
        .build();
    let runtime = Runtime::from_current_tokio(Default::default()).expect("a runtime");
    let worker = Worker::new(&runtime, client.clone(), options).expect("a worker");
    let options = WorkflowStartOptions::new(queue.clone(), queue).run_timeout(Duration::from_secs(60)).build();

    let mut ended = None;
    worker
        .run_until(async {
            let transit = client.start_workflow(TransitRefreshWorkflow::run, (), options).await.expect("started");
            ended = Some(transit.get_result(Default::default()).await);
        })
        .await
        .expect("the worker");

    let error = ended.expect("an end").expect_err("a run that fetched nothing succeeded");
    let said = format!("{error:?}");
    assert!(said.contains("every transit feed failed"), "{said}");
    assert_eq!(asked.calls.lock().unwrap().last().map(String::as_str), Some("purge feeds"));
}
