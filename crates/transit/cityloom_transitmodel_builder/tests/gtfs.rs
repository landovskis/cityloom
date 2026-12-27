//! The GTFS transform, against small feeds of `support`.
mod support;

use std::io::Write;

use cityloom_transitmodel::schedule::{ServiceDay, ServicePattern, Stop, TransitNetwork, Weekly};
use cityloom_transitmodel::{Agency, Headway, Period, Route, SampledDates, Season, Trip};
use cityloom_transitmodel_builder::gtfs::{self, GtfsError, Limits};
use support::{CAL, Files, H, MONDAY, feed, hms, left_in, transform_bytes};
use time::Date;
use time::macros::date;

/// The patterns of every route, in the routes' order.
fn patterns(network: &TransitNetwork) -> Vec<&ServicePattern> {
    network.routes.iter().flat_map(|route| &route.patterns).collect()
}

fn only_pattern(network: &TransitNetwork) -> &ServicePattern {
    let patterns = patterns(network);
    assert_eq!(patterns.len(), 1, "one pattern: {patterns:?}");
    patterns[0]
}

/// The times of the pattern's earliest trip, the lowest id of equals.
fn earliest_times(pattern: &ServicePattern) -> Vec<Option<(u32, u32)>> {
    pattern.times(trips(pattern).into_iter().min_by_key(|trip| (trip.start, &trip.id)).expect("a trip"))
}

/// The pattern's trips, day after day.
fn trips(pattern: &ServicePattern) -> Vec<&Trip> {
    pattern.service_days.iter().flat_map(|day| &day.trips).collect()
}

fn trip_ids(pattern: &ServicePattern) -> Vec<&str> {
    trips(pattern).into_iter().map(|trip| trip.id.as_str()).collect()
}

/// The dates of the only season.
fn dates(network: &TransitNetwork) -> SampledDates {
    assert_eq!(network.seasons.len(), 1, "one season: {:?}", network.seasons);
    network.seasons[0].dates
}

/// The departures of a pattern of a feed of one season.
fn departures(pattern: &ServicePattern) -> [u32; 6] {
    assert_eq!(pattern.departures.len(), 1, "one season: {:?}", pattern.departures);
    pattern.departures[0]
}

fn rate(pattern: &ServicePattern, period: Period) -> f64 {
    let index = Period::ALL.iter().position(|&p| p == period).expect("a period");
    period.buses_per_hour(departures(pattern)[index])
}

/// The seconds from the departure at one stop to the arrival at a later one, both by position in the pattern.
fn travel(pattern: &ServicePattern, from: usize, to: usize) -> Option<u32> {
    let times = earliest_times(pattern);
    times[to]?.0.checked_sub(times[from]?.1)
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
    let feed = files.network();
    assert_eq!(feed.agencies, [Agency { id: "A1".into(), name: "Metro".into() }]);
    let route = |id: &str, short: &str, long: &str, kind: u16| Route {
        id: id.into(),
        agency_id: "A1".into(),
        short_name: short.into(),
        long_name: long.into(),
        route_type: kind,
        patterns: Vec::new(),
    };
    assert_eq!(feed.routes, [route("R1", "10", "Main Street", 3), route("R2", "20", "Second Avenue", 3)]);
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
    let feed = files.network();
    let patterns = patterns(&feed);
    let mut shapes: Vec<(u8, Vec<String>)> = patterns.iter().map(|p| (p.direction, p.stops.iter().map(|id| id.to_string()).collect())).collect();
    shapes.sort();
    let stops = |s: &[&str]| s.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(shapes, [(0, stops(&["A", "B", "C"])), (0, stops(&["A", "C"])), (1, stops(&["C", "B", "A"]))]);
    let mut ids: Vec<&str> = patterns.iter().map(|p| p.id.as_str()).collect();
    assert!(ids.is_sorted(), "sorted by id: {ids:?}");
    assert_eq!(feed.routes.len(), 1);
    assert_eq!((feed.routes[0].id.as_str(), feed.routes[0].patterns.len()), ("R1", 3), "all under their route");
    for p in &patterns {
        assert!(p.id.starts_with(&format!("R1:{}:", p.direction)), "{}", p.id);
    }
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 3, "the ids differ");
    assert_eq!(files.network(), feed, "the same on a second read");
}

#[test]
fn pattern_shape_follows_shapes_txt() {
    let mut files = Files::new();
    files.set("trips.txt", "route_id,service_id,trip_id,direction_id,shape_id\nR1,WK,T1,0,S1\n");
    files.append("stop_times.txt", "T1,08:00:00,08:00:00,A,1\nT1,08:10:00,08:10:00,B,2\n");
    files.set("shapes.txt", "shape_id,shape_pt_lat,shape_pt_lon,shape_pt_sequence\nS1,45.2,-73.2,3\nS1,45.0,-73.0,1\nS1,45.1,-73.1,2\nS9,50.0,-70.0,1\n");
    let feed = files.network();
    assert_eq!(only_pattern(&feed).shape[..], [(45.0, -73.0), (45.1, -73.1), (45.2, -73.2)]);

    let mut plain = Files::new();
    plain.ab("WK", "T1", 8 * H);
    assert!(only_pattern(&plain.network()).shape.is_empty());
}

#[test]
fn weekday_buses_per_hour_per_period() {
    let mut files = Files::new();
    let starts = [5 * H, 6 * H, 7 * H, 8 * H, 9 * H, 12 * H, 15 * H, 17 * H + 1800, 18 * H, 20 * H, 23 * H];
    for (i, start) in starts.iter().enumerate() {
        files.ab("WK", &format!("T{i}"), *start);
    }
    let feed = files.network();
    let p = only_pattern(&feed);
    // 06:00, 07:00, 08:00 | 09:00, 12:00 | 15:00, 17:30 | 18:00, 20:00; a trip at a window's end is the next one's.
    assert_close(rate(p, Period::WeekdayMorningPeak), 3.0 / 3.0, "morning peak");
    assert_close(rate(p, Period::WeekdayMidday), 2.0 / 6.0, "midday");
    assert_close(rate(p, Period::WeekdayEveningPeak), 2.0 / 3.0, "evening peak");
    assert_close(rate(p, Period::WeekdayEvening), 2.0 / 5.0, "evening");
    assert_close(rate(p, Period::Saturday), 0.0, "no Saturday service");
    assert_close(rate(p, Period::Sunday), 0.0, "no Sunday service");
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
    let feed = files.network();
    let p = only_pattern(&feed);
    assert_close(rate(p, Period::Saturday), 4.0 / 15.0, "Saturday");
    assert_close(rate(p, Period::Sunday), 1.0 / 15.0, "Sunday");
    assert_close(rate(p, Period::WeekdayMorningPeak), 1.0 / 3.0, "weekday morning");
    assert_close(rate(p, Period::WeekdayMidday), 1.0 / 6.0, "weekday midday");
}

#[test]
fn calendar_start_and_end_dates_limit_service() {
    let mut files = Files::new();
    files.set("calendar.txt", &format!("{CAL}WK,1,1,1,1,1,0,0,20260201,20261231\n"));
    files.ab("WK", "T1", 8 * H);
    let feed = files.network();
    assert_eq!(dates(&feed).weekday, Some(date!(2026 - 02 - 04)), "the Wednesdays before the start date are passed over");
    assert_close(rate(only_pattern(&feed), Period::WeekdayMorningPeak), 1.0 / 3.0, "after the start date");

    let mut ended = Files::new();
    ended.set("calendar.txt", &format!("{CAL}WK,1,1,1,1,1,0,0,20260101,20260106\n"));
    ended.ab("WK", "T1", 8 * H);
    let feed = ended.network();
    assert_eq!(dates(&feed).weekday, None, "no Wednesday has service");
    assert_close(rate(only_pattern(&feed), Period::WeekdayMorningPeak), 0.0, "the service ended on the Tuesday");
}

#[test]
fn calendar_dates_add_and_remove_service() {
    let mut files = Files::new();
    files.set("calendar_dates.txt", "service_id,date,exception_type\nWK,20260107,2\nEX,20260107,1\n");
    files.ab("WK", "W1", 8 * H).ab("EX", "E1", 8 * H).ab("EX", "E2", 7 * H);
    let feed = files.network();
    assert_eq!(dates(&feed).weekday, Some(date!(2026 - 01 - 14)), "the unusual Wednesday is passed over");
    assert_close(rate(only_pattern(&feed), Period::WeekdayMorningPeak), 1.0 / 3.0, "an ordinary week");
    // With the service ending on the 7th, that Wednesday is the only one.
    files.set("calendar.txt", &format!("{CAL}WK,1,1,1,1,1,0,0,20260101,20260107\n"));
    let feed = files.network();
    assert_close(rate(only_pattern(&feed), Period::WeekdayMorningPeak), 2.0 / 3.0, "WK removed, EX added on the Wednesday");

    let mut only_dates = Files::new();
    only_dates.without("calendar.txt");
    only_dates.set("calendar_dates.txt", "service_id,date,exception_type\nWK,20260107,1\n");
    only_dates.ab("WK", "W1", 8 * H);
    let feed = only_dates.network();
    assert_close(rate(only_pattern(&feed), Period::WeekdayMorningPeak), 1.0 / 3.0, "added by a date alone");
    let later = only_dates.network_from(date!(2026 - 01 - 12));
    assert_eq!(dates(&later).weekday, Some(date!(2026 - 01 - 07)), "no later date: the feed's own is used");
    assert_close(rate(only_pattern(&later), Period::WeekdayMorningPeak), 1.0 / 3.0, "the feed's own date");
}

