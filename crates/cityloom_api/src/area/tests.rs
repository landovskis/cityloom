use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use async_trait::async_trait;
use cityloom_streetmodel_builder::places::{Place, Places, Position};
use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use time::macros::date;
use time::{Date, OffsetDateTime};
use tokio::sync::{mpsc as tokio_mpsc, oneshot};
use tokio::task::JoinHandle;

use super::*;
use cityloom_storage::accounts::RepoError;
use cityloom_storage::clock::FixedClock;

const DATA: Date = date!(2026 - 04 - 23);
/// The date of the data after a refresh.
const REFRESHED: Date = date!(2026 - 07 - 01);
/// The tile of an area kept by an older importer: what it holds does not matter.
const OLD_TILE: &[u8] = b"the streets as they were read";
/// A listed place with a street at its centre.
const HERE: Position = Position { lat_e4: 484_489, lon_e4: -685_240 };
/// Another, so that two areas can be asked for.
const THERE: Position = Position { lat_e4: 468_000, lon_e4: -712_000 };
/// Listed, with its only street 600 m north, in the margin of its cut.
const EMPTY: Position = Position { lat_e4: 470_000, lon_e4: -700_000 };
/// Listed as part of a pre-built city.
const IN_A_CITY: Position = Position { lat_e4: 455_000, lon_e4: -736_000 };
/// Listed, with no cut.
const NO_CUT: Position = Position { lat_e4: 460_000, lon_e4: -730_000 };

/// A named street running east by north-east, its west end `north` degrees north of `at`. It is not due east: the
/// importer cannot lay out data whose box has no height.
fn street(at: Position, north: f64) -> String {
    let (lat, lon) = (f64::from(at.lat_e4) / 1e4 + north, f64::from(at.lon_e4) / 1e4);
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<osm version=\"0.6\">\n\
         <node id=\"1\" lat=\"{lat:.7}\" lon=\"{:.7}\"/>\n<node id=\"2\" lat=\"{:.7}\" lon=\"{:.7}\"/>\n\
         <way id=\"1\"><nd ref=\"1\"/><nd ref=\"2\"/><tag k=\"highway\" v=\"residential\"/><tag k=\"name\" v=\"Rue Saint-Germain\"/></way>\n</osm>\n",
        lon - 0.002,
        lat + 0.001,
        lon + 0.002,
    )
}

fn gzipped(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

fn unzipped(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    GzDecoder::new(bytes).read_to_end(&mut out).unwrap();
    out
}

fn place(at: Position, city: Option<&str>) -> Place {
    Place {
        name: "Somewhere".into(),
        kind: "town".into(),
        lat: f64::from(at.lat_e4) / 1e4,
        lon: f64::from(at.lon_e4) / 1e4,
        near: None,
        city: city.map(str::to_string),
        names: Vec::new(),
        province: "QC".into(),
    }
}

/// A folder as the build makes it after a refresh: newer data, in which the street at `HERE` has another name and
/// `listed` are the places.
fn refreshed(listed: &[Position]) -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    let places = Places { data: "2026-07-01".into(), places: listed.iter().map(|at| place(*at, None)).collect() };
    std::fs::write(folder.path().join("places.json"), serde_json::to_vec(&places).unwrap()).unwrap();
    std::fs::create_dir(folder.path().join("cuts")).unwrap();
    for at in listed {
        let roads = street(*at, 0.0).replace("Rue Saint-Germain", "Rue Neuve");
        std::fs::write(folder.path().join("cuts").join(at.file()), gzipped(roads.as_bytes())).unwrap();
    }
    folder
}

/// The names of the streets of a tile.
fn names(tile: &[u8]) -> Vec<String> {
    let tile: NetworkTile = serde_json::from_slice(&unzipped(tile)).unwrap();
    tile.network.roads.into_iter().map(|road| road.name).collect()
}

/// A folder as the build makes it.
fn folder() -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    let places = Places {
        data: "2026-04-23".into(),
        places: vec![place(HERE, None), place(THERE, None), place(EMPTY, None), place(IN_A_CITY, Some("montreal")), place(NO_CUT, None)],
    };
    std::fs::write(folder.path().join("places.json"), serde_json::to_vec(&places).unwrap()).unwrap();
    std::fs::create_dir(folder.path().join("cuts")).unwrap();
    for (at, north) in [(HERE, 0.0), (THERE, 0.0), (EMPTY, 0.0054), (IN_A_CITY, 0.0)] {
        std::fs::write(folder.path().join("cuts").join(at.file()), gzipped(street(at, north).as_bytes())).unwrap();
    }
    folder
}

