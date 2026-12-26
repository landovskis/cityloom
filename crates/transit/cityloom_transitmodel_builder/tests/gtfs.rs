//! The GTFS reader, against small feeds written here. The zips are "stored" (uncompressed), made by hand.
use std::collections::BTreeMap;

use cityloom_transitmodel::{Agency, Pattern, Period, Route};
use cityloom_transitmodel_builder::gtfs::{GtfsError, GtfsFeed};
use time::Date;
use time::macros::date;

const MONDAY: Date = date!(2026 - 01 - 05);

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for byte in data {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

fn zip(files: &BTreeMap<String, String>) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, content) in files {
        let offset = out.len() as u32;
        let crc = crc32(content.as_bytes());
        let size = content.len() as u32;
        let name_len = name.len() as u16;
        out.extend(0x0403_4b50u32.to_le_bytes());
        out.extend(20u16.to_le_bytes());
        out.extend([0u8; 2 + 2 + 2]);
        out.extend(0x21u16.to_le_bytes());
        out.extend(crc.to_le_bytes());
        out.extend(size.to_le_bytes());
        out.extend(size.to_le_bytes());
        out.extend(name_len.to_le_bytes());
        out.extend(0u16.to_le_bytes());
        out.extend(name.as_bytes());
        out.extend(content.as_bytes());

        central.extend(0x0201_4b50u32.to_le_bytes());
        central.extend(20u16.to_le_bytes());
        central.extend(20u16.to_le_bytes());
        central.extend([0u8; 2 + 2 + 2]);
        central.extend(0x21u16.to_le_bytes());
        central.extend(crc.to_le_bytes());
        central.extend(size.to_le_bytes());
        central.extend(size.to_le_bytes());
        central.extend(name_len.to_le_bytes());
        central.extend([0u8; 2 + 2 + 2 + 2 + 4]);
        central.extend(offset.to_le_bytes());
        central.extend(name.as_bytes());
    }
    let central_offset = out.len() as u32;
    let count = files.len() as u16;
    out.extend(&central);
    out.extend(0x0605_4b50u32.to_le_bytes());
    out.extend([0u8; 4]);
    out.extend(count.to_le_bytes());
    out.extend(count.to_le_bytes());
    out.extend((central.len() as u32).to_le_bytes());
    out.extend(central_offset.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out
}

