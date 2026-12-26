//! What the program logs. `RUST_LOG` says how much (`info` without it); it cannot bring back the Temporal server's
//! address. The SDK's client, its core and the transport put it in their events: most are left out, and whatever is
//! written has its addresses taken out, since the core also copies a transport error's words into a workflow's failure.

use std::io::{self, Write};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddrV4, SocketAddrV6};
use std::sync::Arc;

use tracing::{Metadata, Subscriber};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::filter::filter_fn;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::layer::SubscriberExt;

/// The program's log, filtered by `rust_log` (the value of `RUST_LOG`). `address` is the Temporal server's, whose host
/// may be a name. No colours: their codes would run into the addresses.
pub fn subscriber<W>(rust_log: Option<&str>, address: Option<&url::Url>, writer: W) -> impl Subscriber + Send + Sync
where
    W: for<'w> MakeWriter<'w> + Send + Sync + 'static,
{
    let filter = rust_log.and_then(|value| EnvFilter::try_new(value).ok()).unwrap_or_else(|| EnvFilter::new("info"));
    let host = address.and_then(url::Url::host_str).map(Arc::from);
    let lines = tracing_subscriber::fmt::layer().with_ansi(false).with_writer(Redacting { inner: writer, host });
    tracing_subscriber::registry().with(filter).with(filter_fn(may_be_logged)).with(lines)
}

const REDACTED: &str = "[address]";

/// A writer, or the maker of one, that redacts what it is given. The `fmt` layer writes each event, its spans and
/// fields included, in one call.
struct Redacting<W> {
    inner: W,
    host: Option<Arc<str>>,
}

impl<'w, W: MakeWriter<'w>> MakeWriter<'w> for Redacting<W> {
    type Writer = Redacting<W::Writer>;

    fn make_writer(&'w self) -> Self::Writer {
        Redacting { inner: self.inner.make_writer(), host: self.host.clone() }
    }
}

impl<W: Write> Write for Redacting<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.inner.write_all(redact(&String::from_utf8_lossy(bytes), self.host.as_deref()).as_bytes())?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

/// `text` with every IP address, and `host`, replaced.
fn redact(text: &str, host: Option<&str>) -> String {
    let text = match host {
        Some(host) => redact_host(text, host),
        None => text.to_string(),
    };
    let in_address = |c: char| c.is_ascii_hexdigit() || matches!(c, '.' | ':' | '[' | ']' | '%');
    let mut redacted = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(start) = rest.find(in_address) {
        // After a `%` comes a zone's name, of any letters.
        let mut zone = false;
        let end = rest[start..]
            .find(|c: char| {
                zone |= c == '%';
                !(in_address(c) || zone && c.is_alphanumeric())
            })
            .map_or(rest.len(), |length| start + length);
        let run = &rest[start..end];
        let alone = !in_word(rest[..start].chars().next_back()) && !in_word(rest[end..].chars().next());
        redacted.push_str(&rest[..start]);
        match address_in(run, alone) {
            Some((from, to)) => {
                redacted.push_str(&run[..from]);
                redacted.push_str(REDACTED);
                redacted.push_str(&run[to..]);
            }
            None => redacted.push_str(run),
        }
        rest = &rest[end..];
    }
    redacted.push_str(rest);
    redacted
}

fn in_word(c: Option<char>) -> bool {
    c.is_some_and(|c| c.is_alphanumeric() || c == '_')
}

/// `text` with the server's name replaced where it is not part of a longer one: a name as short as `temporal` is in
/// the names of the SDK's crates.
fn redact_host(text: &str, host: &str) -> String {
    let (lower, host) = (text.to_ascii_lowercase(), host.to_ascii_lowercase());
    let in_name = |c: Option<char>| in_word(c) || c == Some('-');
    let mut redacted = String::with_capacity(text.len());
    let mut copied = 0;
    for (start, found) in lower.match_indices(&host) {
        let end = start + found.len();
        if !in_name(text[..start].chars().next_back()) && !in_name(text[end..].chars().next()) {
            redacted.push_str(&text[copied..start]);
            redacted.push_str(REDACTED);
            copied = end;
        }
    }
    redacted.push_str(&text[copied..]);
    redacted
}

