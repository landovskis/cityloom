//! What the program logs. `RUST_LOG` says how much (`info` without it); it cannot bring back an event that may carry
//! the Temporal server's address, which the SDK's client, its core and the transport put in theirs.

use tracing::{Metadata, Subscriber};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::filter::filter_fn;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::layer::SubscriberExt;

/// The program's log, filtered by `rust_log` (the value of `RUST_LOG`).
pub fn subscriber<W>(rust_log: Option<&str>, writer: W) -> impl Subscriber + Send + Sync
where
    W: for<'w> MakeWriter<'w> + Send + Sync + 'static,
{
    let filter = rust_log.and_then(|value| EnvFilter::try_new(value).ok()).unwrap_or_else(|| EnvFilter::new("info"));
    tracing_subscriber::registry().with(filter).with(filter_fn(may_be_logged)).with(tracing_subscriber::fmt::layer().with_writer(writer))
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
        tracing::subscriber::with_default(subscriber(rust_log, move || writer.clone()), || {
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

    #[test]
    fn rust_log_still_narrows() {
        let log = logged(Some("cityloom_worker=info"));
        assert!(log.contains("our own") && !log.contains("Failing workflow"), "{log}");
    }
}
