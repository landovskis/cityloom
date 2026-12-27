#![cfg(feature = "test-provider")]
mod support;

use std::io::{Read as _, Write as _};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use axum::body::Body;
use axum::http::{StatusCode, header};
use cityloom_api::area::{AreaError, Import, Limits, Source, import_tile};
use cityloom_api::config::{AccountSide, Config, RateLimit};
use cityloom_store::area::{AreaRepo, Kept};
use cityloom_store::clock::SystemClock;
use cityloom_streetmodel_builder::places::{Places, Position};
use cityloom_streetsmodel::{IMPORTER_VERSION, NetworkTile};
use cityloom_transitmodel::TransitTile;
use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use serde_json::{Value, json};
use sqlx::PgPool;
use support::*;

const ORIGIN: &str = "http://127.0.0.1:8137";
/// The date of the recorded folder's data.
const DATA: &str = "2026-04-23";
const GENEROUS: RateLimit = RateLimit { period_secs: 1, burst: 1000 };

/// `tests/data/places`: the Plateau, and Westmount, which a city's tiles hold.
fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/places")
}

fn source() -> Source {
    Source::open(&folder()).unwrap()
}

/// The listed place, asked for by its coordinates as `places.json` gives them.
fn listed() -> Value {
    let places: Places = serde_json::from_slice(&std::fs::read(folder().join("places.json")).unwrap()).unwrap();
    json!({ "lat": places.places[0].lat, "lon": places.places[0].lon })
}

fn app(pool: PgPool) -> TestApp {
    TestApp::with_areas(pool, Some(source()), Arc::new(import_tile), Limits::default(), GENEROUS)
}

/// What a page of the site sends, with `Accept-Encoding: <accept>` when there is one.
async fn send(b: &mut Browser, origin: Option<&str>, accept: Option<&str>, body: impl Into<Body>) -> Reply {
    let mut req = http::Request::builder().method("POST").uri("/api/area").header(header::CONTENT_TYPE, "application/json");
    if let Some(origin) = origin {
        req = req.header(header::ORIGIN, origin);
    }
    if let Some(accept) = accept {
        req = req.header(header::ACCEPT_ENCODING, accept);
    }
    b.send(req.body(body.into()).unwrap()).await
}

async fn ask(b: &mut Browser, body: &Value) -> Reply {
    send(b, Some(ORIGIN), None, body.to_string()).await
}

fn unzipped(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    GzDecoder::new(bytes).read_to_end(&mut out).expect("gzip");
    out
}

fn gzipped(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

fn tile(json: &[u8]) -> NetworkTile {
    serde_json::from_slice(json).unwrap_or_else(|e| panic!("not a NetworkTile: {e}"))
}

#[track_caller]
fn refused(r: &Reply, status: StatusCode, code: &str) {
    assert_eq!((r.status, r.json()["error"].as_str()), (status, Some(code)), "{}", r.body);
    assert_eq!(r.headers[header::CACHE_CONTROL], "no-store");
}

#[sqlx::test(migrator = "cityloom_store::db::MIGRATOR")]
async fn anyone_gets_the_streets_of_a_listed_place_and_the_same_ones_again(pool: PgPool) {
    let app = app(pool);
    let mut anyone = app.browser(); // no account, no cookie
    let first = ask(&mut anyone, &listed()).await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.body);
    assert!(!tile(&first.bytes).network.roads.is_empty());
    assert_eq!(first.headers["area-checksum"], format!("{DATA}+i{IMPORTER_VERSION}").as_str());
    assert_eq!(first.headers[header::CONTENT_TYPE], "application/json");
    assert_eq!(first.headers[header::CACHE_CONTROL], "no-store");
    assert_eq!(first.headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    assert_eq!(first.headers[header::VARY], "accept-encoding");
    assert!(first.headers.get(header::CONTENT_ENCODING).is_none());

    let mut dated = listed();
    dated["data"] = json!(DATA);
    let again = ask(&mut app.browser(), &dated).await;
    assert_eq!((again.status, again.bytes == first.bytes), (StatusCode::OK, true));
}

/// A places folder of one place whose street a bus route runs along.
fn folder_with_a_bus_route() -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    let places = json!({ "data": DATA, "places": [{ "name": "Here", "kind": "town", "lat": 45.505, "lon": -73.595, "province": "QC" }] });
    std::fs::write(folder.path().join("places.json"), places.to_string()).unwrap();
    let xml = r#"<?xml version="1.0"?><osm><bounds minlat="45.5" minlon="-73.6" maxlat="45.51" maxlon="-73.59"/>
        <node id="1" lat="45.505" lon="-73.596"/><node id="2" lat="45.505" lon="-73.594"/>
        <way id="10"><nd ref="1"/><nd ref="2"/><tag k="highway" v="residential"/><tag k="name" v="Main Street"/></way>
        <relation id="100"><member type="way" ref="10" role=""/><tag k="type" v="route"/><tag k="route" v="bus"/><tag k="ref" v="7"/></relation></osm>"#;
    std::fs::create_dir(folder.path().join("cuts")).unwrap();
    let cut = Position::of(45.505, -73.595).unwrap().file();
    std::fs::write(folder.path().join("cuts").join(cut), gzipped(xml.as_bytes())).unwrap();
    folder
}

