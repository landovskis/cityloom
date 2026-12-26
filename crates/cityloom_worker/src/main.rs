use std::process::ExitCode;

use cityloom_worker::Settings;
use tracing_subscriber::util::SubscriberInitExt;

#[tokio::main]
async fn main() -> ExitCode {
    let settings = Settings::from_lookup(&|k| std::env::var(k).ok());
    let rust_log = std::env::var("RUST_LOG").ok();
    cityloom_worker::logging::subscriber(rust_log.as_deref(), settings.temporal_address.as_ref(), std::io::stdout).init();
    match cityloom_worker::run(settings, cityloom_store::shutdown::signal()).await {
        Ok(()) => ExitCode::SUCCESS,
        // Not zero: Railway starts it again.
        Err(error) => {
            tracing::error!(%error, "cityloom_worker cannot go on");
            ExitCode::FAILURE
        }
    }
}
