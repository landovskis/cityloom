//! The metro tiles, as the site serves them: where a city's are, its index, and the fetch.
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use async_trait::async_trait;
use cityloom_streetsmodel::Frame;
use cityloom_transitmodel_builder::TransitError;
use reqwest::{StatusCode, redirect};

const TIMEOUT: Duration = Duration::from_secs(60);
/// The largest file of the site that is read: far more than a tile of the densest streets.
const MAX_BYTES: usize = 64 * 1024 * 1024;
const MAX_REDIRECTS: usize = 5;

/// Whether a redirect from `first` to `next`, the `hops`th, is followed: on the site's own host only, and never from
/// https down to http.
fn follows(first: &url::Url, next: &url::Url, hops: usize) -> bool {
    next.host_str() == first.host_str() && (next.scheme() == first.scheme() || next.scheme() == "https") && hops <= MAX_REDIRECTS
}

/// The files of the site.
#[async_trait]
pub trait TileSite: Send + Sync {
    /// None for a 404. `path` is such as "data/metro-quebec/index.json".
    async fn get(&self, path: &str) -> Result<Option<Vec<u8>>, TransitError>;
}

/// The folder of a city's tiles on the site.
pub fn city_folder(city: &str) -> String {
    match city {
        "montreal" => "data/metro".to_string(),
        _ => format!("data/metro-{city}"),
    }
}

/// What a city's `index.json` says of its tiles (`cityloom_streetmodel_builder`'s `metro_index`).
#[derive(serde::Deserialize)]
pub(crate) struct Index {
    lon0: f64,
    lat0: f64,
    dlon: f64,
    dlat: f64,
    /// The tiles there are, as `x_y`.
    pub tiles: BTreeSet<String>,
    #[serde(default)]
    pub checksums: BTreeMap<String, String>,
}

impl Index {
    /// The core of the tile `name`; None when it is not `x_y`, so no other name goes into an address.
    pub(crate) fn core(&self, name: &str) -> Option<Frame> {
        let (x, y) = name.split_once('_')?;
        let (x, y) = (f64::from(x.parse::<u16>().ok()?), f64::from(y.parse::<u16>().ok()?));
        Some(Frame {
            south: self.lat0 + y * self.dlat,
            west: self.lon0 + x * self.dlon,
            north: self.lat0 + (y + 1.0) * self.dlat,
            east: self.lon0 + (x + 1.0) * self.dlon,
        })
    }
}

/// The site at `SITE_URL`. A failure is a kind (`TransitError`), which holds no address.
pub struct HttpSite {
    client: reqwest::Client,
    base: String,
}

impl HttpSite {
    /// `base` is where the site is, such as `https://cityloom.example`; anything but an http(s) address is refused.
    pub fn new(base: &str) -> Result<HttpSite, TransitError> {
        let url = url::Url::parse(base).map_err(|_| TransitError::Malformed)?;
        if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
            return Err(TransitError::Malformed);
        }
        let same_site = redirect::Policy::custom(|attempt| {
            let previous = attempt.previous();
            if follows(&previous[0], attempt.url(), previous.len()) { attempt.follow() } else { attempt.stop() }
        });
        let client = reqwest::Client::builder().redirect(same_site).timeout(TIMEOUT).build().map_err(|_| TransitError::Network)?;
        Ok(HttpSite { client, base: base.trim_end_matches('/').to_string() })
    }

    async fn read(&self, path: &str, max: usize) -> Result<Option<Vec<u8>>, TransitError> {
        let mut response = self.client.get(format!("{}/{path}", self.base)).send().await.map_err(|_| TransitError::Network)?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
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
        Ok(Some(body))
    }
}

#[async_trait]
impl TileSite for HttpSite {
    async fn get(&self, path: &str) -> Result<Option<Vec<u8>>, TransitError> {
        self.read(path, MAX_BYTES).await
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};

    use super::*;