#[test]
fn directions_are_counted_separately() {
    let mut files = Files::new();
    for (i, h) in [6, 7, 8].iter().enumerate() {
        files.trip("WK", &format!("O{i}"), 0, &[("A", h * H), ("B", h * H + 600)]);
    }
    files.trip("WK", "I0", 1, &[("B", 7 * H), ("A", 7 * H + 600)]);
    let feed = files.network();
    let outbound = patterns(&feed).into_iter().find(|p| p.direction == 0).expect("outbound");
    let inbound = patterns(&feed).into_iter().find(|p| p.direction == 1).expect("inbound");
    assert_close(rate(outbound, Period::WeekdayMorningPeak), 1.0, "outbound");
    assert_close(rate(inbound, Period::WeekdayMorningPeak), 1.0 / 3.0, "inbound");
}

#[test]
fn scheduled_times_are_the_earliest_trips() {
    let mut files = Files::new();
    // The later trip is written first and is slower: the earliest trip answers.
    files.trip("WK", "T2", 0, &[("A", 9 * H), ("B", 9 * H + 600), ("C", 9 * H + 1500)]);
    files.trip("WK", "T1", 0, &[("A", 8 * H), ("B", 8 * H + 300), ("C", 8 * H + 750)]);
    let feed = files.network();
    let p = only_pattern(&feed);
    let at = |secs: u32| Some((secs, secs));
    assert_eq!(earliest_times(p), [at(8 * H), at(8 * H + 300), at(8 * H + 750)]);
    assert_eq!(travel(p, 0, 1), Some(300));
    assert_eq!(travel(p, 1, 2), Some(450));
    assert_eq!(travel(p, 0, 2), Some(750));
}

#[test]
fn a_stop_time_may_give_one_time_or_none() {
    let mut files = Files::new();
    files.append("trips.txt", "R1,WK,T1,0\n");
    files.append("stop_times.txt", "T1,,08:00:00,A,1\nT1,,,B,2\nT1,08:10:00,,C,3\n");
    let feed = files.network();
    assert_eq!(earliest_times(only_pattern(&feed)), [Some((8 * H, 8 * H)), None, Some((8 * H + 600, 8 * H + 600))]);
}

#[test]
fn times_past_midnight_are_real_time() {
    let mut files = Files::new();
    files.trip("WK", "T1", 0, &[("A", 23 * H + 3000), ("B", 24 * H + 600)]);
    files.ab("WK", "T2", 25 * H).ab("WK", "T3", 31 * H);
    let feed = files.network();
    let p = only_pattern(&feed);
    assert_eq!(travel(p, 0, 1), Some(1200));
    for period in Period::ALL {
        assert_close(rate(p, period), 0.0, &format!("{period:?}"));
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
        let feed = build(exact).network();
        let p = only_pattern(&feed);
        // 07:00, 07:30, 08:00, 08:30 | 09:00, 09:30; 10:00 is the window's end.
        assert_close(rate(p, Period::WeekdayMorningPeak), 4.0 / 3.0, &format!("morning, exact_times {exact}"));
        assert_close(rate(p, Period::WeekdayMidday), 2.0 / 6.0, &format!("midday, exact_times {exact}"));
        assert_eq!(travel(p, 0, 1), Some(600), "an offset from the first stop");
    }
}

#[test]
fn refuses_a_non_zip() {
    assert_eq!(transform_bytes(b"this is not a zip", MONDAY).err(), Some(GtfsError::NotAZip));
    assert_eq!(transform_bytes(b"", MONDAY).err(), Some(GtfsError::NotAZip));
}

#[test]
fn refuses_a_missing_required_file() {
    let mut files = Files::new();
    files.ab("WK", "T1", 8 * H).without("stop_times.txt");
    assert_eq!(files.result().err(), Some(GtfsError::MissingFile("stop_times.txt".into())));
}

#[test]
fn refuses_a_missing_column() {
    let mut files = Files::new();
    files.set("trips.txt", "route_id,service_id,direction_id\nR1,WK,0\n");
    assert_eq!(files.result().err(), Some(GtfsError::MissingColumn { file: "trips.txt".into(), column: "trip_id".into() }));
}

#[test]
fn refuses_a_bad_time() {
    let mut files = Files::new();
    files.append("trips.txt", "R1,WK,T1,0\n");
    files.append("stop_times.txt", "T1,8am,8am,A,1\nT1,08:10:00,08:10:00,B,2\n");
    assert_eq!(files.result().err(), Some(GtfsError::BadTime { file: "stop_times.txt".into(), value: "8am".into() }));
}

#[test]
fn refuses_a_dangling_stop_id() {
    let mut files = Files::new();
    files.trip("WK", "T1", 0, &[("A", 8 * H), ("Z", 8 * H + 600)]);
    assert_eq!(files.result().err(), Some(GtfsError::DanglingStop { stop_id: "Z".into() }));
}

#[test]
fn a_stop_time_with_a_blank_stop_id_is_skipped() {
    let mut files = Files::new();
    files.ab("WK", "T1", 8 * H);
    // A GTFS-Flex row names a location in place of a stop, and gives a window in place of times.
    files.set(
        "stop_times.txt",
        "trip_id,arrival_time,departure_time,stop_id,stop_sequence,location_id\n\
         T1,08:00:00,08:00:00,A,1,\nT1,,,,2,zone\nT1,08:10:00,08:10:00,B,3,\n",
    );
    assert_eq!(only_pattern(&files.network()).stops.iter().map(|id| &**id).collect::<Vec<_>>(), ["A", "B"]);
}

#[test]
fn same_feed_and_date_give_the_same_answer() {
    let mut files = Files::new();
    files.set("calendar.txt", &format!("{CAL}WK,1,1,1,1,1,0,0,20260101,20261231\nSA,0,0,0,0,0,1,0,20260101,20261231\n"));
    files.ab("WK", "T1", 7 * H).ab("SA", "T2", 9 * H);
    files.trip("WK", "T3", 1, &[("C", 8 * H), ("B", 8 * H + 300)]);
    let bytes = files.zip();
    let first = transform_bytes(&bytes, MONDAY).expect("read");
    assert_eq!(patterns(&first).len(), 2);
    assert_eq!(transform_bytes(&bytes, MONDAY), Ok(first));
}

#[test]
fn rows_of_a_trip_may_be_spread_and_unordered() {
    let mut files = Files::new();
    for i in 0..100 {
        files.trip("WK", &format!("T{i:03}"), 0, &[("A", 8 * H + i), ("B", 8 * H + i + 300), ("C", 8 * H + i + 600)]);
    }
    let sorted = files.network();
    let text = String::from_utf8(files.0["stop_times.txt"].clone()).expect("text");
    let mut lines: Vec<&str> = text.lines().collect();
    lines[1..].reverse();
    files.set("stop_times.txt", &(lines.join("\n") + "\n"));
    assert_eq!(files.network(), sorted);
    assert_eq!(departures(only_pattern(&sorted))[0], 100);
}

#[test]
fn a_byte_order_mark_and_quoted_commas_are_read() {
    let mut files = Files::new();
    files.ab("WK", "T1", 8 * H);
    files.set("stops.txt", "\u{feff}stop_id,stop_name,stop_lat,stop_lon\nA,\"Berri, métro\",45.0,-73.0\nB,Bravo,45.1,-73.1\n");
    assert_eq!(files.network().stops[0].name, "Berri, métro");
}

#[test]
fn only_bus_routes_are_kept() {
    let mut files = Files::new();
    files.set("agency.txt", "agency_id,agency_name\nA1,Metro\nA2,Buses\nA3,Coaches\n");
    files.set("routes.txt", "route_id,agency_id,route_type\nM,A1,1\nR,A2,3\nX,A3,715\n");
    files.append("stops.txt", "D,Delta,45.3,-73.3\nE,Echo,45.4,-73.4\n");
    files.trip_of("M", "WK", "T1", 0, &[("D", 8 * H), ("E", 8 * H + 60)]);
    files.trip_of("R", "WK", "T2", 0, &[("A", 8 * H), ("B", 8 * H + 60)]);
    files.trip_of("X", "WK", "T3", 0, &[("B", 8 * H), ("C", 8 * H + 60)]);
    // A trip of a route the feed does not have.
    files.trip_of("nowhere", "WK", "T4", 0, &[("D", 8 * H), ("A", 8 * H + 60)]);
    let feed = files.network();
    assert_eq!(feed.routes.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["R", "X"]);
    assert_eq!(feed.agencies.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["A2", "A3"]);
    assert_eq!(patterns(&feed).iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["R:0:0", "X:0:0"]);
    assert_eq!(feed.stops.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["A", "B", "C"]);
}

