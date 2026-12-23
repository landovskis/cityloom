//! The browser's side of the ports a view-model is given.

use std::rc::Rc;

use wasm_bindgen::closure::Closure;
use wasm_bindgen::prelude::*;

// `account_error` is imported inside `api` below, where only the wasm32 build uses it: a host build would warn about an unused import, and CI builds with `-D warnings`.
use crate::shared::ports::{
    Account, AccountError, Announcer, Answer, ArchiveFiles, AreaAnswer, AreaApi, AreaFailure, Downloads, Fetched, Fetcher, Me, Navigator, Page, PdfWriter,
    Picked, Ports, ProviderInfo, Scheduler, ShareAnswer, ShareApi, ShareFailure, ShareMade, Storage, WorkAnswer, WorkAsk, WorkError, WorkPage, WorkPushed,
    WorkPut, WorkSync,
};
use crate::shared::{live, store};

struct BrowserAnnouncer;

impl Announcer for BrowserAnnouncer {
    fn say(&self, text: &str) {
        live::say(text);
    }
}

struct BrowserStorage;

impl Storage for BrowserStorage {
    fn recall(&self, key: &str) -> Option<String> {
        store::recall(key)
    }

    fn remember(&self, key: &str, value: &str) -> bool {
        store::remember(key, value)
    }

    fn keys(&self) -> Vec<String> {
        store::keys()
    }

    fn now_ms(&self) -> u64 {
        #[cfg(target_arch = "wasm32")]
        {
            js_sys::Date::now() as u64
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
        }
    }

    fn random_hex(&self) -> Option<String> {
        Some(crate::shared::random::hex128())
    }

    fn identity(&self) -> usize {
        // The page's one localStorage, whatever handle reached it: browser_ports() makes a new handle at every mount.
        0
    }
}

/// Timers, kept by id so that they can be called off.
#[derive(Default)]
struct BrowserScheduler {
    next: std::cell::Cell<u32>,
    #[cfg(target_arch = "wasm32")]
    handles: std::rc::Rc<std::cell::RefCell<std::collections::HashMap<u32, leptos::leptos_dom::helpers::TimeoutHandle>>>,
}

