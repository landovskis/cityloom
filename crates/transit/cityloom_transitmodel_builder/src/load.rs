//! Loads a feed's schedule: its newest kept version, unless this loader or a newer one has loaded or refused it.
use cityloom_transitmodel::{Feed, TransitNetwork};
use time::OffsetDateTime;

use crate::gtfs::{self, GtfsError};
use crate::{LOADER_VERSION, TransitError, TransitRepo};

/// The most bytes of a refusal that are kept.
const REFUSAL_CAP: usize = 512;

/// Why a load failed. Only `Refused` is the feed's doing, and is kept; the rest are ours and are tried again.
#[derive(Debug, thiserror::Error)]
pub(crate) enum LoadError {
    #[error(transparent)]
    Repo(#[from] TransitError),
    #[error("the feed was refused: {0}")]
    Refused(GtfsError),
    #[error("our own disk failed")]
    Scratch,
    #[error("the loading task did not finish")]
    Task,
}

/// Whether a version was loaded; `false` when there was none to load. A refused one is recorded as such.
pub(crate) async fn load(repo: &dyn TransitRepo, feed: &Feed, now: OffsetDateTime) -> Result<bool, LoadError> {
    let Some(sha1) = repo.to_load(&feed.id, LOADER_VERSION).await? else {
        return Ok(false);
    };
    match read(repo, feed, &sha1, now).await {
        Ok(network) => repo.save_schedule(&feed.id, &sha1, LOADER_VERSION, now, &network).await?,
        Err(LoadError::Refused(reason)) => {
            repo.save_refusal(&feed.id, &sha1, LOADER_VERSION, now, &refusal_text(&reason.to_string())).await?;
            return Err(LoadError::Refused(reason));
        }
        Err(error) => return Err(error),
    }
    Ok(true)
}

/// The network of a kept version, its file written to a scratch directory that is removed on return.
async fn read(repo: &dyn TransitRepo, feed: &Feed, sha1: &str, now: OffsetDateTime) -> Result<TransitNetwork, LoadError> {
    let scratch = tempfile::tempdir().map_err(|error| {
        tracing::error!(feed = %feed.id, kind = ?error.kind(), "no scratch directory could be made");
        LoadError::Scratch
    })?;
    let zip = scratch.path().join("feed.zip");
    repo.read(&feed.id, sha1, &zip).await?;
    let (dir, feed, from) = (scratch.path().to_path_buf(), feed.clone(), now.date());
    let result = tokio::task::spawn_blocking(move || gtfs::transform(&zip, &dir, from, &feed)).await.map_err(|_| LoadError::Task)?;
    result.map_err(|error| match error {
        GtfsError::Scratch => LoadError::Scratch,
        refusal => LoadError::Refused(refusal),
    })
}

/// A refusal as it is kept: with no NUL, which Postgres takes in no text, and of at most [`REFUSAL_CAP`] bytes.
fn refusal_text(reason: &str) -> String {
    let mut text = reason.replace('\0', "");
    text.truncate(text.floor_char_boundary(REFUSAL_CAP));
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_is_kept_without_nul_and_cut_at_a_character() {
        assert_eq!(refusal_text("a\0b\0"), "ab");
        let at_the_cap = "x".repeat(REFUSAL_CAP);
        assert_eq!(refusal_text(&at_the_cap), at_the_cap);
        // The two bytes of the é would end past the cap.
        let split = format!("{}é and more", "x".repeat(REFUSAL_CAP - 1));
        assert_eq!(refusal_text(&split), "x".repeat(REFUSAL_CAP - 1));
    }
}