#[test]
fn a_route_with_no_agency_id_keeps_the_only_agency() {
    let mut files = Files::new();
    files.set("routes.txt", "route_id,route_type\nR1,3\n");
    files.ab("WK", "T1", 8 * H);
    let feed = files.network();
    assert_eq!(feed.agencies, [Agency { id: "A1".into(), name: "Metro".into() }]);
    assert_eq!(feed.routes[0].agency_id, "A1");

    // With several agencies there is no saying whose the route is.
    files.set("agency.txt", "agency_id,agency_name\nA1,Metro\nA2,Buses\n");
    assert_eq!(files.network().routes[0].agency_id, "");
}

#[test]
fn stops_have_coordinates_and_only_used_ones_are_kept() {
    let mut files = Files::new();
    files.set("stops.txt", "stop_id,stop_name,stop_lat,stop_lon\nZ,Unused,,\nB,Bravo,45.1,-73.1\nA,Alpha,45.0,-73.0\n");
    files.ab("WK", "T1", 8 * H);
    let stop = |id: &str, name: &str, lat: f64, lon: f64| Stop { id: id.into(), name: name.into(), lat, lon };
    assert_eq!(files.network().stops, [stop("A", "Alpha", 45.0, -73.0), stop("B", "Bravo", 45.1, -73.1)]);

    files.set("stops.txt", "stop_id,stop_name,stop_lat,stop_lon\nA,Alpha,45.0,-73.0\nB,Bravo,45.1,\n");
    assert_eq!(files.result().err(), Some(GtfsError::MissingCoordinates { stop_id: "B".into() }));
    files.set("stops.txt", "stop_id,stop_name,stop_lat,stop_lon\nA,Alpha,north,-73.0\nB,Bravo,45.1,-73.1\n");
    assert_eq!(files.result().err(), Some(GtfsError::Malformed { file: "stops.txt".into() }));
}

#[test]
fn a_duplicate_id_is_refused() {
    let duplicate = |file: &str, id: &str| Some(GtfsError::Duplicate { file: file.into(), id: id.into() });
    let mut trips = Files::new();
    trips.ab("WK", "T1", 8 * H).append("trips.txt", "R1,WK,T1,1\n");
    assert_eq!(trips.result().err(), duplicate("trips.txt", "T1"));

    let mut stops = Files::new();
    stops.ab("WK", "T1", 8 * H).append("stops.txt", "A,Again,45.0,-73.0\n");
    assert_eq!(stops.result().err(), duplicate("stops.txt", "A"));

    let mut routes = Files::new();
    routes.ab("WK", "T1", 8 * H).append("routes.txt", "R1,A1,11,Again,4\n");
    assert_eq!(routes.result().err(), duplicate("routes.txt", "R1"));

    let mut agencies = Files::new();
    agencies.ab("WK", "T1", 8 * H).append("agency.txt", "A1,Again,http://example.test,America/Montreal\n");
    assert_eq!(agencies.result().err(), duplicate("agency.txt", "A1"));

    let mut services = Files::new();
    services.ab("WK", "T1", 8 * H).append("calendar.txt", "WK,0,0,0,0,0,1,0,20260101,20261231\n");
    assert_eq!(services.result().err(), duplicate("calendar.txt", "WK"));
}

#[test]
fn a_shape_comes_from_the_lowest_trip_id_that_has_one() {
    let mut files = Files::new();
    let mut trips = String::from("route_id,service_id,trip_id,direction_id,shape_id\n");
    // Enough trips to lie in many buckets. The first has no shape and the second names one that is not there.
    for i in (0..100).rev() {
        let shape = match i {
            0 => "",
            1 => "gone",
            2 => "S2",
            _ => "S3",
        };
        trips.push_str(&format!("R1,WK,T{i:03},0,{shape}\n"));
        files.append("stop_times.txt", &format!("T{i:03},08:00:00,08:00:00,A,1\nT{i:03},08:10:00,08:10:00,B,2\n"));
    }
    files.set("trips.txt", &trips);
    files.set("shapes.txt", "shape_id,shape_pt_lat,shape_pt_lon,shape_pt_sequence\nS2,2.0,2.0,1\nS3,3.0,3.0,1\n");
    assert_eq!(only_pattern(&files.network()).shape[..], [(2.0, 2.0)]);
}

#[test]
fn latin_1_names_are_refused() {
    let mut files = Files::new();
    files.ab("WK", "T1", 8 * H);
    files.set_bytes("stops.txt", b"stop_id,stop_name,stop_lat,stop_lon\nA,M\xE9tro,45.0,-73.0\nB,Bravo,45.1,-73.1\n");
    assert_eq!(files.result().err(), Some(GtfsError::Malformed { file: "stops.txt".into() }));
}

#[test]
fn an_unwritable_scratch_directory_is_not_the_feeds_fault() {
    let mut files = Files::new();
    files.ab("WK", "T1", 8 * H);
    let dir = tempfile::tempdir().expect("a temporary directory");
    let zip = dir.path().join("feed.zip");
    std::fs::write(&zip, files.zip()).expect("the zip is written");
    assert_eq!(gtfs::transform(&zip, &zip, MONDAY, &feed()), Err(GtfsError::Scratch), "the scratch directory is a file");
    assert_eq!(gtfs::transform(dir.path(), dir.path(), MONDAY, &feed()), Err(GtfsError::Scratch), "a zip our disk cannot read");
    assert_eq!(gtfs::transform(&dir.path().join("gone.zip"), dir.path(), MONDAY, &feed()), Err(GtfsError::Scratch));
}

#[test]
fn a_network_knows_the_feed_it_was_read_from() {
    let mut files = Files::new();
    files.ab("WK", "T1", 8 * H);
    assert_eq!(files.network().feeds, vec![feed()]);
}

#[test]
fn a_trip_that_names_no_shape_has_none() {
    let mut files = Files::new();
    files.ab("WK", "T1", 8 * H);
    files.set("shapes.txt", "shape_id,shape_pt_lat,shape_pt_lon,shape_pt_sequence\n,9.0,9.0,1\n");
    assert!(only_pattern(&files.network()).shape.is_empty());
}

#[test]
fn a_compressed_feed_reads_as_a_stored_one() {
    let mut files = Files::new();
    for i in 0..200 {
        files.ab("WK", &format!("T{i:03}"), 8 * H + i);
    }
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let deflated = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, content) in &files.0 {
        writer.start_file(name.as_str(), deflated).expect("an entry");
        writer.write_all(content).expect("written");
    }
    let bytes = writer.finish().expect("a zip").into_inner();
    assert!(bytes.len() < files.zip().len(), "it is compressed");
    assert_eq!(transform_bytes(&bytes, MONDAY), Ok(files.network()));
}

#[test]
fn a_damaged_entry_is_the_feeds_fault() {
    let mut files = Files::new();
    files.ab("WK", "T1", 8 * H);
    let mut bytes = files.zip();
    // A changed letter of a stop's name, so the entry no longer has its checksum.
    let at = bytes.windows(5).position(|window| window == b"Bravo").expect("the name");
    bytes[at] = b'b';
    assert_eq!(transform_bytes(&bytes, MONDAY).err(), Some(GtfsError::Malformed { file: "stops.txt".into() }));
}

#[test]
fn refuses_a_bad_date_a_zero_headway_and_a_feed_with_no_calendar() {
    let mut files = Files::new();
    files.ab("WK", "T1", 8 * H).set("calendar_dates.txt", "service_id,date,exception_type\nWK,2026-01-07,1\n");
    assert_eq!(files.result().err(), Some(GtfsError::BadDate { file: "calendar_dates.txt".into(), value: "2026-01-07".into() }));

    files.without("calendar_dates.txt").set("frequencies.txt", "trip_id,start_time,end_time,headway_secs\nT1,07:00:00,08:00:00,0\n");
    assert_eq!(files.result().err(), Some(GtfsError::Malformed { file: "frequencies.txt".into() }));

    files.without("frequencies.txt").without("calendar.txt");
    assert_eq!(files.result().err(), Some(GtfsError::MissingFile("calendar.txt".into())));
}

#[test]
fn a_record_over_the_cap_is_refused_in_any_file() {
    let endless = "x".repeat(2 << 20);
    let malformed = |file: &str| Some(GtfsError::Malformed { file: file.into() });
    for file in ["agency.txt", "routes.txt", "trips.txt", "stops.txt", "stop_times.txt", "calendar.txt", "shapes.txt"] {
        let mut files = Files::new();
        files.ab("WK", "T1", 8 * H);
        files.set("shapes.txt", "shape_id,shape_pt_lat,shape_pt_lon,shape_pt_sequence\n");
        // A quote that never closes takes the rest of the file into one field.
        files.append(file, &format!("\"{endless}"));
        assert_eq!(files.result().err(), malformed(file), "{file}: a record");
        // A header with no end.
        files.set(file, &endless);
        assert_eq!(files.result().err(), malformed(file), "{file}: a header");
    }
}

#[test]
fn a_file_over_the_cap_of_small_records_is_read() {
    let mut files = Files::new();
    files.ab("WK", "T1", 8 * H);
    for i in 0..60_000 {
        files.append("stops.txt", &format!("unused{i},A stop no pattern calls at,45.0,-73.0\n"));
    }
    assert!(files.0["stops.txt"].len() > 2 << 20);
    assert_eq!(files.network().stops.len(), 2);
}