impl Scheduler for BrowserScheduler {
    #[cfg(target_arch = "wasm32")]
    fn after(&self, ms: u32, f: Box<dyn FnOnce()>) -> u32 {
        let id = self.next.get() + 1;
        self.next.set(id);
        let handles = self.handles.clone();
        let done = leptos::prelude::set_timeout_with_handle(
            move || {
                handles.borrow_mut().remove(&id);
                f();
            },
            std::time::Duration::from_millis(ms as u64),
        );
        if let Ok(h) = done {
            self.handles.borrow_mut().insert(id, h);
        }
        id
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn after(&self, _ms: u32, _f: Box<dyn FnOnce()>) -> u32 {
        let id = self.next.get() + 1;
        self.next.set(id);
        id
    }

    #[cfg(target_arch = "wasm32")]
    fn cancel(&self, id: u32) {
        if let Some(h) = self.handles.borrow_mut().remove(&id) {
            h.clear();
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn cancel(&self, _id: u32) {}
}

struct BrowserFetcher;

impl Fetcher for BrowserFetcher {
    #[cfg(target_arch = "wasm32")]
    fn fetch(&self, url: &str, body: Option<&str>, done: Box<dyn FnOnce(Fetched)>) {
        let (url, body) = (url.to_string(), body.map(str::to_string));
        wasm_bindgen_futures::spawn_local(async move { done(request(&url, body.as_deref()).await) });
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn fetch(&self, _url: &str, _body: Option<&str>, done: Box<dyn FnOnce(Fetched)>) {
        done(Err("there is no network here".to_string()));
    }
}

#[cfg(target_arch = "wasm32")]
async fn request(url: &str, body: Option<&str>) -> Fetched {
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;
    let words = |e: wasm_bindgen::JsValue| e.as_string().unwrap_or_else(|| "the request failed".to_string());
    let init = web_sys::RequestInit::new();
    if let Some(body) = body {
        init.set_method("POST");
        init.set_body(&wasm_bindgen::JsValue::from_str(body));
    }
    let request = web_sys::Request::new_with_str_and_init(url, &init).map_err(words)?;
    let window = web_sys::window().ok_or("there is no window")?;
    let response: web_sys::Response = JsFuture::from(window.fetch_with_request(&request)).await.map_err(words)?.dyn_into().map_err(words)?;
    if !response.ok() {
        return Err(format!("the server answered {}", response.status()));
    }
    let buffer = JsFuture::from(response.array_buffer().map_err(words)?).await.map_err(words)?;
    Ok(js_sys::Uint8Array::new(&buffer).to_vec())
}

/// The report writer, which the page script loads on first use and offers as
/// `window.cityloomReportPdf(json) -> Promise<Uint8Array>`.
struct BrowserPdfWriter;

impl PdfWriter for BrowserPdfWriter {
    #[cfg(target_arch = "wasm32")]
    fn write(&self, json: String, done: Box<dyn FnOnce(Result<Vec<u8>, String>)>) {
        wasm_bindgen_futures::spawn_local(async move { done(write_pdf(&json).await) });
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn write(&self, _json: String, done: Box<dyn FnOnce(Result<Vec<u8>, String>)>) {
        done(Err("there is no report writer here".to_string()));
    }
}

#[cfg(target_arch = "wasm32")]
async fn write_pdf(json: &str) -> Result<Vec<u8>, String> {
    use wasm_bindgen::JsCast;
    let words = |e: wasm_bindgen::JsValue| {
        e.as_string()
            .or_else(|| js_sys::Reflect::get(&e, &"message".into()).ok().and_then(|m| m.as_string()))
            .unwrap_or_else(|| "the report could not be written".to_string())
    };
    let window = web_sys::window().ok_or("there is no window")?;
    let write = js_sys::Reflect::get(&window, &"cityloomReportPdf".into()).map_err(words)?;
    let write: js_sys::Function = write.dyn_into().map_err(|_| "the page has no report writer".to_string())?;
    let promise = write.call1(&wasm_bindgen::JsValue::NULL, &json.into()).map_err(words)?;
    let bytes = wasm_bindgen_futures::JsFuture::from(js_sys::Promise::from(promise)).await.map_err(words)?;
    Ok(js_sys::Uint8Array::new(&bytes).to_vec())
}

/// Saves a file through a temporary link the browser is made to follow.
struct BrowserDownloads;

impl Downloads for BrowserDownloads {
    #[cfg(target_arch = "wasm32")]
    fn save(&self, name: &str, mime: &str, bytes: Vec<u8>) -> Result<(), String> {
        use wasm_bindgen::JsCast;
        let words = |e: wasm_bindgen::JsValue| e.as_string().unwrap_or_else(|| format!("{e:?}"));
        let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(&bytes[..]));
        let options = web_sys::BlobPropertyBag::new();
        options.set_type(mime);
        let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &options).map_err(words)?;
        let url = web_sys::Url::create_object_url_with_blob(&blob).map_err(words)?;
        let link = (|| -> Result<web_sys::HtmlAnchorElement, wasm_bindgen::JsValue> {
            let document = web_sys::window().and_then(|w| w.document()).ok_or("there is no document")?;
            let link: web_sys::HtmlAnchorElement = document.create_element("a")?.dyn_into()?;
            link.set_href(&url);
            link.set_download(name);
            link.style().set_property("display", "none")?;
            document.body().ok_or("there is no body")?.append_child(&link)?;
            Ok(link)
        })();
        let link = match link {
            Ok(link) => link,
            Err(error) => {
                let _ = web_sys::Url::revoke_object_url(&url);
                return Err(words(error));
            }
        };
        link.click();
        link.remove();
        // The browser may read the blob after the click returns, so the URL is let go only later (as FileSaver.js does).
        let release = wasm_bindgen::closure::Closure::once_into_js(move || {
            let _ = web_sys::Url::revoke_object_url(&url);
        });
        if let Some(window) = web_sys::window() {
            let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(release.unchecked_ref(), 40_000);
        }
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn save(&self, _name: &str, _mime: &str, _bytes: Vec<u8>) -> Result<(), String> {
        Ok(())
    }
}

struct BrowserNavigator;

impl Navigator for BrowserNavigator {
    fn go(&self, href: &str) {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = leptos::prelude::window().location().set_href(href);
        }
        #[cfg(not(target_arch = "wasm32"))]
        let _ = href;
    }
    fn replace(&self, href: &str) {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = leptos::prelude::window().location().replace(href);
        }
        #[cfg(not(target_arch = "wasm32"))]
        let _ = href;
    }
}

/// The browser's side of `ArchiveFiles`: a download through a temporary link, and a file chooser on an input that is
/// never put in the page. Thin glue; every decision about the text is the archive slice's.
struct BrowserFiles;

impl ArchiveFiles for BrowserFiles {
    fn save(&self, name: &str, text: &str) -> bool {
        #[cfg(target_arch = "wasm32")]
        {
            use wasm_bindgen::JsCast;
            let parts = js_sys::Array::of1(&wasm_bindgen::JsValue::from_str(text));
            let options = web_sys::BlobPropertyBag::new();
            options.set_type("application/json");
            let Ok(blob) = web_sys::Blob::new_with_str_sequence_and_options(&parts, &options) else { return false };
            let Ok(url) = web_sys::Url::create_object_url_with_blob(&blob) else { return false };
            let document = leptos::prelude::document();
            let Some(link) = document.create_element("a").ok().and_then(|e| e.dyn_into::<web_sys::HtmlAnchorElement>().ok()) else {
                return false;
            };
            link.set_href(&url);
            link.set_download(name);
            link.click();
            let _ = web_sys::Url::revoke_object_url(&url);
            true
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (name, text);
            false
        }
    }

    fn pick(&self, done: Box<dyn FnOnce(Option<Picked>)>) {
        #[cfg(target_arch = "wasm32")]
        {
            use wasm_bindgen::JsCast;
            let Some(input) = leptos::prelude::document().create_element("input").ok().and_then(|e| e.dyn_into::<web_sys::HtmlInputElement>().ok()) else {
                return done(None);
            };
            input.set_type("file");
            input.set_accept(".json,application/json");
            let done = Rc::new(std::cell::RefCell::new(Some(done)));
            let on_change = {
                let (input, done) = (input.clone(), done.clone());
                Closure::once_into_js(move || {
                    let Some(file) = input.files().and_then(|f| f.get(0)) else {
                        if let Some(done) = done.borrow_mut().take() {
                            done(None);
                        }
                        return;
                    };
                    let name = file.name();
                    wasm_bindgen_futures::spawn_local(async move {
                        let text = wasm_bindgen_futures::JsFuture::from(file.text()).await.ok().and_then(|t| t.as_string());
                        if let Some(done) = done.borrow_mut().take() {
                            done(text.map(|text| Picked { name, text }));
                        }
                    });
                })
            };
            let _ = input.add_event_listener_with_callback("change", on_change.unchecked_ref());
            input.click();
        }
        #[cfg(not(target_arch = "wasm32"))]
        done(None);
    }
}

struct BrowserAccount;

#[cfg(target_arch = "wasm32")]
async fn api(method: &str, path: &str, json: Option<&str>) -> Result<String, AccountError> {
    use crate::shared::ports::account_error;
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;
    let init = web_sys::RequestInit::new();
    init.set_method(method);
    if let Some(json) = json {
        init.set_body(&wasm_bindgen::JsValue::from_str(json));
        let headers = web_sys::Headers::new().map_err(|_| AccountError::Unavailable)?;
        headers.set("content-type", "application/json").map_err(|_| AccountError::Unavailable)?;
        init.set_headers(&headers);
    }
    let request = web_sys::Request::new_with_str_and_init(path, &init).map_err(|_| AccountError::Unavailable)?;
    let window = web_sys::window().ok_or(AccountError::Unavailable)?;
    // The browser sets `Origin` itself on a same-origin PUT, POST or DELETE; cookies go along (same-origin default).
    let response: web_sys::Response =
        JsFuture::from(window.fetch_with_request(&request)).await.map_err(|_| AccountError::Unavailable)?.dyn_into().map_err(|_| AccountError::Unavailable)?;
    if !response.ok() {
        return Err(account_error(response.status()));
    }
    let text = JsFuture::from(response.text().map_err(|_| AccountError::Unavailable)?).await.map_err(|_| AccountError::Unavailable)?;
    Ok(text.as_string().unwrap_or_default())
}

/// Runs the request and tells `done`; natively (no network) the answer is at once `Unavailable`.
fn ask<T: 'static>(method: &'static str, path: String, json: Option<String>, read: fn(&str) -> Result<T, AccountError>, done: Answer<T>) {
    #[cfg(target_arch = "wasm32")]
    wasm_bindgen_futures::spawn_local(async move { done(api(method, &path, json.as_deref()).await.and_then(|body| read(&body))) });
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (method, path, json, read);
        done(Err(AccountError::Unavailable));
    }
}