#[sqlx::test(migrator = "cityloom_store::db::MIGRATOR")]
async fn an_areas_tile_carries_its_bus_routes(pool: PgPool) {
    let folder = folder_with_a_bus_route();
    let app = TestApp::with_areas(pool, Some(Source::open(folder.path()).unwrap()), Arc::new(import_tile), Limits::default(), GENEROUS);
    let r = ask(&mut app.browser(), &json!({ "lat": 45.505, "lon": -73.595 })).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    let read: TransitTile = serde_json::from_slice(&r.bytes).unwrap();
    assert_eq!(read.bus_routes.routes.iter().map(|route| route.id).collect::<Vec<_>>(), [100]);
    // what reads only the streets, as the editor does, still does
    assert_eq!(tile(&r.bytes), read.tile);
}

#[sqlx::test(migrator = "cityloom_store::db::MIGRATOR")]
async fn the_kept_gzip_is_sent_only_to_who_accepts_it(pool: PgPool) {
    let app = app(pool);
    let mut anyone = app.browser();
    let plain = ask(&mut anyone, &listed()).await;
    for accept in ["gzip", "br, GZIP;q=0.5", "*", "br;q=1, *;q=0.1", "gzip, *;q=0"] {
        let r = send(&mut anyone, Some(ORIGIN), Some(accept), listed().to_string()).await;
        assert_eq!(r.status, StatusCode::OK, "{accept}: {}", r.body);
        assert_eq!(r.headers[header::CONTENT_ENCODING], "gzip", "{accept}");
        assert_eq!(r.headers[header::VARY], "accept-encoding", "{accept}");
        assert_eq!(r.headers["area-checksum"], plain.headers["area-checksum"]);
        // once: nothing compresses the stored gzip again
        assert_eq!(unzipped(&r.bytes), plain.bytes, "{accept}");
    }
    for accept in ["br", "identity", "", "gzip;q=0", "gzip; q=0.0, *", "*;q=0", "gzip;q=none", "gzip;Q=0"] {
        let r = send(&mut anyone, Some(ORIGIN), Some(accept), listed().to_string()).await;
        assert!(r.headers.get(header::CONTENT_ENCODING).is_none(), "{accept}");
        assert_eq!(r.headers[header::VARY], "accept-encoding", "{accept}");
        assert!(r.bytes == plain.bytes, "{accept}");
    }
}

#[sqlx::test(migrator = "cityloom_store::db::MIGRATOR")]
async fn the_checksum_names_the_importer_that_made_the_tile(pool: PgPool) {
    let app = app(pool);
    let at = Position::of(48.4489, -68.524).unwrap();
    let older = IMPORTER_VERSION - 1;
    // roads that cannot be read again, so the older tile is answered as it is
    let kept = Kept { osm: b"no roads".to_vec(), tile: gzipped(b"the streets as they were read"), importer: older };
    app.repo.keep(at, time::macros::date!(2026 - 01 - 05), &kept, t0()).await.unwrap();
    let r = ask(&mut app.browser(), &json!({ "lat": 48.4489, "lon": -68.524, "data": "2026-01-05" })).await;
    assert_eq!((r.status, r.body.as_str()), (StatusCode::OK, "the streets as they were read"));
    assert_eq!(r.headers["area-checksum"], format!("2026-01-05+i{older}").as_str());
}

