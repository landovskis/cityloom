pub mod accounts;
pub mod api;
pub mod app;
pub mod area;
pub mod auth;
pub mod clock;
pub mod commands;
pub mod config;
pub mod crypto;
pub mod db;
#[cfg(feature = "test-provider")]
pub mod fake_provider;
pub mod flow;
pub mod providers;
pub mod session;
pub mod share;
pub mod static_files;
pub mod transit;
pub mod work;

use config::{Config, Mount};

/// The account side. No connection is made here: a Postgres that is down at start-up leaves the account routes
/// answering 503 until the background task has migrated it, instead of turning the account side off for the whole
/// run. The error never holds a secret.
pub async fn build_account(
    config: &config::AccountConfig,
    places: Option<area::Source>,
    clock: std::sync::Arc<dyn clock::Clock>,
) -> Result<std::sync::Arc<app::Account>, String> {
    build_account_with_transit(config, places, clock, None).await
}

/// `build_account`, and with a Transitland key the weekly fetch of the transit feeds, which is kept in the database.
pub async fn build_account_with_transit(
    config: &config::AccountConfig,
    places: Option<area::Source>,
    clock: std::sync::Arc<dyn clock::Clock>,
    transit: Option<cityloom_transitmodel_builder::TransitKey>,
) -> Result<std::sync::Arc<app::Account>, String> {
    let pool = db::connect_lazy(&config.database_url).map_err(|_| "DATABASE_URL could not be used".to_string())?;
    let masters = crypto::MasterKeys::new(&config.data_keys, config.data_key_current).map_err(|e| e.to_string())?;
    let ready = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    db::spawn_migrations(pool.clone(), ready.clone());
    let pg = std::sync::Arc::new(db::PgRepo::new(pool, masters, crypto::LookupKey::new(config.lookup_key.clone())));
    let repo: std::sync::Arc<dyn accounts::Repo> = pg.clone();
    let work: std::sync::Arc<dyn work::WorkRepo> = pg.clone();
    let shares: std::sync::Arc<dyn share::ShareRepo> = pg.clone();
    if let Some(key) = transit {
        let api = std::sync::Arc::new(cityloom_transitmodel_builder::reqwest_api::ReqwestTransitland::new(key));
        transit::spawn_refresh(pg.clone(), api, clock.clone(), ready.clone(), cityloom_transitmodel_builder::feeds());
        let next = transit::next_run(clock.now());
        tracing::info!(next = %next, "transit data is on: the feeds are fetched weekly");
    } else {
        tracing::info!("transit data is off: TRANSITLAND_API_KEY is not set");
    }
    let areas = std::sync::Arc::new(area::Areas::new(pg, places, std::sync::Arc::new(area::import_tile), area::Limits::default(), clock.clone()));
    // Its first pass waits for the migrations, which make the table it purges.
    share::spawn_purge(shares.clone(), clock.clone(), ready.clone());
    // Its first pass runs before the database may be ready and then only logs a warning; the next is a day later,
    // which is acceptable because an expired row is refused on read anyway.
    session::spawn_cleanup(repo.clone(), clock.clone());
    // `providers` is never `mut` at the top level, so a build without the feature has no `unused_mut` warning.
    #[cfg(feature = "test-provider")]
    let (providers, fake) = if config.fake_provider {
        let issuer = format!("{}/fake", config.base_url.as_str().trim_end_matches('/'));
        let mut providers = providers::Providers::from_config(config);
        for spec in fake_provider::specs(&issuer) {
            providers = providers.with(spec);
        }
        (providers, Some(fake_provider::FakeState::new(issuer, clock.clone())))
    } else {
        (providers::Providers::from_config(config), None)
    };
    #[cfg(not(feature = "test-provider"))]
    let providers = providers::Providers::from_config(config);
    Ok(std::sync::Arc::new(app::Account {
        repo,
        work,
        shares,
        http: std::sync::Arc::new(providers::ReqwestClient::new()),
        clock,
        providers,
        cookie_key: cookie::Key::from(&config.cookie_key[..]),
        base_url: config.base_url.clone(),
        rate: config.rate,
        work_rate: config.work_rate,
        share_rate: config.share_rate,
        areas,
        area_rate: config.area_rate,
        ready,
        #[cfg(feature = "test-provider")]
        fake,
    }))
}

