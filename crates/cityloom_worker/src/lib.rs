//! CityLoom's background jobs, a program of their own: it serves nothing and holds no encryption key.
pub mod jobs;
pub mod session_cleanup;
pub mod share_purge;
pub mod temporal;
pub mod transit;

use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use cityloom_store::clock::{Clock, SystemClock};
use cityloom_store::db;
use cityloom_transitmodel_builder::TransitKey;
use cityloom_transitmodel_builder::reqwest_api::ReqwestTransitland;
use temporalio_common::RetryPolicy;
use temporalio_sdk::ActivityOptions;
use tokio::task::JoinHandle;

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

/// Starts the jobs: the migrations, the two purges and, with a Transitland key, the weekly refresh. No connection is
/// made here, so a database that is down only makes them wait. The error never holds a secret.
pub fn start(settings: Settings, clock: Arc<dyn Clock>) -> Result<Vec<JoinHandle<()>>, String> {
    let url = settings.database_url.ok_or("DATABASE_URL is not set")?;
    let pool = db::connect_lazy(&url).map_err(|_| "DATABASE_URL could not be used".to_string())?;
    let ready = Arc::new(AtomicBool::new(false));
    let store = Arc::new(db::PgJobs::new(pool.clone()));
    let mut running = vec![
        db::spawn_migrations(pool, ready.clone()),
        jobs::spawn_session_cleanup(store.clone(), clock.clone(), ready.clone()),
        jobs::spawn_share_purge(store.clone(), clock.clone(), ready.clone()),
    ];
    if let Some(key) = settings.transit {
        let api = Arc::new(ReqwestTransitland::new(key));
        let next = transit::next_run(clock.now());
        running.push(transit::spawn_refresh(store, api, clock, ready, cityloom_transitmodel_builder::feeds()));
        tracing::info!(next = %next, "transit data is on: the feeds are fetched weekly");
    } else {
        tracing::info!("transit data is off: TRANSITLAND_API_KEY is not set");
    }
    Ok(running)
}

/// Runs the jobs until `stop`. Without a usable database it says why and still waits: a program that exited would only
/// be started again, to say the same.
pub async fn run(settings: Settings, stop: impl Future<Output = ()>) {
    tracing::info!("cityloom_worker started");
    if let Err(reason) = start(settings, Arc::new(SystemClock)) {
        tracing::warn!(%reason, "no job runs");
    }
    stop.await
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use cityloom_store::clock::SystemClock;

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

    #[tokio::test]
    async fn without_a_usable_database_it_waits_to_be_stopped() {
        for url in [None, Some("not a url")] {
            let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
            let settings = Settings { database_url: url.map(String::from), transit: None, temporal_address: None, port: 0 };
            let running = tokio::spawn(run(settings, async {
                let _ = stopped.await;
            }));
            tokio::time::sleep(Duration::from_millis(100)).await;
            assert!(!running.is_finished(), "{url:?}");
            stop.send(()).unwrap();
            running.await.unwrap();
        }
    }

    #[test]
    fn the_refusal_of_a_database_url_never_holds_it() {
        let error = start(settings(&[("DATABASE_URL", "secret-nonsense")]), Arc::new(SystemClock)).unwrap_err();
        assert!(!error.contains("secret-nonsense"), "{error}");
    }

    // Built alone, as it is deployed, this also shows that the HTTPS client finds its TLS provider.
    #[tokio::test]
    async fn a_transit_key_adds_the_refresh_job() {
        let url = ("DATABASE_URL", "postgres://invalid.invalid/none");
        let without = start(settings(&[url]), Arc::new(SystemClock)).unwrap();
        let with = start(settings(&[url, ("TRANSITLAND_API_KEY", "k")]), Arc::new(SystemClock)).unwrap();
        assert_eq!(without.len(), 3, "the migrations and the two purges");
        assert_eq!(with.len(), 4, "and the refresh");
        without.iter().chain(&with).for_each(|job| job.abort());
    }
}
