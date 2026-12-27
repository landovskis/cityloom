//! The transit facts the worker computes, against a fake site and a store in memory. What the facts say of a unit is
//! tested in `cityloom_transitmodel_builder`.
use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use cityloom_store::accounts::RepoError;
use cityloom_store::clock::FixedClock;
use cityloom_store::facts::{AreaUnit, FactsRepo, KeptFacts, area_key};
use cityloom_streetsmodel::{
    Control, Direction, Edge, Frame, Junction, Lane, LaneKind, Network, NetworkTile, NodeId, NodeRef, Point, Provenance, Road, RoadId, RoadType, WayRef, Zone,
};
use cityloom_transitmodel::{
    Agency, BusRoutes, Period, Route, SampledDates, Season, ServiceDay, ServicePattern, Stop, TransitNetwork, TransitTile, Trip, UnitFacts, Weekly,
};
use cityloom_transitmodel_builder::TransitError;
use cityloom_transitmodel_builder::aggregate::Schedule;
use cityloom_worker::facts::{CITIES, FactsJob, Report, ScheduleSource, compute_areas, compute_tiles, spawn_new_areas};
use cityloom_worker::tiles::{TileSite, city_folder};
use cityloom_worker::transit::AfterRefresh;
use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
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

    /// Quebec's index naming tile 0_0 with `checksum`, and that tile.
    fn quebec(checksum: &str) -> Site {
        Site::with(&[(INDEX, index(&[("0_0", checksum)])), (TILE, tile_bytes())])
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
    facts: Mutex<BTreeMap<(String, String), (String, Vec<u8>)>>,
    areas: Mutex<BTreeMap<(i32, i32, Date), Vec<u8>>>,
}

impl Memory {
    fn add_area(&self, lat_e4: i32, tile: Vec<u8>) {
        self.areas.lock().unwrap().insert((lat_e4, -735_900, date!(2026 - 12 - 01)), tile);
    }

    fn kept(&self, area: &str, tile: &str) -> Option<KeptFacts> {
        self.facts.lock().unwrap().get(&(area.into(), tile.into())).map(|(stamp, facts)| KeptFacts { stamp: stamp.clone(), facts: facts.clone() })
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
        self.facts.lock().unwrap().insert((area.into(), tile.into()), (kept.stamp.clone(), kept.facts.clone()));
        Ok(())
    }
    async fn remove_facts(&self, area: &str, tile: &str) -> Result<(), RepoError> {
        self.facts.lock().unwrap().remove(&(area.into(), tile.into()));
        Ok(())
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
        Ok(self.areas.lock().unwrap().get(&(lat_e4, lon_e4, date)).cloned())
    }
}

fn report(made: usize, unchanged: usize, empty: usize, failed: usize) -> Report {
    Report { made, unchanged, empty, failed }
}

#[tokio::test]
async fn a_tile_a_feed_reaches_is_stored() {
    let (site, repo) = (Site::quebec("abc"), Memory::default());
    assert_eq!(compute_tiles(&site, &repo, &schedules("v1"), NOW).await, report(1, 0, 0, 0));
    let facts = unpacked(&repo.kept("quebec", "0_0").expect("stored"));
    assert_eq!(facts.sources[0].feed, "f-one");
    assert_eq!(facts.streets[0].routes[0].id, "10");
}

#[tokio::test]
async fn an_unchanged_stamp_is_not_recomputed() {
    let (site, repo) = (Site::quebec("abc"), Memory::default());
    compute_tiles(&site, &repo, &schedules("v1"), NOW).await;
    let first = repo.kept("quebec", "0_0").unwrap().stamp;
    assert_eq!(first.len(), 64, "a hex SHA-256: {first}");

    assert_eq!(compute_tiles(&site, &repo, &schedules("v1"), NOW).await, report(0, 1, 0, 0));
    assert_eq!(site.tiles_asked(), 1, "the unchanged tile is not fetched again");

    assert_eq!(compute_tiles(&site, &repo, &schedules("v2"), NOW).await, report(1, 0, 0, 0), "a new version of a feed");
    let second = repo.kept("quebec", "0_0").unwrap().stamp;
    assert_ne!(first, second);

    site.put(INDEX, Ok(index(&[("0_0", "def")])));
    assert_eq!(compute_tiles(&site, &repo, &schedules("v2"), NOW).await, report(1, 0, 0, 0), "a changed tile");
    assert_ne!(repo.kept("quebec", "0_0").unwrap().stamp, second);
}

