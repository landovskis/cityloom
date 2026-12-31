#![cfg(feature = "test-provider")]
mod support;

use std::io::Read as _;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::{StatusCode, header};
use cityloom_api::config::RateLimit;
use cityloom_storage::facts::{FactsRepo, KeptFacts, area_key};
use cityloom_transitmodel::facts::{JunctionFacts, Passage, RouteFacts, Source, StopFacts, StreetFacts, TravelTime, TurnKind, UnitFacts};
use flate2::read::GzDecoder;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use support::*;
use tokio::sync::Semaphore;

const ORIGIN: &str = "http://127.0.0.1:8137";

async fn send(b: &mut Browser, origin: Option<&str>, body: impl Into<Body>) -> Reply {
    let mut req = http::Request::builder().method("POST").uri("/api/transit").header(header::CONTENT_TYPE, "application/json");
    if let Some(origin) = origin {
        req = req.header(header::ORIGIN, origin);
    }
    b.send(req.body(body.into()).unwrap()).await
}

async fn ask(app: &TestApp, body: &Value) -> Reply {
    send(&mut app.browser(), Some(ORIGIN), body.to_string()).await
}

async fn keep_bytes(app: &TestApp, area: &str, tile: &str, stamp: &str, facts: Vec<u8>) {
    app.repo.keep_facts(area, tile, &KeptFacts { stamp: stamp.to_owned(), version: cityloom_transitmodel::FACTS_VERSION, facts }, t0()).await.unwrap();
}

async fn keep(app: &TestApp, area: &str, tile: &str, stamp: &str, facts: &UnitFacts) {
    keep_bytes(app, area, tile, stamp, gzipped(&serde_json::to_vec(facts).unwrap())).await;
}

fn source(feed: &str) -> Source {
    Source { feed: feed.to_owned(), version: "v1".to_owned(), fetched: "2026-12-25".to_owned(), agencies: Vec::new(), seasons: Vec::new() }
}

/// Facts that name `source` in every list that refers to one; `sources` are theirs.
fn facts(sources: &[&str], source_index: u32, way: i64) -> UnitFacts {
    UnitFacts {
        sources: sources.iter().map(|feed| source(feed)).collect(),
        streets: vec![StreetFacts {
            ways: vec![way],
            line: Vec::new(),
            routes: vec![RouteFacts {
                source: source_index,
                id: "r".to_owned(),
                short_name: "1".to_owned(),
                long_name: "One".to_owned(),
                agency: "A".to_owned(),
                forward: None,
                backward: None,
            }],
            travel: vec![TravelTime { source: source_index, forward: true, season: 0, seconds: [None; 6] }],
            stops: vec![StopFacts { source: source_index, id: "s".to_owned(), name: "S".to_owned(), forward: true, lon: -73.5, lat: 45.5, routes: Vec::new() }],
            osm: Vec::new(),
        }],
        junctions: vec![JunctionFacts {
            node: way,
            routes: vec![Passage {
                source: source_index,
                route: "r".to_owned(),
                from_ways: Vec::new(),
                to_ways: Vec::new(),
                turn: TurnKind::Straight,
                from_forward: false,
                to_forward: false,
                departures: Vec::new(),
            }],
            osm: Vec::new(),
        }],
    }
}

fn tiles(names: &[&str]) -> Value {
    json!({ "area": "montreal", "tiles": names })
}

#[track_caller]
fn answered(r: &Reply, expected: Value) {
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!(r.json(), expected);
    assert_eq!(r.headers[header::CACHE_CONTROL], "no-store");
    assert_eq!(r.headers[header::CONTENT_TYPE], "application/json");
}

#[track_caller]
fn refused(r: &Reply, status: StatusCode, code: &str) {
    assert_eq!((r.status, r.json()["error"].as_str()), (status, Some(code)), "{}", r.body);
    assert_eq!(r.headers[header::CACHE_CONTROL], "no-store");
}

#[sqlx::test(migrator = "cityloom_storage::db::MIGRATOR")]
async fn no_facts_says_not_available(pool: PgPool) {
    let app = TestApp::new(pool);
    for body in [tiles(&["1_2"]), tiles(&["1_2", "1_3"]), json!({ "lat": 48.4489, "lon": -68.524, "data": "2026-01-05", "have": "s" })] {
        answered(&ask(&app, &body).await, json!({ "available": false }));
    }
}