fn hms(secs: u32) -> String {
    format!("{:02}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
}

const H: u32 = 3600;

/// A feed in files: one agency, one route R1 and stops A, B, C, with the weekday service WK all of 2026.
struct Files(BTreeMap<String, String>);

impl Files {
    fn new() -> Files {
        let mut f = Files(BTreeMap::new());
        f.set("agency.txt", "agency_id,agency_name,agency_url,agency_timezone\nA1,Metro,http://example.test,America/Montreal\n");
        f.set("routes.txt", "route_id,agency_id,route_short_name,route_long_name,route_type\nR1,A1,10,Main Street,3\n");
        f.set("stops.txt", "stop_id,stop_name,stop_lat,stop_lon\nA,Alpha,45.0,-73.0\nB,Bravo,45.1,-73.1\nC,Charlie,45.2,-73.2\n");
        f.set("trips.txt", "route_id,service_id,trip_id,direction_id\n");
        f.set("stop_times.txt", "trip_id,arrival_time,departure_time,stop_id,stop_sequence\n");
        f.set("calendar.txt", &format!("{CAL}WK,1,1,1,1,1,0,0,20260101,20261231\n"));
        f
    }

    fn set(&mut self, name: &str, content: &str) -> &mut Files {
        self.0.insert(name.to_string(), content.to_string());
        self
    }

    fn append(&mut self, name: &str, rows: &str) -> &mut Files {
        self.0.get_mut(name).expect("the file exists").push_str(rows);
        self
    }

    fn without(&mut self, name: &str) -> &mut Files {
        self.0.remove(name);
        self
    }

    /// A trip of route R1 with its stops and their times in seconds, the first one's departure being its start.
    fn trip(&mut self, service: &str, id: &str, direction: u8, stops: &[(&str, u32)]) -> &mut Files {
        self.append("trips.txt", &format!("R1,{service},{id},{direction}\n"));
        for (i, (stop, secs)) in stops.iter().enumerate() {
            let t = hms(*secs);
            self.append("stop_times.txt", &format!("{id},{t},{t},{stop},{}\n", i + 1));
        }
        self
    }

    /// A trip over A then B, ten minutes apart, starting at `start`.
    fn ab(&mut self, service: &str, id: &str, start: u32) -> &mut Files {
        self.trip(service, id, 0, &[("A", start), ("B", start + 600)])
    }

    fn zip(&self) -> Vec<u8> {
        zip(&self.0)
    }

    fn feed(&self) -> GtfsFeed {
        GtfsFeed::from_zip(&self.zip()).expect("the feed is read")
    }
}

const CAL: &str = "service_id,monday,tuesday,wednesday,thursday,friday,saturday,sunday,start_date,end_date\n";

fn only_pattern(feed: &GtfsFeed) -> Pattern {
    let mut patterns = feed.patterns("R1");
    assert_eq!(patterns.len(), 1, "one pattern: {patterns:?}");
    patterns.remove(0)
}

fn rate(feed: &GtfsFeed, pattern: &Pattern, week: Date, period: Period) -> f64 {
    feed.trips_per_hour(&pattern.id, week, period).expect("a rate")
}

fn assert_close(actual: f64, expected: f64, what: &str) {
    assert!((actual - expected).abs() < 1e-9, "{what}: {actual} is not {expected}");
}

#[test]
fn agencies_and_routes_are_read() {
    let mut files = Files::new();
    files.set(
        "routes.txt",
        "route_id,agency_id,route_short_name,route_long_name,route_type\nR2,A1,20,Second Avenue,3\nR1,A1,10,Main Street,3\nR3,A1,30,The Ferry,4\n",
    );
    let feed = files.feed();
    assert_eq!(feed.agencies(), [Agency { id: "A1".into(), name: "Metro".into() }]);
    let route = |id: &str, short: &str, long: &str, kind: u16| Route {
        id: id.into(),
        agency_id: "A1".into(),
        short_name: short.into(),
        long_name: long.into(),
        route_type: kind,
    };
    assert_eq!(feed.routes(), [route("R1", "10", "Main Street", 3), route("R2", "20", "Second Avenue", 3), route("R3", "30", "The Ferry", 4)]);
}

#[test]
fn patterns_group_trips_by_direction_and_stops() {
    let mut files = Files::new();
    files.set("calendar.txt", &format!("{CAL}WK,1,1,1,1,1,0,0,20260101,20261231\n"));
    // T1's rows are written out of order: the stop sequence orders them.
    files.append("trips.txt", "R1,WK,T1,0\n");
    files.append("stop_times.txt", "T1,08:10:00,08:10:00,C,3\nT1,08:00:00,08:00:00,A,1\nT1,08:05:00,08:05:00,B,2\n");
    files.trip("WK", "T2", 0, &[("A", 9 * H), ("B", 9 * H + 300), ("C", 9 * H + 600)]);
    files.trip("WK", "T3", 0, &[("A", 10 * H), ("C", 10 * H + 600)]);
    files.trip("WK", "T4", 1, &[("C", 8 * H), ("B", 8 * H + 300), ("A", 8 * H + 600)]);
    let feed = files.feed();
    let patterns = feed.patterns("R1");
    let mut shapes: Vec<(u8, Vec<String>)> = patterns.iter().map(|p| (p.direction, p.stops.clone())).collect();
    shapes.sort();
    let stops = |s: &[&str]| s.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(shapes, [(0, stops(&["A", "B", "C"])), (0, stops(&["A", "C"])), (1, stops(&["C", "B", "A"]))]);
    let mut ids: Vec<&str> = patterns.iter().map(|p| p.id.as_str()).collect();
    for p in &patterns {
        assert_eq!(p.route_id, "R1");
        assert!(p.id.starts_with(&format!("R1:{}:", p.direction)), "{}", p.id);
    }
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 3, "the ids differ");
    assert_eq!(feed.patterns("R1"), patterns, "the same on a second ask");
    assert_eq!(files.feed().patterns("R1"), patterns, "the same on a second read");
    assert!(feed.patterns("nothing").is_empty());
}

