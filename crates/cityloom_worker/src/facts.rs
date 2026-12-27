//! The transit facts of each unit: a tile of the metro areas of `CITIES`, computed after each weekly refresh of the
//! feeds, and a kept area, computed then and by an hourly catch-up. What the facts say is
//! `cityloom_transitmodel_builder`'s `aggregate.rs`.
//!
//! A kept area's position is never logged, nor the key its facts are kept under, which holds it.
use std::fmt;
use std::io::Read;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use cityloom_store::clock::Clock;
use cityloom_store::db::PgJobs;
use cityloom_store::facts::{FactsRepo, KeptFacts, area_key};
use cityloom_streetsmodel::{Frame, with_importer};
use cityloom_transitmodel::facts::FACTS_VERSION;
use cityloom_transitmodel::{Feed, TransitTile};
use cityloom_transitmodel_builder::TransitError;
use cityloom_transitmodel_builder::aggregate::{Schedule, Unit, unit_facts};
use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use sha2::{Digest, Sha256};
use time::OffsetDateTime;
use tokio::sync::Mutex;
use tokio::task::JoinHandle;

use crate::tiles::{Index, TileSite, city_folder};
use crate::transit::AfterRefresh;

/// The metro areas whose tiles have facts: those of Quebec's feeds, by the ids of `cities/`.
pub const CITIES: [&str; 7] = ["montreal", "quebec", "sherbrooke", "trois-rivieres", "saguenay", "drummondville", "ottawa-gatineau"];

/// The largest tile of a kept area that is unpacked.
const MAX_AREA_BYTES: u64 = 64 * 1024 * 1024;

/// What a run did with its units.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Report {
    /// Computed and kept.
    pub made: usize,
    /// Left alone, their stamp being the kept one.
    pub unchanged: usize,
    /// Computed, with no street and no junction to say anything of.
    pub empty: usize,
    pub failed: usize,
}

/// Why a unit failed: a kind only, since a cause may hold an area's position.
#[derive(Debug, Clone, Copy)]
enum Failure {
    Fetch(&'static str),
    Database,
    Unreadable,
    Panicked,
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Failure::Fetch(why) => why,
            Failure::Database => "the database failed",
            Failure::Unreadable => "it could not be read",
            Failure::Panicked => "the computation panicked",
        })
    }
}

enum Outcome {
    Made,
    Unchanged,
    Empty,
}

