//! The loopback webhook receiver: verifies a delivery, de-duplicates it, maps it to wake-ups and queues them.
//! It never takes a pass lock and never waits on a worker; it only reads configuration and writes `deliveries`,
//! `wakeups` and `hook_sources`. Nothing from a payload (and no secret or signature) reaches a log line or a row.

use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use treadle_core::hooks::{Expect, Reject, Source, map_github, map_linear, verify_github, verify_linear};
use treadle_core::wake::{Reason, Window};

use crate::config_daemon::HooksConfig;
use crate::daemon::scheduler::Clock;
use crate::daemon::worker::Notify;
use crate::store::Store;

/// The two webhook secrets. Debug-printing never shows them.
pub struct Secrets {
    pub github: Vec<u8>,
    pub linear: Vec<u8>,
}

impl std::fmt::Debug for Secrets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secrets { github: <redacted>, linear: <redacted> }")
    }
}

/// What the receiver accepts beyond `[hooks]`: the configured repository and Linear projects (they come from the
/// project table), and the merge window the queued wake-ups use.
pub struct Accept {
    pub repo: String,
    pub linear_projects: Vec<String>,
    pub window: Window,
}

type LogFn = Arc<dyn Fn(String) + Send + Sync>;

/// The longest body taken.
const BODY_LIMIT: usize = 1024 * 1024;
/// Handler threads behind the front door.
const HANDLERS: usize = 4;
/// Connections served at once; more are dropped unanswered.
const MAX_CONNECTIONS: usize = 64;
/// A connection is closed after this long however it behaves.
const CONNECTION_LIFETIME: Duration = Duration::from_secs(60);

/// A running receiver. Dropping it (or `stop`) ends its threads.
pub struct Receiver {
    pub addr: SocketAddr,
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
}

