//! The transit facts the worker computes, against a fake site and a store in memory. What the facts say of a unit is
//! tested in `cityloom_transitmodel_builder`.
use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use cityloom_storage::accounts::RepoError;
use cityloom_storage::clock::FixedClock;
use cityloom_storage::facts::{AreaUnit, FactsRepo, KeptFacts, area_key};
use cityloom_streetsmodel::{
    Control, Direction, Edge, Frame, Junction, Lane, LaneKind, Network, NetworkTile, NodeId, NodeRef, Point, Provenance, Road, RoadId, RoadType, WayRef, Zone,
};
use cityloom_transitmodel::{
    Agency, BusRoutes, FACTS_VERSION, Period, Route, SampledDates, Season, ServiceDay, ServicePattern, Stop, TransitNetwork, TransitTile, Trip, UnitFacts,
    Weekly,
};
use cityloom_transitmodel_builder::TransitError;
use cityloom_transitmodel_builder::aggregate::Schedule;
use cityloom_worker::facts::{CITIES, FactsJob, Report, ScheduleSource, compute_areas, compute_tiles, spawn_new_areas};
use cityloom_worker::tiles::{TileSite, city_folder};
use cityloom_worker::transit::AfterRefresh;
use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use sha2::{Digest, Sha256};
use time::macros::{date, datetime};
use time::{Date, OffsetDateTime};

const FRAME: Frame = Frame { south: 45.5, west: -73.6, north: 45.52, east: -73.57 };
const NOW: OffsetDateTime = datetime!(2026-12-28 09:00 UTC);
const INDEX: &str = "data/metro-quebec/index.json";
const TILE: &str = "data/metro-quebec/0_0.json";

/// A tile with one two-way street of 400 m, from (0, 200) to (400, 200).
fn tile_bytes() -> Vec<u8> {
    let lane = Lane {
        kind: LaneKind::Driving,
        direction: Direction::Both,
        width_m: 3.0,
        buffer_type: None,
        windows: vec![],
        ways: vec![],
        tracks: vec![],
        shape: vec![],
    };
    let junction = |id: u32, x: f64| Junction {
        id: NodeId(id),
        provenance: Provenance::of_nodes([NodeRef::new(i64::from(id) * 100)]),
        position: Point::new(x, 200.0),
        junction: false,
        control: Control::None,
    };
    let road = Road {
        edge: Edge { id: RoadId(1), from: NodeId(1), to: NodeId(2) },
        provenance: Provenance::of_ways([WayRef::new(101)]),
        against: Vec::new(),
        name: "Rue 1".into(),
        road_type: RoadType::Local,
        zones: vec![Zone::whole(vec![lane])],
        points: vec![Point::new(0.0, 200.0), Point::new(400.0, 200.0)],
    };
    let network = Network { junctions: vec![junction(1, 0.0), junction(2, 400.0)], roads: vec![road], ..Network::default() };
    serde_json::to_vec(&TransitTile { tile: NetworkTile { frame: FRAME, network }, bus_routes: BusRoutes::default() }).unwrap()
}

