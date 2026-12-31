#![cfg(feature = "test-provider")]
// Every file in `tests/` is its own crate and says `mod support;`, so each compiles all of this and uses only some
// of it: `InProcess` is unused in `static_files.rs`, `Browser` in `providers.rs`. CI denies compiler
// warnings (`--config=ci`), which would turn those `dead_code` warnings into errors; this is the one place that
// allows them, and it covers everything added to the file later.
#![allow(dead_code)]
//! Plays the network and the browser for the integration tests.
use std::collections::BTreeMap;
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, StatusCode, header};
use cityloom_api::app::{Account, router};
use cityloom_api::area::{self, Areas, Import, Limits, Source};
use cityloom_api::config::{Config, RateLimit};
use cityloom_api::fake_provider::{self, FakeLogin, FakeState, LOGIN_COOKIE, parse_form_post};
use cityloom_api::providers::{HttpClient, Providers};
use cityloom_storage::accounts::{IdentityInput, IdentityView, Removal, Repo, RepoError, SessionRow, UserView};
use cityloom_storage::area::{AreaRepo, Kept};
use cityloom_storage::clock::FixedClock;
use cityloom_storage::crypto::{LookupKey, MasterKeys};
use cityloom_storage::db::PgRepo;
use cityloom_storage::facts::{AreaUnit, FactsRepo, KeptFacts};
use cityloom_storage::share::{Created, ShareError, ShareRepo, Token};
use cityloom_storage::work::{Ask, Pulled, Pushed, Put, WorkError, WorkRepo};
use cityloom_streetmodel_builder::places::Position;
use http_body_util::BodyExt;
use sqlx::PgPool;
use tower::ServiceExt;

pub fn gzipped(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    std::io::Write::write_all(&mut encoder, bytes).unwrap();
    encoder.finish().unwrap()
}

pub const ISSUER: &str = "http://127.0.0.1:8137/fake";

pub fn t0() -> time::OffsetDateTime {
    time::OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap()
}

/// The fake provider, answering as if it were on the network.
pub struct InProcess(pub Router);

impl InProcess {
    pub fn new(clock: Arc<FixedClock>) -> InProcess {
        InProcess(Router::new().nest("/fake", fake_provider::router(FakeState::new(ISSUER.into(), clock))))
    }
}

#[async_trait::async_trait]
impl HttpClient for InProcess {
    async fn send(&self, request: http::Request<Vec<u8>>) -> Result<http::Response<Vec<u8>>, String> {
        let (parts, body) = request.into_parts();
        let res = self.0.clone().oneshot(http::Request::from_parts(parts, Body::from(body))).await.unwrap();
        let (parts, body) = res.into_parts();
        Ok(http::Response::from_parts(parts, body.collect().await.map_err(|e| e.to_string())?.to_bytes().to_vec()))
    }
}

/// A client for a provider that is down.
pub struct Down;

#[async_trait::async_trait]
impl HttpClient for Down {
    async fn send(&self, _: http::Request<Vec<u8>>) -> Result<http::Response<Vec<u8>>, String> {
        Err("connection refused".into())
    }
}

impl InProcess {
    pub fn with_state(state: Arc<FakeState>) -> InProcess {
        InProcess(Router::new().nest("/fake", fake_provider::router(state)))
    }
}

pub struct Reply {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: String,
    /// The body as it was sent: `body` cannot hold what is not UTF-8.
    pub bytes: Vec<u8>,
}

impl Reply {
    pub fn location(&self) -> Option<String> {
        self.headers.get(header::LOCATION).and_then(|v| v.to_str().ok()).map(str::to_string)
    }
    pub fn set_cookies(&self) -> Vec<String> {
        self.headers.get_all(header::SET_COOKIE).iter().filter_map(|v| v.to_str().ok()).map(str::to_string).collect()
    }
    pub fn json(&self) -> serde_json::Value {
        serde_json::from_str(&self.body).unwrap_or_else(|e| panic!("not JSON ({e}): {}", self.body))
    }
}

/// A browser: a cookie jar in front of the router.
pub struct Browser {
    app: Router,
    cookies: BTreeMap<String, String>,
    pub forwarded_for: String,
}