/// Where in `run` an address is, the longest first: what is around it is punctuation, or words before or after a `:`
/// or `.`. An IPv6 address without a port is taken for one only when it is the whole run, stands `alone` and has a
/// digit: `de::add` in a Rust path is one too.
fn address_in(run: &str, alone: bool) -> Option<(usize, usize)> {
    let punctuation = |c: char| matches!(c, '.' | ':' | '[' | ']' | '%');
    let leading = run.len() - run.trim_start_matches(punctuation).len();
    let trailing = run.len() - run.trim_end_matches(punctuation).len();
    let separators = || run.match_indices([':', '.']).map(|(at, _)| at);
    let starts = (0..=leading).chain(separators().map(|at| at + 1).filter(|&from| from > leading));
    let ends = || (run.len() - trailing..=run.len()).rev().chain(separators().rev().filter(|&to| to < run.len() - trailing));
    let is_address = |from: usize, to: usize| {
        let whole = from <= leading && to >= run.len() - trailing;
        let text = &run[from..to];
        // The standard library reads a zone only as a number.
        let text = match text.split_once('%') {
            Some((before, after)) => format!("{before}{}", &after[after.find(']').unwrap_or(after.len())..]),
            None => text.to_string(),
        };
        text.parse::<SocketAddrV4>().is_ok()
            || text.parse::<Ipv4Addr>().is_ok()
            || text.parse::<SocketAddrV6>().is_ok()
            || (whole && alone && text.contains(|c: char| c.is_ascii_digit()) && text.parse::<Ipv6Addr>().is_ok())
    };
    starts.flat_map(|from| ends().map(move |to| (from, to))).find(|&(from, to)| from < to && is_address(from, to))
}