#[test]
fn coordinates_off_the_globe_are_refused() {
    let malformed = |file: &str| Some(GtfsError::Malformed { file: file.into() });
    for (lat, lon) in [("nan", "0"), ("0", "inf"), ("90.1", "0"), ("-90.1", "0"), ("0", "180.1"), ("0", "-180.1")] {
        let mut stops = Files::new();
        stops.ab("WK", "T1", 8 * H).set("stops.txt", &format!("stop_id,stop_lat,stop_lon\nA,{lat},{lon}\nB,45.1,-73.1\n"));
        assert_eq!(stops.result().err(), malformed("stops.txt"), "stop at {lat},{lon}");

        let mut shapes = Files::new();
        shapes.ab("WK", "T1", 8 * H).set("shapes.txt", &format!("shape_id,shape_pt_lat,shape_pt_lon,shape_pt_sequence\nS1,{lat},{lon},1\n"));
        assert_eq!(shapes.result().err(), malformed("shapes.txt"), "shape point at {lat},{lon}");
    }
    let mut edges = Files::new();
    edges.ab("WK", "T1", 8 * H).set("stops.txt", "stop_id,stop_lat,stop_lon\nA,90,180\nB,-90,-180\n");
    assert_eq!(edges.network().stops.len(), 2);
}

#[test]
fn a_nul_in_a_kept_id_or_name_is_refused() {
    let cases = [
        ("agency.txt", "agency_id,agency_name\nA1,Me\0tro\n"),
        ("routes.txt", "route_id,agency_id,route_short_name,route_long_name,route_type\nR1,A1,10,Main,3\nR\x002,A1,20,Second,3\n"),
        ("routes.txt", "route_id,agency_id,route_short_name,route_long_name,route_type\nR1,A\x001,10,Main,3\n"),
        ("routes.txt", "route_id,agency_id,route_short_name,route_long_name,route_type\nR1,A1,1\x000,Main,3\n"),
        ("routes.txt", "route_id,agency_id,route_short_name,route_long_name,route_type\nR1,A1,10,Ma\0in,3\n"),
        ("stops.txt", "stop_id,stop_name,stop_lat,stop_lon\nA,Al\0pha,45.0,-73.0\nB,Bravo,45.1,-73.1\n"),
    ];
    for (file, content) in cases {
        let mut files = Files::new();
        files.ab("WK", "T1", 8 * H).set(file, content);
        assert_eq!(files.result().err(), Some(GtfsError::Malformed { file: file.into() }), "{content:?}");
    }

    // An agency id is kept when a route names none and so is given it.
    let mut agency_id = Files::new();
    agency_id.ab("WK", "T1", 8 * H).set("routes.txt", "route_id,route_type\nR1,3\n");
    agency_id.set("agency.txt", "agency_id,agency_name\nA\x001,Metro\n");
    assert_eq!(agency_id.result().err(), Some(GtfsError::Malformed { file: "agency.txt".into() }));

    let mut stop_id = Files::new();
    stop_id.trip("WK", "T1", 0, &[("A", 8 * H), ("B\0", 8 * H + 600)]);
    stop_id.set("stops.txt", "stop_id,stop_name,stop_lat,stop_lon\nA,Alpha,45.0,-73.0\nB\0,Bravo,45.1,-73.1\n");
    assert_eq!(stop_id.result().err(), Some(GtfsError::Malformed { file: "stops.txt".into() }));
}

#[test]
fn a_nul_in_a_kept_trips_id_or_service_is_refused() {
    let refused = Some(GtfsError::Malformed { file: "trips.txt".into() });
    let mut trip_id = Files::new();
    trip_id.ab("WK", "T\x001", 8 * H);
    assert_eq!(trip_id.result().err(), refused, "a trip id");

    let mut service_id = Files::new();
    service_id.ab("W\0K", "T1", 8 * H);
    assert_eq!(service_id.result().err(), refused, "a service id");

    // A trip of a route that is not kept is not kept either.
    let mut dropped = Files::new();
    dropped.ab("WK", "T1", 8 * H).trip_of("nowhere", "W\0K", "T\x002", 0, &[("A", 8 * H), ("B", 8 * H + 600)]);
    assert!(dropped.result().is_ok());
}

/// A trip with no headways, as most are.
fn trip_at(id: &str, start: u32, timing: u32) -> Trip {
    Trip { id: id.into(), start, timing, headways: Vec::new() }
}

/// The service day of a `calendar.txt` row with no exceptions.
fn day(service_id: &str, days: [bool; 7], start: Date, end: Date, trips: Vec<Trip>) -> ServiceDay {
    ServiceDay { service_id: service_id.into(), weekly: Some(Weekly { days, start, end }), added: [].into(), removed: [].into(), trips }
}

const WEEKDAYS: [bool; 7] = [true, true, true, true, true, false, false];
const SATURDAYS: [bool; 7] = [false, false, false, false, false, true, false];

/// The weekday service of `Files::new`, with its trips.
fn weekdays(trips: Vec<Trip>) -> ServiceDay {
    day("WK", WEEKDAYS, date!(2026 - 01 - 01), date!(2026 - 12 - 31), trips)
}

#[test]
fn trips_with_the_same_gaps_share_one_timing() {
    let mut files = Files::new();
    files.ab("WK", "T2", 9 * H).ab("WK", "T1", 8 * H);
    let feed = files.network();
    let p = only_pattern(&feed);
    assert_eq!(p.timings, [vec![Some((0, 0)), Some((600, 600))]]);
    assert_eq!(p.service_days, [weekdays(vec![trip_at("T1", 8 * H, 0), trip_at("T2", 9 * H, 0)])]);
    let trips = &p.service_days[0].trips;
    assert_eq!(p.times(&trips[0]), [Some((8 * H, 8 * H)), Some((8 * H + 600, 8 * H + 600))]);
    assert_eq!(p.times(&trips[1]), [Some((9 * H, 9 * H)), Some((9 * H + 600, 9 * H + 600))]);
}

#[test]
fn trips_with_different_gaps_have_their_own_timings() {
    let mut files = Files::new();
    files.ab("WK", "T1", 8 * H);
    files.trip("WK", "T2", 0, &[("A", 9 * H), ("B", 9 * H + 900)]);
    let feed = files.network();
    let p = only_pattern(&feed);
    assert_eq!(p.timings, [vec![Some((0, 0)), Some((600, 600))], vec![Some((0, 0)), Some((900, 900))]]);
    assert_eq!(p.service_days, [weekdays(vec![trip_at("T1", 8 * H, 0), trip_at("T2", 9 * H, 1)])]);
}

#[test]
fn timings_are_numbered_in_order_of_first_use_by_trip_id() {
    let mut files = Files::new();
    // Enough trips to lie in many buckets, each with gaps of its own, shorter for a later id: not their sorted order.
    for i in (0..100).rev() {
        files.trip("WK", &format!("T{i:03}"), 0, &[("A", 8 * H), ("B", 8 * H + 699 - i)]);
    }
    let feed = files.network();
    let p = only_pattern(&feed);
    assert_eq!(p.service_days.len(), 1);
    assert_eq!(p.service_days[0].trips.iter().map(|trip| trip.timing).collect::<Vec<_>>(), (0..100).collect::<Vec<_>>());
    assert!(trip_ids(p).is_sorted(), "sorted by trip id");
    assert_eq!(p.timings.len(), 100);
    for (i, timing) in (0..).zip(&p.timings) {
        assert_eq!(timing[1], Some((699 - i, 699 - i)));
    }
}

#[test]
fn an_arrival_before_the_first_departure_is_a_negative_offset() {
    let mut files = Files::new();
    files.append("trips.txt", "R1,WK,T1,0\n");
    files.append("stop_times.txt", "T1,07:59:00,08:00:00,A,1\nT1,08:10:00,08:11:00,B,2\n");
    let feed = files.network();
    let p = only_pattern(&feed);
    let trip = &p.service_days[0].trips[0];
    assert_eq!(trip.start, 8 * H);
    assert_eq!(p.timings, [vec![Some((-60, 0)), Some((600, 660))]]);
    assert_eq!(p.times(trip), [Some((8 * H - 60, 8 * H)), Some((8 * H + 600, 8 * H + 660))]);
}

#[test]
fn a_stop_with_no_time_stays_without_one_and_a_trip_with_none_is_left_out() {
    let mut files = Files::new();
    files.append("trips.txt", "R1,WK,T1,0\nR1,WK,T2,0\n");
    files.append("stop_times.txt", "T1,,,A,1\nT1,08:00:00,08:01:00,B,2\nT1,,,C,3\nT2,,,A,1\nT2,,,B,2\nT2,,,C,3\n");
    let feed = files.network();
    let p = only_pattern(&feed);
    assert_eq!(p.service_days, [weekdays(vec![trip_at("T1", 8 * H + 60, 0)])], "the start is the first departure given");
    assert_eq!(p.timings, [vec![None, Some((-60, 0)), None]]);
    assert_eq!(p.times(&p.service_days[0].trips[0]), [None, Some((8 * H, 8 * H + 60)), None]);
}

