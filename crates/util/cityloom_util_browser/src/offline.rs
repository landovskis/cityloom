//! The offline copy of the site (CLM-127): the browser's side of keeping it. The page writes Cache Storage itself, one
//! keep at a time across tabs under a Web Lock; `web/sw.js` only answers from those caches when the network fails.
//! A long keep is not cut off as an event of a service worker is.

use std::collections::HashSet;

use cityloom_util_ports_model::ports::KeepFailure;
#[cfg(not(target_arch = "wasm32"))]
use cityloom_util_ports_model::ports::Kept;
#[cfg(not(target_arch = "wasm32"))]
use cityloom_util_ports_model::ports::Offline;

/// The header of the requests a keep makes: the worker answers them from the network only, or a file the network
/// cannot give would be kept from an older copy. `web/sw.js` names it too (a test holds them equal).
pub const KEEP_HEADER: &str = "x-cityloom-keep";

/// The files at the site's root a copy may hold, and the folders: what the present page needs, and nothing of the
/// account, the server's API or the other pages. `web/sw.js` holds the same (a test).
pub const KEPT_FILES: [&str; 2] = ["present.html", "boot.js"];
pub const KEPT_FOLDERS: [&str; 3] = ["v/", "data/", "glyphs/"];

/// Whether `path`, from the site's root with no leading slash, may be kept.
pub fn keepable(path: &str) -> bool {
    KEPT_FILES.contains(&path) || KEPT_FOLDERS.iter().any(|folder| path.starts_with(folder))
}

/// Why a keep failed, from the name of the browser's error.
pub fn failure_named(name: Option<&str>) -> KeepFailure {
    match name {
        Some("QuotaExceededError") => KeepFailure::Quota,
        Some("SecurityError") => KeepFailure::Unavailable,
        _ => KeepFailure::Other,
    }
}

/// The road data among `older`, an older copy's addresses, that `asked` does not name: what a keep fetches again
/// before it deletes that copy, so that the other projects whose tiles it held still run offline.
pub fn carried(older: &[String], asked: &[String]) -> Vec<String> {
    let asked: HashSet<&str> = asked.iter().map(String::as_str).collect();
    let mut data: Vec<String> = older.iter().map(|url| site_path(url)).filter(|path| path.starts_with("data/") && !asked.contains(path.as_str())).collect();
    data.sort();
    data.dedup();
    data
}

/// Each build keeps its files in the cache of this name and its own. `web/sw.js` names it too.
pub const CACHE_PREFIX: &str = "cityloom-";
/// The entry of a cache that says its keep completed, and when: `{"at": <ms since 1970>}`. `web/sw.js` names it too.
pub const RECORD: &str = "/cityloom-kept";

/// An address as a path from the site's root, with no leading slash, no query and no percent-encoding: what a cache
/// lists (`https://…/glyphs/Noto%20Sans%20Regular/0-255.pbf`) as a keep names it.
pub fn site_path(url: &str) -> String {
    let url = url.split(['?', '#']).next().unwrap_or_default();
    let path = match url.split_once("://") {
        Some((_, rest)) => rest.split_once('/').map_or("", |(_, path)| path),
        None => url.trim_start_matches('/'),
    };
    percent_decoded(path)
}