#[sqlx::test(migrator = "cityloom_store::db::MIGRATOR")]
async fn a_kept_tile_that_cannot_be_unzipped_is_unavailable(pool: PgPool) {
    let app = app(pool);
    let at = Position::of(48.4489, -68.524).unwrap();
    let kept = Kept { osm: b"no roads".to_vec(), tile: b"not gzip".to_vec(), importer: IMPORTER_VERSION };
    app.repo.keep(at, time::macros::date!(2026 - 01 - 05), &kept, t0()).await.unwrap();
    let r = ask(&mut app.browser(), &json!({ "lat": 48.4489, "lon": -68.524, "data": "2026-01-05" })).await;
    refused(&r, StatusCode::SERVICE_UNAVAILABLE, "unavailable");
}

#[sqlx::test(migrator = "cityloom_store::db::MIGRATOR")]
async fn what_is_not_a_position_and_a_date_is_a_bad_request(pool: PgPool) {
    let app = app(pool);
    let mut anyone = app.browser();
    let mut too_long = listed().to_string();
    too_long.push_str(&" ".repeat(1024));
    for body in [
        "".to_string(),
        "not json".to_string(),
        "[45.5258, -73.5982]".to_string(),
        "{}".to_string(),
        r#"{"lat": 45.5258}"#.to_string(),
        r#"{"lat": "45.5258", "lon": -73.5982}"#.to_string(),
        r#"{"lat": null, "lon": -73.5982}"#.to_string(),
        r#"{"lat": 91, "lon": -73.5982}"#.to_string(),
        r#"{"lat": 45.5258, "lon": 180.5}"#.to_string(),
        r#"{"lat": 45.5258, "lon": -73.5982, "data": "2026-02-30"}"#.to_string(),
        r#"{"lat": 45.5258, "lon": -73.5982, "data": "yesterday"}"#.to_string(),
        // signed years, which `time` reads and the database refuses
        r#"{"lat": 45.5258, "lon": -73.5982, "data": "-9999-01-01"}"#.to_string(),
        r#"{"lat": 45.5258, "lon": -73.5982, "data": "+2026-04-23"}"#.to_string(),
        r#"{"lat": 45.5258, "lon": -73.5982, "data": "02026-04-23"}"#.to_string(),
        r#"{"lat": 45.5258, "lon": -73.5982, "data": "2026-4-23"}"#.to_string(),
        r#"{"lat": 45.5258, "lon": -73.5982, "data": 20260423}"#.to_string(),
        r#"{"lat": 45.5258, "lon": -73.5982, "name": "home"}"#.to_string(),
        too_long,
    ] {
        let r = send(&mut anyone, Some(ORIGIN), None, body.clone()).await;
        assert_eq!((r.status, r.json()["error"].as_str()), (StatusCode::BAD_REQUEST, Some("bad-request")), "{body}");
    }
}

#[sqlx::test(migrator = "cityloom_store::db::MIGRATOR")]
async fn a_place_that_is_not_listed_is_not_covered(pool: PgPool) {
    let app = app(pool);
    refused(&ask(&mut app.browser(), &json!({ "lat": 48.4489, "lon": -68.524 })).await, StatusCode::NOT_FOUND, "not-covered");
}

#[sqlx::test(migrator = "cityloom_store::db::MIGRATOR")]
async fn data_that_is_gone_names_the_date_there_is(pool: PgPool) {
    let app = app(pool);
    let mut old = listed();
    old["data"] = json!("2020-01-01");
    let r = ask(&mut app.browser(), &old).await;
    refused(&r, StatusCode::GONE, "data-gone");
    assert_eq!(r.json()["current"].as_str(), Some(DATA));
}