/// A store in memory that can be told to fail.
#[derive(Default)]
struct FakeRepo {
    areas: Mutex<HashMap<(Position, Date), (Kept, OffsetDateTime)>>,
    find_error: Mutex<Option<RepoError>>,
    keep_fails: AtomicBool,
    keep_panics: AtomicBool,
    /// What another server process keeps just before the next `keep`, which then changes nothing.
    other_keeps: Mutex<Option<Kept>>,
    /// The next `keep` says it kept the area, and did not.
    keep_loses: AtomicBool,
    remake_fails: AtomicBool,
    /// The tile and importer another server process remakes the area with just before the next `remake`.
    other_remakes: Mutex<Option<(Vec<u8>, u32)>>,
    /// The `find`s after the next `keep` or `remake` fail.
    unreadable_once_kept: AtomicBool,
    /// The next `find` answers what it saw only once this ends.
    hold_find: Mutex<Option<oneshot::Receiver<()>>>,
}

#[async_trait]
impl AreaRepo for FakeRepo {
    async fn find(&self, at: Position, data: Date) -> Result<Option<Kept>, RepoError> {
        if let Some(error) = *self.find_error.lock().unwrap() {
            return Err(error);
        }
        let seen =
            self.areas.lock().unwrap().get(&(at, data)).map(|(kept, _)| Kept { osm: kept.osm.clone(), tile: kept.tile.clone(), importer: kept.importer });
        let gate = self.hold_find.lock().unwrap().take();
        if let Some(gate) = gate {
            let _ = gate.await;
        }
        Ok(seen)
    }

    async fn keep(&self, at: Position, data: Date, kept: &Kept, now: OffsetDateTime) -> Result<(), RepoError> {
        assert!(!self.keep_panics.swap(false, Ordering::SeqCst), "the store panics, as told");
        if self.keep_fails.swap(false, Ordering::SeqCst) {
            return Err(RepoError::Unavailable);
        }
        if self.unreadable_once_kept.swap(false, Ordering::SeqCst) {
            *self.find_error.lock().unwrap() = Some(RepoError::Unavailable);
        }
        if self.keep_loses.swap(false, Ordering::SeqCst) {
            return Ok(());
        }
        let kept = Kept { osm: kept.osm.clone(), tile: kept.tile.clone(), importer: kept.importer };
        let mut areas = self.areas.lock().unwrap();
        if let Some(other) = self.other_keeps.lock().unwrap().take() {
            areas.insert((at, data), (other, now));
        }
        areas.entry((at, data)).or_insert((kept, now));
        Ok(())
    }

    async fn remake(&self, at: Position, data: Date, tile: &[u8], importer: u32) -> Result<(), RepoError> {
        if self.remake_fails.swap(false, Ordering::SeqCst) {
            return Err(RepoError::Unavailable);
        }
        if self.unreadable_once_kept.swap(false, Ordering::SeqCst) {
            *self.find_error.lock().unwrap() = Some(RepoError::Unavailable);
        }
        let mut areas = self.areas.lock().unwrap();
        if let Some((kept, _)) = areas.get_mut(&(at, data)) {
            if let Some((other_tile, other_importer)) = self.other_remakes.lock().unwrap().take() {
                (kept.tile, kept.importer) = (other_tile, other_importer);
            }
            if kept.importer < importer {
                (kept.tile, kept.importer) = (tile.to_vec(), importer);
            }
        }
        Ok(())
    }
}

/// What an import that waits at the gate does when let through.
enum Step {
    Go,
    Fail,
    Panic,
}

struct Rig {
    areas: Arc<Areas>,
    repo: Arc<FakeRepo>,
    imports: Arc<AtomicUsize>,
    /// One message for each import that has begun.
    begun: tokio_mpsc::UnboundedReceiver<()>,
    /// Each import waits for a step; once this is dropped they all go through. Dropped with the rig, so that no
    /// blocking thread outlives a failed test.
    gate: Option<mpsc::Sender<Step>>,
    folder: tempfile::TempDir,
    import: Import,
    limits: Limits,
}

impl Rig {
    /// The real importer, counted and held at a gate.
    fn new(at_once: usize) -> Rig {
        let folder = folder();
        let repo = Arc::new(FakeRepo::default());
        let imports = Arc::new(AtomicUsize::new(0));
        let (began, begun) = tokio_mpsc::unbounded_channel();
        let (gate, steps) = mpsc::channel();
        let steps = Mutex::new(steps);
        let counted = imports.clone();
        let import: Import = Arc::new(move |xml| {
            counted.fetch_add(1, Ordering::SeqCst);
            let _ = began.send(());
            let step = steps.lock().unwrap_or_else(std::sync::PoisonError::into_inner).recv();
            match step {
                Ok(Step::Fail) => Err("the import fails, as told".into()),
                Ok(Step::Panic) => panic!("the import panics, as told"),
                Ok(Step::Go) | Err(_) => import_tile(xml),
            }
        });
        let limits = Limits { at_once, ..Limits::default() };
        let clock = Arc::new(FixedClock::new(OffsetDateTime::UNIX_EPOCH));
        let areas = Arc::new(Areas::new(repo.clone(), Some(Source::open(folder.path()).unwrap()), import.clone(), limits, clock));
        Rig { areas, repo, imports, begun, gate: Some(gate), folder, import, limits }
    }