#[test]
fn a_trip_keeps_its_service_and_its_headways() {
    let mut files = Files::new();
    // SA runs on no weekday, and its trip is kept like any other.
    files.append("calendar.txt", "SA,0,0,0,0,0,1,0,20200101,20200131\n");
    files.ab("WK", "F1", 8 * H).ab("SA", "T1", 9 * H);
    files.set("frequencies.txt", "trip_id,start_time,end_time,headway_secs\nF1,15:00:00,18:00:00,900\nF1,07:00:00,10:00:00,1800\n");
    let feed = files.network();
    let p = only_pattern(&feed);
    let headway = |start: u32, end: u32, every: u32| Headway { start: start * H, end: end * H, every };
    let frequent = Trip { headways: vec![headway(7, 10, 1800), headway(15, 18, 900)], ..trip_at("F1", 8 * H, 0) };
    let saturdays = day("SA", SATURDAYS, date!(2020 - 01 - 01), date!(2020 - 01 - 31), vec![trip_at("T1", 9 * H, 0)]);
    assert_eq!(p.service_days, [saturdays, weekdays(vec![frequent])]);
}

#[test]
fn patterns_sit_under_their_own_route() {
    let mut files = Files::new();
    files.append("routes.txt", "R2,A1,20,Second Avenue,3\nR3,A1,30,No Trips,3\n");
    files.trip_of("R2", "WK", "T1", 0, &[("B", 8 * H), ("C", 8 * H + 600)]);
    files.ab("WK", "T2", 8 * H);
    let feed = files.network();
    let under: Vec<(&str, Vec<(&str, Vec<&str>)>)> =
        feed.routes.iter().map(|route| (route.id.as_str(), route.patterns.iter().map(|p| (p.id.as_str(), trip_ids(p))).collect())).collect();
    assert_eq!(under, [("R1", vec![("R1:0:0", vec!["T2"])]), ("R2", vec![("R2:0:0", vec!["T1"])]), ("R3", Vec::new())]);
}

#[test]
fn a_pattern_has_a_service_day_for_each_service_with_a_kept_trip_in_it() {
    let mut files = Files::new();
    // SU has no trip at all and NO's only trip gives no time, so neither has a day.
    files.append("calendar.txt", "SA,0,0,0,0,0,1,0,20260201,20260630\nSU,0,0,0,0,0,0,1,20260101,20261231\nNO,1,0,0,0,0,0,0,20260101,20261231\n");
    files.trip("WK", "T1", 0, &[("A", 8 * H), ("B", 8 * H + 900)]);
    files.trip("SA", "T2", 0, &[("A", 9 * H), ("B", 9 * H + 1200)]);
    files.ab("WK", "T3", 10 * H).ab("SA", "T0", 11 * H);
    files.append("trips.txt", "R1,NO,T4,0\n").append("stop_times.txt", "T4,,,A,1\nT4,,,B,2\n");
    files.trip("WK", "T5", 1, &[("B", 8 * H), ("A", 8 * H + 600)]);
    let feed = files.network();
    let patterns = &feed.routes[0].patterns;
    let saturdays = day("SA", SATURDAYS, date!(2026 - 02 - 01), date!(2026 - 06 - 30), vec![trip_at("T0", 11 * H, 0), trip_at("T2", 9 * H, 2)]);
    // The timings are numbered by the trips' ids across the days: T0's is first, then T1's of the later day, then T2's.
    assert_eq!(patterns[0].service_days, [saturdays, weekdays(vec![trip_at("T1", 8 * H, 1), trip_at("T3", 10 * H, 0)])]);
    let gap = |secs| vec![Some((0, 0)), Some((secs, secs))];
    assert_eq!(patterns[0].timings, [gap(600), gap(900), gap(1200)]);
    assert_eq!(patterns[1].service_days, [weekdays(vec![trip_at("T5", 8 * H, 0)])]);
}

#[test]
fn a_service_of_calendar_dates_alone_has_no_weekly() {
    let mut files = Files::new();
    files.set("calendar_dates.txt", "service_id,date,exception_type\nEX,20260107,1\n");
    files.ab("EX", "E1", 8 * H);
    let day =
        ServiceDay { service_id: "EX".into(), weekly: None, added: [date!(2026 - 01 - 07)].into(), removed: [].into(), trips: vec![trip_at("E1", 8 * H, 0)] };
    assert_eq!(only_pattern(&files.network()).service_days, [day]);
}

#[test]
fn a_service_no_calendar_file_has_gets_a_day_with_no_dates() {
    let mut files = Files::new();
    files.ab("GHOST", "T1", 8 * H);
    let day = ServiceDay { service_id: "GHOST".into(), weekly: None, added: [].into(), removed: [].into(), trips: vec![trip_at("T1", 8 * H, 0)] };
    assert_eq!(only_pattern(&files.network()).service_days, [day]);
}

#[test]
fn added_and_removed_dates_are_sorted_and_the_last_row_of_a_date_wins() {
    let mut files = Files::new();
    files.set(
        "calendar_dates.txt",
        "service_id,date,exception_type\nWK,20260301,1\nWK,20260215,2\nWK,20260201,1\nWK,20260110,2\n\
         WK,20260401,1\nWK,20260401,2\nWK,20260402,2\nWK,20260402,1\nWK,20260403,1\nWK,20260403,3\n",
    );
    files.ab("WK", "T1", 8 * H);
    let day = ServiceDay {
        added: [date!(2026 - 02 - 01), date!(2026 - 03 - 01), date!(2026 - 04 - 02)].into(),
        removed: [date!(2026 - 01 - 10), date!(2026 - 02 - 15), date!(2026 - 04 - 01)].into(),
        ..weekdays(vec![trip_at("T1", 8 * H, 0)])
    };
    assert_eq!(only_pattern(&files.network()).service_days, [day]);
}

/// The files read into their network under `limits`; no scratch file may be left, whatever the result.
fn within(files: &Files, limits: &Limits) -> Result<TransitNetwork, GtfsError> {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let zip = dir.path().join("feed.zip");
    std::fs::write(&zip, files.zip()).expect("the zip is written");
    let scratch = dir.path().join("scratch");
    std::fs::create_dir(&scratch).expect("a scratch directory");
    let result = gtfs::transform_within(&zip, &scratch, MONDAY, &feed(), limits);
    assert_eq!(left_in(&scratch), 0, "no scratch file is left");
    result
}

fn too_large(file: &str) -> Option<GtfsError> {
    Some(GtfsError::TooLarge { file: file.into() })
}

#[test]
fn a_shape_is_held_once_for_the_patterns_that_use_it() {
    let mut files = Files::new();
    files.set("trips.txt", "route_id,service_id,trip_id,direction_id,shape_id\nR1,WK,T1,0,S1\nR1,WK,T2,1,S1\n");
    files.append("stop_times.txt", "T1,06:00:00,06:00:00,A,1\nT2,07:00:00,07:00:00,B,1\n");
    files.set("shapes.txt", "shape_id,shape_pt_lat,shape_pt_lon,shape_pt_sequence\nS1,45.0,-73.0,1\n");
    let network = files.network();
    let patterns = patterns(&network);
    assert_eq!(patterns.len(), 2);
    assert!(std::sync::Arc::ptr_eq(&patterns[0].shape, &patterns[1].shape));
}

#[test]
fn an_id_or_name_over_the_cap_is_refused() {
    let long = "x".repeat(gtfs::TEXT_CAP + 1);
    let cases: [(&str, String); 5] = [
        ("agency.txt", format!("agency_id,agency_name\nA1,{long}\n")),
        ("routes.txt", format!("route_id,agency_id,route_long_name,route_type\nR1,A1,{long},3\n")),
        ("stops.txt", format!("stop_id,stop_name,stop_lat,stop_lon\nA,{long},45.0,-73.0\nB,Bravo,45.1,-73.1\n")),
        ("trips.txt", format!("route_id,service_id,trip_id\nR1,WK,T1\nR1,WK,{long}\n")),
        ("trips.txt", format!("route_id,service_id,trip_id\nR1,WK,T1\nR1,{long},T2\n")),
    ];
    for (file, content) in cases {
        let mut files = Files::new();
        files.ab("WK", "T1", 6 * H);
        files.set(file, &content);
        assert_eq!(files.result().err(), too_large(file), "{file}");
    }
    let most = "x".repeat(gtfs::TEXT_CAP);
    let mut files = Files::new();
    files.ab("WK", "T1", 6 * H);
    files.set("routes.txt", &format!("route_id,agency_id,route_long_name,route_type\nR1,A1,{most},3\n"));
    assert_eq!(files.network().routes[0].long_name, most);
}

#[test]
fn a_feed_over_a_limit_is_refused() {
    let mut files = Files::new();
    files.set("trips.txt", "route_id,service_id,trip_id,direction_id,shape_id\nR1,WK,T1,0,S1\nR1,SA,T2,0,S1\n");
    files.append("stop_times.txt", "T1,06:00:00,06:00:00,A,1\nT2,07:00:00,07:00:00,B,1\n");
    files.set("shapes.txt", "shape_id,shape_pt_lat,shape_pt_lon,shape_pt_sequence\nS1,45.0,-73.0,1\nS1,45.1,-73.1,2\n");
    assert!(within(&files, &Limits::default()).is_ok());
    // Two rows each in stop_times.txt and shapes.txt, one call in each trip, two services.
    let exact = Limits { stop_time_rows: 2, shape_rows: 2, trip_calls: 1, services: 2, ..Limits::default() };
    assert!(within(&files, &exact).is_ok());
    assert_eq!(within(&files, &Limits { stop_time_rows: 1, ..exact }).err(), too_large("stop_times.txt"));
    assert_eq!(within(&files, &Limits { shape_rows: 1, ..exact }).err(), too_large("shapes.txt"));
    assert_eq!(within(&files, &Limits { trip_calls: 0, ..exact }).err(), too_large("stop_times.txt"));
    assert_eq!(within(&files, &Limits { services: 1, ..exact }).err(), too_large("trips.txt"));
    let largest = files.0.values().map(|content| content.len() as u64).max().expect("files");
    assert!(within(&files, &Limits { file_bytes: largest, ..Limits::default() }).is_ok());
    files.append("stop_times.txt", &"\n".repeat(largest as usize));
    assert_eq!(within(&files, &Limits { file_bytes: largest, ..Limits::default() }).err(), too_large("stop_times.txt"));
}

