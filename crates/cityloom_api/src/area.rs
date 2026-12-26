//! The streets of a place, made when first asked for and kept for good: `Areas` makes them from a `Source`, and remakes
//! them from their kept roads once the importer is newer. `AreaRepo` is the store they are kept in; `db/area.rs` is the
//! Postgres one.

use std::collections::{HashMap, HashSet};
use std::fmt::Display;
use std::fs;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use cityloom_streetmodel_builder::importer::import_whole;
use cityloom_streetmodel_builder::places::{HALF_M, Places, Position};
use cityloom_streetsmodel::{IMPORTER_VERSION, NetworkTile};
use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use time::macros::format_description;
use time::{Date, OffsetDateTime};
use tokio::sync::{Semaphore, watch};
use tokio::time::{Instant, timeout_at};

use crate::accounts::RepoError;
use crate::clock::Clock;

/// What is kept of an area.
pub struct Kept {
    /// The roads it was made from: gzipped OSM XML.
    pub osm: Vec<u8>,
    /// Its streets: a gzipped `NetworkTile` in JSON.
    pub tile: Vec<u8>,
    /// The version of the importer that made `tile`.
    pub importer: u32,
}

/// The areas, each found by its position and the date of its data.
#[async_trait]
pub trait AreaRepo: Send + Sync {
    /// None when the area is not kept.
    async fn find(&self, at: Position, data: Date) -> Result<Option<Kept>, RepoError>;

    /// Keeps the area. The first one kept wins: a later one changes nothing.
    async fn keep(&self, at: Position, data: Date, kept: &Kept, now: OffsetDateTime) -> Result<(), RepoError>;

    /// Replaces the tile of a kept area that an older importer made, and records `importer`. Otherwise, and when the
    /// area is not kept, nothing changes.
    async fn remake(&self, at: Position, data: Date, tile: &[u8], importer: u32) -> Result<(), RepoError>;
}

/// Why there is no answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum AreaError {
    #[error("the place is not covered")]
    NotCovered,
    #[error("there is no street in the area")]
    NoRoads,
    #[error("too many areas are being made")]
    Busy,
    #[error("the area took too long")]
    Timeout,
    /// The data of the date asked for is gone; `current` is the date of the data there is.
    #[error("the data of that date is gone")]
    DataGone { current: Date },
    #[error("the area is unavailable")]
    Unavailable,
}

/// The bounds on making areas.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// How many areas are imported at once.
    pub at_once: usize,
    /// How long an area waits for its turn to be imported.
    pub queue: Duration,
    /// How long one asker waits for an answer.
    pub whole: Duration,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits { at_once: 2, queue: Duration::from_secs(5), whole: Duration::from_secs(20) }
    }
}

/// A date of OpenStreetMap data as it is written, `YYYY-MM-DD`; none for any other text.
pub fn date(text: &str) -> Option<Date> {
    // the format holds four digits, two and two, but `time` also reads a sign before the year, and the database
    // refuses some of those years
    if !text.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    Date::parse(text, format_description!("[year]-[month]-[day]")).ok()
}

/// A folder of `places.json` and `cuts/`, as the build makes it: what new areas are made from.
pub struct Source {
    /// The date of its OpenStreetMap data.
    data: Date,
    /// The listed places that have a cut: those of a pre-built city have none.
    places: HashSet<Position>,
    cuts: PathBuf,
}

impl Source {
    /// Reads `places.json` and checks that `cuts/` is there; the cuts themselves are not read.
    pub fn open(folder: &Path) -> Result<Source, String> {
        let list = folder.join("places.json");
        let said = |reason: &dyn Display| format!("{}: {reason}", list.display());
        let json = fs::read(&list).map_err(|e| said(&e))?;
        let places: Places = serde_json::from_slice(&json).map_err(|e| said(&e))?;
        let data = date(&places.data).ok_or_else(|| said(&format_args!("\"{}\" is not a date", places.data)))?;
        let cuts = folder.join("cuts");
        if !cuts.is_dir() {
            return Err(format!("{}: not a folder", cuts.display()));
        }
        let places = places.places.iter().filter(|place| place.city.is_none()).filter_map(|place| Position::of(place.lat, place.lon)).collect();
        Ok(Source { data, places, cuts })
    }
}

/// Reads the OSM XML of a place's roads into its streets.
pub type Import = Arc<dyn Fn(&[u8]) -> Result<NetworkTile, String> + Send + Sync>;

/// The `Import` the server runs.
pub fn import_tile(osm: &[u8]) -> Result<NetworkTile, String> {
    import_whole(osm).map(|(network, frame)| NetworkTile { frame, network })
}

