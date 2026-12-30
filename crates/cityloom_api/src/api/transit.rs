//! `POST /api/transit`: the transit facts the worker kept (`FactsRepo`) of a metro area's tiles, or of an area made on
//! request, for anyone, signed in or not: they are public data. The guards are the Origin check, a rate limit per
//! address, the size of the body and that of the unpacked facts, and only so many answers are built at once. A position comes in the body, as for `/api/area`, and
//! is never logged, nor the key its facts are kept under, which holds it.
use std::io::Read as _;
use std::sync::Arc;

use axum::body::{Body, Bytes};
use axum::extract::rejection::BytesRejection;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Router, middleware};
use cityloom_storage::accounts::RepoError;
use cityloom_storage::facts::area_key;
use cityloom_streetmodel_builder::places::Position;
use cityloom_transitmodel::facts::UnitFacts;
use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tower_governor::GovernorLayer;
use tower_http::compression::{CompressionLayer, CompressionLevel};

use crate::app::{Account, json_error, json_response, rate_limit, require_origin};
use crate::area;

/// Four tiles and a stamp take under 200 bytes.
const MAX_BODY_BYTES: usize = 1024;
/// How many tiles one request names: those around a corner.
const MAX_TILES: usize = 4;
/// The most that is unpacked for one answer, over all its units.
const MAX_FACTS_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OfTiles {
    area: String,
    tiles: Vec<String>,
    have: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OfPosition {
    lat: f64,
    lon: f64,
    data: String,
    have: Option<String>,
}

/// The units a request asks for, each an `area` and a `tile` of `FactsRepo`, and the stamp the asker holds.
struct Asked {
    units: Vec<(String, String)>,
    have: Option<String>,
}

/// An id of `cities/`: never the key of an area made on request, which has a `:`.
fn is_city(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// `x_y`, as a city's index names its tiles.
fn is_tile(name: &str) -> bool {
    let number = |part: &str| !part.is_empty() && part.len() <= 5 && part.bytes().all(|b| b.is_ascii_digit());
    name.split_once('_').is_some_and(|(x, y)| number(x) && number(y))
}

/// What a body asks for; none where the body is not one.
fn asked(body: &[u8]) -> Option<Asked> {
    // an object only: a derived `Deserialize` would also take an array for the fields
    let value: serde_json::Value = serde_json::from_slice(body).ok()?;
    if value.as_object()?.contains_key("area") {
        let OfTiles { area, tiles, have } = serde_json::from_value(value).ok()?;
        let each_once = tiles.iter().enumerate().all(|(i, tile)| is_tile(tile) && !tiles[..i].contains(tile));
        let fits = is_city(&area) && (1..=MAX_TILES).contains(&tiles.len()) && each_once;
        fits.then(|| Asked { units: tiles.into_iter().map(|tile| (area.clone(), tile)).collect(), have })
    } else {
        let OfPosition { lat, lon, data, have } = serde_json::from_value(value).ok()?;
        let at = Position::of(lat, lon)?;
        let data = area::date(&data)?;
        Some(Asked { units: vec![(area_key(at.lat_e4, at.lon_e4), data.to_string())], have })
    }
}

/// The stamp of an answer: that of the one unit asked for, or, of several tiles, the SHA-256 of the stamps of those that
/// have facts, in request order.
fn stamp_of(found: &[String], asked: usize) -> String {
    match found {
        [one] if asked == 1 => one.clone(),
        _ => Sha256::digest(found.join("\n")).iter().map(|byte| format!("{byte:02x}")).collect(),
    }
}

/// The facts of several units as one, over one list of sources without duplicates. None when a unit refers to a source
/// it does not list.
fn joined(units: Vec<UnitFacts>) -> Option<UnitFacts> {
    let mut all = UnitFacts::default();
    for mut unit in units {
        // where each of the unit's sources is in the one list
        let at: Vec<u32> = unit
            .sources
            .drain(..)
            .map(|source| {
                let found = all.sources.iter().position(|held| *held == source).unwrap_or_else(|| {
                    all.sources.push(source);
                    all.sources.len() - 1
                });
                found as u32
            })
            .collect();
        let streets = unit.streets.iter_mut().flat_map(|street| {
            let routes = street.routes.iter_mut().map(|route| &mut route.source);
            routes.chain(street.travel.iter_mut().map(|travel| &mut travel.source)).chain(street.stops.iter_mut().map(|stop| &mut stop.source))
        });
        let junctions = unit.junctions.iter_mut().flat_map(|junction| junction.routes.iter_mut().map(|passage| &mut passage.source));
        for source in streets.chain(junctions) {
            *source = *at.get(*source as usize)?;
        }
        all.streets.append(&mut unit.streets);
        all.junctions.append(&mut unit.junctions);
    }
    Some(all)
}

#[derive(Serialize)]
struct Given {
    stamp: String,
    facts: UnitFacts,
}

/// The body of an answer with facts: the kept, gzipped `UnitFacts` of the units unpacked and joined. It blocks.
fn given(stamp: String, kept: Vec<Vec<u8>>) -> Result<Vec<u8>, &'static str> {
    let mut left = MAX_FACTS_BYTES;
    let mut units = Vec::with_capacity(kept.len());
    for gzipped in kept {
        let mut json = Vec::new();
        GzDecoder::new(gzipped.as_slice()).take(left + 1).read_to_end(&mut json).map_err(|_| "they cannot be unzipped")?;
        left = left.checked_sub(json.len() as u64).ok_or("they are too large")?;
        units.push(serde_json::from_slice(&json).map_err(|_| "they are not facts")?);
    }
    let facts = joined(units).ok_or("a source they name is not listed")?;
    serde_json::to_vec(&Given { stamp, facts }).map_err(|_| "they cannot be written")
}

/// The answer to what was asked.
async fn answer(a: &Account, Asked { units, have }: Asked) -> Result<Response, Response> {
    let repo = a.facts.as_ref();
    let unavailable = |_: RepoError| json_error(StatusCode::SERVICE_UNAVAILABLE, "unavailable");
    let unchanged = || json_response(StatusCode::OK, serde_json::json!({ "unchanged": true }));
    // the stamps alone first, so that nothing is read for who has these facts
    if let Some(have) = &have {
        let mut stamps = Vec::new();
        for (area, tile) in &units {
            stamps.extend(repo.stamp(area, tile).await.map_err(unavailable)?);
        }
        if !stamps.is_empty() && stamp_of(&stamps, units.len()) == *have {
            return Ok(unchanged());
        }
    }
    // held from before the facts are read until the answer is built: that is what takes memory
    let turn = tokio::time::timeout(a.transit_queue, a.transit_turns.clone().acquire_owned()).await;
    let Ok(Ok(turn)) = turn else { return Err(json_error(StatusCode::SERVICE_UNAVAILABLE, "unavailable")) };
    let (mut stamps, mut kept) = (Vec::new(), Vec::new());
    for (area, tile) in &units {
        if let Some(facts) = repo.facts(area, tile).await.map_err(unavailable)? {
            stamps.push(facts.stamp);
            kept.push(facts.facts);
        }
    }
    if kept.is_empty() {
        return Ok(json_response(StatusCode::OK, serde_json::json!({ "available": false })));
    }
    let stamp = stamp_of(&stamps, units.len());
    let built = tokio::task::spawn_blocking(move || {
        // held until the answer is built, whoever still waits for it
        let _turn = turn;
        given(stamp, kept)
    });
    let body = built.await.unwrap_or(Err("reading them panicked")).map_err(|why| {
        // the unit is not named: the key of an area holds its position. No `error`: anyone can ask for it again and again
        tracing::warn!(why, "kept transit facts cannot be served");
        json_error(StatusCode::SERVICE_UNAVAILABLE, "unavailable")
    })?;
    let mut res = Body::from(body).into_response();
    res.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/json"));
    Ok(res)
}

async fn find(State(a): State<Arc<Account>>, body: Result<Bytes, BytesRejection>) -> Response {
    // the rejection is a body over the limit below, or one that did not arrive whole
    let Some(asked) = body.ok().and_then(|body| asked(&body)) else {
        return json_error(StatusCode::BAD_REQUEST, "bad-request");
    };
    answer(&a, asked).await.unwrap_or_else(|refusal| refusal)
}

/// The route, behind its own rate limit (counted per address as `/auth`'s is) and the Origin check, its answers
/// compressed for who accepts it.
pub fn routes(account: Arc<Account>) -> Router<Arc<Account>> {
    let limit = rate_limit(account.transit_rate);
    Router::new()
        .route("/api/transit", post(find).layer(CompressionLayer::new().quality(CompressionLevel::Fastest)))
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .route_layer(middleware::from_fn_with_state(account, require_origin))
        .layer(GovernorLayer::new(limit).error_handler(super::area::limited))
}
