use cityloom_worker::Settings;
use tracing_subscriber::EnvFilter;

/// What is logged when `RUST_LOG` is not set.
const DEFAULT_LOG_FILTER: &str = "info";

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt().with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| DEFAULT_LOG_FILTER.into())).init();
    let settings = Settings::from_lookup(&|k| std::env::var(k).ok());
    cityloom_worker::run(settings, cityloom_storage::shutdown::signal()).await
}