fn nothing(_: &str) -> Result<(), AccountError> {
    Ok(())
}

impl Account for BrowserAccount {
    fn me(&self, done: Answer<Me>) {
        ask("GET", "/api/me".into(), None, Me::parse, done);
    }
    fn providers(&self, done: Answer<Vec<ProviderInfo>>) {
        ask("GET", "/api/providers".into(), None, ProviderInfo::parse_list, done);
    }
    fn set_storage(&self, store: bool, done: Answer<()>) {
        ask("PUT", "/api/me/storage".into(), Some(format!("{{\"store_on_server\":{store}}}")), nothing, done);
    }
    fn unlink(&self, identity_id: &str, done: Answer<()>) {
        ask("DELETE", format!("/api/me/identities/{identity_id}"), None, nothing, done);
    }
    fn delete(&self, done: Answer<()>) {
        ask("DELETE", "/api/me".into(), None, nothing, done);
    }
    fn sign_out(&self, done: Answer<()>) {
        ask("POST", "/auth/signout".into(), None, nothing, done);
    }
}

struct BrowserWork;

#[cfg(target_arch = "wasm32")]
async fn work_api(method: &str, path: &str, json: Option<&str>, keepalive: bool) -> Result<String, WorkError> {
    use crate::shared::ports::work_error;
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;
    let init = web_sys::RequestInit::new();
    init.set_method(method);
    if keepalive {
        // Lets the request outlive the page that is being left. Set by name: not every web-sys release types it.
        let _ = js_sys::Reflect::set(init.as_ref(), &"keepalive".into(), &true.into());
    }
    if let Some(json) = json {
        init.set_body(&wasm_bindgen::JsValue::from_str(json));
        let headers = web_sys::Headers::new().map_err(|_| WorkError::Unavailable)?;
        headers.set("content-type", "application/json").map_err(|_| WorkError::Unavailable)?;
        init.set_headers(&headers);
    }
    let request = web_sys::Request::new_with_str_and_init(path, &init).map_err(|_| WorkError::Unavailable)?;
    let window = web_sys::window().ok_or(WorkError::Unavailable)?;
    let response: web_sys::Response =
        JsFuture::from(window.fetch_with_request(&request)).await.map_err(|_| WorkError::Unavailable)?.dyn_into().map_err(|_| WorkError::Unavailable)?;
    let status = response.status();
    let text = match response.text() {
        Ok(promise) => JsFuture::from(promise).await.ok().and_then(|t| t.as_string()).unwrap_or_default(),
        Err(_) => String::new(),
    };
    if response.ok() { Ok(text) } else { Err(work_error(status, &text)) }
}