impl Browser {
    pub fn new(app: Router) -> Browser {
        Browser { app, cookies: BTreeMap::new(), forwarded_for: "203.0.113.7".into() }
    }
    pub fn set_cookie(&mut self, name: &str, value: &str) {
        self.cookies.insert(name.into(), value.into());
    }
    pub fn cookie(&self, name: &str) -> Option<&String> {
        self.cookies.get(name)
    }
    pub fn drop_cookie(&mut self, name: &str) {
        self.cookies.remove(name);
    }
    /// Sends `req` with the jar's cookies, and keeps the cookies the answer sets (or drops those it expires).
    pub async fn send(&mut self, mut req: http::Request<Body>) -> Reply {
        let jar = self.cookies.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("; ");
        if !jar.is_empty() {
            req.headers_mut().insert(header::COOKIE, jar.parse().unwrap());
        }
        req.headers_mut().insert("x-forwarded-for", self.forwarded_for.parse().unwrap());
        let res = self.app.clone().oneshot(req).await.unwrap();
        let (parts, body) = res.into_parts();
        let bytes = body.collect().await.unwrap().to_bytes().to_vec();
        let reply = Reply { status: parts.status, headers: parts.headers, body: String::from_utf8_lossy(&bytes).into_owned(), bytes };
        for set in reply.set_cookies() {
            let (pair, attrs) = set.split_once(';').unwrap_or((set.as_str(), ""));
            let (name, value) = pair.split_once('=').unwrap();
            if attrs.contains("Max-Age=0") {
                self.cookies.remove(name);
            } else {
                self.cookies.insert(name.into(), value.into());
            }
        }
        reply
    }
    pub async fn get(&mut self, path: &str) -> Reply {
        self.send(http::Request::builder().uri(path).body(Body::empty()).unwrap()).await
    }
    pub async fn post_form(&mut self, path: &str, fields: &[(String, String)]) -> Reply {
        let body = url::form_urlencoded::Serializer::new(String::new()).extend_pairs(fields).finish();
        self.send(
            http::Request::builder().method("POST").uri(path).header(header::CONTENT_TYPE, "application/x-www-form-urlencoded").body(Body::from(body)).unwrap(),
        )
        .await
    }
    /// A request with a body-less method and the page's own Origin.
    pub async fn request(&mut self, method: &str, path: &str, origin: Option<&str>, json: Option<serde_json::Value>) -> Reply {
        let mut b = http::Request::builder().method(method).uri(path);
        if let Some(o) = origin {
            b = b.header(header::ORIGIN, o);
        }
        let body = match json {
            Some(j) => {
                b = b.header(header::CONTENT_TYPE, "application/json");
                Body::from(j.to_string())
            }
            None => Body::empty(),
        };
        self.send(b.body(body).unwrap()).await
    }
}

fn path_and_query(url: &str) -> String {
    let u = url::Url::parse(url).unwrap_or_else(|_| url::Url::parse(&format!("http://x{url}")).unwrap());
    match u.query() {
        Some(q) => format!("{}?{q}", u.path()),
        None => u.path().to_string(),
    }
}

/// The browser goes to the provider's authorize URL as `login`, and on to our callback.
pub async fn play_provider(b: &mut Browser, provider_url: &str, login: &FakeLogin) -> Reply {
    b.set_cookie(LOGIN_COOKIE, &login.cookie_value());
    let first = b.get(&path_and_query(provider_url)).await;
    if first.status == StatusCode::OK {
        let (action, fields) = parse_form_post(&first.body).expect("a form_post page");
        return b.post_form(&path_and_query(&action), &fields).await;
    }
    b.get(&path_and_query(&first.location().expect("a redirect back"))).await
}

pub async fn sign_in(b: &mut Browser, slug: &str, return_path: &str, login: &FakeLogin) -> Reply {
    let enc = percent_encoding::utf8_percent_encode(return_path, percent_encoding::NON_ALPHANUMERIC);
    let started = b.get(&format!("/auth/{slug}/start?return={enc}")).await;
    assert_eq!(started.status, StatusCode::SEE_OTHER, "start: {}", started.body);
    play_provider(b, &started.location().unwrap(), login).await
}

/// The whole router over `repo` and `work` (shares in `work`'s place where it is a `PgRepo`: `account_router_with`);
/// `http: None` means the in-process fake provider.
pub fn account_router(
    repo: Arc<dyn Repo>,
    work: Arc<dyn WorkRepo>,
    http: Option<Arc<dyn HttpClient>>,
    clock: Arc<FixedClock>,
    fake: Arc<FakeState>,
    rate: RateLimit,
    work_rate: RateLimit,
) -> Router {
    account_router_with(repo, work, Arc::new(NoShares), http, clock, fake, rate, work_rate, RateLimit { period_secs: 1, burst: 1000 })
}