#[test]
fn a_feed_whose_patterns_hold_too_many_shape_points_or_stops_between_them_is_refused() {
    let mut files = Files::new();
    files.set("trips.txt", "route_id,service_id,trip_id,direction_id,shape_id\nR1,WK,T1,0,S1\nR1,WK,T2,1,S1\n");
    files.append("stop_times.txt", "T1,06:00:00,06:00:00,A,1\nT1,06:10:00,06:10:00,B,2\nT2,07:00:00,07:00:00,B,1\nT2,07:10:00,07:10:00,A,2\n");
    files.set("shapes.txt", "shape_id,shape_pt_lat,shape_pt_lon,shape_pt_sequence\nS1,45.0,-73.0,1\nS1,45.1,-73.1,2\n");
    // Two patterns of two stops each, both along the one shape of two points: it counts for each.
    let exact = Limits { pattern_shape_points: 4, pattern_stops: 4, ..Limits::default() };
    assert!(within(&files, &exact).is_ok());
    assert_eq!(within(&files, &Limits { pattern_shape_points: 3, ..exact }).err(), too_large("shapes.txt"));
    assert_eq!(within(&files, &Limits { pattern_stops: 3, ..exact }).err(), too_large("stop_times.txt"));
    let limits = Limits::default();
    assert_eq!((limits.pattern_shape_points, limits.pattern_stops), (10_000_000, 1_000_000));
}

#[test]
fn a_zip_that_unpacks_to_more_than_the_cap_over_all_its_files_is_refused() {
    let mut files = Files::new();
    files.ab("WK", "T1", 6 * H);
    // Every file of this feed is read once, to its end.
    let total: u64 = files.0.values().map(|content| content.len() as u64).sum();
    assert!(within(&files, &Limits { total_bytes: total, ..Limits::default() }).is_ok());
    let over = within(&files, &Limits { total_bytes: total - 1, ..Limits::default() }).err();
    assert!(matches!(over, Some(GtfsError::TooLarge { .. })), "{over:?}");
}

/// What the rows of the files that are kept as they are cost: each row's bytes and 64 more.
fn row_costs(files: &Files) -> u64 {
    files
        .0
        .iter()
        .filter(|(name, _)| !matches!(name.as_str(), "stop_times.txt" | "shapes.txt"))
        .flat_map(|(_, content)| std::str::from_utf8(content).expect("text").lines().skip(1))
        .map(|row| row.replace(',', "").len() as u64 + 64)
        .sum()
}

#[test]
fn what_is_kept_from_all_the_files_shares_one_budget() {
    let mut files = Files::new();
    files.ab("WK", "T1", 6 * H);
    assert_eq!(least_budget(&files), row_costs(&files));
}

#[test]
fn the_only_agency_id_given_to_a_route_is_charged_for_each() {
    let id = "a".repeat(100);
    let mut files = Files::new();
    files.ab("WK", "T1", 6 * H);
    files.set("agency.txt", &format!("agency_id,agency_name\n{id},Metro\n"));
    files.set("routes.txt", "route_id,route_type\nR1,3\nR2,3\nR3,3\n");
    assert_eq!(least_budget(&files), row_costs(&files) + 3 * 100);
}

#[test]
fn a_stop_id_is_held_once_for_the_patterns_that_call_at_it() {
    let mut files = Files::new();
    files.ab("WK", "T1", 6 * H).trip("WK", "T2", 0, &[("A", 7 * H), ("C", 8 * H)]);
    let network = files.network();
    let patterns = patterns(&network);
    assert!(std::sync::Arc::ptr_eq(&patterns[0].stops[0], &patterns[1].stops[0]));
}

#[test]
fn an_error_shows_only_the_start_of_a_long_value() {
    let long = "9".repeat(5000);
    let mut files = Files::new();
    files.ab("WK", "T1", 6 * H);
    files.append("stop_times.txt", &format!("T1,{long},{long},C,3\n"));
    let Some(GtfsError::BadTime { value, .. }) = files.result().err() else { panic!("a bad time") };
    assert_eq!(value, "9".repeat(64));
}

#[test]
fn a_headway_trip_weighs_as_its_departures_when_the_dates_are_chosen() {
    let mut files = Files::new();
    files.ab("WK", "H1", 6 * H);
    for i in 0..10 {
        files.ab("TEN", &format!("N{i}"), 6 * H + i * 60);
    }
    files.ab("TWO", "M0", 6 * H).ab("TWO", "M1", 7 * H);
    // 24 departures.
    files.set("frequencies.txt", "trip_id,start_time,end_time,headway_secs\nH1,06:00:00,10:00:00,600\n");
    let mut exceptions = String::from("service_id,date,exception_type\n");
    for (service, date) in [("TEN", "20260128"), ("TEN", "20260204"), ("TEN", "20260211"), ("TWO", "20260218"), ("TWO", "20260225")] {
        exceptions.push_str(&format!("WK,{date},2\n{service},{date},1\n"));
    }
    files.set("calendar_dates.txt", &exceptions);
    // No timetable lasts four weeks, so the feed has one season, sampled from the day of the load.
    files.set("calendar.txt", &format!("{CAL}WK,1,1,1,1,1,0,0,20260101,20260225\n"));
    // Of eight Wednesdays, three run 24, three 10 and two 2: the upper median is 10. Counted as one departure, H1 would
    // make it 2.
    assert_eq!(dates(&files.network()).weekday, Some(date!(2026 - 01 - 28)));
}

/// The smallest [`Limits::kept_bytes`] the feed is read under.
fn least_budget(files: &Files) -> u64 {
    let fits = |kept_bytes| within(files, &Limits { kept_bytes, ..Limits::default() }).is_ok();
    let (mut refused, mut fitting) = (0, 1 << 20);
    assert!(fits(fitting) && !fits(refused), "the least budget is between them");
    while fitting - refused > 1 {
        let middle = (refused + fitting) / 2;
        if fits(middle) { fitting = middle } else { refused = middle }
    }
    fitting
}

#[test]
fn shape_ids_and_used_points_are_charged_to_the_budget_and_stop_times_are_not() {
    let mut files = Files::new();
    files.set("trips.txt", "route_id,service_id,trip_id,direction_id,shape_id\nR1,WK,T1,0,S1\n");
    files.append("stop_times.txt", "T1,06:00:00,06:00:00,A,1\nT1,06:10:00,06:10:00,B,2\n");
    files.set("shapes.txt", "shape_id,shape_pt_lat,shape_pt_lon,shape_pt_sequence\nS1,45.0,-73.0,1\n");
    // The id, a row's cost over it, and one point.
    let least = least_budget(&files);
    assert_eq!(least, row_costs(&files) + 2 + 64 + 24);
    files.append("stop_times.txt", "T1,06:20:00,06:20:00,C,3\n");
    assert_eq!(least_budget(&files), least, "a call");
    files.append("shapes.txt", "S1,45.1,-73.1,2\n");
    assert_eq!(least_budget(&files), least + 24, "a point of a used shape");
    files.append("shapes.txt", "S9,45.0,-73.0,1\n");
    assert_eq!(least_budget(&files), least + 24 + 2 + 64, "a shape no trip follows: its id alone");
    assert_eq!(within(&files, &Limits { kept_bytes: least + 24 + 2 + 63, ..Limits::default() }).err(), too_large("shapes.txt"));
}

#[test]
fn only_the_services_of_kept_trips_count() {
    let mut files = Files::new();
    files.ab("WK", "T1", 6 * H);
    files.append("routes.txt", "RAIL,A1,R,Rail,2\n");
    files.trip_of("RAIL", "TRAINS", "R1T", 0, &[("A", 7 * H), ("B", 8 * H)]);
    assert!(within(&files, &Limits { services: 1, ..Limits::default() }).is_ok());
}