/// Runs the request and tells `done`; natively (no network) the answer is at once `Unavailable`.
fn ask_work<T: 'static>(
    method: &'static str,
    path: String,
    json: Option<String>,
    keepalive: bool,
    read: fn(&str) -> Result<T, WorkError>,
    done: WorkAnswer<T>,
) {
    #[cfg(target_arch = "wasm32")]
    wasm_bindgen_futures::spawn_local(async move { done(work_api(method, &path, json.as_deref(), keepalive).await.and_then(|body| read(&body))) });
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (method, path, json, keepalive, read);
        done(Err(WorkError::Unavailable));
    }
}

fn nothing_work(_: &str) -> Result<(), WorkError> {
    Ok(())
}

impl WorkSync for BrowserWork {
    fn pull(&self, ask: WorkAsk, done: WorkAnswer<WorkPage>) {
        ask_work("GET", format!("/api/work?{}", ask.query()), None, false, WorkPage::parse, done);
    }
    fn push(&self, batch: Vec<WorkPut>, keepalive: bool, done: WorkAnswer<WorkPushed>) {
        let body = serde_json::json!({ "records": batch }).to_string();
        ask_work("PUT", "/api/work".into(), Some(body), keepalive, WorkPushed::parse, done);
    }
    fn clear(&self, done: WorkAnswer<()>) {
        ask_work("DELETE", "/api/work".into(), None, false, nothing_work, done);
    }
}

struct BrowserShare;