/// `text` with each `%xx` as its byte; a `%` that begins no escape stays. (`place::decode` reads a query, where `+` is
/// a space, which in a path it is not.)
fn percent_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let hex = |at: usize| bytes.get(at).and_then(|&b| (b as char).to_digit(16));
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        match (bytes[at], hex(at + 1), hex(at + 2)) {
            (b'%', Some(high), Some(low)) => {
                out.push((high * 16 + low) as u8);
                at += 3;
            }
            (byte, ..) => {
                out.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The browser's caches and its offline worker. Natively there are none.
#[derive(Default)]
pub struct BrowserOffline {
    /// The registration under way, which a keep waits for.
    #[cfg(target_arch = "wasm32")]
    registered: std::cell::RefCell<Option<js_sys::Promise>>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Offline for BrowserOffline {
    fn register(&self, _build: &str) {}

    fn available(&self) -> bool {
        false
    }

    fn online(&self) -> bool {
        false
    }

    fn keep(&self, _build: &str, _files: Vec<String>, done: Box<dyn FnOnce(Result<usize, KeepFailure>)>) {
        done(Err(KeepFailure::Unavailable));
    }

    fn status(&self, done: Box<dyn FnOnce(Vec<Kept>)>) {
        done(Vec::new());
    }
}

#[cfg(target_arch = "wasm32")]
mod browser {
    use std::cell::RefCell;
    use std::future::Future;
    use std::rc::Rc;

    use js_sys::{Array, Function, Promise, Reflect};
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::{JsCast, JsValue};
    use wasm_bindgen_futures::{JsFuture, future_to_promise, spawn_local};
    use web_sys::{Cache, CacheStorage, Headers, RegistrationOptions, Request, RequestCache, RequestInit, Response, ServiceWorkerContainer};

    use super::{BrowserOffline, CACHE_PREFIX, KEEP_HEADER, RECORD, carried, failure_named, keepable, site_path};
    use cityloom_util_ports_model::ports::{KeepFailure, Kept, Offline};

    /// The Web Lock a keep holds, so that no two tabs write at once.
    const LOCK: &str = "cityloom-keep";
    /// How many files one `addAll` takes.
    const CHUNK: usize = 20;

    fn property(of: &JsValue, name: &str) -> Option<JsValue> {
        Reflect::get(of, &name.into()).ok().filter(|value| !value.is_undefined())
    }

    // `navigator.serviceWorker` and `caches` are not there on an insecure address, nor in some private windows
    fn service_workers() -> Option<ServiceWorkerContainer> {
        property(&leptos::prelude::window().navigator(), "serviceWorker").map(JsValue::unchecked_into)
    }

    fn caches() -> Option<CacheStorage> {
        property(&leptos::prelude::window(), "caches").map(JsValue::unchecked_into)
    }

    fn failure(error: JsValue) -> KeepFailure {
        failure_named(property(&error, "name").and_then(|name| name.as_string()).as_deref())
    }

    async fn settled(promise: Promise) -> Result<JsValue, KeepFailure> {
        JsFuture::from(promise).await.map_err(failure)
    }

    /// A request of a keep, for a file of the site.
    fn request(file: &str, mode: RequestCache) -> Result<Request, KeepFailure> {
        let headers = Headers::new().map_err(failure)?;
        headers.set(KEEP_HEADER, "1").map_err(failure)?;
        let init = RequestInit::new();
        init.set_cache(mode);
        init.set_headers(&headers);
        Request::new_with_str_and_init(&format!("/{file}"), &init).map_err(failure)
    }

    async fn add(cache: &Cache, files: &[String]) -> Result<(), KeepFailure> {
        for chunk in files.chunks(CHUNK) {
            let requests = Array::new();
            for file in chunk {
                // The unversioned files are revalidated, or a tile index the HTTP cache still holds could be stored
                // beside newer tiles. An address under v/<build>/ never changes what it answers.
                let mode = if file.starts_with("v/") { RequestCache::Default } else { RequestCache::NoCache };
                requests.push(&request(file, mode)?.into());
            }
            settled(cache.add_all_with_request_sequence(&requests)).await?;
        }
        Ok(())
    }

    async fn open(caches: &CacheStorage, name: &str) -> Result<Cache, KeepFailure> {
        settled(caches.open(name)).await.map(JsValue::unchecked_into)
    }

    async fn names(caches: &CacheStorage) -> Result<Vec<String>, KeepFailure> {
        let names: Array = settled(caches.keys()).await?.unchecked_into();
        Ok(names.iter().filter_map(|name| name.as_string()).filter(|name| name.starts_with(CACHE_PREFIX)).collect())
    }

    /// The addresses a cache holds, its record left out.
    async fn files(cache: &Cache) -> Result<Vec<String>, KeepFailure> {
        let requests: Array = settled(cache.keys()).await?.unchecked_into();
        let urls = requests.iter().map(|request| request.unchecked_into::<Request>().url());
        Ok(urls.filter(|url| RECORD.trim_start_matches('/') != site_path(url)).collect())
    }

    /// When the keep of a cache completed; none where it never did, or its record cannot be read.
    async fn completed(cache: &Cache) -> Option<u64> {
        let record = settled(cache.match_with_str(RECORD)).await.ok().filter(|found| !found.is_undefined())?;
        let text = settled(record.unchecked_into::<Response>().text().ok()?).await.ok()?.as_string()?;
        serde_json::from_str::<serde_json::Value>(&text).ok()?["at"].as_u64()
    }

    /// The caches whose keep completed. One that cannot be read is left out, so that the others are still told.
    async fn complete(caches: &CacheStorage) -> Result<Vec<Kept>, KeepFailure> {
        let mut kept = Vec::new();
        for name in names(caches).await? {
            let cache = open(caches, &name).await?;
            if let Some(at) = completed(&cache).await
                && let Ok(files) = files(&cache).await
            {
                kept.push(Kept { build: name[CACHE_PREFIX.len()..].to_string(), files, at });
            }
        }
        Ok(kept)
    }

    /// Fetches into `cache` the road data the older cache `name` held beyond `wanted`; nothing for one whose keep never
    /// completed.
    async fn carry(caches: &CacheStorage, name: &str, cache: &Cache, wanted: &[String]) -> Result<(), KeepFailure> {
        let older = open(caches, name).await?;
        if completed(&older).await.is_none() {
            return Ok(());
        }
        add(cache, &carried(&files(&older).await?, wanted)).await
    }

    /// The whole keep, under the lock.
    async fn keep_locked(caches: CacheStorage, build: String, wanted: Vec<String>) -> Result<usize, KeepFailure> {
        // the worker answers for nothing else, so nothing else is kept
        if !wanted.iter().all(|file| keepable(file)) {
            return Err(KeepFailure::Other);
        }
        // Only the server's current build can be kept: after a deploy the page would come from the new build and the
        // files under /v/<build>/ from the browser's own cache of the old one.
        let page = leptos::prelude::window().fetch_with_request(&request("present.html", RequestCache::NoStore)?);
        let page: Response = settled(page).await?.unchecked_into();
        let text = settled(page.text().map_err(failure)?).await?.as_string().unwrap_or_default();
        if !page.ok() || !text.contains(&format!("v/{build}/")) {
            return Err(KeepFailure::Other);
        }
        let name = format!("{CACHE_PREFIX}{build}");
        let cache = open(&caches, &name).await?;
        let written = async {
            add(&cache, &wanted).await?;
            let record = serde_json::json!({ "at": js_sys::Date::now() as u64 }).to_string();
            let record = Response::new_with_opt_str(Some(&record)).map_err(failure)?;
            settled(cache.put_with_str(RECORD, &record)).await
        };
        if let Err(why) = written.await {
            // A cache that was never complete is removed. One that was (of another project of this build) stands.
            if completed(&cache).await.is_none() {
                let _ = settled(caches.delete(&name)).await;
            }
            return Err(why);
        }
        // The other builds' caches go only now that this one is complete, and only once what else they held of the
        // road data is in it. One whose data cannot all be had stays, for the next keep to try again.
        for other in names(&caches).await?.into_iter().filter(|other| *other != name) {
            if carry(&caches, &other, &cache, &wanted).await.is_ok() {
                let _ = settled(caches.delete(&other)).await;
            }
        }
        Ok(wanted.len())
    }

    /// Runs `work` holding the Web Lock. `navigator.locks` is reached by name, as web-sys has it only as an unstable
    /// API. Where a browser has none, the keep runs unlocked: two tabs keeping at once could then delete each other's
    /// cache, and the page would say it is not ready.
    async fn locked(work: impl Future<Output = Result<usize, KeepFailure>> + 'static) -> Result<usize, KeepFailure> {
        let locks = property(&leptos::prelude::window().navigator(), "locks");
        let request = locks.as_ref().and_then(|locks| property(locks, "request")).and_then(|f| f.dyn_into::<Function>().ok());
        let (Some(locks), Some(request)) = (locks, request) else { return work.await };
        let done = Rc::new(RefCell::new(None));
        let result = done.clone();
        let run = Closure::once_into_js(move |_: JsValue| {
            future_to_promise(async move {
                *result.borrow_mut() = Some(work.await);
                Ok(JsValue::UNDEFINED)
            })
        });
        let held = request.call2(&locks, &LOCK.into(), &run).map_err(failure)?;
        settled(held.unchecked_into()).await?;
        done.take().unwrap_or(Err(KeepFailure::Other))
    }

    /// Waits for a worker that is active, without which what is kept would answer nothing.
    async fn active_worker(container: ServiceWorkerContainer, registered: Option<Promise>) -> Result<(), KeepFailure> {
        if let Some(registered) = registered
            && let Err(refused) = JsFuture::from(registered).await
        {
            // Registering a build not registered before needs the network. The worker an earlier build registered
            // still answers for what is kept.
            if settled(container.get_registration()).await?.is_undefined() {
                return Err(failure(refused));
            }
        }
        settled(container.ready().map_err(failure)?).await.map(|_| ())
    }

    impl Offline for BrowserOffline {
        fn register(&self, build: &str) {
            let Some(container) = service_workers() else { return };
            let options = RegistrationOptions::new();
            options.set_scope("/");
            let registered = container.register_with_options(&format!("/sw.js?build={build}"), &options);
            // a refusal is for `keep` to say; taken here too, so one nobody waits for is no unhandled rejection
            let taken = registered.clone();
            spawn_local(async move {
                let _ = JsFuture::from(taken).await;
            });
            *self.registered.borrow_mut() = Some(registered);
        }

        fn available(&self) -> bool {
            service_workers().is_some() && caches().is_some()
        }

        fn online(&self) -> bool {
            leptos::prelude::window().navigator().on_line()
        }

        fn keep(&self, build: &str, files: Vec<String>, done: Box<dyn FnOnce(Result<usize, KeepFailure>)>) {
            let (Some(container), Some(caches)) = (service_workers(), caches()) else {
                done(Err(KeepFailure::Unavailable));
                return;
            };
            let registered = self.registered.borrow().clone();
            let build = build.to_string();
            spawn_local(async move {
                let kept = async {
                    active_worker(container, registered).await?;
                    locked(keep_locked(caches, build, files)).await
                };
                done(kept.await);
            });
        }

        fn status(&self, done: Box<dyn FnOnce(Vec<Kept>)>) {
            let Some(caches) = caches() else {
                done(Vec::new());
                return;
            };
            spawn_local(async move { done(complete(&caches).await.unwrap_or_default()) });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kept_address_is_a_path_of_the_site() {
        let path = "glyphs/Noto Sans Regular/0-255.pbf";
        assert_eq!(site_path("https://cityloom.example/glyphs/Noto%20Sans%20Regular/0-255.pbf"), path);
        assert_eq!(site_path("http://127.0.0.1:8137/present.html?project=p1#x"), "present.html");
        assert_eq!(site_path("/data/metro/index.json"), "data/metro/index.json");
        assert_eq!(site_path(path), path);
        assert_eq!(site_path("v/a/fonts/Caf%C3%A9%2.woff2"), "v/a/fonts/Café%2.woff2", "what is no escape stays");
    }

    #[test]
    fn the_worker_answers_a_keep_s_requests_from_the_network_only() {
        let worker = include_str!("../../../../web/sw.js");
        assert!(worker.contains(&format!(r#"request.headers.has("{KEEP_HEADER}")"#)));
    }

    #[test]
    fn only_the_present_page_and_its_files_may_be_kept() {
        for path in ["present.html", "boot.js", "v/0a/present.js", "data/metro/index.json", "data/plateau/metro/0_0.json", "glyphs/Noto Sans Bold/0-255.pbf"] {
            assert!(keepable(path), "{path}");
        }
        for path in ["", "map.html", "account.html", "index.html", "api/me", "api/work", "sw.js", "city.js", "v", "present.html.bak", "xv/a"] {
            assert!(!keepable(path), "{path}");
        }
    }

    #[test]
    fn the_worker_allows_the_same_paths() {
        let worker = include_str!("../../../../web/sw.js");
        let list = |names: &[&str]| names.iter().map(|name| format!("\"{name}\"")).collect::<Vec<_>>().join(", ");
        assert!(worker.contains(&format!("const KEPT_FILES = new Set([{}]);", list(&KEPT_FILES))));
        assert!(worker.contains(&format!("const KEPT_FOLDERS = [{}];", list(&KEPT_FOLDERS))));
        assert!(worker.contains("return KEPT_FILES.has(path) || KEPT_FOLDERS.some((folder) => path.startsWith(folder));"));
        assert!(worker.contains("if (!keepable(url.pathname.slice(1))) return;"));
    }

    #[test]
    fn the_road_data_of_an_older_copy_is_carried_over() {
        let older: Vec<String> =
            ["present.html", "v/old/present.js", "data/metro/index.json", "data/metro/3_0.json", "data/metro/0_0.json", "data/metro/3_0.json"]
                .iter()
                .map(|file| format!("https://cityloom.example/{file}"))
                .collect();
        let asked = vec!["present.html".to_string(), "data/metro/index.json".to_string(), "data/metro/0_0.json".to_string()];
        assert_eq!(carried(&older, &asked), ["data/metro/3_0.json"]);
    }

    #[test]
    fn the_worker_names_the_cache_and_record_as_the_keep_does() {
        let worker = include_str!("../../../../web/sw.js");
        assert!(worker.contains(&format!(r#"const PREFIX = "{CACHE_PREFIX}";"#)));
        assert!(worker.contains(&format!(r#"const RECORD = "{RECORD}";"#)));
    }

    #[test]
    fn a_failure_is_named_after_the_browser_s_error() {
        assert_eq!(failure_named(Some("QuotaExceededError")), KeepFailure::Quota);
        assert_eq!(failure_named(Some("SecurityError")), KeepFailure::Unavailable);
        assert_eq!(failure_named(Some("TypeError")), KeepFailure::Other);
        assert_eq!(failure_named(None), KeepFailure::Other);
    }
}