/// The same, with the shares and their rate limit too.
#[allow(clippy::too_many_arguments)]
pub fn account_router_with(
    repo: Arc<dyn Repo>,
    work: Arc<dyn WorkRepo>,
    shares: Arc<dyn ShareRepo>,
    http: Option<Arc<dyn HttpClient>>,
    clock: Arc<FixedClock>,
    fake: Arc<FakeState>,
    rate: RateLimit,
    work_rate: RateLimit,
    share_rate: RateLimit,
) -> Router {
    router_of(account_with(repo, work, shares, http, clock, fake, rate, work_rate, share_rate))
}

fn router_of(account: Account) -> Router {
    let config = Config::from_lookup(&|_| None).unwrap();
    router(&config, Some(Arc::new(account)))
}

/// The account side over these stores, with no areas: `TestApp::with_areas` gives it some.
#[allow(clippy::too_many_arguments)]
fn account_with(
    repo: Arc<dyn Repo>,
    work: Arc<dyn WorkRepo>,
    shares: Arc<dyn ShareRepo>,
    http: Option<Arc<dyn HttpClient>>,
    clock: Arc<FixedClock>,
    fake: Arc<FakeState>,
    rate: RateLimit,
    work_rate: RateLimit,
    share_rate: RateLimit,
) -> Account {
    let mut providers = Providers::from_config_for_test(&[]);
    for spec in fake_provider::specs(ISSUER) {
        providers = providers.with(spec);
    }
    let areas = Areas::new(Arc::new(NoAreas), None, Arc::new(area::import_tile), Limits::default(), clock.clone());
    Account {
        repo,
        work,
        shares,
        http: http.unwrap_or_else(|| Arc::new(InProcess::with_state(fake.clone()))),
        clock,
        providers,
        cookie_key: cookie::Key::from(&[7u8; 64]),
        base_url: "http://127.0.0.1:8137".parse().unwrap(),
        rate,
        work_rate,
        share_rate,
        areas: Arc::new(areas),
        area_rate: GENEROUS,
        facts: Arc::new(NoFacts),
        transit_rate: GENEROUS,
        transit_turns: Arc::new(tokio::sync::Semaphore::new(2)),
        transit_queue: std::time::Duration::from_secs(5),
        ready: Arc::new(std::sync::atomic::AtomicBool::new(true)), // `#[sqlx::test(migrator = "cityloom_storage::db::MIGRATOR")]` has migrated the database already
        fake: Some(fake),
    }
}

/// An area store that is down.
pub struct NoAreas;

#[async_trait::async_trait]
impl AreaRepo for NoAreas {
    async fn find(&self, _: Position, _: time::Date) -> Result<Option<Kept>, RepoError> {
        Err(RepoError::Unavailable)
    }
    async fn keep(&self, _: Position, _: time::Date, _: &Kept, _: time::OffsetDateTime) -> Result<(), RepoError> {
        Err(RepoError::Unavailable)
    }
    async fn remake(&self, _: Position, _: time::Date, _: &[u8], _: u32) -> Result<(), RepoError> {
        Err(RepoError::Unavailable)
    }
}

/// A facts store that is down.
pub struct NoFacts;

#[async_trait::async_trait]
impl FactsRepo for NoFacts {
    async fn has_older(&self, _: u32) -> Result<bool, RepoError> {
        Err(RepoError::Unavailable)
    }
    async fn facts(&self, _: &str, _: &str) -> Result<Option<KeptFacts>, RepoError> {
        Err(RepoError::Unavailable)
    }
    async fn stamp(&self, _: &str, _: &str) -> Result<Option<String>, RepoError> {
        Err(RepoError::Unavailable)
    }
    async fn keep_facts(&self, _: &str, _: &str, _: &KeptFacts, _: time::OffsetDateTime) -> Result<(), RepoError> {
        Err(RepoError::Unavailable)
    }
    async fn remove_facts(&self, _: &str, _: &str) -> Result<(), RepoError> {
        Err(RepoError::Unavailable)
    }
    async fn areas(&self, _: bool) -> Result<Vec<AreaUnit>, RepoError> {
        Err(RepoError::Unavailable)
    }
    async fn area_tile(&self, _: i32, _: i32, _: time::Date) -> Result<Option<Vec<u8>>, RepoError> {
        Err(RepoError::Unavailable)
    }
}

/// A work store that is down.
pub struct NoWork;

#[async_trait::async_trait]
impl WorkRepo for NoWork {
    async fn pull(&self, _: uuid::Uuid, _: Ask, _: time::OffsetDateTime) -> Result<Pulled, WorkError> {
        Err(WorkError::Unavailable)
    }
    async fn push(&self, _: uuid::Uuid, _: Vec<Put>, _: time::OffsetDateTime) -> Result<Pushed, WorkError> {
        Err(WorkError::Unavailable)
    }
    async fn clear(&self, _: uuid::Uuid) -> Result<(), WorkError> {
        Err(WorkError::Unavailable)
    }
}

