use std::process::ExitCode;

use cityloom_worker::Settings;
use tracing_subscriber::EnvFilter;

/// What is logged when `RUST_LOG` is not set. The SDK's client and core are off: their failures are logged with the
/// server's address, and what matters of them is logged by the worker itself.
const DEFAULT_LOG_FILTER: &str = "info,temporalio_client=off,temporalio_sdk_core=off";

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt().with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| DEFAULT_LOG_FILTER.into())).init();
    let settings = Settings::from_lookup(&|k| std::env::var(k).ok());
    match cityloom_worker::run(settings, cityloom_store::shutdown::signal()).await {
        Ok(()) => ExitCode::SUCCESS,
        // Not zero: Railway starts it again.
        Err(error) => {
            tracing::error!(%error, "cityloom_worker cannot go on");
            ExitCode::FAILURE
        }
    }
}
