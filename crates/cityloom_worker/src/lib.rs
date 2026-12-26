//! CityLoom's background jobs, a program of their own: it serves `/health` and nothing else, and holds no encryption
//! key. The jobs are Temporal workflows, run by a worker in this process.
pub mod http;
pub mod jobs;
pub mod logging;
pub mod session_cleanup;
pub mod share_purge;
pub mod temporal;
pub mod transit;

use std::collections::HashMap;
use std::future::{Future, IntoFuture};
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use cityloom_store::db;
use cityloom_transitmodel_builder::reqwest_api::ReqwestTransitland;
use cityloom_transitmodel_builder::{TransitKey, TransitlandApi};
use temporalio_common::RetryPolicy;
use temporalio_sdk::{ActivityOptions, Runtime, Worker, WorkerOptions, WorkerRunError};
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use tokio::time::{Instant, MissedTickBehavior};

use crate::http::Status;
use crate::session_cleanup::{SessionActivities, SessionCleanupWorkflow};
use crate::share_purge::{ShareActivities, SharePurgeWorkflow};
use crate::temporal::{ConnectError, ConnectErrorKind, JobStatus, Run};
use crate::transit::{TransitActivities, TransitRefreshWorkflow};

/// The waits between attempts to reach Temporal: doubling from the first to the longest.
const FIRST_RETRY: Duration = Duration::from_secs(1);
const LONGEST_RETRY: Duration = Duration::from_secs(30);
/// How often `/health`'s picture of the jobs is read again.
const REFRESH: Duration = Duration::from_secs(60);
/// How long a worker may take to shut down. An activity still running then is left to be retried; and one whose server
/// has lost the namespace has been seen never to end.
const SHUTDOWN_WITHIN: Duration = Duration::from_secs(10);

/// How a purge's activity runs: ten minutes an attempt, five attempts.
fn purge_options() -> ActivityOptions {
    ActivityOptions::with_start_to_close_timeout(Duration::from_secs(600)).retry_policy(RetryPolicy::builder().maximum_attempts(5).build()).build()
}

/// A workflow's time, as an activity takes it.
fn unix_seconds(workflow_time: Option<SystemTime>) -> i64 {
    let time = workflow_time.expect("an activation carries its time");
    time.duration_since(UNIX_EPOCH).expect("the server's time is after 1970").as_secs() as i64
}

const DEFAULT_PORT: u16 = 8080;

/// The Temporal server's address as a URL. Without a scheme it is plain HTTP, as Railway's references are written
/// (`host:port`, which would otherwise parse with the host as the scheme).
fn server_url(address: &str) -> Option<url::Url> {
    let address = if address.contains("://") { address.to_string() } else { format!("http://{address}") };
    url::Url::parse(&address).ok()
}

/// The worker's environment variables.
pub struct Settings {
    /// `DATABASE_URL`; unset or blank is `None`.
    pub database_url: Option<String>,
    /// `TRANSITLAND_API_KEY`; unset or blank, transit data is off.
    pub transit: Option<TransitKey>,
    /// `TEMPORAL_ADDRESS`, `host:port` or a URL; unset, blank or neither is `None`.
    pub temporal_address: Option<url::Url>,
    /// `PORT`; 8080 when unset or not a port.
    pub port: u16,
}

impl Settings {
    pub fn from_lookup(get: &dyn Fn(&str) -> Option<String>) -> Settings {
        let set = |name: &str| get(name).map(|value| value.trim().to_string()).filter(|value| !value.is_empty());
        Settings {
            database_url: set("DATABASE_URL"),
            transit: set("TRANSITLAND_API_KEY").map(TransitKey::new),
            temporal_address: set("TEMPORAL_ADDRESS").and_then(|address| server_url(&address)),
            port: set("PORT").and_then(|port| port.parse().ok()).unwrap_or(DEFAULT_PORT),
        }
    }
}

/// What ends the program before it is told to stop, and only a restart mends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunError {
    Listen(std::io::ErrorKind),
    Serve,
    Stuck,
}

