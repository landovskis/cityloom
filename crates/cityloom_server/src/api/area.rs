//! `POST /api/area`: the streets of a place (`area::Areas`), for anyone, signed in or not. The guards are the Origin
//! check, a rate limit per address and the bounds of `area::Limits`. Who asked is not logged.
use std::io::Read as _;
use std::sync::Arc;

use axum::body::{Body, Bytes};
use axum::extract::rejection::BytesRejection;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Router, middleware};
use cityloom_model::with_importer_version;
use citymodel_builder::places::Position;
use flate2::read::GzDecoder;
use serde::Deserialize;
use time::Date;
use tower_governor::governor::GovernorConfigBuilder;
use tower_governor::{GovernorError, GovernorLayer};

use crate::app::{Account, ProxyIpKeyExtractor, json_error, json_response, require_origin};
use crate::area::{self, Answer, AreaError};

/// A position and a date take under 100 bytes.
const MAX_BODY_BYTES: usize = 1024;
/// The header that says which data and which importer the streets come from, as `cityloom_model::with_importer`.
const CHECKSUM_HEADER: &str = "area-checksum";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Asked {
    lat: f64,
    lon: f64,
    data: Option<String>,
}

/// The area a body asks for; none where the body is not one.
fn asked(body: &[u8]) -> Option<(Position, Option<Date>)> {
    // an object only: a derived `Deserialize` would also take an array for the fields
    let value: serde_json::Value = serde_json::from_slice(body).ok()?;
    let asked: Asked = serde_json::from_value(value.is_object().then_some(value)?).ok()?;
    let data = match asked.data {
        Some(text) => Some(area::date(&text)?),
        None => None,
    };
    Some((Position::of(asked.lat, asked.lon)?, data))
}

fn area_error(e: AreaError) -> Response {
    match e {
        AreaError::NotCovered => json_error(StatusCode::NOT_FOUND, "not-covered"),
        AreaError::DataGone { current } => json_response(StatusCode::GONE, serde_json::json!({ "error": "data-gone", "current": current.to_string() })),
        AreaError::NoRoads => json_error(StatusCode::UNPROCESSABLE_ENTITY, "no-roads"),
        AreaError::Busy => json_error(StatusCode::SERVICE_UNAVAILABLE, "busy"),
        AreaError::Unavailable => json_error(StatusCode::SERVICE_UNAVAILABLE, "unavailable"),
        AreaError::Timeout => json_error(StatusCode::GATEWAY_TIMEOUT, "timeout"),
    }
}

/// Whether `Accept-Encoding` allows gzip: it names it, or `*` without it, with a weight above zero.
fn accepts_gzip(headers: &HeaderMap) -> bool {
    let (mut gzip, mut any) = (None, None);
    for item in headers.get_all(header::ACCEPT_ENCODING).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(',')) {
        let mut parts = item.split(';').map(str::trim);
        let coding = parts.next().unwrap_or("");
        let weight = parts.find_map(|p| p.strip_prefix("q=").or_else(|| p.strip_prefix("Q=")));
        let allowed = weight.is_none_or(|q| q.parse::<f32>().is_ok_and(|q| q > 0.0));
        if coding.eq_ignore_ascii_case("gzip") {
            gzip = Some(allowed);
        } else if coding == "*" {
            any = Some(allowed);
        }
    }
    gzip.or(any).unwrap_or(false)
}

/// The streets as they are kept, gzipped, for who accepts that; unzipped for the others.
fn streets(answer: Answer, gzip: bool) -> Response {
    let checksum = with_importer_version(&answer.data.to_string(), answer.importer);
    let body = if gzip {
        answer.tile
    } else {
        let mut json = Vec::new();
        if let Err(error) = GzDecoder::new(answer.tile.as_slice()).read_to_end(&mut json) {
            tracing::error!(%error, "a kept tile cannot be unzipped");
            return area_error(AreaError::Unavailable);
        }
        json
    };
    let mut res = Body::from(body).into_response();
    let headers = res.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/json"));
    headers.insert(header::VARY, HeaderValue::from_static("accept-encoding"));
    headers.insert(CHECKSUM_HEADER, HeaderValue::from_str(&checksum).expect("a date and a number"));
    if gzip {
        headers.insert(header::CONTENT_ENCODING, HeaderValue::from_static("gzip"));
    }
    res
}

async fn find(State(a): State<Arc<Account>>, headers: HeaderMap, body: Result<Bytes, BytesRejection>) -> Response {
    // the rejection is a body over the limit below, or one that did not arrive whole
    let Some((at, data)) = body.ok().and_then(|body| asked(&body)) else {
        return json_error(StatusCode::BAD_REQUEST, "bad-request");
    };
    match a.areas.get(at, data).await {
        Ok(answer) => streets(answer, accepts_gzip(&headers)),
        Err(e) => area_error(e),
    }
}

/// The limiter's answer, with this API's body for the one a client meets.
fn limited(error: GovernorError) -> Response {
    match error {
        GovernorError::TooManyRequests { headers, .. } => {
            let mut res = json_error(StatusCode::TOO_MANY_REQUESTS, "too-many");
            res.headers_mut().extend(headers.unwrap_or_default());
            res
        }
        other => other.into(),
    }
}

/// The route, behind its own rate limit (counted per address as `/auth`'s is) and the Origin check.
pub fn routes(account: Arc<Account>) -> Router<Arc<Account>> {
    let limit = Arc::new(
        GovernorConfigBuilder::default()
            .per_second(account.area_rate.period_secs)
            .burst_size(account.area_rate.burst)
            .key_extractor(ProxyIpKeyExtractor)
            .finish()
            .expect("a rate limit with positive numbers"),
    );
    // As for `/auth` in `app::router`: the limiter keeps one entry per address; this forgets the quiet ones.
    if let Ok(runtime) = tokio::runtime::Handle::try_current() {
        let limiter = Arc::downgrade(limit.limiter());
        runtime.spawn(async move {
            let mut every = tokio::time::interval(std::time::Duration::from_secs(60));
            loop {
                every.tick().await;
                let Some(limiter) = limiter.upgrade() else { return };
                limiter.retain_recent();
            }
        });
    }
    Router::new()
        .route("/api/area", post(find))
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .route_layer(middleware::from_fn_with_state(account, require_origin))
        .layer(GovernorLayer::new(limit).error_handler(limited))
}