#[sqlx::test(migrator = "cityloom_storage::db::MIGRATOR")]
async fn facts_are_given_with_their_stamp(pool: PgPool) {
    let app = TestApp::new(pool);
    let kept = facts(&["f-a"], 0, 7);
    keep(&app, "montreal", "1_2", "stamp-1", &kept).await;
    answered(&ask(&app, &tiles(&["1_2"])).await, json!({ "stamp": "stamp-1", "facts": kept }));
}

#[sqlx::test(migrator = "cityloom_storage::db::MIGRATOR")]
async fn the_same_stamp_is_unchanged(pool: PgPool) {
    let app = TestApp::new(pool);
    let kept = facts(&["f-a"], 0, 7);
    keep(&app, "montreal", "1_2", "stamp-1", &kept).await;
    let mut body = tiles(&["1_2"]);
    body["have"] = json!("stamp-1");
    answered(&ask(&app, &body).await, json!({ "unchanged": true }));
    body["have"] = json!("stamp-0");
    answered(&ask(&app, &body).await, json!({ "stamp": "stamp-1", "facts": kept }));
}

#[sqlx::test(migrator = "cityloom_storage::db::MIGRATOR")]
async fn two_tiles_share_their_sources(pool: PgPool) {
    let app = TestApp::new(pool);
    keep(&app, "montreal", "1_2", "s1", &facts(&["f-a", "f-b"], 1, 7)).await;
    keep(&app, "montreal", "1_3", "s2", &facts(&["f-b", "f-c"], 1, 8)).await;
    keep(&app, "montreal", "1_4", "s3", &facts(&["f-b"], 0, 9)).await;

    // in request order; a tile with no facts adds nothing
    let r = ask(&app, &tiles(&["1_3", "9_9", "1_2", "1_4"])).await;
    let stamp: String = Sha256::digest("s2\ns1\ns3").iter().map(|byte| format!("{byte:02x}")).collect();
    let mut all = UnitFacts { sources: vec![source("f-b"), source("f-c"), source("f-a")], ..UnitFacts::default() };
    // f-c is 1, f-b is 0, f-b is 0
    for (way, index) in [(8, 1), (7, 0), (9, 0)] {
        let unit = facts(&[], index, way);
        all.streets.extend(unit.streets);
        all.junctions.extend(unit.junctions);
    }
    answered(&r, json!({ "stamp": stamp, "facts": all }));

    let mut again = tiles(&["1_3", "9_9", "1_2", "1_4"]);
    again["have"] = json!(stamp);
    answered(&ask(&app, &again).await, json!({ "unchanged": true }));
}

#[sqlx::test(migrator = "cityloom_storage::db::MIGRATOR")]
async fn an_area_is_asked_by_position_and_date(pool: PgPool) {
    let app = TestApp::new(pool);
    let kept = facts(&["f-a"], 0, 7);
    keep(&app, &area_key(455258, -735982), "2026-01-05", "stamp-1", &kept).await;
    // rounded to four decimals, as `/api/area` rounds it
    let mut body = json!({ "lat": 45.52582, "lon": -73.59818, "data": "2026-01-05" });
    answered(&ask(&app, &body).await, json!({ "stamp": "stamp-1", "facts": kept }));
    body["have"] = json!("stamp-1");
    answered(&ask(&app, &body).await, json!({ "unchanged": true }));
    body["data"] = json!("2026-01-06");
    answered(&ask(&app, &body).await, json!({ "available": false }));
}