/// A request to `/api/share`: the body's text, or why not. A link's token rides in the `Share-Token` header, never in
/// the path, which proxies and edge logs may keep. No answer at all (the network) is status 0.
#[cfg(target_arch = "wasm32")]
async fn share_api(method: &str, json: Option<&str>, token: Option<&str>) -> Result<String, ShareFailure> {
    use crate::shared::ports::share_failure;
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;
    let init = web_sys::RequestInit::new();
    init.set_method(method);
    let headers = web_sys::Headers::new().map_err(|_| ShareFailure::Unavailable)?;
    if let Some(json) = json {
        init.set_body(&wasm_bindgen::JsValue::from_str(json));
        headers.set("content-type", "application/json").map_err(|_| ShareFailure::Unavailable)?;
    }
    if let Some(token) = token {
        headers.set("share-token", token).map_err(|_| ShareFailure::Unavailable)?;
    }
    init.set_headers(&headers);
    let request = web_sys::Request::new_with_str_and_init("/api/share", &init).map_err(|_| ShareFailure::Unavailable)?;
    let window = web_sys::window().ok_or(ShareFailure::Unavailable)?;
    // A fetch that rejects never had an answer: the network, not the server.
    let response: web_sys::Response =
        JsFuture::from(window.fetch_with_request(&request)).await.map_err(|_| share_failure(0, ""))?.dyn_into().map_err(|_| ShareFailure::Unavailable)?;
    let status = response.status();
    let text = match response.text() {
        Ok(promise) => JsFuture::from(promise).await.ok().and_then(|t| t.as_string()).unwrap_or_default(),
        Err(_) => String::new(),
    };
    if response.ok() { Ok(text) } else { Err(share_failure(status, &text)) }
}

/// Runs the request and tells `done`; natively (no network) the answer is at once `Network`.
fn ask_share<T: 'static>(method: &'static str, json: Option<String>, token: Option<String>, read: fn(&str) -> Result<T, ShareFailure>, done: ShareAnswer<T>) {
    let token = token.map(|token| token_header(&token));
    #[cfg(target_arch = "wasm32")]
    wasm_bindgen_futures::spawn_local(async move { done(share_api(method, json.as_deref(), token.as_deref()).await.and_then(|body| read(&body))) });
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (method, json, token, read);
        done(Err(ShareFailure::Network));
    }
}

/// A token as its header carries it: only the characters a token has (base64url) pass, so no other text, and no other
/// header, can ride with it.
fn token_header(token: &str) -> String {
    token.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect()
}

impl ShareApi for BrowserShare {
    fn create(&self, body: String, done: ShareAnswer<ShareMade>) {
        ask_share("POST", Some(body), None, ShareMade::parse, done);
    }
    fn open(&self, token: &str, done: ShareAnswer<String>) {
        ask_share("GET", None, Some(token.to_string()), |body| Ok(body.to_string()), done);
    }
    fn delete(&self, token: &str, done: ShareAnswer<()>) {
        ask_share("DELETE", None, Some(token.to_string()), |_| Ok(()), done);
    }
}

struct BrowserAreas;

/// `POST api/area`, relative to the page. No answer at all (the network) is status 0.
#[cfg(target_arch = "wasm32")]
async fn area_api(json: &str) -> Result<crate::shared::ports::AreaStreets, AreaFailure> {
    use crate::shared::ports::{area_answer, area_failure};
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;
    let init = web_sys::RequestInit::new();
    init.set_method("POST");
    let headers = web_sys::Headers::new().map_err(|_| AreaFailure::Unavailable)?;
    headers.set("content-type", "application/json").map_err(|_| AreaFailure::Unavailable)?;
    init.set_headers(&headers);
    init.set_body(&wasm_bindgen::JsValue::from_str(json));
    let request = web_sys::Request::new_with_str_and_init("api/area", &init).map_err(|_| AreaFailure::Unavailable)?;
    let window = web_sys::window().ok_or(AreaFailure::Unavailable)?;
    // A fetch that rejects never had an answer: the network, not the server.
    let response: web_sys::Response =
        JsFuture::from(window.fetch_with_request(&request)).await.map_err(|_| area_failure(0, ""))?.dyn_into().map_err(|_| AreaFailure::Unavailable)?;
    let checksum = response.headers().get("area-checksum").ok().flatten();
    let body = match response.array_buffer() {
        Ok(promise) => JsFuture::from(promise).await.ok().map(|buffer| js_sys::Uint8Array::new(&buffer).to_vec()).unwrap_or_default(),
        Err(_) => Vec::new(),
    };
    area_answer(response.status(), checksum, body)
}