impl Receiver {
    pub fn stop(self) {
        drop(self);
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // Wake the front door out of `accept`.
        let _ = TcpStream::connect_timeout(&self.addr, Duration::from_secs(1));
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

/// Starts the receiver on 127.0.0.1 only.
///
/// Design notes. `tiny_http` has no read timeout of its own, so a front door sits on the public loopback port: it
/// accepts each connection, gives it a read timeout and a lifetime, and passes the bytes to the `tiny_http` server on
/// a second, ephemeral loopback port, where `HANDLERS` threads serve the requests. A client that stalls is closed
/// by the front door, which frees whatever `tiny_http` held for it.
///
/// Order of work for a delivery: size, signature, freshness (Linear), delivery id, map, then queue each wake-up and
/// only then record the delivery id and `hook_sources.last_delivery`. The id is checked first without being
/// recorded, so a store error answers 500 with the id still unseen and the sender's retry succeeds; a repeat after
/// success is a 200 that does nothing. (Queueing is idempotent under the merge window, so two racing copies of one
/// delivery only collapse into one row.)
pub fn start(cfg: &HooksConfig, secrets: Secrets, store_path: &Path, notify: Arc<Notify>, clock: Arc<dyn Clock>, accept: Accept) -> Result<Receiver, String> {
    let log: LogFn = Arc::new(|line| eprintln!("{line}"));
    start_with(cfg, secrets, store_path, notify, clock, accept, log, Duration::from_secs(5))
}

struct Ctx {
    public_host: String,
    linear_org: String,
    default_branch: String,
    capture_dir: Option<PathBuf>,
    secrets: Secrets,
    accept: Accept,
    notify: Arc<Notify>,
    clock: Arc<dyn Clock>,
    log: LogFn,
}

#[allow(clippy::too_many_arguments)]
fn start_with(
    cfg: &HooksConfig,
    secrets: Secrets,
    store_path: &Path,
    notify: Arc<Notify>,
    clock: Arc<dyn Clock>,
    accept: Accept,
    log: LogFn,
    io_timeout: Duration,
) -> Result<Receiver, String> {
    let front = TcpListener::bind(("127.0.0.1", cfg.listen_port)).map_err(|e| format!("cannot listen on 127.0.0.1:{}: {e}", cfg.listen_port))?;
    let addr = front.local_addr().map_err(|e| format!("cannot read the listening address: {e}"))?;
    let inner = Arc::new(tiny_http::Server::http(("127.0.0.1", 0)).map_err(|e| format!("cannot start the HTTP server: {e}"))?);
    let inner_addr = inner.server_addr().to_ip().ok_or("the HTTP server has no address")?;
    let capture_dir = cfg.capture.then(|| store_path.parent().map_or_else(|| PathBuf::from("."), Path::to_path_buf).join("hook-capture"));
    let ctx = Arc::new(Ctx {
        public_host: cfg.public_host.clone(),
        linear_org: cfg.linear_org.clone(),
        default_branch: cfg.default_branch.clone(),
        capture_dir,
        secrets,
        accept,
        notify,
        clock,
        log,
    });
    let stop = Arc::new(AtomicBool::new(false));
    let mut threads = Vec::new();
    for _ in 0..HANDLERS {
        // Each handler has its own connection; open them here so a bad database path fails the start.
        let store = Store::open(store_path).map_err(|e| e.to_string())?;
        let (ctx, inner, stop) = (ctx.clone(), inner.clone(), stop.clone());
        threads.push(std::thread::spawn(move || handler_loop(&ctx, &store, &inner, &stop)));
    }
    let front_stop = stop.clone();
    threads.push(std::thread::spawn(move || {
        front_door(&front, inner_addr, &front_stop, io_timeout);
    }));
    Ok(Receiver { addr, stop, threads })
}

fn handler_loop(ctx: &Ctx, store: &Store, server: &tiny_http::Server, stop: &AtomicBool) {
    while !stop.load(Ordering::SeqCst) {
        match server.recv_timeout(Duration::from_millis(100)) {
            Ok(Some(request)) => handle(ctx, store, request),
            Ok(None) => {}
            Err(_) => break,
        }
    }
}

/// Accepts connections and serves each on its own thread.
fn front_door(listener: &TcpListener, inner: SocketAddr, stop: &Arc<AtomicBool>, io_timeout: Duration) {
    let live = Arc::new(AtomicUsize::new(0));
    for conn in listener.incoming() {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        let Ok(client) = conn else { continue };
        if live.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
            live.fetch_sub(1, Ordering::SeqCst);
            continue; // dropped: closed without an answer
        }
        let (live, stop) = (live.clone(), stop.clone());
        std::thread::spawn(move || {
            relay(client, inner, stop, io_timeout);
            live.fetch_sub(1, Ordering::SeqCst);
        });
    }
}

/// Copies one connection to the HTTP server and back. Every read has `io_timeout`; the whole connection has
/// `CONNECTION_LIFETIME`. Either limit closes both ends, which unblocks the server's read of a stalled client.
fn relay(client: TcpStream, inner: SocketAddr, stop: Arc<AtomicBool>, io_timeout: Duration) {
    let Ok(upstream) = TcpStream::connect_timeout(&inner, Duration::from_secs(1)) else { return };
    let deadline = Instant::now() + CONNECTION_LIFETIME;
    let _ = client.set_read_timeout(Some(io_timeout));
    let _ = upstream.set_read_timeout(Some(io_timeout.max(Duration::from_secs(30))));
    let close_all = |a: &TcpStream, b: &TcpStream| {
        let _ = a.shutdown(Shutdown::Both);
        let _ = b.shutdown(Shutdown::Both);
    };
    // Client to server on a helper thread.
    let (c2, u2) = (client.try_clone(), upstream.try_clone());
    let inward_stop = stop.clone();
    let inward = match (c2, u2) {
        (Ok(mut from), Ok(mut to)) => Some(std::thread::spawn(move || {
            let mut buf = [0u8; 8192];
            loop {
                if inward_stop.load(Ordering::SeqCst) || Instant::now() > deadline {
                    break;
                }
                match from.read(&mut buf) {
                    Ok(0) => {
                        let _ = to.shutdown(Shutdown::Write); // the client is done sending
                        return;
                    }
                    Ok(n) => {
                        if to.write_all(&buf[..n]).is_err() {
                            break;
                        }
                    }
                    Err(_) => break, // a timeout or a reset: cut it off
                }
            }
            let _ = from.shutdown(Shutdown::Both);
            let _ = to.shutdown(Shutdown::Both);
        })),
        _ => None,
    };
    let (mut from, mut to) = (upstream, client);
    let mut buf = [0u8; 8192];
    while Instant::now() <= deadline {
        match from.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                if to.write_all(&buf[..n]).is_err() {
                    break;
                }
            }
        }
    }
    close_all(&to, &from);
    if let Some(t) = inward {
        let _ = t.join();
    }
}