#[test]
fn pattern_shape_follows_shapes_txt() {
    let mut files = Files::new();
    files.set("trips.txt", "route_id,service_id,trip_id,direction_id,shape_id\nR1,WK,T1,0,S1\n");
    files.append("stop_times.txt", "T1,08:00:00,08:00:00,A,1\nT1,08:10:00,08:10:00,B,2\n");
    files.set("shapes.txt", "shape_id,shape_pt_lat,shape_pt_lon,shape_pt_sequence\nS1,45.2,-73.2,3\nS1,45.0,-73.0,1\nS1,45.1,-73.1,2\nS9,50.0,-70.0,1\n");
    let feed = files.feed();
    assert_eq!(only_pattern(&feed).shape, [(45.0, -73.0), (45.1, -73.1), (45.2, -73.2)]);

    let mut plain = Files::new();
    plain.ab("WK", "T1", 8 * H);
    assert!(only_pattern(&plain.feed()).shape.is_empty());
}

#[test]
fn weekday_buses_per_hour_per_period() {
    let mut files = Files::new();
    let starts = [5 * H, 6 * H, 7 * H, 8 * H, 9 * H, 12 * H, 15 * H, 17 * H + 1800, 18 * H, 20 * H, 23 * H];
    for (i, start) in starts.iter().enumerate() {
        files.ab("WK", &format!("T{i}"), *start);
    }
    let feed = files.feed();
    let p = only_pattern(&feed);
    // 06:00, 07:00, 08:00 | 09:00, 12:00 | 15:00, 17:30 | 18:00, 20:00; a trip at a window's end is the next one's.
    assert_close(rate(&feed, &p, MONDAY, Period::WeekdayMorningPeak), 3.0 / 3.0, "morning peak");
    assert_close(rate(&feed, &p, MONDAY, Period::WeekdayMidday), 2.0 / 6.0, "midday");
    assert_close(rate(&feed, &p, MONDAY, Period::WeekdayEveningPeak), 2.0 / 3.0, "evening peak");
    assert_close(rate(&feed, &p, MONDAY, Period::WeekdayEvening), 2.0 / 5.0, "evening");
    assert_close(rate(&feed, &p, MONDAY, Period::Saturday), 0.0, "no Saturday service");
    assert_close(rate(&feed, &p, MONDAY, Period::Sunday), 0.0, "no Sunday service");
}

#[test]
fn saturday_and_sunday_use_their_own_service() {
    let mut files = Files::new();
    files.set("calendar.txt", &format!("{CAL}WK,1,1,1,1,1,0,0,20260101,20261231\nSA,0,0,0,0,0,1,0,20260101,20261231\nSU,0,0,0,0,0,0,1,20260101,20261231\n"));
    files.ab("WK", "W1", 8 * H).ab("WK", "W2", 10 * H);
    for (i, h) in [8, 9, 10, 11].iter().enumerate() {
        files.ab("SA", &format!("S{i}"), h * H);
    }
    files.ab("SU", "U1", 8 * H);
    let feed = files.feed();
    let p = only_pattern(&feed);
    assert_close(rate(&feed, &p, MONDAY, Period::Saturday), 4.0 / 15.0, "Saturday");
    assert_close(rate(&feed, &p, MONDAY, Period::Sunday), 1.0 / 15.0, "Sunday");
    assert_close(rate(&feed, &p, MONDAY, Period::WeekdayMorningPeak), 1.0 / 3.0, "weekday morning");
    assert_close(rate(&feed, &p, MONDAY, Period::WeekdayMidday), 1.0 / 6.0, "weekday midday");
}

#[test]
fn calendar_start_and_end_dates_limit_service() {
    let mut files = Files::new();
    files.set("calendar.txt", &format!("{CAL}WK,1,1,1,1,1,0,0,20260201,20261231\n"));
    files.ab("WK", "T1", 8 * H);
    let feed = files.feed();
    let p = only_pattern(&feed);
    assert_close(rate(&feed, &p, MONDAY, Period::WeekdayMorningPeak), 0.0, "before the start date");
    assert_close(rate(&feed, &p, date!(2026 - 02 - 02), Period::WeekdayMorningPeak), 1.0 / 3.0, "after the start date");

    let mut ended = Files::new();
    ended.set("calendar.txt", &format!("{CAL}WK,1,1,1,1,1,0,0,20260101,20260106\n"));
    ended.ab("WK", "T1", 8 * H);
    let feed = ended.feed();
    let p = only_pattern(&feed);
    assert_close(rate(&feed, &p, MONDAY, Period::WeekdayMorningPeak), 0.0, "the service ended on the Tuesday");
}