#[sqlx::test(migrator = "cityloom_storage::db::MIGRATOR")]
async fn a_bad_body_is_refused(pool: PgPool) {
    let app = TestApp::new(pool);
    let mut anyone = app.browser();
    let mut too_long = tiles(&["1_2"]).to_string();
    too_long.push_str(&" ".repeat(1024));
    for body in [
        "",
        "not json",
        "[]",
        "{}",
        r#"{"area": "montreal"}"#,
        r#"{"area": "montreal", "tiles": []}"#,
        r#"{"area": "montreal", "tiles": ["1_1", "1_2", "1_3", "1_4", "1_5"]}"#,
        r#"{"area": "montreal", "tiles": ["1_2", "1_2"]}"#,
        r#"{"area": "montreal", "tiles": ["1-2"]}"#,
        r#"{"area": "montreal", "tiles": ["1_"]}"#,
        r#"{"area": "montreal", "tiles": ["+1_2"]}"#,
        r#"{"area": "montreal", "tiles": "1_2"}"#,
        r#"{"area": "at:455258,-735982", "tiles": ["1_2"]}"#,
        r#"{"area": "", "tiles": ["1_2"]}"#,
        r#"{"area": "montreal", "tiles": ["1_2"], "lat": 45.5}"#,
        r#"{"area": "montreal", "tiles": ["1_2"], "have": 3}"#,
        r#"{"lat": 45.5258, "lon": -73.5982}"#,
        r#"{"lat": 91, "lon": -73.5982, "data": "2026-01-05"}"#,
        r#"{"lat": 45.5258, "lon": -73.5982, "data": "+2026-01-05"}"#,
        r#"{"lat": 45.5258, "lon": -73.5982, "data": "2026-01-05", "name": "home"}"#,
        too_long.as_str(),
    ] {
        let r = send(&mut anyone, Some(ORIGIN), body.to_owned()).await;
        assert_eq!((r.status, r.json()["error"].as_str()), (StatusCode::BAD_REQUEST, Some("bad-request")), "{body}");
    }
    for origin in [Some("https://evil.example"), None] {
        refused(&send(&mut anyone, origin, tiles(&["1_2"]).to_string()).await, StatusCode::FORBIDDEN, "origin");
    }
}

#[sqlx::test(migrator = "cityloom_storage::db::MIGRATOR")]
async fn facts_that_cannot_be_read_are_unavailable(pool: PgPool) {
    let sink = capture_logs();
    let app = TestApp::new(pool);
    keep_bytes(&app, "montreal", "1_1", "s", b"not gzip".to_vec()).await;
    keep_bytes(&app, "montreal", "1_2", "s", gzipped(b"not JSON")).await;
    // a source index that names no source
    keep(&app, "montreal", "1_3", "s", &facts(&["f-a"], 1, 7)).await;
    // more than is unpacked for one answer: alone, and two that are too much only together
    let mut huge = b"{}".to_vec();
    huge.resize(33 * 1024 * 1024, b' ');
    keep_bytes(&app, "montreal", "1_4", "s", gzipped(&huge)).await;
    huge.truncate(17 * 1024 * 1024);
    keep_bytes(&app, "montreal", "1_5", "s", gzipped(&huge)).await;
    keep_bytes(&app, "montreal", "1_6", "s", gzipped(&huge)).await;
    for names in [&["1_1"][..], &["1_2"], &["1_3"], &["1_4"], &["1_5", "1_6"]] {
        refused(&ask(&app, &tiles(names)).await, StatusCode::SERVICE_UNAVAILABLE, "unavailable");
    }
    assert_eq!(ask(&app, &tiles(&["1_5"])).await.status, StatusCode::OK);
    // anyone can ask again and again for what is kept wrong, so it is no `error` line for each call
    let logs = sink.text();
    let why: Vec<_> = logs.lines().filter(|line| line.contains("kept transit facts cannot be served")).collect();
    assert_eq!(why.len(), 5, "{logs}");
    assert!(why.iter().all(|line| line.contains("WARN")), "{logs}");
}

#[sqlx::test(migrator = "cityloom_storage::db::MIGRATOR")]
async fn an_answer_that_gets_no_turn_is_unavailable(pool: PgPool) {
    let turns = Arc::new(Semaphore::new(1));
    let app = TestApp::with_transit_turns(pool, turns.clone(), Duration::from_millis(20));
    let kept = facts(&["f-a"], 0, 7);
    keep(&app, "montreal", "1_2", "stamp-1", &kept).await;

    let held = turns.clone().acquire_owned().await.unwrap();
    refused(&ask(&app, &tiles(&["1_2"])).await, StatusCode::SERVICE_UNAVAILABLE, "unavailable");
    // who has the facts already needs none: nothing is read or built
    let mut unchanged = tiles(&["1_2"]);
    unchanged["have"] = json!("stamp-1");
    answered(&ask(&app, &unchanged).await, json!({ "unchanged": true }));

    drop(held);
    // and each answer gives its turn back
    for _ in 0..3 {
        answered(&ask(&app, &tiles(&["1_2"])).await, json!({ "stamp": "stamp-1", "facts": kept }));
    }
    assert_eq!(turns.available_permits(), 1);
}

