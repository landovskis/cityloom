//! Against a running Temporal server, named by `TEMPORAL_ADDRESS` (`temporal server start-dev`). Without it each test
//! says so and passes: no test starts or downloads a server. A server that already holds the schedules will do.

use std::collections::BTreeSet;
use std::future::Future;
use std::io::Write;
use std::time::Duration;

use cityloom_worker::Settings;
use cityloom_worker::temporal::{self, JobStatus, NAMESPACE, TASK_QUEUE};
use futures::StreamExt;
use temporalio_client::schedules::ScheduleDescription;
use temporalio_client::{Client, NamespacedClient, UntypedWorkflow};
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