/// A file's checksum as `index.json` has it.
fn sum(bytes: &[u8]) -> String {
    Sha256::digest(bytes)[..8].iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The index of a grid whose tile 0_0 holds the street and whose tile 9_9 is elsewhere.
fn index(tiles: &[(&str, &str)]) -> Vec<u8> {
    let names: Vec<String> = tiles.iter().map(|(name, _)| format!("\"{name}\"")).collect();
    let sums: Vec<String> = tiles.iter().map(|(name, sum)| format!("\"{name}\":\"{sum}\"")).collect();
    format!(r#"{{"lon0":-73.6,"lat0":45.5,"dlon":0.03,"dlat":0.02,"tiles":[{}],"checksums":{{{}}}}}"#, names.join(","), sums.join(",")).into_bytes()
}

/// A feed whose route 10 runs along the street.
fn schedule(version: &str) -> Schedule {
    let at = |x: f64| {
        let [lon, lat] = FRAME.lon_lat(x, 200.0);
        (lat, lon)
    };
    let stop = |id: &str, x: f64| {
        let (lat, lon) = at(x);
        Stop { id: id.into(), name: format!("Stop {id}"), lat, lon }
    };
    let weekly = Weekly { days: [true, true, true, true, true, false, false], start: date!(2026 - 01 - 01), end: date!(2026 - 12 - 31) };
    let pattern = ServicePattern {
        id: "10:0:0".into(),
        direction: 0,
        stops: vec!["a".into(), "c".into()],
        shape: [at(0.0), at(400.0)].into_iter().collect(),
        departures: vec![std::array::from_fn(|p| u32::from(Period::ALL[p] == Period::ALL[0]))],
        timings: vec![vec![Some((0, 0)), Some((60, 60))]],
        service_days: vec![ServiceDay {
            service_id: "wk".into(),
            weekly: Some(weekly),
            added: Arc::from([]),
            removed: Arc::from([]),
            trips: vec![Trip { id: "t".into(), start: 7 * 3600, timing: 0, headways: Vec::new() }],
        }],
    };
    Schedule {
        feed: "f-one".into(),
        version: version.into(),
        fetched: date!(2026 - 12 - 21),
        network: TransitNetwork {
            feeds: Vec::new(),
            agencies: vec![Agency { id: "ag".into(), name: "Agency".into() }],
            routes: vec![Route {
                id: "10".into(),
                agency_id: "ag".into(),
                short_name: "10".into(),
                long_name: "Ten".into(),
                route_type: 3,
                patterns: vec![pattern],
            }],
            stops: vec![stop("a", 0.0), stop("c", 400.0)],
            seasons: vec![Season {
                start: date!(2026 - 01 - 01),
                end: date!(2026 - 12 - 31),
                dates: SampledDates { weekday: Some(date!(2026 - 01 - 07)), saturday: None, sunday: None },
            }],
        },
    }
}

fn schedules(version: &str) -> Arc<[Schedule]> {
    Arc::from([schedule(version)])
}

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut gzip = GzEncoder::new(Vec::new(), Compression::default());
    gzip.write_all(bytes).unwrap();
    gzip.finish().unwrap()
}

fn unpacked(kept: &KeptFacts) -> UnitFacts {
    let mut json = Vec::new();
    GzDecoder::new(&kept.facts[..]).read_to_end(&mut json).unwrap();
    serde_json::from_slice(&json).unwrap()
}

/// A site of fixed files, which notes what it was asked for. A path it does not hold is a 404.
#[derive(Default)]
struct Site {
    files: Mutex<HashMap<String, Result<Vec<u8>, TransitError>>>,
    asked: Mutex<Vec<String>>,
}

impl Site {
    fn with(files: &[(&str, Vec<u8>)]) -> Site {
        let site = Site::default();
        for (path, bytes) in files {
            site.put(path, Ok(bytes.clone()));
        }
        site
    }

    /// Quebec's index naming tile 0_0, and that tile.
    fn quebec() -> Site {
        Site::with(&[(INDEX, index(&[("0_0", &sum(&tile_bytes()))])), (TILE, tile_bytes())])
    }

    fn put(&self, path: &str, answer: Result<Vec<u8>, TransitError>) {
        self.files.lock().unwrap().insert(path.into(), answer);
    }

    fn tiles_asked(&self) -> usize {
        self.asked.lock().unwrap().iter().filter(|path| !path.ends_with("index.json")).count()
    }
}

#[async_trait]
impl TileSite for Site {
    async fn get(&self, path: &str) -> Result<Option<Vec<u8>>, TransitError> {
        self.asked.lock().unwrap().push(path.into());
        self.files.lock().unwrap().get(path).cloned().transpose()
    }
}

/// Facts by area and tile, and the kept areas with their tiles.
#[derive(Default)]
struct Memory {
    facts: Mutex<BTreeMap<(String, String), (String, u32, Vec<u8>)>>,
    areas: Mutex<BTreeMap<(i32, i32, Date), Vec<u8>>>,
    /// The latitudes of the areas whose tile the database fails to read.
    broken: Mutex<Vec<i32>>,
    /// Whether the database fails to say if any facts are old.
    versions_unreadable: AtomicBool,
}

impl Memory {
    fn add_area(&self, lat_e4: i32, tile: Vec<u8>) {
        self.areas.lock().unwrap().insert((lat_e4, -735_900, date!(2026 - 12 - 01)), tile);
    }

    fn kept(&self, area: &str, tile: &str) -> Option<KeptFacts> {
        self.facts.lock().unwrap().get(&(area.into(), tile.into())).map(|(stamp, version, facts)| KeptFacts {
            stamp: stamp.clone(),
            version: *version,
            facts: facts.clone(),
        })
    }

    fn units(&self) -> usize {
        self.facts.lock().unwrap().len()
    }
}

#[async_trait]
impl FactsRepo for Memory {
    async fn facts(&self, area: &str, tile: &str) -> Result<Option<KeptFacts>, RepoError> {
        Ok(self.kept(area, tile))
    }
    async fn stamp(&self, area: &str, tile: &str) -> Result<Option<String>, RepoError> {
        Ok(self.kept(area, tile).map(|kept| kept.stamp))
    }
    async fn keep_facts(&self, area: &str, tile: &str, kept: &KeptFacts, _: OffsetDateTime) -> Result<(), RepoError> {
        self.facts.lock().unwrap().insert((area.into(), tile.into()), (kept.stamp.clone(), kept.version, kept.facts.clone()));
        Ok(())
    }
    async fn remove_facts(&self, area: &str, tile: &str) -> Result<(), RepoError> {
        self.facts.lock().unwrap().remove(&(area.into(), tile.into()));
        Ok(())
    }
    async fn has_older(&self, version: u32) -> Result<bool, RepoError> {
        if self.versions_unreadable.load(Ordering::SeqCst) {
            return Err(RepoError::Unavailable);
        }
        Ok(self.facts.lock().unwrap().values().any(|(_, kept, _)| *kept < version))
    }
    async fn areas(&self, only_without_facts: bool) -> Result<Vec<AreaUnit>, RepoError> {
        let facts = self.facts.lock().unwrap();
        Ok(self
            .areas
            .lock()
            .unwrap()
            .keys()
            .filter(|(lat, lon, date)| !only_without_facts || !facts.contains_key(&(area_key(*lat, *lon), date.to_string())))
            .map(|&(lat_e4, lon_e4, date)| AreaUnit { lat_e4, lon_e4, date })
            .collect())
    }
    async fn area_tile(&self, lat_e4: i32, lon_e4: i32, date: Date) -> Result<Option<Vec<u8>>, RepoError> {
        if self.broken.lock().unwrap().contains(&lat_e4) {
            return Err(RepoError::Unavailable);
        }
        Ok(self.areas.lock().unwrap().get(&(lat_e4, lon_e4, date)).cloned())
    }
}

fn report(made: usize, unchanged: usize, empty: usize, failed: usize) -> Report {
    Report { made, unchanged, empty, failed }
}

#[tokio::test]
async fn a_tile_a_feed_reaches_is_stored() {
    let (site, repo) = (Site::quebec(), Memory::default());
    assert_eq!(compute_tiles(&site, &repo, &schedules("v1"), NOW).await, report(1, 0, 0, 0));
    let facts = unpacked(&repo.kept("quebec", "0_0").expect("stored"));
    assert_eq!(facts.sources[0].feed, "f-one");
    assert_eq!(facts.streets[0].routes[0].id, "10");
}

#[tokio::test]
async fn an_unchanged_stamp_is_not_recomputed() {
    let (site, repo) = (Site::quebec(), Memory::default());
    compute_tiles(&site, &repo, &schedules("v1"), NOW).await;
    let first = repo.kept("quebec", "0_0").unwrap().stamp;
    assert_eq!(first.len(), 64, "a hex SHA-256: {first}");

    assert_eq!(compute_tiles(&site, &repo, &schedules("v1"), NOW).await, report(0, 1, 0, 0));
    assert_eq!(site.tiles_asked(), 1, "the unchanged tile is not fetched again");

    assert_eq!(compute_tiles(&site, &repo, &schedules("v2"), NOW).await, report(1, 0, 0, 0), "a new version of a feed");
    let second = repo.kept("quebec", "0_0").unwrap().stamp;
    assert_ne!(first, second);

    let mut changed = tile_bytes();
    changed.push(b' ');
    site.put(INDEX, Ok(index(&[("0_0", &sum(&changed))])));
    site.put(TILE, Ok(changed));
    assert_eq!(compute_tiles(&site, &repo, &schedules("v2"), NOW).await, report(1, 0, 0, 0), "a changed tile");
    assert_ne!(repo.kept("quebec", "0_0").unwrap().stamp, second);
}

#[tokio::test]
async fn a_tile_no_feed_reaches_is_not_stored() {
    // Tile 9_9's core is far from the street, so it owns none of it.
    let site = Site::with(&[(INDEX, index(&[("9_9", &sum(&tile_bytes()))])), ("data/metro-quebec/9_9.json", tile_bytes())]);
    let repo = Memory::default();
    let old = KeptFacts { stamp: "old".into(), version: FACTS_VERSION, facts: gzip(b"{}") };
    repo.keep_facts("quebec", "9_9", &old, NOW).await.unwrap();
    assert_eq!(compute_tiles(&site, &repo, &schedules("v1"), NOW).await, report(0, 0, 1, 0));
    assert!(repo.kept("quebec", "9_9").is_none(), "the facts it had are removed");
}

#[tokio::test]
async fn a_city_with_no_index_is_skipped() {
    let (site, repo) = (Site::default(), Memory::default());
    assert_eq!(compute_tiles(&site, &repo, &schedules("v1"), NOW).await, Report::default());
    assert_eq!(site.asked.lock().unwrap().len(), CITIES.len());
    assert_eq!(repo.units(), 0);
}

#[tokio::test]
async fn one_bad_tile_does_not_stop_the_others() {
    let site = Site::with(&[
        (INDEX, index(&[("0_0", &sum(&tile_bytes())), ("1_0", &sum(b"not a tile")), ("2_0", "c"), ("3_0", "d")])),
        (TILE, tile_bytes()),
        ("data/metro-quebec/1_0.json", b"not a tile".to_vec()),
    ]);
    site.put("data/metro-quebec/2_0.json", Err(TransitError::Status(500)));
    // 3_0 is named by the index and not there.
    site.put("data/metro/index.json", Ok(b"not an index".to_vec()));
    let repo = Memory::default();
    assert_eq!(compute_tiles(&site, &repo, &schedules("v1"), NOW).await, report(1, 0, 0, 4));
    assert!(repo.kept("quebec", "0_0").is_some());
}

#[tokio::test]
async fn a_tile_name_that_is_not_two_numbers_is_not_asked_for() {
    let site = Site::with(&[(INDEX, index(&[("../secret", "a")]))]);
    assert_eq!(compute_tiles(&site, &Memory::default(), &schedules("v1"), NOW).await, report(0, 0, 0, 1));
    assert_eq!(site.tiles_asked(), 0);
}

#[tokio::test]
async fn new_areas_only_computes_those_without_facts() {
    let repo = Memory::default();
    repo.add_area(455_000, gzip(&tile_bytes()));
    assert_eq!(compute_areas(&repo, &schedules("v1"), true, NOW).await, report(1, 0, 0, 0));
    let first = repo.kept(&area_key(455_000, -735_900), "2026-12-01").expect("kept by position and date");
    assert_eq!(unpacked(&first).streets[0].routes[0].id, "10");

    repo.add_area(455_001, gzip(&tile_bytes()));
    assert_eq!(compute_areas(&repo, &schedules("v2"), true, NOW).await, report(1, 0, 0, 0));
    assert_eq!(repo.kept(&area_key(455_000, -735_900), "2026-12-01").unwrap().stamp, first.stamp, "left as it was");

    assert_eq!(compute_areas(&repo, &schedules("v2"), false, NOW).await, report(1, 1, 0, 0), "the weekly run looks at every area");
}

#[tokio::test]
async fn an_area_no_feed_reaches_is_stored_empty() {
    let repo = Memory::default();
    let network = Network::default();
    let empty = serde_json::to_vec(&TransitTile { tile: NetworkTile { frame: FRAME, network }, bus_routes: BusRoutes::default() }).unwrap();
    repo.add_area(455_000, gzip(&empty));
    assert_eq!(compute_areas(&repo, &schedules("v1"), true, NOW).await, report(0, 0, 1, 0));
    assert_eq!(unpacked(&repo.kept(&area_key(455_000, -735_900), "2026-12-01").unwrap()), UnitFacts::default());
    assert_eq!(compute_areas(&repo, &schedules("v1"), true, NOW).await, Report::default(), "not taken up again");
}

/// What this thread has logged. The subscriber is the process's, since one set for a thread alone can miss a message
/// that another thread's test logged first.
fn logged() -> String {
    String::from_utf8(LOG.take()).unwrap()
}

thread_local! {
    static LOG: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
}

struct ThreadLog;

impl Write for ThreadLog {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        LOG.with_borrow_mut(|log| log.extend_from_slice(bytes));
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Starts keeping what is logged, and forgets what this thread has logged so far.
fn keep_logs() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let subscriber = tracing_subscriber::fmt().with_ansi(false).with_writer(|| ThreadLog).finish();
        tracing::subscriber::set_global_default(subscriber).unwrap();
    });
    LOG.take();
}