/// One request's outcome: the status, and for a hook route the words for the log line.
struct Answer {
    status: u16,
    log: Option<(Source, String, String, &'static str)>, // source, event, delivery id, outcome
    close: bool,
}

fn plain(status: u16) -> Answer {
    Answer { status, log: None, close: false }
}

fn status_text(status: u16) -> &'static str {
    match status {
        200 => "ok",
        400 => "bad request",
        401 => "unauthorized",
        404 => "not found",
        405 => "method not allowed",
        413 => "payload too large",
        _ => "error",
    }
}

fn header<'a>(req: &'a tiny_http::Request, name: &str) -> Option<&'a str> {
    req.headers().iter().find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name)).map(|h| h.value.as_str())
}

/// The host part of a `Host` header value, without a port.
fn host_of(value: &str) -> &str {
    if value.starts_with('[') { value.split_once(']').map_or(value, |(h, _)| &value[..=h.len()]) } else { value.split(':').next().unwrap_or(value) }
}

/// Letters, digits, `_` and `-`, at most 40 of them; anything else is `unknown`.
fn clean_event(s: Option<&str>) -> String {
    match s {
        Some(e) if !e.is_empty() && e.len() <= 40 && e.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') => e.to_string(),
        _ => "unknown".to_string(),
    }
}