#[test]
fn calendar_dates_add_and_remove_service() {
    let mut files = Files::new();
    files.set("calendar_dates.txt", "service_id,date,exception_type\nWK,20260107,2\nEX,20260107,1\n");
    files.ab("WK", "W1", 8 * H).ab("EX", "E1", 8 * H).ab("EX", "E2", 7 * H);
    let feed = files.feed();
    let p = only_pattern(&feed);
    assert_close(rate(&feed, &p, MONDAY, Period::WeekdayMorningPeak), 2.0 / 3.0, "WK removed, EX added on the Wednesday");
    assert_close(rate(&feed, &p, date!(2026 - 01 - 12), Period::WeekdayMorningPeak), 1.0 / 3.0, "an ordinary week");

    let mut only_dates = Files::new();
    only_dates.without("calendar.txt");
    only_dates.set("calendar_dates.txt", "service_id,date,exception_type\nWK,20260107,1\n");
    only_dates.ab("WK", "W1", 8 * H);
    let feed = only_dates.feed();
    let p = only_pattern(&feed);
    assert_close(rate(&feed, &p, MONDAY, Period::WeekdayMorningPeak), 1.0 / 3.0, "added by a date alone");
    assert_close(rate(&feed, &p, date!(2026 - 01 - 12), Period::WeekdayMorningPeak), 0.0, "no other day");
}

#[test]
fn directions_are_counted_separately() {
    let mut files = Files::new();
    for (i, h) in [6, 7, 8].iter().enumerate() {
        files.trip("WK", &format!("O{i}"), 0, &[("A", h * H), ("B", h * H + 600)]);
    }
    files.trip("WK", "I0", 1, &[("B", 7 * H), ("A", 7 * H + 600)]);
    let feed = files.feed();
    let patterns = feed.patterns("R1");
    let outbound = patterns.iter().find(|p| p.direction == 0).expect("outbound");
    let inbound = patterns.iter().find(|p| p.direction == 1).expect("inbound");
    assert_close(rate(&feed, outbound, MONDAY, Period::WeekdayMorningPeak), 1.0, "outbound");
    assert_close(rate(&feed, inbound, MONDAY, Period::WeekdayMorningPeak), 1.0 / 3.0, "inbound");
}

#[test]
fn scheduled_time_between_stops() {
    let mut files = Files::new();
    // The later trip is written first and is slower: the earliest trip answers.
    files.trip("WK", "T2", 0, &[("A", 9 * H), ("B", 9 * H + 600), ("C", 9 * H + 1500)]);
    files.trip("WK", "T1", 0, &[("A", 8 * H), ("B", 8 * H + 300), ("C", 8 * H + 750)]);
    let feed = files.feed();
    let p = only_pattern(&feed);
    let time = |from: &str, to: &str| feed.scheduled_time(&p.id, from, to).expect("a known pattern");
    assert_eq!(time("A", "B"), Some(300));
    assert_eq!(time("B", "C"), Some(450));
    assert_eq!(time("A", "C"), Some(750));
    assert_eq!(time("C", "A"), None, "wrong order");
    assert_eq!(time("A", "Z"), None, "not in the pattern");
    assert_eq!(time("Z", "A"), None, "not in the pattern");
}

#[test]
fn times_past_midnight_are_real_time() {
    let mut files = Files::new();
    files.trip("WK", "T1", 0, &[("A", 23 * H + 3000), ("B", 24 * H + 600)]);
    files.ab("WK", "T2", 25 * H).ab("WK", "T3", 31 * H);
    let feed = files.feed();
    let p = only_pattern(&feed);
    assert_eq!(feed.scheduled_time(&p.id, "A", "B"), Ok(Some(1200)));
    for period in Period::ALL {
        assert_close(rate(&feed, &p, MONDAY, period), 0.0, &format!("{period:?}"));
    }
}