impl std::fmt::Display for RunError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RunError::Listen(kind) => write!(f, "the health port could not be opened ({kind})"),
            RunError::Serve => f.write_str("the health server ended"),
            RunError::Stuck => f.write_str("the Temporal worker would not shut down"),
        }
    }
}

impl std::error::Error for RunError {}

/// Serves `/health` and runs the jobs until `stop`. A Temporal server that fails is tried again in this program; a
/// health server that ends, or a worker that cannot be rid of, is an error, for Railway to start the program again. Without a usable database or Temporal address it says why and still
/// waits: a program that exited would only be started again, to say the same.
pub async fn run(settings: Settings, stop: impl Future<Output = ()>) -> Result<(), RunError> {
    tracing::info!("cityloom_worker started");
    let listener = TcpListener::bind(("0.0.0.0", settings.port)).await.map_err(|error| RunError::Listen(error.kind()))?;
    let status = Arc::new(Status::default());
    let mut health = tokio::spawn(axum::serve(listener, http::router(status.clone())).into_future());
    let ran = tokio::select! {
        _ = &mut health => Err(RunError::Serve),
        ran = jobs(settings, &status, stop) => ran,
    };
    health.abort();
    ran
}

/// The failed run of each job already warned of, by its time: `/health`'s picture is read again every minute, and a
/// failed run stays the last one until the next.
#[derive(Default)]
struct Warned(HashMap<&'static str, String>);

impl Warned {
    /// `job`'s last run, when it failed and this is the first time it is seen to have.
    fn first_time<'a>(&mut self, job: &'a JobStatus) -> Option<&'a Run> {
        let run = job.last_run.as_ref().filter(|run| run.succeeded == Some(false))?;
        (self.0.insert(job.id, run.at.clone()).as_ref() != Some(&run.at)).then_some(run)
    }
}

/// Waits for the database, then keeps a worker on the Temporal server until `stop`.
async fn jobs(settings: Settings, status: &Status, stop: impl Future<Output = ()>) -> Result<(), RunError> {
    tokio::pin!(stop);
    let address = settings.temporal_address;
    if address.is_some() {
        status.disconnected();
    } else {
        tracing::warn!("no job runs: TEMPORAL_ADDRESS is not set or is no address");
    }
    // No connection yet. The reason it cannot be used never holds it.
    let pool = settings
        .database_url
        .ok_or("DATABASE_URL is not set")
        .and_then(|url| db::connect_lazy(&url).map_err(|_| "DATABASE_URL could not be used"))
        .inspect_err(|reason| tracing::warn!(%reason, "no job runs"));
    let (Some(address), Ok(pool)) = (address, pool) else {
        stop.await;
        return Ok(());
    };

    let mut migrations = db::spawn_migrations(pool.clone(), Arc::new(AtomicBool::new(false)));
    tokio::select! {
        () = &mut stop => {
            migrations.abort();
            return Ok(());
        }
        ran = &mut migrations => ran.expect("the migrations do not panic"),
    }
    status.database_ready();

    let api = transit_api(settings.transit);
    match api {
        Some(_) => tracing::info!("transit data is on: the feeds are fetched weekly"),
        None => tracing::info!("transit data is off: TRANSITLAND_API_KEY is not set"),
    }
    let store = Arc::new(db::PgJobs::new(pool));
    let mut triggered = false;
    let mut wait = FIRST_RETRY;
    // Kept across connections, so that a new one does not warn of the same run again.
    let mut warned = Warned::default();
    // A failure here leaves the program up, saying it is disconnected, and is tried again.
    loop {
        let started = Instant::now();
        let prepared = tokio::select! {
            () = &mut stop => return Ok(()),
            prepared = prepare(&address, &mut triggered) => prepared,
        };
        match prepared {
            Ok(client) => match worker(client.clone(), &store, api.clone()) {
                Ok(worker) => {
                    if work(worker, &client, status, &mut warned, stop.as_mut()).await? {
                        return Ok(());
                    }
                    // One that worked for a while starts the waits over.
                    if started.elapsed() > LONGEST_RETRY {
                        wait = FIRST_RETRY;
                    }
                }
                Err(reason) => tracing::warn!(%reason, "the Temporal worker could not be made"),
            },
            Err(error) => tracing::warn!(%error, retry_in_secs = wait.as_secs(), "Temporal is not ready"),
        }
        status.disconnected();
        tokio::select! {
            () = &mut stop => return Ok(()),
            () = tokio::time::sleep(wait) => {}
        }
        wait = (wait * 2).min(LONGEST_RETRY);
    }
}