    /// The areas as a server started on `folder` has them, over the same store and importer.
    fn restarted(&self, folder: Option<&Path>) -> Arc<Areas> {
        let source = folder.map(|folder| Source::open(folder).unwrap());
        let clock = Arc::new(FixedClock::new(OffsetDateTime::UNIX_EPOCH));
        Arc::new(Areas::new(self.repo.clone(), source, self.import.clone(), self.limits, clock))
    }

    /// Puts an area of `DATA` in the store, as `importer` made it from `roads`.
    fn keeps(&self, at: Position, roads: &str, importer: u32) {
        let kept = Kept { osm: gzipped(roads.as_bytes()), tile: OLD_TILE.to_vec(), importer };
        self.repo.areas.lock().unwrap().insert((at, DATA), (kept, OffsetDateTime::UNIX_EPOCH));
    }

    /// The tile and the importer of the kept area of `DATA`.
    fn row(&self, at: Position) -> (Vec<u8>, u32) {
        let areas = self.repo.areas.lock().unwrap();
        let (kept, _) = &areas[&(at, DATA)];
        (kept.tile.clone(), kept.importer)
    }

    /// One whose imports do not wait.
    fn open() -> Rig {
        let mut rig = Rig::new(2);
        rig.gate = None;
        rig
    }

    fn let_one(&self, step: Step) {
        self.gate.as_ref().unwrap().send(step).unwrap();
    }

    fn ask(&self, at: Position) -> JoinHandle<Result<Answer, AreaError>> {
        let areas = self.areas.clone();
        tokio::spawn(async move { areas.get(at, None).await })
    }

    fn imports(&self) -> usize {
        self.imports.load(Ordering::SeqCst)
    }

    fn kept(&self) -> usize {
        self.repo.areas.lock().unwrap().len()
    }

    /// Returns once `askers` wait for the job of `at`.
    async fn joined(&self, at: Position, askers: usize) {
        until(|| self.areas.jobs.lock().unwrap().get(&(at, DATA)).is_some_and(|job| job.receiver_count() >= askers)).await;
    }

    /// Returns once no job runs.
    async fn settled(&self) {
        until(|| self.areas.jobs.lock().unwrap().is_empty()).await;
    }
}

/// Lets the other tasks run until `done`, and fails the test instead of spinning for ever. The limit is of real time,
/// not of yields: an import runs on a thread of its own.
async fn until(done: impl Fn() -> bool) {
    let start = std::time::Instant::now();
    while !done() {
        assert!(start.elapsed() < Duration::from_secs(30), "it never happened");
        tokio::task::yield_now().await;
    }
}

/// Moves the paused clock on, a second at a time, until the asker has its answer: tokio does not move it by itself
/// while an import runs. Returns the answer and how long it took.
async fn pass_time(asker: JoinHandle<Result<Answer, AreaError>>) -> (Result<Answer, AreaError>, Duration) {
    let start = tokio::time::Instant::now();
    while !asker.is_finished() {
        assert!(start.elapsed() < Duration::from_secs(60), "no answer in a minute of the paused clock");
        tokio::time::advance(Duration::from_secs(1)).await;
    }
    let took = start.elapsed();
    (asker.await.unwrap(), took)
}

thread_local! { static LOG_SINK: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) }; }

struct Routed;