#[test]
fn frequencies_expand_exact_and_inexact() {
    let build = |exact: u8| {
        let mut files = Files::new();
        files.trip("WK", "F1", 0, &[("A", 8 * H), ("B", 8 * H + 600)]);
        files.set("frequencies.txt", &format!("trip_id,start_time,end_time,headway_secs,exact_times\nF1,07:00:00,10:00:00,1800,{exact}\n"));
        files
    };
    for exact in [0, 1] {
        let feed = build(exact).feed();
        let p = only_pattern(&feed);
        // 07:00, 07:30, 08:00, 08:30 | 09:00, 09:30; 10:00 is the window's end.
        assert_close(rate(&feed, &p, MONDAY, Period::WeekdayMorningPeak), 4.0 / 3.0, &format!("morning, exact_times {exact}"));
        assert_close(rate(&feed, &p, MONDAY, Period::WeekdayMidday), 2.0 / 6.0, &format!("midday, exact_times {exact}"));
        assert_eq!(feed.scheduled_time(&p.id, "A", "B"), Ok(Some(600)), "an offset from the first stop");
    }
}

#[test]
fn refuses_a_non_zip() {
    assert_eq!(GtfsFeed::from_zip(b"this is not a zip").err(), Some(GtfsError::NotAZip));
    assert_eq!(GtfsFeed::from_zip(b"").err(), Some(GtfsError::NotAZip));
}

#[test]
fn refuses_a_missing_required_file() {
    let mut files = Files::new();
    files.ab("WK", "T1", 8 * H).without("stop_times.txt");
    assert_eq!(GtfsFeed::from_zip(&files.zip()).err(), Some(GtfsError::MissingFile("stop_times.txt".into())));
}

#[test]
fn refuses_a_missing_column() {
    let mut files = Files::new();
    files.set("trips.txt", "route_id,service_id,direction_id\nR1,WK,0\n");
    assert_eq!(GtfsFeed::from_zip(&files.zip()).err(), Some(GtfsError::MissingColumn { file: "trips.txt".into(), column: "trip_id".into() }));
}

#[test]
fn refuses_a_bad_time() {
    let mut files = Files::new();
    files.append("trips.txt", "R1,WK,T1,0\n");
    files.append("stop_times.txt", "T1,8am,8am,A,1\nT1,08:10:00,08:10:00,B,2\n");
    assert_eq!(GtfsFeed::from_zip(&files.zip()).err(), Some(GtfsError::BadTime { file: "stop_times.txt".into(), value: "8am".into() }));
}

#[test]
fn refuses_a_dangling_stop_id() {
    let mut files = Files::new();
    files.trip("WK", "T1", 0, &[("A", 8 * H), ("Z", 8 * H + 600)]);
    assert_eq!(GtfsFeed::from_zip(&files.zip()).err(), Some(GtfsError::DanglingStop { stop_id: "Z".into() }));
}

#[test]
fn refuses_a_week_start_that_is_not_monday() {
    let mut files = Files::new();
    files.ab("WK", "T1", 8 * H);
    let feed = files.feed();
    let p = only_pattern(&feed);
    assert_eq!(feed.trips_per_hour(&p.id, date!(2026 - 01 - 07), Period::WeekdayMorningPeak), Err(GtfsError::NotAMonday));
}

#[test]
fn refuses_an_unknown_pattern() {
    let mut files = Files::new();
    files.ab("WK", "T1", 8 * H);
    let feed = files.feed();
    assert_eq!(feed.trips_per_hour("nope", MONDAY, Period::WeekdayMidday), Err(GtfsError::UnknownPattern("nope".into())));
    assert_eq!(feed.scheduled_time("nope", "A", "B"), Err(GtfsError::UnknownPattern("nope".into())));
}

#[test]
fn same_feed_and_week_give_the_same_answer() {
    let mut files = Files::new();
    files.set("calendar.txt", &format!("{CAL}WK,1,1,1,1,1,0,0,20260101,20261231\nSA,0,0,0,0,0,1,0,20260101,20261231\n"));
    files.ab("WK", "T1", 7 * H).ab("SA", "T2", 9 * H);
    files.trip("WK", "T3", 1, &[("C", 8 * H), ("B", 8 * H + 300)]);
    let bytes = files.zip();
    let (first, second) = (GtfsFeed::from_zip(&bytes).expect("read"), GtfsFeed::from_zip(&bytes).expect("read"));
    assert_eq!(first.agencies(), second.agencies());
    assert_eq!(first.routes(), second.routes());
    let patterns = first.patterns("R1");
    assert_eq!(patterns.len(), 2);
    assert_eq!(patterns, second.patterns("R1"));
    for p in &patterns {
        for period in Period::ALL {
            assert_eq!(first.trips_per_hour(&p.id, MONDAY, period), second.trips_per_hour(&p.id, MONDAY, period));
        }
    }
}
