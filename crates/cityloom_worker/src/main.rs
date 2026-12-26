use std::process::ExitCode;

use cityloom_worker::Settings;
use tracing_subscriber::util::SubscriberInitExt;

#[tokio::main]
async fn main() -> ExitCode {
    cityloom_worker::logging::subscriber(std::env::var("RUST_LOG").ok().as_deref(), std::io::stdout).init();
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
