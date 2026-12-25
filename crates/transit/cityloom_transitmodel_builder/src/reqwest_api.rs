//! The real Transitland REST client and the agencies' downloads. A failure is a kind (`TransitError`): reqwest's own
//! errors hold the address, so none is passed on.
use async_trait::async_trait;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use cityloom_transitmodel::LatestVersion;

use crate::{MAX_FEED_BYTES, TransitError, TransitKey, TransitlandApi};

const BASE_URL: &str = "https://transit.land";
const API_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);
const DOWNLOAD_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(600);
/// A Transitland answer for one feed version is small.
const MAX_API_BYTES: usize = 4 * 1024 * 1024;

pub struct ReqwestTransitland {
    client: reqwest::Client,
    key: TransitKey,
    base: String,
}

impl ReqwestTransitland {
    pub fn new(key: TransitKey) -> ReqwestTransitland {
        ReqwestTransitland { client: reqwest::Client::new(), key, base: BASE_URL.into() }
    }
}

#[derive(serde::Deserialize)]
struct Versions {
    #[serde(default)]
    feed_versions: Vec<Version>,
}

#[derive(serde::Deserialize)]
struct Version {
    sha1: String,
    fetched_at: Option<String>,
}

/// Reads the body up to `max` bytes; more is `TooLarge`.
async fn read_capped(mut response: reqwest::Response, max: usize) -> Result<Vec<u8>, TransitError> {
    if !response.status().is_success() {
        return Err(TransitError::Status(response.status().as_u16()));
    }
    if response.content_length().is_some_and(|n| n > max as u64) {
        return Err(TransitError::TooLarge);
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| TransitError::Network)? {
        if body.len() + chunk.len() > max {
            return Err(TransitError::TooLarge);
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

#[async_trait]
impl TransitlandApi for ReqwestTransitland {
    async fn latest_version(&self, feed_id: &str) -> Result<LatestVersion, TransitError> {
        let mut url = url::Url::parse(&format!("{}/api/v2/rest/feed_versions", self.base)).map_err(|_| TransitError::Malformed)?;
        url.query_pairs_mut().append_pair("feed_onestop_id", feed_id).append_pair("limit", "1");
        let mut key = http::HeaderValue::from_str(self.key.expose()).map_err(|_| TransitError::Malformed)?;
        key.set_sensitive(true);
        let response = self.client.get(url).header("apikey", key).timeout(API_TIMEOUT).send().await.map_err(|_| TransitError::Network)?;
        let body = read_capped(response, MAX_API_BYTES).await?;
        let versions: Versions = serde_json::from_slice(&body).map_err(|_| TransitError::Malformed)?;
        let latest = versions.feed_versions.into_iter().next().ok_or(TransitError::Malformed)?;
        let fetched_at = latest.fetched_at.and_then(|at| OffsetDateTime::parse(&at, &Rfc3339).ok());
        Ok(LatestVersion { sha1: latest.sha1, fetched_at })
    }

    async fn download(&self, url: &str) -> Result<Vec<u8>, TransitError> {
        let response = self.client.get(url).timeout(DOWNLOAD_TIMEOUT).send().await.map_err(|_| TransitError::Network)?;
        read_capped(response, MAX_FEED_BYTES).await
    }
}