/// Connects, and makes the namespace and the schedules. The purges are run once for each start of the program.
async fn prepare(address: &url::Url, triggered: &mut bool) -> Result<temporalio_client::Client, ConnectError> {
    let client = temporal::connect(address).await?;
    temporal::ensure_namespace(&client).await?;
    temporal::ensure_schedules(&client).await?;
    if !*triggered {
        temporal::trigger_purges(&client).await?;
        *triggered = true;
    }
    Ok(client)
}

/// The Transitland client; `None` without a key, and transit data is off.
fn transit_api(key: Option<TransitKey>) -> Option<Arc<dyn TransitlandApi>> {
    key.map(|key| Arc::new(ReqwestTransitland::new(key)) as Arc<dyn TransitlandApi>)
}

/// A worker of the three workflows. The error is a fixed sentence: the SDK's words can hold the server's address.
fn worker(client: temporalio_client::Client, store: &Arc<db::PgJobs>, api: Option<Arc<dyn TransitlandApi>>) -> Result<Worker, &'static str> {
    let runtime = Runtime::from_current_tokio(Default::default()).map_err(|_| "no runtime")?;
    let options = WorkerOptions::new(temporal::TASK_QUEUE)
        .register_activities(TransitActivities { repo: store.clone(), api, feeds: cityloom_transitmodel_builder::feeds() })
        .register_activities(ShareActivities { repo: store.clone() })
        .register_activities(SessionActivities { repo: store.clone() })
        .register_workflow::<TransitRefreshWorkflow>()
        .and_then(|options| options.register_workflow::<SharePurgeWorkflow>())
        .and_then(|options| options.register_workflow::<SessionCleanupWorkflow>())
        .map_err(|_| "a workflow could not be registered")?
        .build();
    Worker::new(&runtime, client, options).map_err(|_| "the worker was refused")
}

/// What `run` returns, or `None` when it is not done [`SHUTDOWN_WITHIN`] after `asked` to shut down.
async fn bounded<T>(run: impl Future<Output = T>, asked: oneshot::Receiver<()>) -> Option<T> {
    let overdue = async {
        match asked.await {
            Ok(()) => tokio::time::sleep(SHUTDOWN_WITHIN).await,
            // Never to be asked.
            Err(_) => std::future::pending().await,
        }
    };
    tokio::select! {
        done = run => Some(done),
        () = overdue => None,
    }
}

/// Runs the worker until `stop`, which is `true`, or until it fails or its schedules are gone, which is `false`. Its
/// run is not `Send`, so it stays on this task.
async fn work(
    worker: Worker,
    client: &temporalio_client::Client,
    status: &Status,
    warned: &mut Warned,
    stop: Pin<&mut impl Future<Output = ()>>,
) -> Result<bool, RunError> {
    let mut stopped = false;
    let (ask, asked) = oneshot::channel();
    let run = worker.run_until(async {
        tokio::select! {
            () = stop => stopped = true,
            () = watch(client, status, warned) => {}
        }
        let _ = ask.send(());
    });
    match bounded(run, asked).await {
        None if stopped => tracing::warn!("the Temporal worker did not shut down in time"),
        None => return Err(RunError::Stuck),
        // The kind only: the sources can hold the server's address.
        Some(Err(WorkerRunError::Validation(_))) => tracing::warn!("the Temporal worker failed: the server refused it"),
        Some(Err(WorkerRunError::Fatal { message, .. })) => tracing::warn!(reason = %message, "the Temporal worker failed"),
        Some(Err(_)) => tracing::warn!("the Temporal worker failed"),
        Some(Ok(())) if !stopped => tracing::warn!("the Temporal worker ended"),
        Some(Ok(())) => tracing::info!("the Temporal worker has shut down"),
    }
    Ok(stopped)
}