#[sqlx::test(migrator = "cityloom_store::db::MIGRATOR")]
async fn a_place_with_no_street_says_so(pool: PgPool) {
    let empty: Import = Arc::new(|osm| {
        import_tile(osm).map(|mut tile| {
            tile.tile.network.roads.clear();
            tile
        })
    });
    let app = TestApp::with_areas(pool, Some(source()), empty, Limits::default(), GENEROUS);
    refused(&ask(&mut app.browser(), &listed()).await, StatusCode::UNPROCESSABLE_ENTITY, "no-roads");
}

#[sqlx::test(migrator = "cityloom_store::db::MIGRATOR")]
async fn an_area_that_gets_no_turn_is_busy(pool: PgPool) {
    let no_turn = Limits { at_once: 0, queue: Duration::ZERO, ..Limits::default() };
    let app = TestApp::with_areas(pool, Some(source()), Arc::new(import_tile), no_turn, GENEROUS);
    refused(&ask(&mut app.browser(), &listed()).await, StatusCode::SERVICE_UNAVAILABLE, "busy");
}

#[sqlx::test(migrator = "cityloom_store::db::MIGRATOR")]
async fn an_area_that_takes_too_long_times_out(pool: PgPool) {
    let no_time = Limits { whole: Duration::ZERO, ..Limits::default() };
    let app = TestApp::with_areas(pool, Some(source()), Arc::new(import_tile), no_time, GENEROUS);
    refused(&ask(&mut app.browser(), &listed()).await, StatusCode::GATEWAY_TIMEOUT, "timeout");
}

#[sqlx::test(migrator = "cityloom_store::db::MIGRATOR")]
async fn a_new_area_without_a_places_folder_is_unavailable(pool: PgPool) {
    let app = TestApp::with_areas(pool, None, Arc::new(import_tile), Limits::default(), GENEROUS);
    refused(&ask(&mut app.browser(), &listed()).await, StatusCode::SERVICE_UNAVAILABLE, "unavailable");
}

#[sqlx::test(migrator = "cityloom_store::db::MIGRATOR")]
async fn another_site_s_page_may_not_ask(pool: PgPool) {
    let app = app(pool);
    let mut anyone = app.browser();
    for origin in [Some("https://evil.example"), None] {
        refused(&send(&mut anyone, origin, None, listed().to_string()).await, StatusCode::FORBIDDEN, "origin");
    }
}

#[sqlx::test(migrator = "cityloom_store::db::MIGRATOR")]
async fn areas_have_their_own_rate_limit(pool: PgPool) {
    let app = TestApp::with_areas(pool, Some(source()), Arc::new(import_tile), Limits::default(), RateLimit { period_secs: 3600, burst: 20 });
    let mut anyone = app.browser();
    for _ in 0..20 {
        assert_eq!(ask(&mut anyone, &listed()).await.status, StatusCode::OK);
    }
    let r = ask(&mut anyone, &listed()).await;
    refused(&r, StatusCode::TOO_MANY_REQUESTS, "too-many");
    assert_eq!(r.headers[header::CONTENT_TYPE], "application/json");
    let wait: u64 = r.headers[header::RETRY_AFTER].to_str().unwrap().parse().unwrap();
    assert!(wait > 0 && r.headers.contains_key("x-ratelimit-after"), "what the limiter says is kept: {:?}", r.headers);
    assert_eq!(anyone.get("/api/share").await.status, StatusCode::NOT_FOUND, "the other routes are not counted with it");
    anyone.forwarded_for = "198.51.100.9".into();
    assert_eq!(ask(&mut anyone, &listed()).await.status, StatusCode::OK, "counted per address");
}

#[sqlx::test(migrator = "cityloom_store::db::MIGRATOR")]
async fn before_the_migrations_it_answers_503_and_counts_nothing(pool: PgPool) {
    let app = TestApp::with_areas(pool, Some(source()), Arc::new(import_tile), Limits::default(), RateLimit { period_secs: 3600, burst: 1 });
    app.ready.store(false, Ordering::Release);
    let mut anyone = app.browser();
    for _ in 0..3 {
        refused(&ask(&mut anyone, &listed()).await, StatusCode::SERVICE_UNAVAILABLE, "account-unavailable");
    }
    app.ready.store(true, Ordering::Release);
    assert_eq!(ask(&mut anyone, &listed()).await.status, StatusCode::OK);
}