impl AreaApi for BrowserAreas {
    #[cfg(target_arch = "wasm32")]
    fn find(&self, lat: f64, lon: f64, data: &str, done: AreaAnswer) {
        let json = crate::shared::ports::area_body(lat, lon, data);
        wasm_bindgen_futures::spawn_local(async move { done(area_api(&json).await) });
    }

    /// Natively there is no network.
    #[cfg(not(target_arch = "wasm32"))]
    fn find(&self, _lat: f64, _lon: f64, _data: &str, done: AreaAnswer) {
        done(Err(AreaFailure::Network));
    }
}

struct BrowserPage;

impl Page for BrowserPage {
    fn path(&self) -> String {
        #[cfg(target_arch = "wasm32")]
        {
            let location = leptos::prelude::window().location();
            format!("{}{}", location.pathname().unwrap_or_else(|_| "/".into()), location.search().unwrap_or_default())
        }
        #[cfg(not(target_arch = "wasm32"))]
        "/".to_string()
    }

    fn take_fragment(&self) -> Option<String> {
        #[cfg(target_arch = "wasm32")]
        {
            let window = leptos::prelude::window();
            let location = window.location();
            let hash = location.hash().ok().filter(|h| h.len() > 1 && super::ports::is_account_fragment(&h[1..]))?;
            let clean = format!("{}{}", location.pathname().unwrap_or_default(), location.search().unwrap_or_default());
            if let Ok(history) = window.history() {
                let _ = history.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&clean));
            }
            Some(hash[1..].to_string())
        }
        #[cfg(not(target_arch = "wasm32"))]
        None
    }

    fn replace_path(&self, path: &str) {
        #[cfg(target_arch = "wasm32")]
        if let Ok(history) = leptos::prelude::window().history() {
            let _ = history.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(path));
        }
        #[cfg(not(target_arch = "wasm32"))]
        let _ = path;
    }

    fn languages(&self) -> Vec<String> {
        #[cfg(target_arch = "wasm32")]
        {
            let navigator: web_sys::Navigator = leptos::prelude::window().navigator();
            let list: Vec<String> = navigator.languages().iter().filter_map(|tag| tag.as_string()).collect();
            if list.is_empty() { navigator.language().into_iter().collect() } else { list }
        }
        #[cfg(not(target_arch = "wasm32"))]
        Vec::new()
    }

    fn set_lang(&self, tag: &str) {
        #[cfg(target_arch = "wasm32")]
        {
            if let Some(root) = leptos::prelude::document().document_element() {
                let _ = root.set_attribute("lang", tag);
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        let _ = tag;
    }

    fn hash(&self) -> String {
        #[cfg(target_arch = "wasm32")]
        {
            let hash = leptos::prelude::window().location().hash().unwrap_or_default();
            hash.strip_prefix('#').unwrap_or(&hash).to_string()
        }
        #[cfg(not(target_arch = "wasm32"))]
        String::new()
    }

    fn origin(&self) -> String {
        #[cfg(target_arch = "wasm32")]
        {
            leptos::prelude::window().location().origin().unwrap_or_default()
        }
        #[cfg(not(target_arch = "wasm32"))]
        String::new()
    }
}

#[wasm_bindgen]
extern "C" {
    /// The map of the page: the adapter `createMapCanvas` makes in `web/mapcanvas.js`.
    pub type MapCanvas;
    #[wasm_bindgen(method, js_name = setPlaces)]
    fn set_places(this: &MapCanvas, layers: &str, data: &str);
    #[wasm_bindgen(method, js_name = setRestrictions)]
    fn set_restrictions(this: &MapCanvas, layers: &str, data: &str);
    #[wasm_bindgen(method, js_name = setDraft)]
    fn set_draft(this: &MapCanvas, layers: &str, data: &str);
    #[wasm_bindgen(method, js_name = setZoneTicks)]
    fn set_zone_ticks(this: &MapCanvas, layers: &str, data: &str);
    #[wasm_bindgen(method, js_name = setCurbside)]
    fn set_curbside(this: &MapCanvas, layers: &str, data: &str);
    #[wasm_bindgen(method, js_name = setPieces)]
    fn set_pieces(this: &MapCanvas, layers: &str, data: &str);
    #[wasm_bindgen(method, js_name = setCalming)]
    fn set_calming(this: &MapCanvas, layers: &str, data: &str);
    #[wasm_bindgen(method, js_name = setStops)]
    fn set_stops(this: &MapCanvas, layers: &str, data: &str);
    #[wasm_bindgen(method, js_name = setContext)]
    fn set_context(this: &MapCanvas, layers: &str, data: &str);
    /// The middle of the view, as a `Float64Array` of longitude and latitude.
    #[wasm_bindgen(method)]
    fn centre(this: &MapCanvas) -> Vec<f64>;
    #[wasm_bindgen(method)]
    fn fit(this: &MapCanvas, bounds: &[f64], insets: &[f64]);
    #[wasm_bindgen(method, js_name = setInsets)]
    fn set_insets(this: &MapCanvas, insets: &[f64]);
    #[wasm_bindgen(method, js_name = setEditable)]
    fn set_editable(this: &MapCanvas, hot: Vec<String>);
    #[wasm_bindgen(method, js_name = setSelected)]
    fn set_selected(this: &MapCanvas, hot: Vec<String>);
    #[wasm_bindgen(method, js_name = zoomBy)]
    fn zoom_by(this: &MapCanvas, factor: f64);
    #[wasm_bindgen(method, js_name = panBy)]
    fn pan_by(this: &MapCanvas, dx: f64, dy: f64);
    #[wasm_bindgen(method)]
    fn highlight(this: &MapCanvas, hot: Option<String>);
    #[wasm_bindgen(method, js_name = setImperial)]
    fn set_imperial(this: &MapCanvas, imperial: bool);
    #[wasm_bindgen(method)]
    fn listen(this: &MapCanvas, on: &js_sys::Function);
}

/// The map on the page, as a `Mapper`.
pub struct BrowserMapper(MapCanvas);

impl BrowserMapper {
    pub fn new(canvas: MapCanvas) -> BrowserMapper {
        BrowserMapper(canvas)
    }
}

impl crate::shared::ports::Mapper for BrowserMapper {
    fn set_places(&self, layers: &str, data: &str) {
        self.0.set_places(layers, data);
    }
    fn set_restrictions(&self, layers: &str, data: &str) {
        self.0.set_restrictions(layers, data);
    }
    fn set_draft(&self, layers: &str, data: &str) {
        self.0.set_draft(layers, data);
    }
    fn set_zone_ticks(&self, layers: &str, data: &str) {
        self.0.set_zone_ticks(layers, data);
    }
    fn set_curbside(&self, layers: &str, data: &str) {
        self.0.set_curbside(layers, data);
    }
    fn set_pieces(&self, layers: &str, data: &str) {
        self.0.set_pieces(layers, data);
    }
    fn set_calming(&self, layers: &str, data: &str) {
        self.0.set_calming(layers, data);
    }
    fn set_stops(&self, layers: &str, data: &str) {
        self.0.set_stops(layers, data);
    }
    fn set_context(&self, layers: &str, data: &str) {
        self.0.set_context(layers, data);
    }
    fn centre(&self) -> [f64; 2] {
        let c = self.0.centre();
        [c.first().copied().unwrap_or(0.0), c.get(1).copied().unwrap_or(0.0)]
    }
    fn fit(&self, bounds: [f64; 4], insets: [f64; 4]) {
        self.0.fit(&bounds, &insets);
    }
    fn set_insets(&self, insets: [f64; 4]) {
        self.0.set_insets(&insets);
    }
    fn set_editable(&self, hot: &[String]) {
        self.0.set_editable(hot.to_vec());
    }
    fn set_selected(&self, hot: &[String]) {
        self.0.set_selected(hot.to_vec());
    }
    fn zoom_by(&self, factor: f64) {
        self.0.zoom_by(factor);
    }
    fn pan_by(&self, dx: f64, dy: f64) {
        self.0.pan_by(dx, dy);
    }
    fn highlight(&self, hot: Option<&str>) {
        self.0.highlight(hot.map(String::from));
    }
    fn set_imperial(&self, imperial: bool) {
        self.0.set_imperial(imperial);
    }
    fn listen(&self, on: Box<dyn Fn(crate::shared::ports::MapEvent)>) {
        let callback = Closure::<dyn Fn(String)>::new(move |json: String| {
            // An event the module cannot read is dropped, but said in the console: the adapter and the module disagree.
            match serde_json::from_str(&json) {
                Ok(event) => on(event),
                Err(error) => web_sys::console::warn_2(&format!("The map said something the page cannot read ({error}):").into(), &json.into()),
            }
        });
        self.0.listen(callback.as_ref().unchecked_ref());
        callback.forget();
    }
}

/// What a view-model gets on a page: the live region and local storage.
pub fn browser_ports() -> Ports {
    Ports {
        navigator: Rc::new(BrowserNavigator),
        pdf: Rc::new(BrowserPdfWriter),
        downloads: Rc::new(BrowserDownloads),
        fetcher: Rc::new(BrowserFetcher),
        announcer: Rc::new(BrowserAnnouncer),
        storage: Rc::new(BrowserStorage),
        scheduler: Rc::new(BrowserScheduler::default()),
        mapper: Rc::new(crate::shared::ports::NoMapper),
        page: Rc::new(BrowserPage),
        account: Rc::new(BrowserAccount),
        work: Rc::new(BrowserWork),
        files: Rc::new(BrowserFiles),
        share: Rc::new(BrowserShare),
        areas: Rc::new(BrowserAreas),
    }
}

/// `browser_ports()` inside project `project`: its storage keeps the project's own keys apart
/// (`shared::scoped::ScopedStorage`). The shell and the sync keep `browser_ports()`, the root storage.
pub fn browser_ports_in(project: &str) -> Ports {
    crate::shared::scoped::in_project(browser_ports(), project)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn a_projects_browser_ports_keep_its_keys_apart_and_share_the_page_storage() {
        let ports = browser_ports_in("p1");
        assert_eq!(ports.storage.project().as_deref(), Some("p1"));
        assert_eq!(browser_ports().storage.project(), None);
        assert_eq!(ports.storage.identity(), browser_ports().storage.identity());
    }

    #[test]
    fn natively_the_browser_account_says_unavailable_and_the_page_has_a_root_path_and_no_fragment() {
        let ports = browser_ports();
        let got = Rc::new(RefCell::new(None));
        let g = got.clone();
        ports.account.me(Box::new(move |r| *g.borrow_mut() = Some(r.map(|m| m.id))));
        assert_eq!(*got.borrow(), Some(Err(AccountError::Unavailable)));
        assert_eq!(ports.page.path(), "/");
        assert_eq!(ports.page.take_fragment(), None);
    }

    #[test]
    fn natively_the_browser_share_says_no_network_and_a_token_reaches_only_its_own_header() {
        let ports = browser_ports();
        let got = Rc::new(RefCell::new(None));
        let g = got.clone();
        ports.share.open("tok", Box::new(move |r| *g.borrow_mut() = Some(r)));
        assert_eq!(*got.borrow(), Some(Err(ShareFailure::Network)));
        assert_eq!(token_header("AbC-_9"), "AbC-_9");
        assert_eq!(token_header("../me?x=1#y\r\nX: 1"), "mex1yX1", "only a token's characters: no other header, no other text");
        assert_eq!((ports.page.hash(), ports.page.origin()), (String::new(), String::new()));
    }

    #[test]
    fn natively_the_browser_work_says_unavailable_and_the_clock_and_randomness_work() {
        let ports = browser_ports();
        let got = Rc::new(RefCell::new(None));
        let g = got.clone();
        ports.work.pull(crate::shared::ports::WorkAsk::first(0), Box::new(move |r| *g.borrow_mut() = Some(r.map(|p| p.rev))));
        assert_eq!(*got.borrow(), Some(Err(crate::shared::ports::WorkError::Unavailable)));
        assert!(ports.storage.now_ms() > 1_700_000_000_000);
        let (a, b) = (ports.storage.random_hex().unwrap(), ports.storage.random_hex().unwrap());
        assert_eq!((a.len(), a == b), (32, false));
    }

    #[test]
    fn every_browser_storage_is_the_same_storage_whatever_handle_reaches_it() {
        // each mount calls browser_ports() again, and the editor's store and the shell's sync must still meet
        assert_eq!(browser_ports().storage.identity(), browser_ports().storage.identity());
    }
}