#[test]
fn every_error_shows_only_the_first_characters_of_a_long_value() {
    // Two bytes each, so that a cut by bytes would show.
    let long = "é".repeat(100);
    let short = "é".repeat(64);

    let mut files = Files::new();
    files.ab("WK", "T1", 6 * H);
    files.append("stop_times.txt", &format!("T1,07:00:00,07:00:00,{long},3\n"));
    assert_eq!(files.result().err(), Some(GtfsError::DanglingStop { stop_id: short.clone() }));

    let mut files = Files::new();
    files.ab("WK", "T1", 6 * H);
    files.set("calendar.txt", &format!("{CAL}WK,1,1,1,1,1,0,0,{long},20261231\n"));
    assert_eq!(files.result().err(), Some(GtfsError::BadDate { file: "calendar.txt".into(), value: short.clone() }));

    let mut files = Files::new();
    files.ab("WK", "T1", 6 * H);
    files.append("stops.txt", &format!("{long},One,45.0,-73.0\n{long},Two,45.0,-73.0\n"));
    assert_eq!(files.result().err(), Some(GtfsError::Duplicate { file: "stops.txt".into(), id: short.clone() }));

    let mut files = Files::new();
    files.ab("WK", "T1", 6 * H);
    files.append("stops.txt", &format!("{long},Nowhere,,\n"));
    files.append("stop_times.txt", &format!("T1,07:00:00,07:00:00,{long},3\n"));
    assert_eq!(files.result().err(), Some(GtfsError::MissingCoordinates { stop_id: short }));
}

const FREQUENCIES: &str = "trip_id,start_time,end_time,headway_secs\n";

#[test]
fn two_windows_of_a_trip_from_the_same_time_are_refused() {
    let mut files = Files::new();
    files.ab("WK", "T1", 8 * H).ab("WK", "T2", 8 * H);
    files.set("frequencies.txt", &format!("{FREQUENCIES}T1,07:00:00,08:00:00,600\nT2,07:00:00,08:00:00,600\nT1,08:00:00,09:00:00,600\n"));
    assert!(files.result().is_ok(), "another trip, or another time");
    files.append("frequencies.txt", "T2,07:00:00,09:00:00,900\nT1,08:00:00,09:00:00,600\n");
    // Of the trips that have one, the first by id is named, whatever the rows' order.
    assert_eq!(files.result().err(), Some(GtfsError::Duplicate { file: "frequencies.txt".into(), id: "T1".into() }));
}

#[test]
fn a_headway_over_a_day_is_refused() {
    let mut files = Files::new();
    files.ab("WK", "T1", 8 * H);
    files.set("frequencies.txt", &format!("{FREQUENCIES}T1,07:00:00,08:00:00,86400\n"));
    assert!(files.result().is_ok());
    files.set("frequencies.txt", &format!("{FREQUENCIES}T1,07:00:00,08:00:00,86401\n"));
    assert_eq!(files.result().err(), Some(GtfsError::Malformed { file: "frequencies.txt".into() }));
}

#[test]
fn more_departures_in_a_period_than_can_be_kept_are_refused() {
    let mut files = Files::new();
    files.append("calendar.txt", "SA,0,0,0,0,0,1,0,20260101,20261231\n");
    files.ab("SA", "T1", 8 * H).ab("SA", "T2", 8 * H);
    // A departure a second from each of 25,000 times before 07:00: 54,000 of each are inside Saturday's period.
    let windows = |trip: &str| (0..25_000).map(|from| format!("{trip},{},100:00:00,1\n", hms(from))).collect::<String>();
    files.set("frequencies.txt", &format!("{FREQUENCIES}{}", windows("T1")));
    assert_eq!(departures(only_pattern(&files.network()))[4], 1_350_000_001, "and T2's own departure");
    files.append("frequencies.txt", &windows("T2"));
    assert_eq!(files.result().err(), Some(GtfsError::Malformed { file: "frequencies.txt".into() }));
}

/// The network's seasons as `(start, end, weekday date)`.
fn seasons(network: &TransitNetwork) -> Vec<(Date, Date, Option<Date>)> {
    network.seasons.iter().map(|&Season { start, end, dates }| (start, end, dates.weekday)).collect()
}

/// Weekday services of `(id, first date, last date)` as `calendar.txt`.
fn weekday_calendar(services: &[(&str, &str, &str)]) -> String {
    services.iter().fold(String::from(CAL), |rows, (id, start, end)| rows + &format!("{id},1,1,1,1,1,0,0,{start},{end}\n"))
}

#[test]
fn two_timetables_give_two_seasons_with_their_own_dates_and_departures() {
    let mut files = Files::new();
    files.set("calendar.txt", &weekday_calendar(&[("FALL", "20260105", "20260301"), ("WINTER", "20260302", "20260426")]));
    files.ab("FALL", "F1", 8 * H).ab("WINTER", "W1", 9 * H).ab("WINTER", "W2", 10 * H);
    let network = files.network();
    assert_eq!(
        seasons(&network),
        [
            (date!(2026 - 01 - 05), date!(2026 - 03 - 01), Some(date!(2026 - 01 - 07))),
            (date!(2026 - 03 - 02), date!(2026 - 04 - 26), Some(date!(2026 - 03 - 04))),
        ]
    );
    assert_eq!(only_pattern(&network).departures, [[1, 0, 0, 0, 0, 0], [0, 2, 0, 0, 0, 0]]);
}

/// `WK` but for the Wednesdays `holidays`, when `HOL` runs instead.
fn holidays(files: &mut Files, holidays: &[&str]) {
    let rows = holidays.iter().map(|date| format!("WK,{date},2\nHOL,{date},1\n")).collect::<String>();
    files.set("calendar_dates.txt", &format!("service_id,date,exception_type\n{rows}"));
    files.ab("HOL", "H1", 12 * H).ab("HOL", "H2", 13 * H);
}

#[test]
fn two_holiday_weeks_inside_a_season_do_not_split_it() {
    let mut files = Files::new();
    files.set("calendar.txt", &weekday_calendar(&[("WK", "20260105", "20260315")]));
    files.ab("WK", "T1", 8 * H);
    holidays(&mut files, &["20260204", "20260211"]);
    assert_eq!(seasons(&files.network()), [(date!(2026 - 01 - 05), date!(2026 - 03 - 15), Some(date!(2026 - 01 - 07)))]);
}

#[test]
fn a_short_tail_of_the_old_season_is_kept_and_sampled_from_its_regular_weeks() {
    let mut files = Files::new();
    files.set("calendar.txt", &weekday_calendar(&[("WK", "20251103", "20260201"), ("NEW", "20260202", "20260426")]));
    files.ab("WK", "T1", 8 * H).ab("NEW", "N1", 9 * H);
    // A holiday week a month before the fetch, which has two weeks of the old season left.
    holidays(&mut files, &["20251224"]);
    let network = files.network_from(date!(2026 - 01 - 19));
    assert_eq!(
        seasons(&network),
        [
            (date!(2025 - 11 - 03), date!(2026 - 02 - 01), Some(date!(2025 - 12 - 10))),
            (date!(2026 - 02 - 02), date!(2026 - 04 - 26), Some(date!(2026 - 02 - 04))),
        ]
    );
    assert_eq!(only_pattern(&network).departures, [[1, 0, 0, 0, 0, 0], [0, 1, 0, 0, 0, 0]]);
}

#[test]
fn a_season_that_ended_before_the_week_of_the_fetch_is_dropped() {
    let mut files = Files::new();
    files.set("calendar.txt", &weekday_calendar(&[("OLD", "20251006", "20260104"), ("NEW", "20260105", "20260329")]));
    files.ab("OLD", "O1", 8 * H).ab("NEW", "N1", 9 * H);
    let network = files.network_from(date!(2026 - 01 - 07));
    assert_eq!(seasons(&network), [(date!(2026 - 01 - 05), date!(2026 - 03 - 29), Some(date!(2026 - 01 - 07)))]);
    assert_eq!(departures(only_pattern(&network)), [0, 1, 0, 0, 0, 0]);
}

#[test]
fn a_feed_with_no_run_of_four_weeks_has_one_season_of_all_it_has() {
    let mut files = Files::new();
    files.set("calendar.txt", &weekday_calendar(&[("WK", "20260107", "20260125")]));
    files.ab("WK", "T1", 8 * H);
    assert_eq!(seasons(&files.network()), [(date!(2026 - 01 - 07), date!(2026 - 01 - 25), Some(date!(2026 - 01 - 07)))]);
}

#[test]
fn a_feed_of_a_service_id_per_date_is_grouped_by_its_trips() {
    let mut files = Files::new();
    files.without("calendar.txt");
    let mut rows = String::from("service_id,date,exception_type\n");
    let mut wednesday = date!(2026 - 01 - 07);
    for week in 0..12 {
        let (year, month, day) = wednesday.to_calendar_date();
        rows.push_str(&format!("D{week},{year}{:02}{day:02},1\n", u8::from(month)));
        files.ab(&format!("D{week}"), &format!("T{week}"), if week < 6 { 8 * H } else { 9 * H });
        wednesday += time::Duration::weeks(1);
    }
    files.set("calendar_dates.txt", &rows);
    assert_eq!(
        seasons(&files.network()),
        [
            (date!(2026 - 01 - 05), date!(2026 - 02 - 15), Some(date!(2026 - 01 - 07))),
            (date!(2026 - 02 - 16), date!(2026 - 03 - 29), Some(date!(2026 - 02 - 18))),
        ]
    );
}

#[test]
fn weeks_that_share_four_trips_in_five_are_one_season() {
    let build = |extra: u32| {
        let mut files = Files::new();
        files.set("calendar.txt", &format!("{}MORE,1,1,1,1,1,0,0,20260302,20260426\n", weekday_calendar(&[("WK", "20260105", "20260426")])));
        for i in 0..4 {
            files.ab("WK", &format!("T{i}"), (8 + i) * H);
        }
        for i in 0..extra {
            files.ab("MORE", &format!("M{i}"), (14 + i) * H);
        }
        files.network().seasons.len()
    };
    assert_eq!(build(1), 1);
    assert_eq!(build(2), 2);
}