/// Who asked, and where, stays out of what is logged on the request's thread when it succeeds. The import runs on a
/// blocking thread, whose lines this capture does not see.
#[sqlx::test(migrator = "cityloom_store::db::MIGRATOR")]
async fn the_log_of_an_answered_area_holds_no_position(pool: PgPool) {
    let sink = capture_logs();
    let app = app(pool);
    let mut anyone = app.browser();
    assert_eq!(ask(&mut anyone, &listed()).await.status, StatusCode::OK);
    assert_eq!(ask(&mut anyone, &listed()).await.status, StatusCode::OK);
    let logs = sink.text();
    assert_eq!(logs.matches("path=/api/area status=200").count(), 2, "{logs}");
    for personal in ["45.5258", "73.5982", "455258", "735982", anyone.forwarded_for.as_str()] {
        assert!(!logs.contains(personal), "the log holds {personal}:\n{logs}");
    }
}

/// The server's variables with the account side on, over this test's database, and the recorded places folder.
fn variables(pool: &PgPool, port: u16) -> Config {
    use base64::Engine;
    let b64 = |bytes: &[u8]| base64::engine::general_purpose::STANDARD.encode(bytes);
    let mut database = url::Url::parse(&std::env::var("DATABASE_URL").unwrap()).unwrap();
    database.set_path(pool.connect_options().get_database().unwrap());
    let vars = [
        ("DATABASE_URL", database.to_string()),
        ("BASE_URL", ORIGIN.into()),
        ("COOKIE_KEY", b64(&[7u8; 64])),
        ("DATA_KEYS", format!("1:{}", b64(&[1u8; 32]))),
        ("DATA_KEY_CURRENT", "1".into()),
        ("LOOKUP_KEY", b64(&[9u8; 32])),
        ("CITYLOOM_PLACES", folder().to_str().unwrap().into()),
        ("E2E_PORT", port.to_string()),
    ];
    Config::from_lookup(&|name| vars.iter().find(|(key, _)| *key == name).map(|(_, value)| value.clone())).unwrap()
}

/// Only an account side that was given the places folder can say a position is not covered: without it, it cannot know.
#[sqlx::test(migrator = "cityloom_store::db::MIGRATOR")]
async fn the_account_side_the_server_builds_makes_areas_from_the_places_folder(pool: PgPool) {
    let config = variables(&pool, 0);
    let AccountSide::On(account_config) = &config.account else { panic!("expected AccountSide::On") };
    let account = cityloom_api::build_account(account_config, Some(source()), Arc::new(SystemClock)).await.unwrap();
    let unlisted = Position::of(48.4489, -68.524).unwrap();
    assert_eq!(account.areas.get(unlisted, None).await, Err(AreaError::NotCovered));
}

/// The same from the variable, through `run`: over the network, as nothing else reaches what `run` builds.
#[sqlx::test(migrator = "cityloom_store::db::MIGRATOR")]
async fn a_running_server_makes_areas_from_cityloom_places(pool: PgPool) {
    // a port that was free a moment ago
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let server = tokio::spawn(cityloom_api::run(variables(&pool, port)));
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let until = std::time::Instant::now() + Duration::from_secs(30);
    let (status, body) = loop {
        assert!(!server.is_finished(), "the server stopped");
        assert!(std::time::Instant::now() < until, "the server does not answer");
        let sent = client
            .post(format!("http://127.0.0.1:{port}/api/area"))
            .header("origin", ORIGIN)
            .body(json!({ "lat": 48.4489, "lon": -68.524 }).to_string())
            .send()
            .await;
        // refused until it listens, and `account-unavailable` until its migrations have run
        if let Ok(res) = sent {
            let status = res.status().as_u16();
            let body = res.text().await.unwrap();
            if !body.contains("account-unavailable") {
                break (status, body);
            }
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    server.abort();
    assert_eq!((status, body.as_str()), (404, r#"{"error":"not-covered"}"#));
}