/// With `CITYLOOM_AREAS` set: verifies and unpacks each `.citymodel` file of the folder into `DATA_ROOT/<area>` (or
/// reuses what an earlier start unpacked) and sets `config.data_mounts` to those directories, for the router. Several
/// must include `static_files::ROOT_AREA`. Without the variable nothing happens. An error is meant to stop the
/// server: nothing unverified may be served.
pub async fn unpack_areas(config: &mut Config) -> std::io::Result<()> {
    let Some(areas) = config.areas.clone() else { return Ok(()) };
    let (folder, data_root) = (areas.folder.clone(), areas.data_root.clone());
    let refused = |error: String| std::io::Error::other(format!("CITYLOOM_AREAS {} (DATA_ROOT {}): {error}", folder.display(), data_root.display()));
    let unpacked = tokio::task::spawn_blocking(move || cityloom_streetmodel_builder::archive::unpack_folder(&areas.folder, &areas.data_root))
        .await
        .map_err(std::io::Error::other)?
        .map_err(|error| {
            tracing::error!(%error, "the area archives are refused");
            refused(error.to_string())
        })?;
    let root = static_files::ROOT_AREA;
    if unpacked.len() > 1 && !unpacked.iter().any(|u| u.area == root) {
        return Err(refused(format!("several archives and none of the area {root:?}, which /data/metro/ is served from")));
    }
    for area in &unpacked {
        tracing::info!(area = %area.area, reused = area.reused, tiles = area.tiles, "area archive ready");
    }
    config.data_mounts = unpacked.into_iter().map(|u| Mount { area: u.area, dir: u.dir }).collect();
    Ok(())
}

/// With `CITYLOOM_PLACES` set: the folder new areas are made from. An error is meant to stop the server, as for the
/// area archives.
async fn open_places(config: &Config) -> std::io::Result<Option<area::Source>> {
    let Some(folder) = config.places.clone() else { return Ok(None) };
    let named = format!("CITYLOOM_PLACES {}", folder.display());
    let opened = tokio::task::spawn_blocking(move || area::Source::open(&folder)).await.map_err(std::io::Error::other)?;
    opened.map(Some).map_err(|error| {
        tracing::error!(%error, "the places folder is refused");
        std::io::Error::other(format!("{named}: {error}"))
    })
}

/// Serves until the process is told to stop.
pub async fn run(mut config: Config) -> std::io::Result<()> {
    unpack_areas(&mut config).await?;
    let places = open_places(&config).await?;
    let account = match &config.account {
        config::AccountSide::On(account_config) => {
            match build_account_with_transit(account_config, places, std::sync::Arc::new(clock::SystemClock), config::transit_key(&|k| std::env::var(k).ok()))
                .await
            {
                Ok(account) => Some(account),
                Err(reason) => {
                    tracing::warn!(%reason, "the account side is off");
                    None
                }
            }
        }
        config::AccountSide::Off(reason) => {
            tracing::warn!(%reason, "the account side is off, so transit data is off");
            None
        }
    };
    let app = app::router(&config, account);
    let listener = tokio::net::TcpListener::bind(config.bind).await?;
    tracing::info!(addr = %config.bind, "listening");
    axum::serve(listener, app.into_make_service_with_connect_info::<std::net::SocketAddr>()).with_graceful_shutdown(shutdown_signal()).await
}

/// Ctrl-C, and on unix SIGTERM too: Railway (and Docker) stop a container with SIGTERM.
async fn shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        match signal(SignalKind::terminate()) {
            Ok(mut term) => {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = term.recv() => {}
                }
                return;
            }
            Err(error) => tracing::warn!(%error, "SIGTERM cannot be handled; only Ctrl-C stops the server gracefully"),
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}

#[cfg(all(test, unix))]
mod shutdown_tests {
    #[tokio::test]
    async fn sigterm_ends_the_wait() {
        let waiting = tokio::spawn(super::shutdown_signal());
        // The handler is installed when the task first runs; without it the signal would end this test process.
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        let status = std::process::Command::new("kill").args(["-TERM", &std::process::id().to_string()]).status().unwrap();
        assert!(status.success());
        tokio::time::timeout(std::time::Duration::from_secs(5), waiting).await.expect("SIGTERM did not end the wait").unwrap();
    }
}