#[tokio::test]
async fn a_bad_area_is_logged_without_its_position_and_the_others_go_on() {
    let repo = Memory::default();
    repo.add_area(455_000, b"not gzip".to_vec());
    repo.add_area(455_001, gzip(&tile_bytes()));
    keep_logs();
    assert_eq!(compute_areas(&repo, &schedules("v1"), false, NOW).await, report(1, 0, 0, 1));
    let log = logged();
    assert!(log.contains("2026-12-01"), "{log}");
    for position in ["455000", "455_000", "45.5", "735900", "at:"] {
        assert!(!log.contains(position), "{log}");
    }
}

/// A config of `cities/` without `prebuilt = false` is a metro area whose tiles are deployed, as
/// `scripts/deploy-build.sh` reads it.
#[test]
fn every_city_with_deployed_tiles_is_listed() {
    let cities = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../cities");
    let mut deployed = Vec::new();
    for entry in std::fs::read_dir(cities).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|extension| extension != "toml") {
            continue;
        }
        let config = std::fs::read_to_string(&path).unwrap();
        let held_back = config.lines().any(|line| line.strip_prefix("prebuilt").is_some_and(|rest| rest.trim_start_matches([' ', '=']).starts_with("false")));
        if !held_back {
            deployed.push(path.file_stem().unwrap().to_string_lossy().into_owned());
        }
    }
    deployed.sort();
    assert!(deployed.iter().any(|id| id == "montreal"), "{deployed:?}");
    let missing: Vec<_> = deployed.iter().filter(|id| !CITIES.contains(&id.as_str())).collect();
    assert!(missing.is_empty(), "deployed, so their tiles need transit facts, but not in CITIES: {missing:?}");
}