/// A delivery id: at most 64 characters of letters, digits and `-`.
fn clean_id(s: Option<&str>) -> Option<&str> {
    s.filter(|i| !i.is_empty() && i.len() <= 64 && i.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
}

fn handle(ctx: &Ctx, store: &Store, mut req: tiny_http::Request) {
    let answer = process(ctx, store, &mut req);
    if let Some((source, event, id, outcome)) = &answer.log {
        (ctx.log)(format!("treadle daemon: hook {} {event} {id} -> {outcome}", source.name()));
    }
    let mut response = tiny_http::Response::from_string(status_text(answer.status)).with_status_code(answer.status);
    if answer.close
        && let Ok(h) = tiny_http::Header::from_bytes("Connection", "close")
    {
        response = response.with_header(h);
    }
    let _ = req.respond(response);
}

fn process(ctx: &Ctx, store: &Store, req: &mut tiny_http::Request) -> Answer {
    let host = header(req, "Host").map(host_of);
    let host_ok = host.is_some_and(|h| h.eq_ignore_ascii_case(&ctx.public_host) || matches!(h, "127.0.0.1" | "localhost" | "[::1]"));
    let source = match req.url() {
        "/hooks/github" => Source::Github,
        "/hooks/linear" => Source::Linear,
        _ => return plain(404),
    };
    if !host_ok {
        return plain(404);
    }
    if *req.method() != tiny_http::Method::Post {
        return plain(405);
    }
    let too_big = Answer { close: true, ..plain(413) };
    if req.body_length().is_some_and(|n| n > BODY_LIMIT) {
        return too_big;
    }
    let mut body = Vec::new();
    if req.as_reader().take(BODY_LIMIT as u64 + 1).read_to_end(&mut body).is_err() {
        return plain(400);
    }
    if body.len() > BODY_LIMIT {
        return too_big;
    }
    let now = ctx.clock.wall();
    let id_header = header(req, if source == Source::Github { "X-GitHub-Delivery" } else { "Linear-Delivery" });
    let sig_header = header(req, if source == Source::Github { "X-Hub-Signature-256" } else { "Linear-Signature" });
    let github_event = header(req, "X-GitHub-Event");
    let id_for_log = clean_id(id_header).unwrap_or("?").to_string();
    let refuse =
        |status: u16, event: &str, outcome: &'static str| Answer { status, log: Some((source, event.to_string(), id_for_log.clone(), outcome)), close: false };

    let verified = match source {
        Source::Github => verify_github(&ctx.secrets.github, &body, sig_header),
        Source::Linear => verify_linear(&ctx.secrets.linear, &body, sig_header, now.saturating_mul(1000)),
    };
    let event = match source {
        Source::Github => clean_event(github_event),
        Source::Linear => clean_event(serde_json::from_slice::<serde_json::Value>(&body).ok().as_ref().and_then(|v| v.get("type")).and_then(|t| t.as_str())),
    };
    match verified {
        Ok(()) => {}
        Err(Reject::MissingSignature) => return refuse(401, "?", "no signature"),
        Err(Reject::BadSignature) => return refuse(401, "?", "bad signature"),
        Err(Reject::Stale) => return refuse(401, "?", "stale"),
        Err(Reject::BadBody) => return refuse(400, "?", "bad body"),
    }
    if let Some(dir) = &ctx.capture_dir
        && capture(dir, source, &event, &body).is_err()
    {
        (ctx.log)(format!("treadle daemon: hook {} {event} {id_for_log} -> capture failed", source.name()));
    }
    let Some(id) = clean_id(id_header) else { return refuse(400, &event, "no delivery id") };
    match store.has_delivery(source, id) {
        Ok(true) => return refuse(200, &event, "duplicate"),
        Ok(false) => {}
        Err(_) => return refuse(500, &event, "store error"),
    }
    let expect =
        Expect { repo: &ctx.accept.repo, linear_org: &ctx.linear_org, linear_projects: &ctx.accept.linear_projects, default_branch: &ctx.default_branch };
    let wakes = match source {
        Source::Github => map_github(github_event.unwrap_or(""), &body, &expect),
        Source::Linear => map_linear(&body, &expect),
    };
    let reason = if source == Source::Github { Reason::Github } else { Reason::Linear };
    let queued = !wakes.is_empty();
    let stored = wakes
        .into_iter()
        .try_for_each(|w| store.enqueue(treadle_core::wake::Wake { reason, ..w }, now, ctx.accept.window).map(drop))
        .and_then(|()| store.touch_hook_source(source, now))
        .and_then(|()| store.record_delivery(source, id, now).map(drop));
    if stored.is_err() {
        return refuse(500, &event, "store error");
    }
    if queued {
        ctx.notify.notify();
    }
    refuse(200, &event, if queued { "queued" } else { "nothing to queue" })
}

/// Writes the verified raw body to `<dir>/<source>-<event>.json`, mode 0600, in a 0700 folder.
fn capture(dir: &Path, source: Source, event: &str, body: &[u8]) -> std::io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    let path = dir.join(format!("{}-{event}.json", source.name()));
    let mut file = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&path)?;
    file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    file.write_all(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hmac::{Hmac, KeyInit, Mac};
    use rusqlite::Connection;
    use sha2::Sha256;
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicI64, Ordering};
    use treadle_core::hooks::Source;

    const GH_SECRET: &[u8] = b"gh-secret-value-1";
    const LIN_SECRET: &[u8] = b"lin-secret-value-2";
    const NOW: i64 = 1_796_904_000; // the fixtures' webhookTimestamp, in seconds
    const W: Window = Window { delay: 3, cap: 30 };

    const PUSH_MAIN: &str = include_str!("../../tests/fixtures/hooks/github_push_main.json");
    const PR: &str = include_str!("../../tests/fixtures/hooks/github_pull_request.json");
    const L_COMMENT: &str = include_str!("../../tests/fixtures/hooks/linear_comment_create.json");
    const L_OTHER_ORG: &str = include_str!("../../tests/fixtures/hooks/linear_other_org.json");

    struct FakeClock(AtomicI64);

    impl Clock for FakeClock {
        fn wall(&self) -> i64 {
            self.0.load(Ordering::SeqCst)
        }
        fn mono_ms(&self) -> u64 {
            0
        }
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    fn sign(secret: &[u8], body: &[u8]) -> String {
        let mut mac = Hmac::<Sha256>::new_from_slice(secret).unwrap();
        mac.update(body);
        hex(&mac.finalize().into_bytes())
    }

    struct Harness {
        _dir: tempfile::TempDir,
        db: std::path::PathBuf,
        rx: Option<Receiver>,
        clock: Arc<FakeClock>,
        notify: Arc<Notify>,
        logs: Arc<Mutex<Vec<String>>>,
        agent: ureq::Agent,
    }

    impl Harness {
        fn new(capture: bool) -> Harness {
            Harness::with_timeout(capture, Duration::from_secs(5))
        }

        fn with_timeout(capture: bool, io_timeout: Duration) -> Harness {
            let dir = tempfile::tempdir().unwrap();
            let db = dir.path().join("state").join("t.db");
            crate::store::Store::open(&db).unwrap();
            let cfg = HooksConfig {
                listen_port: 0,
                public_host: "hooks.example.com".to_string(),
                github_secret_file: "unused".into(),
                linear_secret_file: "unused".into(),
                linear_org: "org-1".to_string(),
                default_branch: "main".to_string(),
                silent_secs: 1800,
                capture,
            };
            let clock = Arc::new(FakeClock(AtomicI64::new(NOW)));
            let notify = Arc::new(Notify::new());
            let logs = Arc::new(Mutex::new(Vec::new()));
            let sink = logs.clone();
            let log: LogFn = Arc::new(move |l| sink.lock().unwrap().push(l));
            let accept = Accept { repo: "landovskis/cityloom".to_string(), linear_projects: vec!["proj-1".to_string()], window: W };
            let secrets = Secrets { github: GH_SECRET.to_vec(), linear: LIN_SECRET.to_vec() };
            let rx = start_with(&cfg, secrets, &db, notify.clone(), clock.clone(), accept, log, io_timeout).unwrap();
            let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).build().into();
            Harness { _dir: dir, db, rx: Some(rx), clock, notify, logs, agent }
        }

        fn addr(&self) -> SocketAddr {
            self.rx.as_ref().unwrap().addr
        }

        fn send(&self, method: &str, path: &str, headers: &[(&str, &str)], body: &[u8]) -> u16 {
            let url = format!("http://{}{path}", self.addr());
            let mut req = ureq::http::Request::builder().method(method).uri(url);
            for (k, v) in headers {
                req = req.header(*k, *v);
            }
            let resp = self.agent.run(req.body(body.to_vec()).unwrap()).unwrap();
            resp.status().as_u16()
        }

        fn github(&self, event: &str, id: &str, body: &str) -> u16 {
            let sig = format!("sha256={}", sign(GH_SECRET, body.as_bytes()));
            self.send("POST", "/hooks/github", &[("X-GitHub-Event", event), ("X-GitHub-Delivery", id), ("X-Hub-Signature-256", &sig)], body.as_bytes())
        }

        fn linear(&self, id: &str, body: &str) -> u16 {
            let sig = sign(LIN_SECRET, body.as_bytes());
            self.send("POST", "/hooks/linear", &[("Linear-Delivery", id), ("Linear-Signature", &sig)], body.as_bytes())
        }

        fn count(&self, table: &str) -> i64 {
            Connection::open(&self.db).unwrap().query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0)).unwrap()
        }

        fn log_lines(&self) -> Vec<String> {
            self.logs.lock().unwrap().clone()
        }
    }

    #[test]
    fn good_github_delivery_queues_wakes_and_answers_200() {
        let h = Harness::new(false);
        let seen = h.notify.epoch();
        assert_eq!(h.github("push", "11111111-aaaa", PUSH_MAIN), 200);
        // A push to the default branch wakes merge, deploy and the whole implement loop.
        assert_eq!(h.count("wakeups"), 3);
        assert_eq!(h.count("deliveries"), 1);
        let db = Connection::open(&h.db).unwrap();
        let last: i64 = db.query_row("SELECT last_delivery FROM hook_sources WHERE source = 'github'", [], |r| r.get(0)).unwrap();
        assert_eq!(last, NOW);
        let reasons: i64 = db.query_row("SELECT COUNT(*) FROM wakeups WHERE reason = 'github' AND not_before = ?1", [NOW + 3], |r| r.get(0)).unwrap();
        assert_eq!(reasons, 3);
        assert!(h.notify.epoch() > seen, "the workers are told");
        assert_eq!(h.log_lines(), vec!["treadle daemon: hook github push 11111111-aaaa -> queued".to_string()]);
    }

    #[test]
    fn bad_signature_is_401_and_leaves_no_rows() {
        let h = Harness::new(false);
        let body = PUSH_MAIN.as_bytes();
        let wrong = format!("sha256={}", sign(b"not-the-secret", body));
        assert_eq!(h.send("POST", "/hooks/github", &[("X-GitHub-Event", "push"), ("X-GitHub-Delivery", "d1"), ("X-Hub-Signature-256", &wrong)], body), 401);
        assert_eq!(h.send("POST", "/hooks/github", &[("X-GitHub-Event", "push"), ("X-GitHub-Delivery", "d1")], body), 401, "no signature header");
        assert_eq!(h.send("POST", "/hooks/linear", &[("Linear-Delivery", "d2"), ("Linear-Signature", "00")], L_COMMENT.as_bytes()), 401);
        for t in ["wakeups", "deliveries", "hook_sources"] {
            assert_eq!(h.count(t), 0, "{t}");
        }
    }

    #[test]
    fn stale_linear_timestamp_is_401() {
        let h = Harness::new(false);
        assert_eq!(h.linear("l1", L_COMMENT), 200);
        h.clock.0.store(NOW + 120, Ordering::SeqCst);
        assert_eq!(h.linear("l2", L_COMMENT), 401);
        assert_eq!(h.count("deliveries"), 1);
        assert_eq!(h.count("wakeups"), 2);
    }

    #[test]
    fn a_repeat_delivery_is_200_and_queues_nothing_more() {
        let h = Harness::new(false);
        assert_eq!(h.github("push", "same-id", PUSH_MAIN), 200);
        let before = h.count("wakeups");
        let seen = h.notify.epoch();
        assert_eq!(h.github("push", "same-id", PUSH_MAIN), 200);
        assert_eq!(h.count("wakeups"), before);
        assert_eq!(h.count("deliveries"), 1);
        assert_eq!(h.notify.epoch(), seen);
        assert!(h.log_lines()[1].ends_with("-> duplicate"));
    }

    #[test]
    fn the_same_id_from_the_other_source_is_a_new_delivery() {
        let h = Harness::new(false);
        assert_eq!(h.github("push", "shared-id", PUSH_MAIN), 200);
        assert_eq!(h.linear("shared-id", L_COMMENT), 200);
        assert_eq!(h.count("deliveries"), 2);
        // github: merge, deploy and the whole implement loop; linear: intake, and an implement wake the whole loop covers
        assert_eq!(h.count("wakeups"), 4);
    }

    #[test]
    fn other_paths_methods_and_hosts_are_refused() {
        let h = Harness::new(false);
        let sig = format!("sha256={}", sign(GH_SECRET, PUSH_MAIN.as_bytes()));
        let good = [("X-GitHub-Event", "push"), ("X-GitHub-Delivery", "d1"), ("X-Hub-Signature-256", sig.as_str())];
        let body = PUSH_MAIN.as_bytes();
        assert_eq!(h.send("POST", "/", &good, body), 404);
        assert_eq!(h.send("POST", "/hooks/other", &good, body), 404);
        assert_eq!(h.send("POST", "/hooks/github/", &good, body), 404);
        assert_eq!(h.send("GET", "/hooks/github", &[], b""), 405);
        assert_eq!(h.send("PUT", "/hooks/linear", &[], b""), 405);
        assert_eq!(h.send("DELETE", "/hooks/github", &[], b""), 405);
        let mut evil = good.to_vec();
        evil.push(("Host", "evil.example.com"));
        assert_eq!(h.send("POST", "/hooks/github", &evil, body), 404);
        let mut loopback_name = good.to_vec();
        loopback_name.push(("Host", "localhost:8731"));
        assert_eq!(h.send("POST", "/hooks/github", &loopback_name, body), 200);
        let mut public = good.to_vec();
        public.push(("Host", "Hooks.Example.com"));
        assert_eq!(h.send("POST", "/hooks/github", &public, body), 200, "the public host, with any case");
        assert_eq!(h.count("deliveries"), 1, "only the two good ones were taken, and they share an id");
    }

    #[test]
    fn an_oversized_body_is_413() {
        let h = Harness::new(false);
        let big = vec![b'a'; 1024 * 1024 + 1];
        assert_eq!(h.send("POST", "/hooks/github", &[("X-GitHub-Event", "push"), ("X-GitHub-Delivery", "d1")], &big), 413);
        assert_eq!(h.count("deliveries"), 0);
        // A lying Content-Length cannot get past the cap either: the read itself is bounded.
        let mut s = TcpStream::connect(h.addr()).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        write!(s, "POST /hooks/github HTTP/1.1\r\nHost: 127.0.0.1\r\nTransfer-Encoding: chunked\r\n\r\n").unwrap();
        let chunk = vec![b'a'; 64 * 1024];
        for _ in 0..17 {
            if write!(s, "{:x}\r\n", chunk.len()).is_err() || s.write_all(&chunk).is_err() || s.write_all(b"\r\n").is_err() {
                break; // the receiver already refused and closed
            }
        }
        let mut reply = String::new();
        let _ = s.read_to_string(&mut reply);
        assert!(reply.starts_with("HTTP/1.1 413"), "{reply:?}");
    }

    #[test]
    fn an_unconfigured_project_is_200_and_queues_nothing() {
        let h = Harness::new(false);
        assert_eq!(h.linear("l1", L_OTHER_ORG), 200);
        assert_eq!(h.count("wakeups"), 0);
        assert_eq!(h.count("deliveries"), 1, "it was a good delivery, only it reaches nothing");
        assert_eq!(h.github("pull_request", "g1", &PR.replace("landovskis/cityloom", "someone/else")), 200);
        assert_eq!(h.count("wakeups"), 0);
        assert_eq!(h.github("ping", "g2", "{}"), 200, "an unknown event");
        assert_eq!(h.count("wakeups"), 0);
    }

    #[test]
    fn a_store_error_is_500_and_the_id_is_not_recorded() {
        let h = Harness::new(false);
        Connection::open(&h.db).unwrap().execute_batch("DROP TABLE wakeups").unwrap();
        assert_eq!(h.github("push", "retry-me", PUSH_MAIN), 500);
        assert_eq!(h.count("deliveries"), 0);
        assert_eq!(h.count("hook_sources"), 0);
        // The sender retries once the store is back: the same id is then a new delivery.
        crate::store::Store::open(&h.db).unwrap();
        assert_eq!(h.github("push", "retry-me", PUSH_MAIN), 200);
        assert_eq!(h.count("wakeups"), 3);
        assert_eq!(h.count("deliveries"), 1);
        assert!(h.log_lines()[0].ends_with("-> store error"));
    }

    #[test]
    fn a_slow_client_is_cut_off_and_does_not_block_the_next() {
        let h = Harness::with_timeout(false, Duration::from_millis(400));
        // One client stops in the middle of its headers, another in the middle of its body.
        let mut a = TcpStream::connect(h.addr()).unwrap();
        a.write_all(b"POST /hooks/github HTTP/1.1\r\nHost: 127.0.0.1\r\nX-GitHub-Ev").unwrap();
        let mut b = TcpStream::connect(h.addr()).unwrap();
        b.write_all(b"POST /hooks/github HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 500\r\n\r\n{\"half\":").unwrap();
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(h.github("push", "good-1", PUSH_MAIN), 200);
        // Both are closed by the receiver within a few timeouts, not held open.
        for s in [&mut a, &mut b] {
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let started = std::time::Instant::now();
            let mut sink = Vec::new();
            let _ = s.read_to_end(&mut sink);
            assert!(started.elapsed() < Duration::from_secs(4), "still open after {:?}", started.elapsed());
        }
        assert_eq!(h.github("push", "good-2", PUSH_MAIN), 200);
    }

    #[test]
    fn capture_writes_a_0600_file_only_when_enabled() {
        use std::os::unix::fs::PermissionsExt;
        let off = Harness::new(false);
        assert_eq!(off.github("push", "c0", PUSH_MAIN), 200);
        assert!(!off.db.parent().unwrap().join("hook-capture").exists());

        let on = Harness::new(true);
        assert_eq!(on.github("push", "c1", PUSH_MAIN), 200);
        assert_eq!(on.linear("c2", L_COMMENT), 200);
        assert_eq!(on.github("pull_request", "c3", PR), 200);
        let dir = on.db.parent().unwrap().join("hook-capture");
        assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
        let file = dir.join("github-push.json");
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), PUSH_MAIN);
        assert_eq!(std::fs::read_to_string(dir.join("linear-Comment.json")).unwrap(), L_COMMENT);
        assert!(dir.join("github-pull_request.json").exists());
        // An unverified delivery is never captured.
        assert_eq!(
            on.send("POST", "/hooks/github", &[("X-GitHub-Event", "evil"), ("X-GitHub-Delivery", "c4"), ("X-Hub-Signature-256", "sha256=00")], b"{}"),
            401
        );
        assert!(!dir.join("github-evil.json").exists());
        // A hostile event name is not a file name.
        assert_eq!(on.github("../../etc/x", "c5", "{}"), 200);
        assert!(dir.join("github-unknown.json").exists());
    }

    #[test]
    fn logs_and_rows_hold_no_payload_text_or_secret() {
        let h = Harness::new(true);
        let marker = "PAYLOAD-TEXT-MARKER";
        let body = PUSH_MAIN.replace("\"commits\": []", &format!("\"commits\": [], \"note\": \"{marker}\""));
        assert!(body.contains(marker));
        assert_eq!(h.github("push", "log-1", &body), 200);
        let sig = format!("sha256={}", sign(GH_SECRET, body.as_bytes()));
        assert_eq!(
            h.send(
                "POST",
                "/hooks/github",
                &[("X-GitHub-Event", "push"), ("X-GitHub-Delivery", "log-2"), ("X-Hub-Signature-256", "sha256=ab")],
                body.as_bytes()
            ),
            401
        );
        assert_eq!(
            h.send("POST", "/hooks/github", &[("X-GitHub-Event", "push"), ("X-GitHub-Delivery", "bad id!"), ("X-Hub-Signature-256", &sig)], body.as_bytes()),
            400
        );
        assert_eq!(h.linear("log-3", L_COMMENT), 200);
        let lines = h.log_lines();
        assert_eq!(lines.len(), 4);
        for l in &lines {
            assert!(l.starts_with("treadle daemon: hook "), "{l}");
            for bad in [marker, "gh-secret", "lin-secret", "sha256", sig.as_str(), "landovskis", "proj-1", "CLM-12"] {
                assert!(!l.contains(bad), "{l} holds {bad}");
            }
        }
        assert!(lines[2].contains(" ? -> "), "an unusable delivery id is logged as ?: {}", lines[2]);
        // The database holds ids, kinds and times only.
        let db = Connection::open(&h.db).unwrap();
        let mut dump = String::new();
        for table in ["wakeups", "deliveries", "hook_sources"] {
            let mut stmt = db.prepare(&format!("SELECT * FROM {table}")).unwrap();
            let n = stmt.column_count();
            let mut rows = stmt.query([]).unwrap();
            while let Some(r) = rows.next().unwrap() {
                for i in 0..n {
                    dump.push_str(&format!("{:?} ", r.get_ref(i).unwrap()));
                }
            }
        }
        for bad in [marker, "gh-secret", "lin-secret", "sha256"] {
            assert!(!dump.contains(bad), "the rows hold {bad}");
        }
    }

    #[test]
    fn start_listens_on_loopback_and_stop_frees_the_port() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("t.db");
        let cfg = HooksConfig {
            listen_port: 0,
            public_host: "hooks.example.com".to_string(),
            github_secret_file: "unused".into(),
            linear_secret_file: "unused".into(),
            linear_org: "org-1".to_string(),
            default_branch: "main".to_string(),
            silent_secs: 1800,
            capture: false,
        };
        let accept = Accept { repo: "a/b".to_string(), linear_projects: vec![], window: W };
        let secrets = Secrets { github: b"g".to_vec(), linear: b"l".to_vec() };
        let rx = start(&cfg, secrets, &db, Arc::new(Notify::new()), Arc::new(FakeClock(AtomicI64::new(NOW))), accept).unwrap();
        let addr = rx.addr;
        assert!(addr.ip().is_loopback() && addr.port() != 0);
        assert!(TcpStream::connect(addr).is_ok());
        rx.stop();
        assert!(TcpStream::connect_timeout(&addr, Duration::from_secs(1)).is_err());
    }

    #[test]
    fn the_secrets_are_redacted_in_debug() {
        let s = Secrets { github: b"topsecret".to_vec(), linear: b"alsosecret".to_vec() };
        let shown = format!("{s:?}");
        assert!(!shown.contains("secret") || shown.contains("redacted"));
        assert!(!shown.contains("topsecret") && !shown.contains("alsosecret"));
        let _ = Source::Github;
    }
}