/// A share store that is down.
pub struct NoShares;

#[async_trait::async_trait]
impl ShareRepo for NoShares {
    async fn create(&self, _: uuid::Uuid, _: &Token, _: &[u8], _: time::OffsetDateTime) -> Result<Created, ShareError> {
        Err(ShareError::Unavailable)
    }
    async fn open(&self, _: &Token, _: time::OffsetDateTime) -> Result<Vec<u8>, ShareError> {
        Err(ShareError::Unavailable)
    }
    async fn delete(&self, _: uuid::Uuid, _: &Token, _: time::OffsetDateTime) -> Result<(), ShareError> {
        Err(ShareError::Unavailable)
    }
}

/// A store that is down: every call fails as `Unavailable`.
pub struct DownRepo;

#[async_trait::async_trait]
impl Repo for DownRepo {
    async fn find_identity(&self, _: &str, _: &str) -> Result<Option<uuid::Uuid>, RepoError> {
        Err(RepoError::Unavailable)
    }
    async fn create_user(&self, _: &str, _: &IdentityInput) -> Result<uuid::Uuid, RepoError> {
        Err(RepoError::Unavailable)
    }
    async fn add_identity(&self, _: uuid::Uuid, _: &IdentityInput) -> Result<(), RepoError> {
        Err(RepoError::Unavailable)
    }
    async fn user(&self, _: uuid::Uuid) -> Result<Option<UserView>, RepoError> {
        Err(RepoError::Unavailable)
    }
    async fn identities(&self, _: uuid::Uuid) -> Result<Vec<IdentityView>, RepoError> {
        Err(RepoError::Unavailable)
    }
    async fn remove_identity(&self, _: uuid::Uuid, _: &str) -> Result<Removal, RepoError> {
        Err(RepoError::Unavailable)
    }
    async fn set_storage(&self, _: uuid::Uuid, _: bool) -> Result<(), RepoError> {
        Err(RepoError::Unavailable)
    }
    async fn delete_user(&self, _: uuid::Uuid) -> Result<(), RepoError> {
        Err(RepoError::Unavailable)
    }
    async fn create_session(&self, _: [u8; 32], _: uuid::Uuid, _: time::OffsetDateTime, _: time::OffsetDateTime) -> Result<(), RepoError> {
        Err(RepoError::Unavailable)
    }
    async fn session(&self, _: &[u8; 32]) -> Result<Option<SessionRow>, RepoError> {
        Err(RepoError::Unavailable)
    }
    async fn touch_session(&self, _: &[u8; 32], _: time::OffsetDateTime, _: time::OffsetDateTime) -> Result<(), RepoError> {
        Err(RepoError::Unavailable)
    }
    async fn delete_session(&self, _: &[u8; 32]) -> Result<(), RepoError> {
        Err(RepoError::Unavailable)
    }
}

const GENEROUS: RateLimit = RateLimit { period_secs: 1, burst: 1000 };

pub struct TestApp {
    pub router: Router,
    pub repo: Arc<PgRepo>,
    pub clock: Arc<FixedClock>,
    pub fake: Arc<FakeState>,
    /// The account side's `ready`: cleared, the server is as before its migrations.
    pub ready: Arc<std::sync::atomic::AtomicBool>,
}

