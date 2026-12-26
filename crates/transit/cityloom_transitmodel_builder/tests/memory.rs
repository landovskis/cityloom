//! The transform's memory does not grow with the rows of `stop_times.txt`. One test: the allocator counts everything
//! the program holds.
mod support;

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

use cityloom_transitmodel_builder::gtfs;
use support::{Files, H, MONDAY, feed};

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
    let before = LIVE.load(Ordering::SeqCst);
    PEAK.store(before, Ordering::SeqCst);
    let network = gtfs::transform(&zip, dir.path(), MONDAY, &feed()).expect("the feed is read");
    let peak = PEAK.load(Ordering::SeqCst) - before;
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
    let (peak_20, _) = peak_of(20);
    let (peak_200, stop_times_bytes_200) = peak_of(200);
    assert!(peak_200.saturating_sub(peak_20) < stop_times_bytes_200 / 4, "{peak_20} {peak_200} {stop_times_bytes_200}");
}