impl Report {
    fn count(&mut self, outcome: Outcome) {
        match outcome {
            Outcome::Made => self.made += 1,
            Outcome::Unchanged => self.unchanged += 1,
            Outcome::Empty => self.empty += 1,
        }
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Changes when the facts of a unit may: with their format, a feed's version or the unit's `data`.
fn stamp(schedules: &[Schedule], data: &str) -> String {
    let mut feeds: Vec<(&str, &str)> = schedules.iter().map(|s| (s.feed.as_str(), s.version.as_str())).collect();
    feeds.sort_unstable();
    let mut hashed = format!("{FACTS_VERSION}\n");
    for (feed, version) in feeds {
        hashed.push_str(&format!("{feed}:{version}\n"));
    }
    hashed.push_str(data);
    sha256_hex(hashed.as_bytes())
}

/// The facts of one unit as they are kept, and whether they say nothing. `bytes` is a `TransitTile` in JSON, gzipped
/// for a kept area. On a blocking thread: it is all computation.
async fn facts_of(bytes: Vec<u8>, gzipped: bool, core: Option<Frame>, schedules: Arc<[Schedule]>) -> Result<(Vec<u8>, bool), Failure> {
    tokio::task::spawn_blocking(move || {
        let json = if gzipped {
            let mut json = Vec::new();
            GzDecoder::new(&bytes[..]).take(MAX_AREA_BYTES + 1).read_to_end(&mut json).map_err(|_| Failure::Unreadable)?;
            if json.len() as u64 > MAX_AREA_BYTES {
                return Err(Failure::Unreadable);
            }
            json
        } else {
            bytes
        };
        let TransitTile { tile, bus_routes } = serde_json::from_slice(&json).map_err(|_| Failure::Unreadable)?;
        let facts = unit_facts(&Unit { network: &tile.network, bus_routes: &bus_routes, frame: tile.frame, core }, &schedules);
        let empty = facts.streets.is_empty() && facts.junctions.is_empty();
        let mut gzip = GzEncoder::new(Vec::new(), Compression::default());
        serde_json::to_writer(&mut gzip, &facts).map_err(|_| Failure::Unreadable)?;
        Ok((gzip.finish().map_err(|_| Failure::Unreadable)?, empty))
    })
    .await
    .map_err(|_| Failure::Panicked)?
}

/// One tile of a city's index. An empty one is not kept.
async fn compute_tile(
    site: &dyn TileSite,
    repo: &dyn FactsRepo,
    schedules: &Arc<[Schedule]>,
    city: &str,
    index: &Index,
    name: &str,
    now: OffsetDateTime,
) -> Result<Outcome, Failure> {
    let core = index.core(name).ok_or(Failure::Unreadable)?;
    let kept = repo.stamp(city, name).await.map_err(|_| Failure::Database)?;
    let listed = index.checksums.get(name).map(|sum| stamp(schedules, &with_importer(sum)));
    if listed.is_some() && listed == kept {
        return Ok(Outcome::Unchanged);
    }
    let bytes = match site.get(&format!("{}/{name}.json", city_folder(city))).await {
        Ok(Some(bytes)) => bytes,
        Ok(None) => return Err(Failure::Fetch("the site does not have it")),
        Err(_) => return Err(Failure::Fetch("it could not be fetched")),
    };
    // an index made before the checksums were has none: the file's own says whether it changed
    let stamp = match listed {
        Some(stamp) => stamp,
        None => self::stamp(schedules, &with_importer(&sha256_hex(&bytes))),
    };
    if kept.as_ref() == Some(&stamp) {
        return Ok(Outcome::Unchanged);
    }
    let (facts, empty) = facts_of(bytes, false, Some(core), schedules.clone()).await?;
    if empty {
        repo.remove_facts(city, name).await.map_err(|_| Failure::Database)?;
        return Ok(Outcome::Empty);
    }
    repo.keep_facts(city, name, &KeptFacts { stamp, facts }, now).await.map_err(|_| Failure::Database)?;
    Ok(Outcome::Made)
}

/// The facts of every tile of the cities of `CITIES` the site has.
pub async fn compute_tiles(site: &dyn TileSite, repo: &dyn FactsRepo, schedules: &Arc<[Schedule]>, now: OffsetDateTime) -> Report {
    let mut report = Report::default();
    for city in CITIES {
        let index = match site.get(&format!("{}/index.json", city_folder(city))).await {
            Ok(Some(json)) => serde_json::from_slice::<Index>(&json).map_err(|_| "it could not be read".to_string()),
            Ok(None) => {
                tracing::info!(area = city, "the site has no tiles of it");
                continue;
            }
            Err(e) => Err(e.to_string()),
        };
        let index = match index {
            Ok(index) => index,
            Err(why) => {
                report.failed += 1;
                tracing::warn!(area = city, %why, "the index of its tiles is unusable");
                continue;
            }
        };
        for name in &index.tiles {
            match compute_tile(site, repo, schedules, city, &index, name, now).await {
                Ok(outcome) => report.count(outcome),
                Err(why) => {
                    report.failed += 1;
                    tracing::warn!(area = city, tile = %name, %why, "the transit facts of a tile could not be computed");
                }
            }
        }
    }
    report
}

/// One kept area; None when it is gone. An empty one is kept, so that the catch-up does not take it up again.
async fn compute_area(
    repo: &dyn FactsRepo,
    schedules: &Arc<[Schedule]>,
    (lat_e4, lon_e4, date): (i32, i32, time::Date),
    now: OffsetDateTime,
) -> Result<Option<Outcome>, Failure> {
    let Some(bytes) = repo.area_tile(lat_e4, lon_e4, date).await.map_err(|_| Failure::Database)? else { return Ok(None) };
    let (area, tile) = (area_key(lat_e4, lon_e4), date.to_string());
    let stamp = stamp(schedules, &sha256_hex(&bytes));
    if repo.stamp(&area, &tile).await.map_err(|_| Failure::Database)?.as_ref() == Some(&stamp) {
        return Ok(Some(Outcome::Unchanged));
    }
    let (facts, empty) = facts_of(bytes, true, None, schedules.clone()).await?;
    repo.keep_facts(&area, &tile, &KeptFacts { stamp, facts }, now).await.map_err(|_| Failure::Database)?;
    Ok(Some(if empty { Outcome::Empty } else { Outcome::Made }))
}

/// The facts of the kept areas, or only of those that have none.
pub async fn compute_areas(repo: &dyn FactsRepo, schedules: &Arc<[Schedule]>, only_new: bool, now: OffsetDateTime) -> Report {
    let mut report = Report::default();
    let areas = match repo.areas(only_new).await {
        Ok(areas) => areas,
        Err(e) => {
            tracing::warn!(%e, "the areas could not be listed");
            report.failed += 1;
            return report;
        }
    };
    for unit in areas {
        match compute_area(repo, schedules, (unit.lat_e4, unit.lon_e4, unit.date), now).await {
            Ok(Some(outcome)) => report.count(outcome),
            Ok(None) => {}
            Err(why) => {
                report.failed += 1;
                tracing::warn!(area = "on demand", tile = %unit.date, %why, "the transit facts of an area could not be computed");
            }
        }
    }
    report
}

/// Where a run's schedules come from.
#[async_trait]
pub trait ScheduleSource: Send + Sync {
    async fn load(&self) -> Result<Vec<Schedule>, TransitError>;
}

/// The loaded schedule of each of `feeds` in the database.
pub struct KeptSchedules {
    pub store: Arc<PgJobs>,
    pub feeds: Vec<Feed>,
}

#[async_trait]
impl ScheduleSource for KeptSchedules {
    async fn load(&self) -> Result<Vec<Schedule>, TransitError> {
        self.store.schedules(&self.feeds).await
    }
}

/// The computing of facts as the worker runs it: one run at a time, so that the schedules, which are large, are held
/// once.
pub struct FactsJob {
    repo: Arc<dyn FactsRepo>,
    /// Without one (`SITE_URL` is unset) the tiles are left out.
    site: Option<Arc<dyn TileSite>>,
    schedules: Arc<dyn ScheduleSource>,
    running: Mutex<()>,
}

impl FactsJob {
    pub fn new(repo: Arc<dyn FactsRepo>, site: Option<Arc<dyn TileSite>>, schedules: Arc<dyn ScheduleSource>) -> FactsJob {
        FactsJob { repo, site, schedules, running: Mutex::new(()) }
    }

    async fn load(&self) -> Option<Arc<[Schedule]>> {
        match self.schedules.load().await {
            Ok(schedules) => Some(schedules.into()),
            Err(e) => {
                tracing::warn!(%e, "the schedules could not be read: no transit facts are computed");
                None
            }
        }
    }

    /// Computes the areas that have no facts, loading the schedules only when there is one.
    async fn new_areas(&self, now: OffsetDateTime) {
        let _running = self.running.lock().await;
        match self.repo.areas(true).await {
            Ok(areas) if areas.is_empty() => return,
            Ok(_) => {}
            Err(e) => return tracing::warn!(%e, "the areas could not be listed"),
        }
        let Some(schedules) = self.load().await else { return };
        log("new areas", compute_areas(self.repo.as_ref(), &schedules, true, now).await);
    }
}

fn log(units: &str, Report { made, unchanged, empty, failed }: Report) {
    tracing::info!(units, made, unchanged, empty, failed, "transit facts computed");
}

#[async_trait]
impl AfterRefresh for FactsJob {
    /// Computes every tile and every area: the feeds may have changed.
    async fn after_refresh(&self, now: OffsetDateTime) {
        let _running = self.running.lock().await;
        let Some(schedules) = self.load().await else { return };
        match &self.site {
            Some(site) => log("tiles", compute_tiles(site.as_ref(), self.repo.as_ref(), &schedules, now).await),
            None => tracing::warn!("SITE_URL is not set or is not an address: the transit facts of the metro tiles are not computed"),
        }
        log("areas", compute_areas(self.repo.as_ref(), &schedules, false, now).await);
    }
}

/// Once the database is ready (`ready`) and then hourly, computes the areas that have no facts yet.
pub fn spawn_new_areas(job: Arc<FactsJob>, clock: Arc<dyn Clock>, ready: Arc<AtomicBool>) -> JoinHandle<()> {
    tokio::spawn(async move {
        while !ready.load(Ordering::Acquire) {
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        let mut every_hour = tokio::time::interval(Duration::from_secs(3600));
        every_hour.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            every_hour.tick().await;
            job.new_areas(clock.now()).await;
        }
    })
}