#[test]
fn every_city_listed_has_a_config() {
    macro_rules! configs {
        ($($id:literal),*) => { [$(($id, include_str!(concat!("../../../../cities/", $id, ".toml")))),*] };
    }
    let configs = configs!("montreal", "quebec", "sherbrooke", "trois-rivieres", "saguenay", "drummondville", "ottawa-gatineau", "toronto", "vancouver");
    assert_eq!(configs.map(|(id, _)| id), CITIES);
    for (id, config) in configs {
        assert!(config.lines().any(|line| line == format!("id = \"{id}\"")), "{id}");
        // Montreal's config names no folder: its tiles are in data/metro.
        let tiles = config.lines().find_map(|line| line.strip_prefix("tiles = \"")?.strip_suffix('"')).unwrap_or("metro");
        assert_eq!(city_folder(id), format!("data/{tiles}"), "{id}");
    }
}

/// Schedules that count how often they are loaded.
struct Loads {
    count: AtomicUsize,
    schedules: Vec<Schedule>,
}

impl Default for Loads {
    fn default() -> Loads {
        Loads { count: AtomicUsize::new(0), schedules: vec![schedule("v1")] }
    }
}

impl Loads {
    fn count(&self) -> usize {
        self.count.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl ScheduleSource for Loads {
    async fn load(&self) -> Result<Vec<Schedule>, TransitError> {
        self.count.fetch_add(1, Ordering::SeqCst);
        Ok(self.schedules.clone())
    }
}

#[tokio::test]
async fn after_a_refresh_the_tiles_and_every_area_are_computed() {
    let (repo, loads) = (Arc::new(Memory::default()), Arc::new(Loads::default()));
    repo.add_area(455_000, gzip(&tile_bytes()));
    FactsJob::new(repo.clone(), Some(Arc::new(Site::quebec())), loads.clone()).after_refresh(NOW).await;
    assert_eq!(repo.units(), 2);
    assert_eq!(loads.count(), 1, "the schedules are loaded once a run");
}

#[tokio::test]
async fn without_a_site_the_areas_are_still_computed() {
    let repo = Arc::new(Memory::default());
    repo.add_area(455_000, gzip(&tile_bytes()));
    FactsJob::new(repo.clone(), None, Arc::new(Loads::default())).after_refresh(NOW).await;
    assert_eq!(repo.units(), 1);
}

/// Waits, for half a minute at most, for what a blocking thread does, which the paused clock does not wait for.
async fn wait_until(done: impl Fn() -> bool) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !done() {
        assert!(std::time::Instant::now() < deadline, "it did not happen");
        tokio::task::yield_now().await;
    }
}

#[tokio::test(start_paused = true)]
async fn new_areas_are_looked_for_each_hour_and_the_schedules_loaded_only_for_one() {
    let (repo, loads) = (Arc::new(Memory::default()), Arc::new(Loads::default()));
    let job = Arc::new(FactsJob::new(repo.clone(), None, loads.clone()));
    let ready = Arc::new(AtomicBool::new(false));
    let handle = spawn_new_areas(job.clone(), Arc::new(FixedClock::new(NOW)), ready.clone());
    // The clock is paused: each sleep lets the job do all it can first.
    let pass = |seconds| tokio::time::sleep(std::time::Duration::from_secs(seconds));

    pass(10).await;
    ready.store(true, Ordering::Release);
    pass(10).await;
    assert_eq!(loads.count(), 0, "there is no new area");

    repo.add_area(455_000, gzip(&tile_bytes()));
    let refreshing = job.turns().lock_owned().await;
    pass(3600).await;
    assert_eq!(loads.count(), 0, "not while the feeds are being refreshed");
    drop(refreshing);
    wait_until(|| repo.units() > 0).await;
    assert_eq!(loads.count(), 1);
    pass(3600).await;
    assert_eq!(loads.count(), 1, "it has its facts");
    handle.abort();
}

#[tokio::test]
async fn without_checksums_the_tiles_own_bytes_say_whether_it_changed() {
    let index = br#"{"lon0":-73.6,"lat0":45.5,"dlon":0.03,"dlat":0.02,"tiles":["0_0"]}"#.to_vec();
    let site = Site::with(&[(INDEX, index), (TILE, tile_bytes())]);
    let repo = Memory::default();
    assert_eq!(compute_tiles(&site, &repo, &schedules("v1"), NOW).await, report(1, 0, 0, 0));
    assert_eq!(compute_tiles(&site, &repo, &schedules("v1"), NOW).await, report(0, 1, 0, 0));
    assert_eq!(site.tiles_asked(), 2, "it is fetched to be compared");

    let mut changed = tile_bytes();
    changed.push(b' ');
    site.put(TILE, Ok(changed));
    assert_eq!(compute_tiles(&site, &repo, &schedules("v1"), NOW).await, report(1, 0, 0, 0));
}

/// Schedules that cannot be read.
struct Unreadable;

#[async_trait]
impl ScheduleSource for Unreadable {
    async fn load(&self) -> Result<Vec<Schedule>, TransitError> {
        Err(TransitError::Store)
    }
}

#[tokio::test]
async fn schedules_that_cannot_be_read_change_no_facts() {
    let repo = Arc::new(Memory::default());
    repo.add_area(455_000, gzip(&tile_bytes()));
    let old = KeptFacts { stamp: "old".into(), version: FACTS_VERSION, facts: gzip(b"{}") };
    repo.keep_facts("quebec", "0_0", &old, NOW).await.unwrap();
    FactsJob::new(repo.clone(), Some(Arc::new(Site::quebec())), Arc::new(Unreadable)).after_refresh(NOW).await;
    assert_eq!(repo.units(), 1);
    assert_eq!(repo.kept("quebec", "0_0").unwrap().stamp, "old");
}

/// The hourly job over `repo`, ready, having made its first pass; with the count of its schedule loads.
async fn hourly(repo: &Arc<Memory>, source: Vec<Schedule>) -> (Arc<FactsJob>, Arc<Loads>, tokio::task::JoinHandle<()>) {
    let loads = Arc::new(Loads { count: AtomicUsize::new(0), schedules: source });
    let job = Arc::new(FactsJob::new(repo.clone(), None, loads.clone()));
    let handle = spawn_new_areas(job.clone(), Arc::new(FixedClock::new(NOW)), Arc::new(AtomicBool::new(true)));
    wait_until(|| loads.count() == 1).await;
    // the pass holds the job's turn until it is done
    drop(job.turns().lock_owned().await);
    (job, loads, handle)
}

/// Lets an hour pass, and whatever pass it starts end.
async fn an_hour(job: &FactsJob) {
    tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
    for _ in 0..100 {
        tokio::task::yield_now().await;
    }
    drop(job.turns().lock_owned().await);
}

#[tokio::test(start_paused = true)]
async fn an_area_that_cannot_be_read_is_not_taken_up_again_each_hour() {
    let repo = Arc::new(Memory::default());
    repo.add_area(455_000, b"not gzip".to_vec());
    let (job, loads, handle) = hourly(&repo, vec![schedule("v1")]).await;
    an_hour(&job).await;
    assert_eq!(loads.count(), 1);

    repo.add_area(455_001, gzip(&tile_bytes()));
    an_hour(&job).await;
    wait_until(|| repo.units() == 1).await;
    assert_eq!(loads.count(), 2, "another new area is still computed");

    job.after_refresh(NOW).await;
    assert_eq!(loads.count(), 3, "the weekly run tries it again");
    an_hour(&job).await;
    assert_eq!(loads.count(), 3, "and it failed again");

    repo.areas.lock().unwrap().insert((455_000, -735_900, date!(2026 - 12 - 01)), gzip(&tile_bytes()));
    job.after_refresh(NOW).await;
    assert_eq!(repo.units(), 2, "mended, the weekly run computes it");
    handle.abort();
}

#[tokio::test(start_paused = true)]
async fn an_area_that_panics_the_computation_is_not_taken_up_again_each_hour() {
    let repo = Arc::new(Memory::default());
    repo.add_area(455_000, gzip(&tile_bytes()));
    let (job, loads, handle) = hourly(&repo, vec![panicking_schedule()]).await;
    an_hour(&job).await;
    assert_eq!(loads.count(), 1);
    handle.abort();
}

#[tokio::test(start_paused = true)]
async fn an_area_the_database_failed_on_is_taken_up_again() {
    let repo = Arc::new(Memory::default());
    repo.add_area(455_000, gzip(&tile_bytes()));
    repo.broken.lock().unwrap().push(455_000);
    let (job, loads, handle) = hourly(&repo, vec![schedule("v1")]).await;
    repo.broken.lock().unwrap().clear();
    an_hour(&job).await;
    wait_until(|| repo.units() == 1).await;
    assert_eq!(loads.count(), 2);
    handle.abort();
}

/// A feed whose trip names timings it does not have, which panics the computation of a unit its route runs in.
fn panicking_schedule() -> Schedule {
    let mut schedule = schedule("v1");
    schedule.network.routes[0].patterns[0].service_days[0].trips[0].timing = 9;
    schedule
}

#[tokio::test]
async fn a_unit_that_panics_does_not_stop_the_others() {
    // Tile 9_9 owns none of the street, so its computation stops short of the fault.
    let site = Site::with(&[
        (INDEX, index(&[("0_0", &sum(&tile_bytes())), ("9_9", &sum(&tile_bytes()))])),
        (TILE, tile_bytes()),
        ("data/metro-quebec/9_9.json", tile_bytes()),
    ]);
    let schedules: Arc<[Schedule]> = Arc::from([panicking_schedule()]);
    assert_eq!(compute_tiles(&site, &Memory::default(), &schedules, NOW).await, report(0, 0, 1, 1));
}

#[tokio::test]
async fn a_tile_that_is_not_the_one_the_index_names_is_not_kept() {
    let site = Site::with(&[(INDEX, index(&[("0_0", &sum(b"the newer tile"))])), (TILE, tile_bytes())]);
    let repo = Memory::default();
    let old = KeptFacts { stamp: "old".into(), version: FACTS_VERSION, facts: gzip(b"{}") };
    repo.keep_facts("quebec", "0_0", &old, NOW).await.unwrap();
    assert_eq!(compute_tiles(&site, &repo, &schedules("v1"), NOW).await, report(0, 0, 0, 1));
    assert_eq!(repo.kept("quebec", "0_0").unwrap().stamp, "old");
}

#[tokio::test]
async fn with_no_schedule_loaded_the_tiles_are_left_alone() {
    let repo = Arc::new(Memory::default());
    repo.add_area(455_000, gzip(&tile_bytes()));
    let old = KeptFacts { stamp: "old".into(), version: FACTS_VERSION, facts: gzip(b"{}") };
    repo.keep_facts("quebec", "0_0", &old, NOW).await.unwrap();
    let site = Arc::new(Site::quebec());
    let none = Arc::new(Loads { count: AtomicUsize::new(0), schedules: Vec::new() });
    FactsJob::new(repo.clone(), Some(site.clone()), none).after_refresh(NOW).await;
    assert_eq!(repo.kept("quebec", "0_0").unwrap().stamp, "old");
    assert!(site.asked.lock().unwrap().is_empty());
    assert_eq!(repo.units(), 2, "the area is computed");
}

/// Facts of the format before this one, of the area at 455_000 and of Quebec's tile.
async fn old_facts() -> Arc<Memory> {
    let repo = Arc::new(Memory::default());
    repo.add_area(455_000, gzip(&tile_bytes()));
    let old = KeptFacts { stamp: "old".into(), version: FACTS_VERSION - 1, facts: gzip(b"{}") };
    repo.keep_facts(&area_key(455_000, -735_900), "2026-12-01", &old, NOW).await.unwrap();
    repo.keep_facts("quebec", "0_0", &old, NOW).await.unwrap();
    repo
}

/// The stamp and version of the facts of `old_facts`, the area's then the tile's.
fn stamps(repo: &Memory) -> [(String, u32); 2] {
    [(area_key(455_000, -735_900), "2026-12-01"), ("quebec".into(), "0_0")].map(|(area, tile)| {
        let kept = repo.kept(&area, tile).expect("kept");
        (kept.stamp, kept.version)
    })
}

/// The job of a worker with no Transitland key, which has no refresh, ready, over `repo` and Quebec's site.
fn started(repo: &Arc<Memory>, source: Vec<Schedule>) -> (Arc<FactsJob>, Arc<Site>, Arc<Loads>, tokio::task::JoinHandle<()>) {
    let site = Arc::new(Site::quebec());
    let loads = Arc::new(Loads { count: AtomicUsize::new(0), schedules: source });
    let job = Arc::new(FactsJob::new(repo.clone(), Some(site.clone()), loads.clone()));
    let handle = spawn_new_areas(job.clone(), Arc::new(FixedClock::new(NOW)), Arc::new(AtomicBool::new(true)));
    (job, site, loads, handle)
}

#[tokio::test(start_paused = true)]
async fn old_facts_are_all_computed_again_at_start_up() {
    let repo = old_facts().await;
    let (job, _, loads, handle) = started(&repo, vec![schedule("v1")]);
    wait_until(|| loads.count() == 1).await;
    // the run holds the job's turn until it is done
    drop(job.turns().lock_owned().await);
    for (stamp, version) in stamps(&repo) {
        assert_ne!(stamp, "old");
        assert_eq!(version, FACTS_VERSION);
    }
    an_hour(&job).await;
    assert_eq!(loads.count(), 1, "once");
    handle.abort();
}

#[tokio::test(start_paused = true)]
async fn current_facts_are_left_alone_at_start_up() {
    let repo = Arc::new(Memory::default());
    let current = KeptFacts { stamp: "old".into(), version: FACTS_VERSION, facts: gzip(b"{}") };
    repo.keep_facts("quebec", "0_0", &current, NOW).await.unwrap();
    let (job, site, loads, handle) = started(&repo, vec![schedule("v1")]);
    an_hour(&job).await;
    assert_eq!(loads.count(), 0);
    assert!(site.asked.lock().unwrap().is_empty());
    assert_eq!(repo.kept("quebec", "0_0").unwrap().stamp, "old");
    handle.abort();
}

#[tokio::test(start_paused = true)]
async fn with_no_schedule_old_facts_are_left_alone() {
    let repo = old_facts().await;
    let (job, site, loads, handle) = started(&repo, Vec::new());
    wait_until(|| loads.count() == 1).await;
    an_hour(&job).await;
    assert_eq!(stamps(&repo), [("old".to_string(), FACTS_VERSION - 1), ("old".to_string(), FACTS_VERSION - 1)]);
    assert!(site.asked.lock().unwrap().is_empty());
    handle.abort();
}

#[tokio::test(start_paused = true)]
async fn facts_whose_versions_cannot_be_read_do_not_stop_the_hourly_runs() {
    let repo = old_facts().await;
    repo.versions_unreadable.store(true, Ordering::SeqCst);
    repo.add_area(455_001, gzip(&tile_bytes()));
    let (_, site, loads, handle) = started(&repo, vec![schedule("v1")]);
    wait_until(|| repo.units() == 3).await;
    assert_eq!(loads.count(), 1, "for the new area alone");
    assert!(site.asked.lock().unwrap().is_empty());
    assert_eq!(stamps(&repo), [("old".to_string(), FACTS_VERSION - 1), ("old".to_string(), FACTS_VERSION - 1)]);
    handle.abort();
}

#[tokio::test(start_paused = true)]
async fn schedules_unreadable_at_start_up_leave_old_facts_alone() {
    let repo = old_facts().await;
    let job = Arc::new(FactsJob::new(repo.clone(), None, Arc::new(Unreadable)));
    let handle = spawn_new_areas(job.clone(), Arc::new(FixedClock::new(NOW)), Arc::new(AtomicBool::new(true)));
    an_hour(&job).await;
    assert_eq!(stamps(&repo), [("old".to_string(), FACTS_VERSION - 1), ("old".to_string(), FACTS_VERSION - 1)]);
    assert!(!handle.is_finished());
    handle.abort();
}

#[tokio::test(start_paused = true)]
async fn old_facts_wait_for_the_database_to_be_ready() {
    let (repo, loads) = (old_facts().await, Arc::new(Loads::default()));
    let job = Arc::new(FactsJob::new(repo.clone(), None, loads.clone()));
    let ready = Arc::new(AtomicBool::new(false));
    let handle = spawn_new_areas(job.clone(), Arc::new(FixedClock::new(NOW)), ready.clone());
    an_hour(&job).await;
    assert_eq!(loads.count(), 0);
    ready.store(true, Ordering::Release);
    // the clock is paused: the job's next look at `ready` needs time to pass
    tokio::time::sleep(std::time::Duration::from_secs(10)).await;
    wait_until(|| loads.count() == 1).await;
    handle.abort();
}
