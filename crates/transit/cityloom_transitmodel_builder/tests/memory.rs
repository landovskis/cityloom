//! The transform's memory does not grow with the rows of `stop_times.txt` when trips share their timings, nor as
//! patterns times dates. The allocator
//! counts everything the program holds, so each test takes its turn.
mod support;

use std::alloc::{GlobalAlloc, Layout, System};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use cityloom_transitmodel::schedule::TransitNetwork;
use cityloom_transitmodel_builder::gtfs;
use support::{Files, H, MONDAY, feed};
use time::macros::date;

static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

/// The system's allocator, keeping the bytes held now and the most held.
struct Counting;

fn grow(bytes: usize) {
    PEAK.fetch_max(LIVE.fetch_add(bytes, Ordering::SeqCst) + bytes, Ordering::SeqCst);
}

// SAFETY: every call is the system allocator's; the counters touch no memory of the caller's.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        grow(layout.size());
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size(), Ordering::SeqCst);
        unsafe { System.dealloc(pointer, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// Held by the test that is measuring.
static TURN: Mutex<()> = Mutex::new(());

fn take_turn() -> MutexGuard<'static, ()> {
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The network read from the zip, and the most held while reading it, above what was held before.
fn transform_measured(zip: &Path, scratch: &Path) -> (TransitNetwork, usize) {
    let before = LIVE.load(Ordering::SeqCst);
    PEAK.store(before, Ordering::SeqCst);
    let network = gtfs::transform(zip, scratch, MONDAY, &feed()).expect("the feed is read");
    (network, PEAK.load(Ordering::SeqCst) - before)
}

/// The most held while transforming 500 trips of one pattern of `stops` stops, above what was held before; and the
/// size of its `stop_times.txt`.
fn peak_of(stops: u32) -> (usize, usize) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let zip = dir.path().join("feed.zip");
    let names: Vec<String> = (0..stops).map(|i| format!("S{i:03}")).collect();
    let stop_times_bytes = {
        let mut files = Files::new();
        files.set("stops.txt", "stop_id,stop_name,stop_lat,stop_lon\n");
        for name in &names {
            files.append("stops.txt", &format!("{name},{name},45.0,-73.0\n"));
        }
        for trip in 0..500 {
            let calls: Vec<(&str, u32)> = names.iter().zip(0..).map(|(name, i)| (name.as_str(), 6 * H + trip * 60 + i * 30)).collect();
            files.trip("WK", &format!("T{trip:03}"), 0, &calls);
        }
        std::fs::write(&zip, files.zip()).expect("the zip is written");
        files.0["stop_times.txt"].len()
    };
    let (network, peak) = transform_measured(&zip, dir.path());
    let patterns = &network.routes[0].patterns;
    assert_eq!(patterns.len(), 1);
    assert_eq!(patterns[0].service_days.len(), 1);
    assert_eq!(patterns[0].service_days[0].trips.len(), 500);
    assert_eq!(patterns[0].timings.len(), 1, "the trips share their timing");
    assert_eq!(patterns[0].timings[0].len(), stops as usize);
    (peak, stop_times_bytes)
}

#[test]
fn memory_does_not_grow_with_the_rows_of_stop_times() {
    let _turn = take_turn();
    let (peak_20, _) = peak_of(20);
    let (peak_200, stop_times_bytes_200) = peak_of(200);
    assert!(peak_200.saturating_sub(peak_20) < stop_times_bytes_200 / 4, "{peak_20} {peak_200} {stop_times_bytes_200}");
}

/// The most held while transforming `patterns` patterns of one service that has `dates` rows in `calendar_dates.txt`,
/// half adding a date and half removing one.
fn peak_with_dates(patterns: u32, dates: u32) -> usize {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let zip = dir.path().join("feed.zip");
    {
        let mut files = Files::new();
        files.set("stops.txt", "stop_id,stop_name,stop_lat,stop_lon\nA,Alpha,45.0,-73.0\n");
        for i in 0..patterns {
            let stop = format!("S{i:04}");
            files.append("stops.txt", &format!("{stop},{stop},45.0,-73.0\n"));
            files.trip("WK", &format!("T{i:04}"), 0, &[("A", 6 * H), (&stop, 7 * H)]);
        }
        let mut rows = String::from("service_id,date,exception_type\n");
        let days = std::iter::successors(Some(date!(2000 - 01 - 01)), |day| day.next_day());
        for (day, i) in days.zip(0..dates) {
            rows.push_str(&format!("WK,{}{:02}{:02},{}\n", day.year(), u8::from(day.month()), day.day(), 1 + i % 2));
        }
        files.set("calendar_dates.txt", &rows);
        std::fs::write(&zip, files.zip()).expect("the zip is written");
    }
    let (network, peak) = transform_measured(&zip, dir.path());
    let read = &network.routes[0].patterns;
    assert_eq!(read.len(), patterns as usize);
    for pattern in read {
        let day = &pattern.service_days[0];
        assert_eq!(day.added.len() + day.removed.len(), dates as usize);
    }
    peak
}

#[test]
fn memory_does_not_grow_as_patterns_times_dates() {
    let _turn = take_turn();
    let (patterns, dates) = (500, 5000);
    let few = peak_with_dates(patterns, 2);
    let many = peak_with_dates(patterns, dates);
    // A copy of the dates in each pattern would be at least four bytes for each pattern and date.
    assert!(many.saturating_sub(few) < (patterns * dates) as usize, "{few} {many}");
}
