use base64::Engine;
use cityloom_server::config::{AccountSide, Config};
use zeroize::Zeroizing;

fn fail(code: i32, message: impl std::fmt::Display) -> ! {
    eprintln!("{message}");
    std::process::exit(code)
}

/// What is logged when `RUST_LOG` is not set. The importer's crates are off: they warn and report errors by the dozen
/// on ordinary data, and a failed import is logged by `area`.
const DEFAULT_LOG_FILTER: &str = "info,osm2streets=off,streets_reader=off";

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt().with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| DEFAULT_LOG_FILTER.into())).init();
    let config = Config::from_lookup(&|k| std::env::var(k).ok()).unwrap_or_else(|e| fail(2, e));
    let Some(command) = std::env::args().nth(1) else {
        if let Err(e) = cityloom_server::run(config).await {
            fail(1, format!("the server stopped: {e}"));
        }
        return;
    };
    // `cityloom_server rewrap` or `cityloom_server rehash`: they need the account side, and so its variables.
    let account = match &config.account {
        AccountSide::On(account) => account,
        AccountSide::Off(reason) => fail(2, reason),
    };
    // The lookup key the data was hashed with, for `rehash`; `LOOKUP_KEY` is the new one.
    let old_lookup_key = match std::env::var("OLD_LOOKUP_KEY") {
        Err(_) => None,
        Ok(text) => {
            let bytes = Zeroizing::new(base64::engine::general_purpose::STANDARD.decode(text.trim()).unwrap_or_default());
            let Ok(key) = <[u8; 32]>::try_from(&bytes[..]) else { fail(2, "OLD_LOOKUP_KEY is not valid") };
            Some(Zeroizing::new(key))
        }
    };
    match cityloom_server::commands::run(&command, account, old_lookup_key).await {
        Ok(done) => println!("{done}"),
        Err(e) => fail(1, e),
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::sync::{Arc, Mutex};

    use super::*;

    #[derive(Clone, Default)]
    struct Sink(Arc<Mutex<Vec<u8>>>);

    impl Write for Sink {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn by_default_the_importers_crates_are_silent_and_our_own_failures_are_logged() {
        let sink = Sink::default();
        let written = sink.clone();
        let subscriber = tracing_subscriber::fmt().with_env_filter(DEFAULT_LOG_FILTER).with_writer(move || written.clone()).finish();
        tracing::subscriber::with_default(subscriber, || {
            tracing::error!(target: "osm2streets::geometry", "of the importer");
            tracing::warn!(target: "streets_reader::split_ways", "of the reader");
            tracing::error!(target: "cityloom_server::area", "an area is unavailable");
            tracing::info!(target: "cityloom_server::app", "request");
        });
        let log = String::from_utf8(sink.0.lock().unwrap().clone()).unwrap();
        assert!(!log.contains("of the importer") && !log.contains("of the reader"), "{log}");
        assert!(log.contains("an area is unavailable") && log.contains("request"), "{log}");
    }
}