    /// Answers one request with each of `answers` in turn, on a local port; its address.
    fn serve(answers: impl FnOnce(u16) -> Vec<String>) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let answers = answers(port);
        std::thread::spawn(move || {
            for answer in answers {
                let (mut stream, _) = listener.accept().unwrap();
                let _ = stream.read(&mut [0; 4096]).unwrap();
                // The reader may have given up already.
                let _ = stream.write_all(answer.as_bytes());
            }
        });
        format!("http://127.0.0.1:{port}/")
    }

    fn answer(status: &str, headers: &str, body: &str) -> String {
        format!("HTTP/1.1 {status}\r\n{headers}Connection: close\r\n\r\n{body}")
    }

    async fn get(answers: impl FnOnce(u16) -> Vec<String>, max: usize) -> Result<Option<Vec<u8>>, TransitError> {
        HttpSite::new(&serve(answers)).unwrap().read("data/metro/index.json", max).await
    }

    #[tokio::test]
    async fn a_file_is_its_body_and_a_404_is_none() {
        assert_eq!(get(|_| vec![answer("200 OK", "Content-Length: 2\r\n", "{}")], 10).await, Ok(Some(b"{}".to_vec())));
        assert_eq!(get(|_| vec![answer("404 Not Found", "Content-Length: 0\r\n", "")], 10).await, Ok(None));
        assert_eq!(get(|_| vec![answer("500 Oops", "Content-Length: 0\r\n", "")], 10).await, Err(TransitError::Status(500)));
    }

    #[tokio::test]
    async fn a_file_over_the_limit_is_too_large_whether_it_is_announced_or_not() {
        assert_eq!(get(|_| vec![answer("200 OK", "Content-Length: 11\r\n", "eleven byte")], 10).await, Err(TransitError::TooLarge));
        assert_eq!(get(|_| vec![answer("200 OK", "", "eleven byte")], 10).await, Err(TransitError::TooLarge));
    }

    #[tokio::test]
    async fn a_redirect_is_followed_on_the_same_host_only() {
        let moved = |to: String| answer("302 Found", &format!("Location: {to}\r\nContent-Length: 0\r\n"), "");
        let followed = get(|_| vec![moved("/elsewhere".into()), answer("200 OK", "Content-Length: 2\r\n", "ok")], 10).await;
        assert_eq!(followed, Ok(Some(b"ok".to_vec())));
        // `localhost` is the same machine under another name, so a followed redirect would be answered.
        let away = get(|port| vec![moved(format!("http://localhost:{port}/x")), answer("200 OK", "Content-Length: 2\r\n", "ok")], 10).await;
        assert_eq!(away, Err(TransitError::Status(302)));
    }

    #[tokio::test]
    async fn redirects_are_followed_up_to_a_limit() {
        let chain = |redirects: usize| {
            move |_| {
                let moved = answer("302 Found", "Location: /again\r\nContent-Length: 0\r\n", "");
                let mut answers = vec![moved; redirects];
                answers.push(answer("200 OK", "Content-Length: 2\r\n", "ok"));
                answers
            }
        };
        assert_eq!(get(chain(MAX_REDIRECTS), 10).await, Ok(Some(b"ok".to_vec())));
        assert_eq!(get(chain(MAX_REDIRECTS + 1), 10).await, Err(TransitError::Status(302)));
    }

    #[test]
    fn a_redirect_never_goes_from_https_down_to_http() {
        let url = |url: &str| url::Url::parse(url).unwrap();
        assert!(!follows(&url("https://site.example/a"), &url("http://site.example/a"), 1));
        assert!(follows(&url("http://site.example/a"), &url("https://site.example/a"), 1));
        assert!(follows(&url("https://site.example/a"), &url("https://site.example/b"), 1));
        assert!(!follows(&url("https://site.example/a"), &url("https://other.example/a"), 1));
    }

    #[test]
    fn only_an_http_address_is_a_site() {
        for bad in ["", "cityloom.example", "file:///etc/passwd"] {
            assert!(HttpSite::new(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_tiles_core_is_its_square_of_the_grid() {
        let index: Index = serde_json::from_str(r#"{"lon0":-74.0,"lat0":45.0,"dlon":0.5,"dlat":0.25,"tiles":["2_4"]}"#).unwrap();
        assert_eq!(index.core("2_4"), Some(Frame { south: 46.0, west: -73.0, north: 46.25, east: -72.5 }));
        for bad in ["..", "1", "a_b", "1_2_3", "-1_0"] {
            assert_eq!(index.core(bad), None, "{bad}");
        }
    }
}