/// The streets of an area.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    /// A gzipped `NetworkTile` in JSON.
    pub tile: Vec<u8>,
    /// The date of the OpenStreetMap data it was made from.
    pub data: Date,
    /// The version of the importer that made it.
    pub importer: u32,
}

type Key = (Position, Date);
/// None until the job ends.
type Outcome = Option<Result<Answer, AreaError>>;

/// The areas: those kept, and the making of new ones.
pub struct Areas {
    repo: Arc<dyn AreaRepo>,
    source: Option<Source>,
    import: Import,
    limits: Limits,
    clock: Arc<dyn Clock>,
    /// The imports' turns, `limits.at_once` of them.
    turns: Arc<Semaphore>,
    /// The areas being made or remade, each with the channel its askers wait on. Never locked across an await.
    jobs: Mutex<HashMap<Key, watch::Sender<Outcome>>>,
}

impl Areas {
    pub fn new(repo: Arc<dyn AreaRepo>, source: Option<Source>, import: Import, limits: Limits, clock: Arc<dyn Clock>) -> Areas {
        Areas { repo, source, import, limits, clock, turns: Arc::new(Semaphore::new(limits.at_once)), jobs: Mutex::default() }
    }

    /// The streets of the area at `at`, made and kept if they are not yet. `data` is the date of the data they are to be
    /// made from; without one, the source's. A kept area is answered whatever the source now holds, and even without one.
    pub async fn get(self: &Arc<Self>, at: Position, data: Option<Date>) -> Result<Answer, AreaError> {
        let until = Instant::now() + self.limits.whole;
        let data = data.or_else(|| self.source.as_ref().map(|source| source.data)).ok_or(AreaError::Unavailable)?;
        let found = timeout_at(until, self.find(at, data)).await.map_err(|_| AreaError::Timeout)??;
        match found {
            Some(kept) if kept.importer >= IMPORTER_VERSION => Ok(answer(kept, data)),
            Some(old) => Ok(self.remade(at, answer(old, data), until).await),
            None => timeout_at(until, self.make_new(at, data)).await.unwrap_or(Err(AreaError::Timeout)),
        }
    }

    /// `old`, a kept area that an older importer made, remade from its kept roads; as it was if that fails or is not done
    /// by `until`. A remake that is late goes on.
    async fn remade(self: &Arc<Self>, at: Position, old: Answer, until: Instant) -> Answer {
        let job = self.join((at, old.data), None);
        let error = match timeout_at(until, outcome(job)).await {
            Ok(Ok(remade)) => return remade,
            Ok(Err(error)) => error,
            Err(_) => AreaError::Timeout,
        };
        tracing::warn!(?at, %error, "a kept area was not remade: it is answered as it was");
        old
    }

    /// An area that is not kept, which only the source's cut of a listed place makes.
    async fn make_new(self: &Arc<Self>, at: Position, data: Date) -> Result<Answer, AreaError> {
        let source = self.source.as_ref().ok_or(AreaError::Unavailable)?;
        if data != source.data {
            return Err(AreaError::DataGone { current: source.data });
        }
        if !source.places.contains(&at) {
            return Err(AreaError::NotCovered);
        }
        outcome(self.join((at, data), Some(source.cuts.join(at.file())))).await
    }

    async fn find(&self, at: Position, data: Date) -> Result<Option<Kept>, AreaError> {
        self.repo.find(at, data).await.map_err(|error| unavailable(at, &error))
    }

    /// The channel of the job that makes or remakes the area, which is started unless one runs. It is a task of its own:
    /// it goes on when its askers leave. `cut` holds the roads of an area that is not kept.
    fn join(self: &Arc<Self>, key: Key, cut: Option<PathBuf>) -> watch::Receiver<Outcome> {
        let mut jobs = self.jobs.lock().unwrap();
        if let Some(job) = jobs.get(&key) {
            return job.subscribe();
        }
        let (sender, receiver) = watch::channel(None);
        jobs.insert(key, sender);
        // released first: a runtime that is shutting down drops the task within `spawn`, and `Job` locks the map
        drop(jobs);
        tokio::spawn(Job { areas: self.clone(), key, outcome: None }.run(cut));
        receiver
    }