/// A list of what may be logged, not of what may not: a dependency that is new here is silent until it is looked at.
/// Read in the sources of the SDK's crates at 1.4.0 and its core at 0.13.0; an upgrade has to read them again.
fn may_be_logged(metadata: &Metadata<'_>) -> bool {
    let target = metadata.target();
    match target {
        // Why a workflow task fails, non-determinism among them.
        "temporalio_sdk_core::worker::workflow::managed_run" => true,
        // The same; its events about calls to the server have them in `error`.
        "temporalio_sdk_core::worker::workflow" => metadata.fields().field("error").is_none(),
        _ => {
            let krate = target.split("::").next().unwrap_or(target);
            krate.starts_with("cityloom_") || matches!(krate, "sqlx" | "temporalio_sdk" | "temporalio_workflow" | "temporalio_common")
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::sync::{Arc, Mutex};

    use super::*;

    #[derive(Clone, Default)]
    struct Captured(Arc<Mutex<Vec<u8>>>);

    impl Write for Captured {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// What is written of the events the SDK's crates make, with their targets, fields and words.
    fn logged(rust_log: Option<&str>) -> String {
        let captured = Captured::default();
        let writer = captured.clone();
        tracing::subscriber::with_default(subscriber(rust_log, None, move || writer.clone()), || {
            let address = "10.1.2.3:7233";
            // Each of these carries what the server or the transport said.
            tracing::warn!(target: "temporalio_client::retry", error = %address, "gRPC call retried");
            tracing::warn!(target: "temporalio_sdk_core::worker::heartbeat", error = %address, "heartbeat");
            tracing::warn!(target: "temporalio_sdk_core::pollers", error = %address, "polling");
            tracing::warn!(target: "temporalio_sdk_core::worker", "shutdown_worker rpc errored: {address}");
            tracing::warn!(target: "temporalio_sdk_core::worker::workflow", error = %address, "Error while completing workflow activation");
            tracing::error!(target: "temporalio_sdk_core::worker::workflow::workflow_stream", "must shut down {address}");
            tracing::debug!(target: "hyper_util::client::legacy::connect::http", "connecting to {address}");
            tracing::debug!(target: "tonic::transport", "connecting to {address}");
            // These say why a job does not get done.
            tracing::warn!(target: "temporalio_sdk_core::worker::workflow::managed_run", "Failing workflow due to nondeterminism error");
            tracing::warn!(target: "temporalio_sdk_core::worker::workflow", run_id = "r", failure = "f", "Failing workflow task");
            tracing::warn!(target: "temporalio_sdk::workflow_future", "Workflow task failed for r");
            tracing::info!(target: "cityloom_worker", "our own");
        });
        String::from_utf8(captured.0.lock().unwrap().clone()).unwrap()
    }

    #[test]
    fn whatever_rust_log_says_no_address_is_logged_and_a_failing_workflow_is() {
        let everything = "trace,temporalio_client=trace,temporalio_client::retry=trace,temporalio_sdk_core::worker::heartbeat=trace";
        for rust_log in [None, Some("info"), Some("debug"), Some(everything), Some("not=a=filter")] {
            let log = logged(rust_log);
            assert!(!log.contains("10.1.2.3"), "{rust_log:?}:\n{log}");
            for said in ["nondeterminism error", "Failing workflow task", "Workflow task failed for r", "our own"] {
                assert!(log.contains(said), "{rust_log:?} lost {said:?}:\n{log}");
            }
        }
    }

    /// What the core puts in a failure when a history fetch fails: a `tonic::Status`'s `Debug`, its source and all.
    const FETCH_FAILED: &str = concat!(
        r#"Fetching history failed: Status { code: Unavailable, message: "tcp connect error", source: Some("#,
        r#"tonic::transport::Error(Transport, ConnectError(ConnectError("tcp connect error", 10.1.2.3:7233, "#,
        r#"Os { code: 61, kind: ConnectionRefused, message: "Connection refused" })))) } [fd12::9:1]:7233 "#,
        r#"temporal.example.internal:7233 dial tcp 10.1.2.3: refused (fd12::9:1)"#
    );

    #[derive(Debug)]
    #[allow(dead_code)] // Read by `Debug`.
    struct Failure {
        message: String,
    }

    #[test]
    fn an_address_inside_an_allowed_events_words_is_taken_out() {
        let address = url::Url::parse("http://temporal.example.internal:7233").unwrap();
        for rust_log in [None, Some("trace"), Some("[job]=trace"), Some("info,[job{id}]=trace")] {
            let captured = Captured::default();
            let writer = captured.clone();
            tracing::subscriber::with_default(subscriber(rust_log, Some(&address), move || writer.clone()), || {
                let span = tracing::info_span!(target: "cityloom_worker", "job", id = 1, from = FETCH_FAILED);
                let _inside = span.enter();
                let failure = Failure { message: FETCH_FAILED.into() };
                tracing::warn!(target: "temporalio_sdk_core::worker::workflow", run_id = "r", failure = ?failure, "Failing workflow task");
                tracing::warn!(target: "temporalio_sdk_core::worker::workflow", failure = ?failure, "Failing legacy query request");
                tracing::debug!(target: "temporalio_sdk_core::worker::workflow::managed_run", reason = %FETCH_FAILED, "Eviction requested");
                tracing::warn!(target: "temporalio_sdk::workflow_future", "Workflow task failed: {FETCH_FAILED}");
                tracing::error!(target: "temporalio_sdk_core::worker::workflow::workflow_stream", "{FETCH_FAILED}");
            });
            let log = String::from_utf8(captured.0.lock().unwrap().clone()).unwrap();
            for address in ["10.1.2.3", "fd12::9:1", "temporal.example.internal"] {
                assert!(!log.contains(address), "{rust_log:?}:\n{log}");
            }
            // The failure is still reported, with what it was.
            for said in ["Failing workflow task", "Failing legacy query request", "Fetching history failed", "Unavailable", "Connection refused"] {
                assert!(log.contains(said), "{rust_log:?} lost {said:?}:\n{log}");
            }
        }
    }

    #[test]
    fn only_addresses_are_taken_out() {
        for kept in [
            "2026-12-26T17:12:12.022133Z  WARN temporalio_sdk_core::worker::workflow::managed_run: at 17:12:12",
            "run 01a2b357-ce8f-73d4-9db0-66cf37f7b227 of version 1.4.0, step 3:4, de::add, Vec<u8>::new, ::1x",
        ] {
            assert_eq!(redact(kept, None), kept);
        }
        for (text, said) in [
            ("at 127.0.0.1:7233.", "at [address]."),
            ("(\"x\", 10.0.0.7, Os)", "(\"x\", [address], Os)"),
            ("dial [::1]:7233: no", "dial [address]: no"),
            ("http://[fd12::9:1]:7233/", "http://[address]/"),
            ("to ::ffff:10.0.0.7 and fe80::1.", "to [address] and [address]."),
            ("é 10.0.0.7 é", "é [address] é"),
        ] {
            assert_eq!(redact(text, None), said, "{text}");
        }
        assert_eq!(redact("to db.internal now", Some("db.internal")), "to [address] now");
        for (text, said) in [
            ("source:10.0.0.7", "source:[address]"),
            ("face:10.0.0.7:7233:dead", "face:[address]:dead"),
            ("on fe80::1%en0 and [fe80::1%en0]:7233.", "on [address] and [address]."),
        ] {
            assert_eq!(redact(text, None), said, "{text}");
        }
        // A short host name is only itself.
        assert_eq!(redact("temporalio_sdk to Temporal:7233, temporal-ui", Some("temporal")), "temporalio_sdk to [address]:7233, temporal-ui");
    }

    #[test]
    fn rust_log_still_narrows() {
        let log = logged(Some("cityloom_worker=info"));
        assert!(log.contains("our own") && !log.contains("Failing workflow"), "{log}");
    }
}