#[sqlx::test(migrator = "cityloom_storage::db::MIGRATOR")]
async fn a_request_waits_for_its_turn(pool: PgPool) {
    let turns = Arc::new(Semaphore::new(1));
    let app = TestApp::with_transit_turns(pool, turns.clone(), Duration::from_secs(30));
    keep(&app, "montreal", "1_2", "stamp-1", &facts(&["f-a"], 0, 7)).await;
    let held = turns.acquire_owned().await.unwrap();
    let body = tiles(&["1_2"]);
    let release = async {
        tokio::time::sleep(Duration::from_millis(100)).await;
        drop(held);
    };
    let (r, ()) = tokio::join!(ask(&app, &body), release);
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
}

#[sqlx::test(migrator = "cityloom_storage::db::MIGRATOR")]
async fn an_answer_is_compressed_for_who_accepts_it(pool: PgPool) {
    let app = TestApp::new(pool);
    keep(&app, "montreal", "1_2", "stamp-1", &facts(&["f-a"], 0, 7)).await;
    let body = tiles(&["1_2"]);
    let plain = ask(&app, &body).await;
    assert!(plain.headers.get(header::CONTENT_ENCODING).is_none());

    let req = http::Request::builder()
        .method("POST")
        .uri("/api/transit")
        .header(header::ORIGIN, ORIGIN)
        .header(header::ACCEPT_ENCODING, "gzip")
        .body(Body::from(body.to_string()))
        .unwrap();
    let r = app.browser().send(req).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.headers[header::CONTENT_ENCODING], "gzip");
    assert_eq!(r.headers[header::VARY], "accept-encoding");
    let mut unzipped = Vec::new();
    GzDecoder::new(r.bytes.as_slice()).read_to_end(&mut unzipped).unwrap();
    assert_eq!(unzipped, plain.bytes);
}

#[sqlx::test(migrator = "cityloom_storage::db::MIGRATOR")]
async fn the_limit_answers_too_many(pool: PgPool) {
    let app = TestApp::with_transit_rate(pool, RateLimit { period_secs: 3600, burst: 2 });
    let mut anyone = app.browser();
    let body = tiles(&["1_2"]).to_string();
    for _ in 0..2 {
        assert_eq!(send(&mut anyone, Some(ORIGIN), body.clone()).await.status, StatusCode::OK);
    }
    let r = send(&mut anyone, Some(ORIGIN), body.clone()).await;
    refused(&r, StatusCode::TOO_MANY_REQUESTS, "too-many");
    assert!(r.headers.contains_key(header::RETRY_AFTER), "{:?}", r.headers);
    assert_eq!(anyone.get("/api/share").await.status, StatusCode::NOT_FOUND, "the other routes are not counted with it");
    anyone.forwarded_for = "198.51.100.9".into();
    assert_eq!(send(&mut anyone, Some(ORIGIN), body).await.status, StatusCode::OK, "counted per address");
}

/// Answered, unchanged, not available, refused and failed: none logs the position or who asked.
#[sqlx::test(migrator = "cityloom_storage::db::MIGRATOR")]
async fn no_position_is_logged(pool: PgPool) {
    let sink = capture_logs();
    let app = TestApp::new(pool);
    keep(&app, &area_key(455258, -735982), "2026-01-05", "stamp-1", &facts(&["f-a"], 0, 7)).await;
    keep_bytes(&app, &area_key(455258, -735982), "2026-01-06", "s", b"not gzip".to_vec()).await;
    let at = |data: &str| json!({ "lat": 45.5258, "lon": -73.5982, "data": data });
    let mut unchanged = at("2026-01-05");
    unchanged["have"] = json!("stamp-1");
    let mut extra = at("2026-01-05");
    extra["name"] = json!("home");
    for body in [at("2026-01-05"), unchanged, at("2026-01-07"), extra, at("2026-01-06")] {
        ask(&app, &body).await;
    }
    let logs = sink.text();
    assert_eq!(logs.matches("path=/api/transit status=").count(), 5, "{logs}");
    for personal in ["45.5258", "73.5982", "455258", "735982", "203.0.113.7"] {
        assert!(!logs.contains(personal), "the log holds {personal}:\n{logs}");
    }
}