impl TestApp {
    pub fn new(pool: PgPool) -> TestApp {
        TestApp::build(pool, GENEROUS, GENEROUS, GENEROUS, None, |_, _| {})
    }
    pub fn with_rate(pool: PgPool, rate: RateLimit) -> TestApp {
        TestApp::build(pool, rate, GENEROUS, GENEROUS, None, |_, _| {})
    }
    /// The work routes' own limit (the sign-in routes keep the generous one).
    pub fn with_work_rate(pool: PgPool, work_rate: RateLimit) -> TestApp {
        TestApp::build(pool, GENEROUS, work_rate, GENEROUS, None, |_, _| {})
    }
    /// The share routes' own limit (the others keep the generous one).
    pub fn with_share_rate(pool: PgPool, share_rate: RateLimit) -> TestApp {
        TestApp::build(pool, GENEROUS, GENEROUS, share_rate, None, |_, _| {})
    }
    /// The server's calls out go to `http` instead of the fake provider (a provider that is down, say).
    pub fn with_http(pool: PgPool, http: Arc<dyn HttpClient>) -> TestApp {
        TestApp::build(pool, GENEROUS, GENEROUS, GENEROUS, Some(http), |_, _| {})
    }
    /// The transit route's own limit (the others keep the generous one).
    pub fn with_transit_rate(pool: PgPool, transit_rate: RateLimit) -> TestApp {
        TestApp::build(pool, GENEROUS, GENEROUS, GENEROUS, None, |account, _| account.transit_rate = transit_rate)
    }
    /// The turns the transit answers are built in, held by the test too, and how long a request waits for one.
    pub fn with_transit_turns(pool: PgPool, turns: Arc<tokio::sync::Semaphore>, queue: std::time::Duration) -> TestApp {
        TestApp::build(pool, GENEROUS, GENEROUS, GENEROUS, None, |account, _| (account.transit_turns, account.transit_queue) = (turns, queue))
    }
    /// Areas over the database, made from `source` by `import`, behind their own limit (the others keep the generous
    /// one).
    pub fn with_areas(pool: PgPool, source: Option<Source>, import: Import, limits: Limits, area_rate: RateLimit) -> TestApp {
        TestApp::build(pool, GENEROUS, GENEROUS, GENEROUS, None, |account, repo| {
            account.areas = Arc::new(Areas::new(repo, source, import, limits, account.clock.clone()));
            account.area_rate = area_rate;
        })
    }
    fn build(
        pool: PgPool,
        rate: RateLimit,
        work_rate: RateLimit,
        share_rate: RateLimit,
        http: Option<Arc<dyn HttpClient>>,
        adjust: impl FnOnce(&mut Account, Arc<PgRepo>),
    ) -> TestApp {
        let clock = Arc::new(FixedClock::new(t0()));
        let fake = FakeState::new(ISSUER.into(), clock.clone());
        let repo = Arc::new(PgRepo::new(
            pool,
            MasterKeys::new(&[(1, zeroize::Zeroizing::new([1; 32]))], 1).unwrap(),
            LookupKey::new(zeroize::Zeroizing::new([3; 32])),
        ));
        let mut account = account_with(repo.clone(), repo.clone(), repo.clone(), http, clock.clone(), fake.clone(), rate, work_rate, share_rate);
        account.facts = repo.clone();
        adjust(&mut account, repo.clone());
        let ready = account.ready.clone();
        TestApp { router: router_of(account), repo, clock, fake, ready }
    }
    /// The router over a repository of the test's choosing (one that is down, say).
    pub fn with_repo(repo: Arc<dyn Repo>) -> Router {
        let clock = Arc::new(FixedClock::new(t0()));
        let fake = FakeState::new(ISSUER.into(), clock.clone());
        let rate = RateLimit { period_secs: 1, burst: 1000 };
        account_router(repo, Arc::new(NoWork), None, clock, fake, rate, rate)
    }
    pub fn browser(&self) -> Browser {
        Browser::new(self.router.clone())
    }
}

/// What the log says while the running test captures it (`capture_logs`).
pub struct Captured(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

impl Captured {
    pub fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }
}

thread_local! { static LOG_SINK: std::cell::RefCell<Option<std::sync::Arc<std::sync::Mutex<Vec<u8>>>>> = const { std::cell::RefCell::new(None) }; }

/// Writes to the sink of the thread that logs, if it captures.
struct Routed;

impl std::io::Write for Routed {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        LOG_SINK.with(|s| {
            if let Some(sink) = s.borrow().as_ref() {
                sink.lock().unwrap().extend_from_slice(b);
            }
        });
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

struct RoutedWriters;

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for RoutedWriters {
    type Writer = Routed;
    fn make_writer(&'a self) -> Routed {
        Routed
    }
}

/// Captures what the running test's thread logs from now on. One global subscriber for the whole test binary, writing
/// to whichever sink the running test's thread holds (a `sqlx::test` runs on one thread, so that is all of its log). A
/// per-thread subscriber (`set_default`) is not enough: tracing caches whether a call site is wanted, and a test of
/// another thread that ran first, with no subscriber, makes it "never", so a test would randomly miss lines.
pub fn capture_logs() -> Captured {
    static INSTALL: std::sync::Once = std::sync::Once::new();
    INSTALL.call_once(|| tracing::subscriber::set_global_default(tracing_subscriber::fmt().with_writer(RoutedWriters).with_ansi(false).finish()).unwrap());
    let sink = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    LOG_SINK.with(|s| *s.borrow_mut() = Some(sink.clone()));
    Captured(sink)
}
