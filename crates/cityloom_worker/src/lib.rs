//! CityLoom's background jobs, a program of their own: it serves nothing and holds no encryption key.
pub mod facts;
pub mod jobs;
pub mod tiles;
pub mod transit;

use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use cityloom_storage::clock::{Clock, SystemClock};
use cityloom_storage::db;
use cityloom_transitmodel_builder::TransitKey;
use cityloom_transitmodel_builder::reqwest_api::ReqwestTransitland;
use tokio::task::JoinHandle;

use crate::facts::{FactsJob, KeptSchedules};
use crate::tiles::{HttpSite, TileSite};

/// The worker's environment variables.
pub struct Settings {
    /// `DATABASE_URL`; unset or blank is `None`.
    pub database_url: Option<String>,
    /// `TRANSITLAND_API_KEY`; unset or blank, transit data is off.
    pub transit: Option<TransitKey>,
    /// `SITE_URL`, where the site serves the metro tiles; unset or blank, their transit facts are not computed.
    pub site_url: Option<String>,
}

impl Settings {
    pub fn from_lookup(get: &dyn Fn(&str) -> Option<String>) -> Settings {
        let set = |name: &str| get(name).map(|value| value.trim().to_string()).filter(|value| !value.is_empty());
        Settings { database_url: set("DATABASE_URL"), transit: set("TRANSITLAND_API_KEY").map(TransitKey::new), site_url: set("SITE_URL") }
    }
}

/// Starts the jobs: the migrations, the two purges, the hourly transit facts of new areas (before which facts of an
/// older format are computed again) and, with a Transitland key, the weekly refresh, after which all transit facts are
/// computed. No connection is made here, so a database that is down only makes them wait. The error never holds a secret.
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
    let feeds = cityloom_transitmodel_builder::feeds();
    // with a key the next word of it would otherwise be Monday's run
    if settings.transit.is_some() && settings.site_url.is_none() {
        tracing::warn!("SITE_URL is not set: the transit facts of the metro tiles will not be computed until it is");
    }
    let site = settings.site_url.and_then(|url| match HttpSite::new(&url) {
        Ok(site) => Some(Arc::new(site) as Arc<dyn TileSite>),
        Err(_) => {
            tracing::warn!("SITE_URL is not an http(s) address: the transit facts of the metro tiles are not computed");
            None
        }
    });
    let schedules = Arc::new(KeptSchedules { store: store.clone(), feeds: feeds.clone() });
    let facts = Arc::new(FactsJob::new(store.clone(), site, schedules));
    running.push(facts::spawn_new_areas(facts.clone(), clock.clone(), ready.clone()));
    if let Some(key) = settings.transit {
        let api = Arc::new(ReqwestTransitland::new(key));
        let next = transit::next_run(clock.now());
        running.push(transit::spawn_refresh(store, api, clock, ready, feeds, facts));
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

    use cityloom_storage::clock::SystemClock;

    use super::*;

    fn settings(pairs: &[(&str, &str)]) -> Settings {
        Settings::from_lookup(&|k| pairs.iter().find(|(name, _)| *name == k).map(|(_, v)| v.to_string()))
    }

    #[test]
    fn blank_values_are_unset() {
        let s = settings(&[("DATABASE_URL", "  "), ("TRANSITLAND_API_KEY", "   ")]);
        assert!(s.database_url.is_none() && s.transit.is_none());
        assert!(settings(&[("SITE_URL", " ")]).site_url.is_none());
        assert_eq!(settings(&[("SITE_URL", " https://site.example\n")]).site_url.as_deref(), Some("https://site.example"));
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
    fn temporal_sdk_links() {
        let options = temporalio_client::ClientOptions::new("cityloom").build();
        assert_eq!(options.namespace, "cityloom");
    }

    #[tokio::test]
    async fn without_a_usable_database_it_waits_to_be_stopped() {
        for url in [None, Some("not a url")] {
            let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
            let settings = Settings { database_url: url.map(String::from), transit: None, site_url: None };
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

    /// What this thread has logged. The subscriber is the process's, since one set for a thread alone can miss a message
    /// that another thread's test logged first.
    fn logged() -> String {
        String::from_utf8(LOG.take()).unwrap()
    }

    thread_local! {
        static LOG: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
    }

    struct ThreadLog;

    impl std::io::Write for ThreadLog {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            LOG.with_borrow_mut(|log| log.extend_from_slice(bytes));
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// Starts keeping what is logged, and forgets what this thread has logged so far.
    fn keep_logs() {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            let subscriber = tracing_subscriber::fmt().with_ansi(false).with_writer(|| ThreadLog).finish();
            tracing::subscriber::set_global_default(subscriber).unwrap();
        });
        LOG.take();
    }

    #[tokio::test]
    async fn a_site_url_that_is_no_address_is_warned_of_without_its_value() {
        keep_logs();
        let jobs = start(settings(&[("DATABASE_URL", "postgres://invalid.invalid/none"), ("SITE_URL", "secret-nonsense")]), Arc::new(SystemClock)).unwrap();
        jobs.iter().for_each(|job| job.abort());
        let log = logged();
        assert!(log.contains("WARN") && log.contains("SITE_URL"), "{log}");
        assert!(!log.contains("secret-nonsense"), "{log}");
    }

    #[tokio::test]
    async fn a_transit_key_without_a_site_url_is_warned_of_at_start() {
        let base = [("DATABASE_URL", "postgres://invalid.invalid/none"), ("TRANSITLAND_API_KEY", "tl-secret")];
        let site = [base[0], base[1], ("SITE_URL", "https://site.invalid")];
        for (pairs, warned) in [(&base[..], true), (&site[..], false), (&base[..1], false)] {
            keep_logs();
            let jobs = start(settings(pairs), Arc::new(SystemClock)).unwrap();
            jobs.iter().for_each(|job| job.abort());
            let log = logged();
            assert_eq!(log.lines().any(|line| line.contains("WARN") && line.contains("SITE_URL")), warned, "{log}");
            assert!(!log.contains("tl-secret"), "{log}");
        }
    }

    // Built alone, as it is deployed, this also shows that the HTTPS client finds its TLS provider.
    #[tokio::test]
    async fn a_transit_key_adds_the_refresh_job() {
        let url = ("DATABASE_URL", "postgres://invalid.invalid/none");
        let without = start(settings(&[url]), Arc::new(SystemClock)).unwrap();
        let with = start(settings(&[url, ("TRANSITLAND_API_KEY", "k"), ("SITE_URL", "https://site.invalid")]), Arc::new(SystemClock)).unwrap();
        assert_eq!(without.len(), 4, "the migrations, the two purges and the facts of new areas");
        assert_eq!(with.len(), 5, "and the refresh");
        without.iter().chain(&with).for_each(|job| job.abort());
    }
}