/// Keeps `/health`'s picture of the jobs. Returns when a schedule is gone, so the schedules are made again.
async fn watch(client: &temporalio_client::Client, status: &Status, warned: &mut Warned) {
    let mut every = tokio::time::interval(REFRESH);
    every.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut first = true;
    loop {
        every.tick().await;
        match temporal::job_statuses(client).await {
            Ok(jobs) => {
                for job in &jobs {
                    if first {
                        tracing::info!(job = job.id, next_run = job.next_run.as_deref().unwrap_or("none"), "scheduled");
                    }
                    if let Some(run) = warned.first_time(job) {
                        tracing::warn!(job = job.id, at = %run.at, "the last run failed");
                    }
                }
                first = false;
                status.connected(jobs);
            }
            Err(error) => {
                tracing::warn!(%error, "Temporal does not answer");
                status.disconnected();
                if error == (ConnectError { kind: ConnectErrorKind::Status, code: Some(temporalio_client::tonic::Code::NotFound) }) {
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn settings(pairs: &[(&str, &str)]) -> Settings {
        Settings::from_lookup(&|k| pairs.iter().find(|(name, _)| *name == k).map(|(_, v)| v.to_string()))
    }

    #[test]
    fn blank_values_are_unset() {
        let s = settings(&[("DATABASE_URL", "  "), ("TRANSITLAND_API_KEY", "   ")]);
        assert!(s.database_url.is_none() && s.transit.is_none());
        let s = settings(&[]);
        assert!(s.database_url.is_none() && s.transit.is_none());
    }

    #[test]
    fn a_transitland_key_is_trimmed_and_debug_hides_it() {
        let key = settings(&[("TRANSITLAND_API_KEY", " tl-secret-key-123\n")]).transit.expect("a key");
        assert_eq!(key.expose(), "tl-secret-key-123");
        assert!(!format!("{key:?}").contains("tl-secret-key-123"));
    }

    #[test]
    fn an_address_without_a_scheme_is_plain_http() {
        let address = |value| settings(&[("TEMPORAL_ADDRESS", value)]).temporal_address.map(String::from);
        let host_and_port = address(" cityloom-temporal.railway.internal:7233 ");
        assert_eq!(host_and_port.as_deref(), Some("http://cityloom-temporal.railway.internal:7233/"));
        assert_eq!(address("http://h:1").as_deref(), Some("http://h:1/"));
        assert_eq!(address("  "), None);
        assert_eq!(address("not a url"), None);
        assert!(settings(&[]).temporal_address.is_none());
    }

    #[test]
    fn port_defaults_to_8080() {
        assert_eq!(settings(&[]).port, 8080);
        assert_eq!(settings(&[("PORT", "x")]).port, 8080);
        assert_eq!(settings(&[("PORT", "9000")]).port, 9000);
    }

    /// Runs the worker for a moment, asks `/health`, then stops it.
    async fn health_of(database_url: Option<&str>, temporal: Option<&str>) -> serde_json::Value {
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let settings = Settings { database_url: database_url.map(String::from), transit: None, temporal_address: temporal.and_then(server_url), port };
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let running = run(settings, async {
            let _ = stopped.await;
        });
        tokio::pin!(running);
        tokio::select! {
            ended = &mut running => panic!("ended by itself: {ended:?}"),
            _ = tokio::time::sleep(Duration::from_millis(100)) => {}
        }
        let (line, body) = tokio::select! {
            ended = &mut running => panic!("ended by itself: {ended:?}"),
            answer = http::tests::get_health(port) => answer.unwrap(),
        };
        assert_eq!(line, "HTTP/1.1 200 OK");
        stop.send(()).unwrap();
        tokio::time::timeout(Duration::from_secs(5), running).await.expect("stopped").unwrap();
        body
    }

    #[tokio::test]
    async fn without_a_usable_database_or_address_it_serves_health_and_waits() {
        let database = Some("postgres://invalid.invalid/none");
        let temporal = Some("127.0.0.1:1");
        for (url, address, state) in
            [(None, temporal, "disconnected"), (Some("not a url"), temporal, "disconnected"), (database, None, "off"), (None, None, "off")]
        {
            let body = health_of(url, address).await;
            assert_eq!(body, serde_json::json!({"database": "waiting", "temporal": state, "jobs": []}), "{url:?} {address:?}");
        }
    }

    #[tokio::test]
    async fn it_stops_while_still_waiting_for_the_database() {
        let body = health_of(Some("postgres://invalid.invalid/none"), Some("127.0.0.1:1")).await;
        assert_eq!(body["database"], "waiting");
    }

    #[tokio::test]
    async fn a_health_port_that_is_taken_ends_the_program() {
        let taken = std::net::TcpListener::bind("0.0.0.0:0").unwrap();
        let settings = Settings { database_url: None, transit: None, temporal_address: None, port: taken.local_addr().unwrap().port() };
        let ended = tokio::time::timeout(Duration::from_secs(5), run(settings, std::future::pending())).await.expect("an end");
        assert_eq!(ended, Err(RunError::Listen(std::io::ErrorKind::AddrInUse)));
    }

    #[tokio::test(start_paused = true)]
    async fn a_shutdown_that_does_not_end_is_given_up_after_ten_seconds() {
        let (ask, asked) = oneshot::channel();
        let started = Instant::now();
        let stuck = async {
            tokio::time::sleep(Duration::from_secs(3600)).await;
            ask.send(()).unwrap();
            std::future::pending::<()>().await
        };
        assert_eq!(bounded(stuck, asked).await, None);
        assert_eq!(started.elapsed().as_secs(), 3610, "nothing limits it before it is asked to shut down");
    }

    #[tokio::test(start_paused = true)]
    async fn a_run_that_ends_in_time_is_returned() {
        let (ask, asked) = oneshot::channel();
        let run = async {
            ask.send(()).unwrap();
            tokio::time::sleep(Duration::from_secs(9)).await;
            7
        };
        assert_eq!(bounded(run, asked).await, Some(7));
        // One that ends by itself is never asked.
        let (_, asked) = oneshot::channel();
        assert_eq!(bounded(async { 8 }, asked).await, Some(8));
    }

    #[test]
    fn a_failed_run_is_warned_of_once() {
        let job = |id, at: &str, succeeded| temporal::JobStatus { id, last_run: Some(temporal::Run { at: at.into(), succeeded }), next_run: None };
        let mut warned = Warned::default();
        let mut new = |job: temporal::JobStatus| warned.first_time(&job).map(|run| run.at.clone());
        assert_eq!(new(job("share-purge", "t1", Some(false))).as_deref(), Some("t1"));
        assert_eq!(new(job("share-purge", "t1", Some(false))), None, "read again a minute later");
        assert_eq!(new(job("session-cleanup", "t1", Some(false))).as_deref(), Some("t1"), "another job's");
        assert_eq!(new(job("share-purge", "t2", None)), None, "still running");
        assert_eq!(new(job("share-purge", "t2", Some(false))).as_deref(), Some("t2"));
        assert_eq!(new(job("share-purge", "t3", Some(true))), None);
        assert_eq!(new(temporal::JobStatus { id: "share-purge", last_run: None, next_run: None }), None);
    }

    // Built alone, as it is deployed, this also shows that the HTTPS client finds its TLS provider.
    #[test]
    fn a_transitland_key_makes_a_client() {
        assert!(transit_api(None).is_none());
        assert!(transit_api(Some(TransitKey::new("k".into()))).is_some());
    }
}