#[test]
fn every_season_is_held_to_what_can_be_kept() {
    let mut files = Files::new();
    files.set("calendar.txt", &weekday_calendar(&[("FALL", "20260105", "20260301"), ("WINTER", "20260302", "20260426")]));
    // Saturdays of the second season alone.
    files.append("calendar.txt", "SA,0,0,0,0,0,1,0,20260302,20260426\n");
    files.ab("FALL", "F1", 8 * H).ab("WINTER", "W1", 9 * H).ab("SA", "T1", 8 * H).ab("SA", "T2", 8 * H);
    let windows = |trip: &str| (0..25_000).map(|from| format!("{trip},{},100:00:00,1\n", hms(from))).collect::<String>();
    files.set("frequencies.txt", &format!("{FREQUENCIES}{}", windows("T1")));
    assert_eq!(files.network().seasons.len(), 2);
    files.append("frequencies.txt", &windows("T2"));
    assert_eq!(files.result().err(), Some(GtfsError::Malformed { file: "frequencies.txt".into() }));
}

#[test]
fn the_seasons_of_all_the_patterns_are_limited() {
    let mut files = Files::new();
    files.set("calendar.txt", &weekday_calendar(&[("FALL", "20260105", "20260301"), ("WINTER", "20260302", "20260426")]));
    files.ab("FALL", "F1", 8 * H).ab("WINTER", "W1", 9 * H);
    files.trip("FALL", "F2", 1, &[("B", 8 * H), ("A", 9 * H)]);
    let exact = Limits { pattern_seasons: 4, ..Limits::default() };
    assert!(within(&files, &exact).is_ok());
    assert_eq!(within(&files, &Limits { pattern_seasons: 3, ..exact }).err(), too_large("calendar.txt"));
    assert_eq!(Limits::default().pattern_seasons, 1_000_000);
}

#[test]
fn four_weeks_make_a_season_and_it_is_kept_in_the_week_it_ends() {
    let mut files = Files::new();
    files.set("calendar.txt", &weekday_calendar(&[("FOUR", "20260105", "20260201"), ("NEXT", "20260202", "20260329")]));
    files.ab("FOUR", "F1", 8 * H).ab("NEXT", "N1", 9 * H);
    let first = (date!(2026 - 01 - 05), date!(2026 - 02 - 01));
    // Fetched on the last day of the first season's last week, then the day after.
    let of = |from| seasons(&files.network_from(from)).into_iter().map(|(start, end, _)| (start, end)).collect::<Vec<_>>();
    assert_eq!(of(date!(2026 - 02 - 01)), [first, (date!(2026 - 02 - 02), date!(2026 - 03 - 29))]);
    assert_eq!(of(date!(2026 - 02 - 02)), [(date!(2026 - 02 - 02), date!(2026 - 03 - 29))]);
}

#[test]
fn weeks_are_compared_past_sixty_four_trips_and_services() {
    let mut files = Files::new();
    let ids: Vec<String> = (0..70).map(|i| format!("S{i:02}")).collect();
    let services: Vec<(&str, &str, &str)> =
        ids.iter().enumerate().map(|(i, id)| if i < 35 { (id.as_str(), "20260105", "20260301") } else { (id.as_str(), "20260302", "20260426") }).collect();
    files.set("calendar.txt", &weekday_calendar(&services));
    for (i, id) in ids.iter().enumerate() {
        // Two trips each, all at their own times: 140 pairs.
        files.ab(id, &format!("A{i}"), 5 * H + 60 * i as u32).ab(id, &format!("B{i}"), 12 * H + 60 * i as u32);
    }
    assert_eq!(files.network().seasons.len(), 2);
}

/// The network's seasons as `(start, end)`.
fn spans(network: &TransitNetwork) -> Vec<(Date, Date)> {
    network.seasons.iter().map(|season| (season.start, season.end)).collect()
}

#[test]
fn short_runs_before_and_between_count_toward_their_season() {
    // Two weeks, two holiday weeks, then ten.
    let mut files = Files::new();
    files.set("calendar.txt", &weekday_calendar(&[("WK", "20260105", "20260412")]));
    files.ab("WK", "T1", 8 * H);
    holidays(&mut files, &["20260121", "20260128"]);
    assert_eq!(spans(&files.network()), [(date!(2026 - 01 - 05), date!(2026 - 04 - 12))]);

    // No run of the timetable lasts four weeks: three, a holiday, three, a holiday, three.
    let mut files = Files::new();
    files.set("calendar.txt", &weekday_calendar(&[("WK", "20260106", "20260320")]));
    files.ab("WK", "T1", 8 * H);
    holidays(&mut files, &["20260128", "20260225"]);
    assert_eq!(spans(&files.network()), [(date!(2026 - 01 - 05), date!(2026 - 03 - 22))]);
}

#[test]
fn a_short_timetable_before_the_first_season_counts_toward_it() {
    // Three weeks of one timetable, loaded in the first, then nine of another.
    let mut files = Files::new();
    files.set("calendar.txt", &weekday_calendar(&[("NOW", "20260105", "20260125"), ("NEXT", "20260126", "20260329")]));
    files.ab("NOW", "T1", 8 * H).ab("NEXT", "N1", 9 * H).ab("NEXT", "N2", 10 * H);
    assert_eq!(spans(&files.network_from(date!(2026 - 01 - 07))), [(date!(2026 - 01 - 05), date!(2026 - 03 - 29))]);
}

#[test]
fn only_the_first_season_starts_with_the_earliest_short_timetable() {
    // A week with no Wednesday of service, two timetables of two weeks each, then two seasons.
    let mut files = Files::new();
    let services = [("A", "20260101", "20260118"), ("B", "20260119", "20260201"), ("FALL", "20260202", "20260329"), ("WINTER", "20260330", "20260524")];
    files.set("calendar.txt", &weekday_calendar(&services));
    files.ab("A", "A1", 6 * H).ab("B", "B1", 7 * H).ab("FALL", "F1", 8 * H).ab("WINTER", "W1", 9 * H);
    assert_eq!(
        spans(&files.network_from(date!(2026 - 01 - 07))),
        [(date!(2026 - 01 - 05), date!(2026 - 03 - 29)), (date!(2026 - 03 - 30), date!(2026 - 05 - 24))]
    );
}

#[test]
fn weeks_with_no_trips_do_not_gather_the_weeks_between_them() {
    let mut files = Files::new();
    // The week of 29 December has no Wednesday of service, and nor has that of 26 January.
    files.set("calendar.txt", &weekday_calendar(&[("WK", "20260101", "20260220")]));
    files.set("calendar_dates.txt", "service_id,date,exception_type\nWK,20260128,2\n");
    files.ab("WK", "T1", 8 * H);
    assert_eq!(spans(&files.network()), [(date!(2026 - 01 - 05), date!(2026 - 02 - 22))]);
}

#[test]
fn a_season_lasts_until_the_next_one_starts() {
    let mut files = Files::new();
    files.set("calendar.txt", &weekday_calendar(&[("FALL", "20260105", "20260301"), ("HOL", "20260302", "20260315"), ("WINTER", "20260316", "20260510")]));
    files.ab("FALL", "F1", 8 * H).ab("HOL", "H1", 12 * H).ab("HOL", "H2", 13 * H).ab("WINTER", "W1", 9 * H);
    // Loaded during the holiday.
    let network = files.network_from(date!(2026 - 03 - 04));
    assert_eq!(
        seasons(&network),
        [
            (date!(2026 - 01 - 05), date!(2026 - 03 - 15), Some(date!(2026 - 01 - 21))),
            (date!(2026 - 03 - 16), date!(2026 - 05 - 10), Some(date!(2026 - 03 - 18))),
        ]
    );
    assert_eq!(only_pattern(&network).departures, [[1, 0, 0, 0, 0, 0], [0, 1, 0, 0, 0, 0]]);
    assert_eq!(spans(&files.network_from(date!(2026 - 03 - 16))), [(date!(2026 - 03 - 16), date!(2026 - 05 - 10))]);
}

#[test]
fn the_last_season_lasts_to_the_end_of_the_feed() {
    let mut files = Files::new();
    files.set("calendar.txt", &weekday_calendar(&[("WK", "20260105", "20260301"), ("END", "20260302", "20260311")]));
    files.ab("WK", "T1", 8 * H).ab("END", "E1", 9 * H);
    assert_eq!(spans(&files.network()), [(date!(2026 - 01 - 05), date!(2026 - 03 - 15))]);
}

#[test]
fn a_trip_that_never_leaves_does_not_make_a_timetable() {
    let mut files = Files::new();
    files.set("calendar.txt", &weekday_calendar(&[("WK", "20260105", "20260426"), ("NONE", "20260302", "20260426")]));
    files.ab("WK", "T1", 8 * H).ab("NONE", "N1", 14 * H).ab("NONE", "N2", 15 * H);
    files.set("frequencies.txt", &format!("{FREQUENCIES}N1,14:00:00,14:00:00,600\nN2,15:00:00,15:00:00,600\n"));
    assert_eq!(files.network().seasons.len(), 1);
}
