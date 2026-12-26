//! The real Transitland REST client and the agencies' downloads. A failure is a kind (`TransitError`): reqwest's own
//! errors hold the address, so none is passed on.
use async_trait::async_trait;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use cityloom_transitmodel::LatestVersion;

use crate::spool::{Download, Spool};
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

/// An answer that failed, or that announces more than `max` bytes, is not read.
fn check(response: &reqwest::Response, max: u64) -> Result<(), TransitError> {
    if !response.status().is_success() {
        return Err(TransitError::Status(response.status().as_u16()));
    }
    if response.content_length().is_some_and(|n| n > max) {
        return Err(TransitError::TooLarge);
    }
    Ok(())
}

/// Reads the body up to `max` bytes; more is `TooLarge`.
async fn read_capped(mut response: reqwest::Response, max: usize) -> Result<Vec<u8>, TransitError> {
    check(&response, max as u64)?;
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| TransitError::Network)? {
        if body.len() + chunk.len() > max {
            return Err(TransitError::TooLarge);
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// Writes the body to a temporary file, a chunk at a time, up to `max` bytes; more is `TooLarge`.
async fn spool_capped(mut response: reqwest::Response, max: u64) -> Result<Download, TransitError> {
    check(&response, max)?;
    let mut spool = Spool::new(max)?;
    while let Some(chunk) = response.chunk().await.map_err(|_| TransitError::Network)? {
        spool.push(&chunk)?;
    }
    spool.finish()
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

    async fn download(&self, url: &str) -> Result<Download, TransitError> {
        let response = self.client.get(url).timeout(DOWNLOAD_TIMEOUT).send().await.map_err(|_| TransitError::Network)?;
        spool_capped(response, MAX_FEED_BYTES as u64).await
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};

    use super::*;

    /// Answers one request on a local port with `answer`, then closes; the address to ask.
    fn serve(answer: impl Into<String>) -> String {
        let answer = answer.into();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/gtfs.zip", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.read(&mut [0; 4096]).unwrap();
            // The reader may have given up already.
            let _ = stream.write_all(answer.as_bytes());
        });
        url
    }

    fn client() -> reqwest::Client {
        reqwest::Client::builder().no_proxy().build().unwrap()
    }

    async fn spooled(answer: &'static str, max: u64) -> Result<Download, TransitError> {
        spool_capped(client().get(serve(answer)).send().await.unwrap(), max).await
    }

    #[tokio::test]
    async fn a_download_is_the_body_in_a_file() {
        let api = ReqwestTransitland { client: client(), key: TransitKey::new(String::new()), base: String::new() };
        let done = api.download(&serve("HTTP/1.1 200 OK\r\nContent-Length: 7\r\nConnection: close\r\n\r\nPK feed")).await.unwrap();
        assert_eq!(std::fs::read(&done.file).unwrap(), b"PK feed");
        assert_eq!(done.byte_size, 7);
    }

    #[tokio::test]
    async fn a_download_announced_over_the_feed_cap_is_too_large() {
        let api = ReqwestTransitland { client: client(), key: TransitKey::new(String::new()), base: String::new() };
        let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", MAX_FEED_BYTES + 1);
        assert_eq!(api.download(&serve(head)).await.unwrap_err(), TransitError::TooLarge);
    }

    #[tokio::test]
    async fn a_refused_cut_off_or_too_large_download_is_an_error_by_its_kind() {
        let refused = spooled("HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n", 10).await;
        assert_eq!(refused.unwrap_err(), TransitError::Status(404));
        let announced = spooled("HTTP/1.1 200 OK\r\nContent-Length: 11\r\nConnection: close\r\n\r\n", 10).await;
        assert_eq!(announced.unwrap_err(), TransitError::TooLarge);
        let unannounced = spooled("HTTP/1.1 200 OK\r\nConnection: close\r\n\r\neleven byte", 10).await;
        assert_eq!(unannounced.unwrap_err(), TransitError::TooLarge);
        let cut_off = spooled("HTTP/1.1 200 OK\r\nContent-Length: 10\r\nConnection: close\r\n\r\nPK", 10).await;
        assert_eq!(cut_off.unwrap_err(), TransitError::Network);
    }
}