impl std::io::Write for Routed {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        LOG_SINK.with(|sink| sink.borrow_mut().extend_from_slice(bytes));
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// What this thread logs from now on; a `tokio::test` runs on one thread. One subscriber for the whole test binary, as
/// in `tests/support`: tracing caches whether a call site is wanted, so one per thread would miss lines.
fn capture_logs() -> impl Fn() -> String {
    static INSTALL: std::sync::Once = std::sync::Once::new();
    INSTALL.call_once(|| tracing::subscriber::set_global_default(tracing_subscriber::fmt().with_writer(|| Routed).with_ansi(false).finish()).unwrap());
    LOG_SINK.with(|sink| sink.borrow_mut().clear());
    || LOG_SINK.with(|sink| String::from_utf8(sink.borrow().clone()).unwrap())
}

/// The lines logged at `level` about `at`.
fn lines_about(logs: &str, level: &str, at: Position) -> usize {
    logs.lines().filter(|line| line.contains(level) && line.contains(&at.lat_e4.to_string()) && line.contains(&at.lon_e4.to_string())).count()
}

fn errors_about(logs: &str, at: Position) -> usize {
    lines_about(logs, "ERROR", at)
}

/// What an asker gets of an area that could not be remade.
fn as_kept() -> Answer {
    Answer { tile: OLD_TILE.to_vec(), data: DATA, importer: IMPORTER_VERSION - 1 }
}

#[tokio::test]
async fn an_area_is_made_kept_and_then_found() {
    let rig = Rig::open();
    let made = rig.areas.get(HERE, None).await.unwrap();
    assert_eq!((made.data, made.importer), (DATA, IMPORTER_VERSION));
    let tile: NetworkTile = serde_json::from_slice(&unzipped(&made.tile)).unwrap();
    assert!(!tile.network.roads.is_empty());
    {
        let areas = rig.repo.areas.lock().unwrap();
        let (kept, at) = &areas[&(HERE, DATA)];
        assert_eq!(unzipped(&kept.osm), street(HERE, 0.0).as_bytes(), "the roads it was made from");
        assert_eq!((&kept.tile, kept.importer, *at), (&made.tile, IMPORTER_VERSION, OffsetDateTime::UNIX_EPOCH));
    }
    assert_eq!(rig.areas.get(HERE, Some(DATA)).await.unwrap(), made);
    assert_eq!(rig.imports(), 1);
}

/// The map around an area shows the streets of the margin too.
#[tokio::test]
async fn the_streets_of_the_margin_are_kept_with_the_areas_own() {
    let rig = Rig::open();
    // one street at the centre and one 600 m north, outside the box
    let (inside, margin) = (street(HERE, 0.0), street(HERE, 0.0054));
    let margin = &margin[margin.find("<node").unwrap()..margin.find("</osm>").unwrap()];
    let margin = margin
        .replace("node id=\"1\"", "node id=\"3\"")
        .replace("node id=\"2\"", "node id=\"4\"")
        .replace("ref=\"1\"", "ref=\"3\"")
        .replace("ref=\"2\"", "ref=\"4\"")
        .replace("way id=\"1\"", "way id=\"2\"")
        .replace("Rue Saint-Germain", "Rue de la Marge");
    let cut = inside.replace("</osm>", &format!("{margin}</osm>"));
    std::fs::write(rig.folder.path().join("cuts").join(HERE.file()), gzipped(cut.as_bytes())).unwrap();
    let answer = rig.areas.get(HERE, None).await.unwrap();
    let areas = rig.repo.areas.lock().unwrap();
    let (kept, _) = &areas[&(HERE, DATA)];
    assert_eq!(kept.tile, answer.tile);
    let tile: NetworkTile = serde_json::from_slice(&unzipped(&kept.tile)).unwrap();
    let mut names: Vec<String> = tile.network.roads.iter().map(|road| road.name.clone()).collect();
    names.sort();
    assert_eq!(names, ["Rue Saint-Germain", "Rue de la Marge"]);
}

/// Two servers overlap during a deploy, and may run different importers.
#[tokio::test]
async fn what_another_server_kept_first_is_what_is_answered() {
    let rig = Rig::open();
    let other = Kept { osm: b"their roads".to_vec(), tile: b"their streets".to_vec(), importer: IMPORTER_VERSION + 1 };
    *rig.repo.other_keeps.lock().unwrap() = Some(other);
    let answer = rig.areas.get(HERE, None).await.unwrap();
    assert_eq!(answer, Answer { tile: b"their streets".to_vec(), data: DATA, importer: IMPORTER_VERSION + 1 });
    assert_eq!(rig.imports(), 1);
}

#[tokio::test]
async fn an_area_that_cannot_be_read_back_is_unavailable() {
    for told in [|repo: &FakeRepo| &repo.keep_loses, |repo: &FakeRepo| &repo.unreadable_once_kept] as [fn(&FakeRepo) -> &AtomicBool; 2] {
        let logs = capture_logs();
        let rig = Rig::open();
        told(&rig.repo).store(true, Ordering::SeqCst);
        assert_eq!(rig.areas.get(HERE, None).await, Err(AreaError::Unavailable));
        assert_eq!(errors_about(&logs(), HERE), 1, "{}", logs());
    }
}

#[tokio::test(start_paused = true)]
async fn an_import_that_takes_long_is_logged_once_and_still_kept() {
    let logs = capture_logs();
    let warnings = || logs().lines().filter(|line| line.contains("WARN") && line.contains(&HERE.lat_e4.to_string())).count();
    let mut rig = Rig::new(2);
    let asker = rig.ask(HERE);
    rig.begun.recv().await.unwrap();
    tokio::time::advance(Duration::from_secs(19)).await;
    tokio::task::yield_now().await;
    assert_eq!(warnings(), 0, "{}", logs());
    assert_eq!(pass_time(asker).await.0, Err(AreaError::Timeout));
    for _ in 0..10 {
        tokio::time::advance(Duration::from_secs(20)).await;
        tokio::task::yield_now().await;
    }
    assert_eq!(warnings(), 1, "{}", logs());
    rig.gate = None;
    rig.settled().await;
    assert_eq!((rig.imports(), rig.kept()), (1, 1));
}

#[tokio::test]
async fn ten_requests_at_once_import_once() {
    let mut rig = Rig::new(2);
    let askers: Vec<_> = (0..10).map(|_| rig.ask(HERE)).collect();
    rig.joined(HERE, 10).await;
    rig.gate = None;
    let mut answers = Vec::new();
    for asker in askers {
        answers.push(asker.await.unwrap().unwrap());
    }
    assert!(answers.iter().all(|answer| answer == &answers[0]));
    assert_eq!((rig.imports(), rig.kept()), (1, 1));
}

#[tokio::test]
async fn a_request_that_missed_the_store_just_before_a_job_ended_does_not_import_again() {
    let rig = Rig::open();
    let (release, held) = oneshot::channel();
    *rig.repo.hold_find.lock().unwrap() = Some(held);
    let late = rig.ask(HERE);
    until(|| rig.repo.hold_find.lock().unwrap().is_none()).await;
    let first = rig.areas.get(HERE, None).await.unwrap();
    rig.settled().await;
    release.send(()).unwrap();
    assert_eq!(late.await.unwrap().unwrap(), first);
    assert_eq!(rig.imports(), 1);
}

#[tokio::test]
async fn the_work_goes_on_when_the_asker_leaves() {
    let mut rig = Rig::new(2);
    let asker = rig.ask(HERE);
    rig.begun.recv().await.unwrap();
    asker.abort();
    assert!(asker.await.unwrap_err().is_cancelled());
    rig.gate = None;
    rig.settled().await;
    assert_eq!((rig.imports(), rig.kept()), (1, 1));
}

#[tokio::test]
async fn a_panic_or_an_error_keeps_nothing() {
    let logs = capture_logs();
    let rig = Rig::new(2);
    for step in [Step::Fail, Step::Panic] {
        rig.let_one(step);
        assert_eq!(rig.areas.get(HERE, None).await, Err(AreaError::Unavailable));
        assert_eq!(rig.kept(), 0);
    }
    assert_eq!(errors_about(&logs(), HERE), 2, "{}", logs());
    rig.let_one(Step::Go);
    rig.areas.get(HERE, None).await.unwrap();
    assert_eq!((rig.imports(), rig.kept()), (3, 1));
}

#[tokio::test]
async fn a_job_that_panics_does_not_leave_its_area_stuck() {
    let logs = capture_logs();
    let rig = Rig::open();
    rig.repo.keep_panics.store(true, Ordering::SeqCst);
    assert_eq!(rig.areas.get(HERE, None).await, Err(AreaError::Unavailable));
    assert_eq!(errors_about(&logs(), HERE), 1, "{}", logs());
    rig.areas.get(HERE, None).await.unwrap();
    assert_eq!((rig.imports(), rig.kept()), (2, 1));
}

#[tokio::test]
async fn no_street_in_the_box_is_no_roads() {
    let rig = Rig::open();
    assert_eq!(rig.areas.get(EMPTY, None).await, Err(AreaError::NoRoads));
    assert_eq!((rig.imports(), rig.kept()), (1, 0));
}

#[tokio::test]
async fn a_failure_to_keep_is_unavailable() {
    let logs = capture_logs();
    let rig = Rig::open();
    rig.repo.keep_fails.store(true, Ordering::SeqCst);
    assert_eq!(rig.areas.get(HERE, None).await, Err(AreaError::Unavailable));
    assert_eq!(errors_about(&logs(), HERE), 1, "{}", logs());
    assert_eq!(rig.kept(), 0);
    rig.areas.get(HERE, None).await.unwrap();
    assert_eq!((rig.imports(), rig.kept()), (2, 1));
}

#[tokio::test]
async fn a_store_that_cannot_be_read_is_unavailable_and_nothing_is_imported() {
    for error in [RepoError::Unavailable, RepoError::Corrupt] {
        let logs = capture_logs();
        let rig = Rig::open();
        *rig.repo.find_error.lock().unwrap() = Some(error);
        assert_eq!(rig.areas.get(HERE, None).await, Err(AreaError::Unavailable));
        assert_eq!(errors_about(&logs(), HERE), 1, "{}", logs());
        assert_eq!(rig.imports(), 0);
    }
}

#[tokio::test]
async fn two_areas_are_imported_at_once() {
    let mut rig = Rig::new(2);
    let askers = [rig.ask(HERE), rig.ask(THERE)];
    // both have begun while neither has ended
    until(|| rig.imports() == 2).await;
    rig.gate = None;
    for asker in askers {
        asker.await.unwrap().unwrap();
    }
    assert_eq!(rig.kept(), 2);
}

#[tokio::test(start_paused = true)]
async fn a_full_queue_is_busy() {
    let mut rig = Rig::new(1);
    let first = rig.ask(HERE);
    rig.begun.recv().await.unwrap();
    let second = rig.ask(THERE);
    let third = rig.ask(THERE);
    rig.joined(THERE, 2).await;
    let (answer, took) = pass_time(second).await;
    assert_eq!(answer, Err(AreaError::Busy));
    assert!((Duration::from_secs(5)..=Duration::from_secs(6)).contains(&took), "{took:?}");
    assert_eq!(third.await.unwrap(), Err(AreaError::Busy), "everyone who asked");
    rig.gate = None;
    first.await.unwrap().unwrap();
    rig.areas.get(THERE, None).await.unwrap();
    assert_eq!((rig.imports(), rig.kept()), (2, 2));
}

#[tokio::test(start_paused = true)]
async fn a_slow_import_times_out() {
    let mut rig = Rig::new(1);
    let first = rig.ask(HERE);
    rig.begun.recv().await.unwrap();
    let (answer, took) = pass_time(first).await;
    assert_eq!(answer, Err(AreaError::Timeout));
    assert!((Duration::from_secs(20)..=Duration::from_secs(21)).contains(&took), "{took:?}");
    // the import goes on, and still has its turn
    let other = rig.ask(THERE);
    rig.joined(THERE, 1).await;
    assert_eq!(pass_time(other).await.0, Err(AreaError::Busy));
    // the same request joins the job, and what it makes late is kept
    let again = rig.ask(HERE);
    rig.joined(HERE, 1).await;
    rig.gate = None;
    again.await.unwrap().unwrap();
    assert_eq!((rig.imports(), rig.kept()), (1, 1));
}

#[tokio::test]
async fn an_unlisted_place_is_not_covered() {
    let rig = Rig::open();
    let unlisted = Position { lat_e4: HERE.lat_e4 + 1, ..HERE };
    for at in [unlisted, IN_A_CITY] {
        assert_eq!(rig.areas.get(at, None).await, Err(AreaError::NotCovered), "{at:?}");
    }
    assert_eq!((rig.imports(), rig.kept()), (0, 0));
}

#[tokio::test]
async fn a_listed_place_whose_cut_is_missing_is_unavailable() {
    let logs = capture_logs();
    let rig = Rig::open();
    assert_eq!(rig.areas.get(NO_CUT, None).await, Err(AreaError::Unavailable));
    assert_eq!(errors_about(&logs(), NO_CUT), 1, "{}", logs());
    assert_eq!((rig.imports(), rig.kept()), (0, 0));
    // and one that is not gzip
    std::fs::write(rig.folder.path().join("cuts").join(NO_CUT.file()), "not gzip").unwrap();
    assert_eq!(rig.areas.get(NO_CUT, None).await, Err(AreaError::Unavailable));
    assert_eq!(errors_about(&logs(), NO_CUT), 2, "{}", logs());
    assert_eq!((rig.imports(), rig.kept()), (0, 0));
}

#[test]
fn a_folder_without_a_list_a_date_or_cuts_is_refused_saying_which() {
    let refused = |folder: &Path, saying: &str| {
        let reason = Source::open(folder).err().expect(saying);
        assert!(reason.contains(saying), "{reason}");
    };
    let folder = folder();
    let list = folder.path().join("places.json");
    Source::open(folder.path()).unwrap();
    std::fs::remove_dir_all(folder.path().join("cuts")).unwrap();
    refused(folder.path(), "cuts");
    std::fs::write(&list, r#"{"data":"April 2026","places":[]}"#).unwrap();
    refused(folder.path(), "April 2026");
    std::fs::write(&list, "{").unwrap();
    refused(folder.path(), "places.json");
    std::fs::remove_file(&list).unwrap();
    refused(folder.path(), "places.json");
}

#[tokio::test]
async fn a_kept_area_is_found_after_its_place_left_the_list() {
    let rig = Rig::open();
    let made = rig.areas.get(HERE, None).await.unwrap();
    let folder = refreshed(&[THERE]);
    let areas = rig.restarted(Some(folder.path()));
    assert_eq!(areas.get(HERE, Some(DATA)).await, Ok(made));
    assert_eq!(areas.get(HERE, None).await, Err(AreaError::NotCovered), "the refreshed data has none");
    assert_eq!(rig.imports(), 1);
}

#[tokio::test]
async fn kept_areas_are_answered_without_a_source() {
    let rig = Rig::open();
    let made = rig.areas.get(HERE, None).await.unwrap();
    let areas = rig.restarted(None);
    assert_eq!(areas.get(HERE, Some(DATA)).await, Ok(made));
    assert_eq!(areas.get(THERE, Some(DATA)).await, Err(AreaError::Unavailable));
    assert_eq!(rig.imports(), 1);
    // an old one is remade all the same, from what is kept
    rig.keeps(THERE, &street(THERE, 0.0), IMPORTER_VERSION - 1);
    assert_eq!(areas.get(THERE, Some(DATA)).await.unwrap().importer, IMPORTER_VERSION);
    assert_eq!(rig.imports(), 2);
}

#[tokio::test]
async fn an_older_date_with_nothing_kept_is_gone() {
    let rig = Rig::open();
    let unlisted = Position { lat_e4: HERE.lat_e4 + 1, ..HERE };
    for at in [HERE, unlisted] {
        assert_eq!(rig.areas.get(at, Some(date!(2026 - 01 - 01))).await, Err(AreaError::DataGone { current: DATA }), "{at:?}");
    }
    assert_eq!((rig.imports(), rig.kept()), (0, 0));
}

#[tokio::test]
async fn two_dates_at_one_place_keep_their_own_streets() {
    let rig = Rig::open();
    let first = rig.areas.get(HERE, None).await.unwrap();
    let folder = refreshed(&[HERE]);
    let areas = rig.restarted(Some(folder.path()));
    let second = areas.get(HERE, None).await.unwrap();
    assert_eq!((second.data, names(&second.tile)), (REFRESHED, vec!["Rue Neuve".to_string()]));
    assert_eq!(areas.get(HERE, Some(DATA)).await, Ok(first.clone()));
    assert_eq!(areas.get(HERE, Some(REFRESHED)).await, Ok(second));
    assert_eq!(names(&first.tile), ["Rue Saint-Germain"]);
    assert_eq!((rig.imports(), rig.kept()), (2, 2));
}

#[tokio::test]
async fn a_newer_importer_reads_the_kept_roads_again() {
    let rig = Rig::open();
    let roads = street(HERE, 0.0).replace("Rue Saint-Germain", "Rue Gardée");
    rig.keeps(HERE, &roads, IMPORTER_VERSION - 1);
    // the source's file is not read
    std::fs::remove_file(rig.folder.path().join("cuts").join(HERE.file())).unwrap();
    let answer = rig.areas.get(HERE, None).await.unwrap();
    assert_eq!((answer.data, answer.importer, names(&answer.tile)), (DATA, IMPORTER_VERSION, vec!["Rue Gardée".to_string()]));
    assert_eq!(rig.row(HERE), (answer.tile.clone(), IMPORTER_VERSION));
    assert_eq!(unzipped(&rig.repo.areas.lock().unwrap()[&(HERE, DATA)].0.osm), roads.as_bytes(), "the roads stay");
    assert_eq!(rig.areas.get(HERE, None).await, Ok(answer));
    assert_eq!(rig.imports(), 1);
}

#[tokio::test]
async fn a_newer_importer_that_fails_leaves_the_kept_tile() {
    let rig = Rig::new(2);
    rig.keeps(HERE, &street(HERE, 0.0), IMPORTER_VERSION - 1);
    for step in [Step::Fail, Step::Panic] {
        let logs = capture_logs();
        rig.let_one(step);
        assert_eq!(rig.areas.get(HERE, None).await, Ok(as_kept()));
        assert_eq!(lines_about(&logs(), "WARN", HERE), 1, "{}", logs());
        assert_eq!(rig.row(HERE), (OLD_TILE.to_vec(), IMPORTER_VERSION - 1));
    }
    // the store does not take it
    let logs = capture_logs();
    rig.repo.remake_fails.store(true, Ordering::SeqCst);
    rig.let_one(Step::Go);
    assert_eq!(rig.areas.get(HERE, None).await, Ok(as_kept()));
    assert_eq!(lines_about(&logs(), "WARN", HERE), 1, "{}", logs());
    assert_eq!(rig.row(HERE), (OLD_TILE.to_vec(), IMPORTER_VERSION - 1));
    // no failure is remembered
    rig.let_one(Step::Go);
    assert_eq!(rig.areas.get(HERE, None).await.unwrap().importer, IMPORTER_VERSION);
    assert_eq!(rig.imports(), 4);
}

#[tokio::test]
async fn a_tile_of_a_newer_importer_is_served_as_it_is() {
    let rig = Rig::open();
    rig.keeps(HERE, &street(HERE, 0.0), IMPORTER_VERSION + 1);
    assert_eq!(rig.areas.get(HERE, None).await, Ok(Answer { tile: OLD_TILE.to_vec(), data: DATA, importer: IMPORTER_VERSION + 1 }));
    assert_eq!(rig.imports(), 0);
}

#[tokio::test]
async fn a_remade_area_that_cannot_be_read_back_is_answered_as_it_was() {
    let logs = capture_logs();
    let rig = Rig::open();
    rig.keeps(HERE, &street(HERE, 0.0), IMPORTER_VERSION - 1);
    rig.repo.unreadable_once_kept.store(true, Ordering::SeqCst);
    assert_eq!(rig.areas.get(HERE, None).await, Ok(as_kept()));
    assert_eq!(lines_about(&logs(), "WARN", HERE), 1, "{}", logs());
}

#[tokio::test]
async fn what_another_server_remade_first_is_what_is_answered() {
    let rig = Rig::open();
    rig.keeps(HERE, &street(HERE, 0.0), IMPORTER_VERSION - 1);
    *rig.repo.other_remakes.lock().unwrap() = Some((b"their streets".to_vec(), IMPORTER_VERSION + 1));
    let answer = rig.areas.get(HERE, None).await;
    assert_eq!(answer, Ok(Answer { tile: b"their streets".to_vec(), data: DATA, importer: IMPORTER_VERSION + 1 }));
    assert_eq!(rig.imports(), 1);
}

#[tokio::test]
async fn two_askers_of_an_old_tile_import_once() {
    let mut rig = Rig::new(2);
    rig.keeps(HERE, &street(HERE, 0.0), IMPORTER_VERSION - 1);
    let askers = [rig.ask(HERE), rig.ask(HERE)];
    rig.joined(HERE, 2).await;
    rig.gate = None;
    let mut answers = Vec::new();
    for asker in askers {
        answers.push(asker.await.unwrap().unwrap());
    }
    assert_eq!(answers[0], answers[1]);
    assert_eq!((answers[0].importer, rig.imports()), (IMPORTER_VERSION, 1));
}

#[tokio::test]
async fn a_request_that_saw_the_old_tile_just_before_a_remake_ended_does_not_import_again() {
    let rig = Rig::open();
    rig.keeps(HERE, &street(HERE, 0.0), IMPORTER_VERSION - 1);
    let (release, held) = oneshot::channel();
    *rig.repo.hold_find.lock().unwrap() = Some(held);
    let late = rig.ask(HERE);
    until(|| rig.repo.hold_find.lock().unwrap().is_none()).await;
    let first = rig.areas.get(HERE, None).await.unwrap();
    rig.settled().await;
    release.send(()).unwrap();
    assert_eq!(late.await.unwrap(), Ok(first));
    assert_eq!(rig.imports(), 1);
}

/// A remake waits its turn as a new area does.
#[tokio::test(start_paused = true)]
async fn a_remake_that_is_busy_answers_the_kept_tile() {
    let logs = capture_logs();
    let mut rig = Rig::new(1);
    rig.keeps(HERE, &street(HERE, 0.0), IMPORTER_VERSION - 1);
    let other = rig.ask(THERE);
    rig.begun.recv().await.unwrap();
    let asker = rig.ask(HERE);
    rig.joined(HERE, 1).await;
    let (answer, took) = pass_time(asker).await;
    assert_eq!(answer, Ok(as_kept()));
    assert!((Duration::from_secs(5)..=Duration::from_secs(6)).contains(&took), "{took:?}");
    assert_eq!(lines_about(&logs(), "WARN", HERE), 1, "{}", logs());
    rig.gate = None;
    other.await.unwrap().unwrap();
    assert_eq!(rig.areas.get(HERE, None).await.unwrap().importer, IMPORTER_VERSION);
    assert_eq!(rig.imports(), 2);
}

#[tokio::test(start_paused = true)]
async fn a_slow_remake_answers_the_kept_tile_and_is_kept_later() {
    let logs = capture_logs();
    let mut rig = Rig::new(2);
    rig.keeps(HERE, &street(HERE, 0.0), IMPORTER_VERSION - 1);
    let asker = rig.ask(HERE);
    until(|| rig.imports() == 1).await;
    let (answer, took) = pass_time(asker).await;
    assert_eq!(answer, Ok(as_kept()));
    assert!((Duration::from_secs(20)..=Duration::from_secs(21)).contains(&took), "{took:?}");
    assert!(logs().lines().any(|line| line.contains("WARN") && line.contains("not remade")), "{}", logs());
    rig.gate = None;
    rig.settled().await;
    assert_eq!(rig.row(HERE).1, IMPORTER_VERSION);
    assert_eq!(rig.areas.get(HERE, None).await.unwrap().importer, IMPORTER_VERSION);
    assert_eq!(rig.imports(), 1);
}

#[tokio::test]
async fn a_remake_that_finds_no_street_in_the_box_answers_the_kept_tile() {
    let logs = capture_logs();
    let rig = Rig::open();
    rig.keeps(HERE, &street(HERE, 0.0054), IMPORTER_VERSION - 1);
    assert_eq!(rig.areas.get(HERE, None).await, Ok(as_kept()));
    assert_eq!(lines_about(&logs(), "WARN", HERE), 1, "{}", logs());
    assert_eq!(rig.row(HERE), (OLD_TILE.to_vec(), IMPORTER_VERSION - 1));
    assert_eq!(rig.imports(), 1);
}

/// Which date is meant cannot be known.
#[tokio::test]
async fn no_source_and_no_date_is_unavailable() {
    let rig = Rig::open();
    rig.areas.get(HERE, None).await.unwrap();
    assert_eq!(rig.restarted(None).get(HERE, None).await, Err(AreaError::Unavailable));
}