    async fn make(&self, (at, data): Key, cut: Option<PathBuf>) -> Result<Answer, AreaError> {
        // the store says what there is to do: an earlier job for this area may have ended since the asker looked
        let roads = match self.find(at, data).await? {
            Some(kept) if kept.importer >= IMPORTER_VERSION => return Ok(answer(kept, data)),
            Some(old) => Roads::Kept(old.osm),
            // no cut: the asker saw it kept, and nothing deletes an area
            None => Roads::Cut(cut.ok_or_else(|| unavailable(at, &"it is no longer in the store"))?),
        };
        let remaking = matches!(roads, Roads::Kept(_));
        let turn = tokio::time::timeout(self.limits.queue, self.turns.clone().acquire_owned())
            .await
            .map_err(|_| AreaError::Busy)?
            .map_err(|error| unavailable(at, &error))?;
        let import = self.import.clone();
        let mut made = tokio::task::spawn_blocking(move || {
            // held until the import ends, whoever still waits for it
            let _turn = turn;
            make_area(roads, at, &import)
        });
        let made = match tokio::time::timeout(self.limits.whole, &mut made).await {
            Ok(made) => made,
            // its askers have given up, and a hung one keeps its turn: without a line nothing would say why areas are busy
            Err(_) => {
                tracing::warn!(?at, "an area's import is taking longer than an asker waits");
                made.await
            }
        };
        // the outer error is a panic of the import
        let made = made.map_err(|error| unavailable(at, &error))?.map_err(|reason| unavailable(at, &reason))?;
        let made = made.ok_or(AreaError::NoRoads)?;
        let written =
            if remaking { self.repo.remake(at, data, &made.tile, made.importer).await } else { self.repo.keep(at, data, &made, self.clock.now()).await };
        written.map_err(|error| unavailable(at, &error))?;
        // read back: another server process may have kept or remade the area first, and then nothing was changed
        let stored = self.find(at, data).await?.ok_or_else(|| unavailable(at, &"it is not in the store once kept"))?;
        Ok(answer(stored, data))
    }
}

/// What a kept area answers.
fn answer(kept: Kept, data: Date) -> Answer {
    Answer { tile: kept.tile, data, importer: kept.importer }
}

/// What the job says when it ends.
async fn outcome(mut job: watch::Receiver<Outcome>) -> Result<Answer, AreaError> {
    // an error: the job panicked, and its channel closed with nothing said
    let outcome = job.wait_for(Option::is_some).await.ok().and_then(|outcome| outcome.clone());
    outcome.unwrap_or(Err(AreaError::Unavailable))
}

/// Where the roads of an area to be imported are.
enum Roads {
    /// The source's file of a new area: gzipped OSM XML.
    Cut(PathBuf),
    /// Those a kept area was made from, gzipped too.
    Kept(Vec<u8>),
}

/// A running job's place in the map, which it leaves however it ends: a panic included.
struct Job {
    areas: Arc<Areas>,
    key: Key,
    outcome: Outcome,
}

impl Job {
    async fn run(mut self, cut: Option<PathBuf>) {
        self.outcome = Some(self.areas.make(self.key, cut).await);
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        // out of the map first: whoever asks once the askers have heard starts anew
        let sender = self.areas.jobs.lock().unwrap().remove(&self.key);
        match (self.outcome.take(), sender) {
            (Some(outcome), Some(sender)) => drop(sender.send_replace(Some(outcome))),
            _ => tracing::error!(at = ?self.key.0, "the making of an area did not finish"),
        }
    }
}

/// Logs why the area at `at` could not be had; who asked is never logged.
fn unavailable(at: Position, why: &dyn Display) -> AreaError {
    tracing::error!(?at, %why, "an area is unavailable");
    AreaError::Unavailable
}

/// Imports the roads of an area: what is to be kept, or none when no street reaches the area's own box.
/// It blocks, for as long as the import takes.
fn make_area(roads: Roads, at: Position, import: &Import) -> Result<Option<Kept>, String> {
    let osm = match roads {
        Roads::Cut(cut) => fs::read(cut).map_err(|e| format!("its roads cannot be read: {e}"))?,
        Roads::Kept(osm) => osm,
    };
    let mut xml = Vec::new();
    GzDecoder::new(osm.as_slice()).read_to_end(&mut xml).map_err(|e| format!("its roads cannot be unzipped: {e}"))?;
    let tile = import(&xml)?;
    // the streets of the margin are kept with the area's, for the map around it, but make no area alone
    if tile.network.clip_to(&tile.frame, &at.frame(HALF_M)).roads.is_empty() {
        return Ok(None);
    }
    let json = serde_json::to_vec(&tile).map_err(|e| format!("its streets cannot be written: {e}"))?;
    let mut gzip = GzEncoder::new(Vec::new(), Compression::default());
    let tile = gzip.write_all(&json).and_then(|()| gzip.finish()).map_err(|e| format!("its streets cannot be zipped: {e}"))?;
    Ok(Some(Kept { osm, tile, importer: IMPORTER_VERSION }))
}

#[cfg(test)]
mod tests;