#[tokio::test]
async fn a_tile_no_feed_reaches_is_not_stored() {
    // Tile 9_9's core is far from the street, so it owns none of it.
    let site = Site::with(&[(INDEX, index(&[("9_9", "abc")])), ("data/metro-quebec/9_9.json", tile_bytes())]);
    let repo = Memory::default();
    let old = KeptFacts { stamp: "old".into(), facts: gzip(b"{}") };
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
        (INDEX, index(&[("0_0", "a"), ("1_0", "b"), ("2_0", "c"), ("3_0", "d")])),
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

/// What the log subscriber of a test writes.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl Write for Log {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn a_bad_area_is_logged_without_its_position_and_the_others_go_on() {
    let repo = Memory::default();
    repo.add_area(455_000, b"not gzip".to_vec());
    repo.add_area(455_001, gzip(&tile_bytes()));
    let log = Log::default();
    let written = log.clone();
    let subscriber = tracing_subscriber::fmt().with_ansi(false).with_writer(move || written.clone()).finish();
    let guard = tracing::subscriber::set_default(subscriber);
    assert_eq!(compute_areas(&repo, &schedules("v1"), false, NOW).await, report(1, 0, 0, 1));
    drop(guard);
    let log = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    assert!(log.contains("2026-12-01"), "{log}");
    for position in ["455000", "455_000", "45.5", "735900", "at:"] {
        assert!(!log.contains(position), "{log}");
    }
}

#[test]
fn every_city_listed_has_a_config() {
    macro_rules! configs {
        ($($id:literal),*) => { [$(($id, include_str!(concat!("../../../cities/", $id, ".toml")))),*] };
    }
    let configs = configs!("montreal", "quebec", "sherbrooke", "trois-rivieres", "saguenay", "drummondville", "ottawa-gatineau");
    assert_eq!(configs.map(|(id, _)| id), CITIES);
    for (id, config) in configs {
        assert!(config.lines().any(|line| line == format!("id = \"{id}\"")), "{id}");
        // Montreal's config names no folder: its tiles are in data/metro.
        let tiles = config.lines().find_map(|line| line.strip_prefix("tiles = \"")?.strip_suffix('"')).unwrap_or("metro");
        assert_eq!(city_folder(id), format!("data/{tiles}"), "{id}");
    }
}

/// Schedules that count how often they are loaded.
#[derive(Default)]
struct Loads(AtomicUsize);

#[async_trait]
impl ScheduleSource for Loads {
    async fn load(&self) -> Result<Vec<Schedule>, TransitError> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(vec![schedule("v1")])
    }
}

#[tokio::test]
async fn after_a_refresh_the_tiles_and_every_area_are_computed() {
    let (repo, loads) = (Arc::new(Memory::default()), Arc::new(Loads::default()));
    repo.add_area(455_000, gzip(&tile_bytes()));
    FactsJob::new(repo.clone(), Some(Arc::new(Site::quebec("abc"))), loads.clone()).after_refresh(NOW).await;
    assert_eq!(repo.units(), 2);
    assert_eq!(loads.0.load(Ordering::SeqCst), 1, "the schedules are loaded once a run");
}

#[tokio::test]
async fn without_a_site_the_areas_are_still_computed() {
    let repo = Arc::new(Memory::default());
    repo.add_area(455_000, gzip(&tile_bytes()));
    FactsJob::new(repo.clone(), None, Arc::new(Loads::default())).after_refresh(NOW).await;
    assert_eq!(repo.units(), 1);
}

#[tokio::test(start_paused = true)]
async fn new_areas_are_looked_for_each_hour_and_the_schedules_loaded_only_for_one() {
    let (repo, loads) = (Arc::new(Memory::default()), Arc::new(Loads::default()));
    let job = Arc::new(FactsJob::new(repo.clone(), None, loads.clone()));
    let ready = Arc::new(AtomicBool::new(false));
    let handle = spawn_new_areas(job, Arc::new(FixedClock::new(NOW)), ready.clone());
    // The clock is paused: each sleep lets the job do all it can first.
    let pass = |seconds| tokio::time::sleep(std::time::Duration::from_secs(seconds));

    pass(10).await;
    ready.store(true, Ordering::Release);
    pass(10).await;
    assert_eq!(loads.0.load(Ordering::SeqCst), 0, "there is no new area");

    repo.add_area(455_000, gzip(&tile_bytes()));
    pass(3600).await;
    // The computation is on a blocking thread, which the paused clock does not wait for.
    while repo.units() == 0 {
        tokio::task::yield_now().await;
    }
    assert_eq!(loads.0.load(Ordering::SeqCst), 1);
    pass(3600).await;
    assert_eq!(loads.0.load(Ordering::SeqCst), 1, "it has its facts");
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
    let old = KeptFacts { stamp: "old".into(), facts: gzip(b"{}") };
    repo.keep_facts("quebec", "0_0", &old, NOW).await.unwrap();
    FactsJob::new(repo.clone(), Some(Arc::new(Site::quebec("abc"))), Arc::new(Unreadable)).after_refresh(NOW).await;
    assert_eq!(repo.units(), 1);
    assert_eq!(repo.kept("quebec", "0_0").unwrap().stamp, "old");
}
