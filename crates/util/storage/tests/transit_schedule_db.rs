//! The schedule tables of the Postgres `TransitRepo`: needs `DATABASE_URL`, like the other `*_db` tests.
use std::sync::{Arc, Mutex, OnceLock};

use cityloom_storage::db::PgJobs;
use cityloom_transitmodel::{
    Agency, Feed, Headway, NewVersion, Route, SampledDates, Season, ServiceDay, ServicePattern, Stop, TransitNetwork, Trip, Weekly, retention_cutoff,
};
use cityloom_transitmodel_builder::aggregate::Schedule;
use cityloom_transitmodel_builder::spool::Spool;
use cityloom_transitmodel_builder::{TransitError, TransitRepo};
use sqlx::{PgPool, Row};
use time::macros::date;
use time::{Duration, OffsetDateTime};

fn t0() -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap()
}

async fn store(r: &PgJobs, feed: &str, sha1: &str, fetched_at: OffsetDateTime, body: &[u8]) {
    let mut spool = Spool::new(body.len() as u64).unwrap();
    spool.push(body).unwrap();
    let download = spool.finish().unwrap();
    r.store(NewVersion {
        feed_id: feed.into(),
        transitland_sha1: sha1.into(),
        sha256: format!("sha256-of-{sha1}"),
        fetched_at,
        source_url: format!("https://agency.example/{feed}.zip"),
        body: download.file.to_path_buf(),
        byte_size: body.len() as i64,
    })
    .await
    .unwrap();
}

const WEEKDAYS: [bool; 7] = [true, true, true, true, true, false, false];

/// The service `WK`, with its calendar row and its exceptions.
fn weekday_day(trips: Vec<Trip>) -> ServiceDay {
    ServiceDay {
        service_id: "WK".into(),
        weekly: Some(Weekly { days: WEEKDAYS, start: date!(2026 - 01 - 05), end: date!(2026 - 12 - 31) }),
        added: Arc::from([date!(2026 - 07 - 04)]),
        removed: Arc::from([date!(1999 - 12 - 31), date!(2026 - 02 - 02)]),
        trips,
    }
}

fn trip(id: &str, start: u32, timing: u32, headways: &[(u32, u32, u32)]) -> Trip {
    let headways = headways.iter().map(|&(start, end, every)| Headway { start, end, every }).collect();
    Trip { id: id.into(), start, timing, headways }
}

/// Two routes: `10` with a shape, a stop with no time and two trips sharing a timing; `20` with no shape, a service
/// with no calendar row, the service `WK` again and a trip with headways. `tag` tells one network's names from
/// another's.
fn network(tag: &str) -> TransitNetwork {
    let stop = |id: &str, lat: f64| Stop { id: id.into(), name: format!("{tag} {id}"), lat, lon: -73.5 };
    let holidays = ServiceDay {
        service_id: "HOL".into(),
        weekly: None,
        added: Arc::from([date!(2026 - 12 - 25)]),
        removed: Arc::from([]),
        trips: vec![trip("t4", 90_000, 0, &[])],
    };
    let ten = ServicePattern {
        id: "10:0:0".into(),
        direction: 0,
        stops: vec!["a".into(), "b".into()],
        shape: Arc::from([(45.5, -73.5), (45.6, -73.6)]),
        departures: vec![[30, 0, 0, 0, 0, 0], [20, 0, 0, 0, 0, 0]],
        timings: vec![vec![Some((-60, 0)), None], vec![Some((0, 0)), Some((600, 660))]],
        service_days: vec![weekday_day(vec![trip("t1", 21_600, 0, &[]), trip("t2", 22_200, 0, &[]), trip("t3", 23_000, 1, &[])])],
    };
    let twenty = ServicePattern {
        id: "20:1:0".into(),
        direction: 1,
        stops: vec!["b".into(), "a".into()],
        shape: Arc::from([]),
        departures: vec![[0, 0, 0, 0, 30, 15], [0; 6]],
        timings: vec![vec![Some((0, 0)), Some((300, 300))]],
        service_days: vec![holidays, weekday_day(vec![trip("t5", 25_200, 0, &[(25_200, 28_800, 600), (57_600, 61_200, 900)])])],
    };
    let route = |id: &str, pattern| Route {
        id: id.into(),
        agency_id: "ag".into(),
        short_name: id.into(),
        long_name: format!("{tag} line {id}"),
        route_type: 3,
        patterns: vec![pattern],
    };
    TransitNetwork {
        feeds: vec![Feed {
            id: "f-a".into(),
            url: "https://agency.example/f-a.zip".into(),
            agency: "Agency".into(),
            licence: "CC BY 4.0".into(),
            licence_url: "https://agency.example/licence".into(),
            credit: None,
        }],
        agencies: vec![Agency { id: "ag".into(), name: format!("{tag} agency") }],
        routes: vec![route("10", ten), route("20", twenty)],
        stops: vec![stop("a", 45.5), stop("b", 45.6)],
        seasons: vec![
            Season {
                start: date!(2026 - 01 - 05),
                end: date!(2026 - 03 - 29),
                dates: SampledDates { weekday: Some(date!(2026 - 01 - 07)), saturday: Some(date!(2026 - 01 - 10)), sunday: None },
            },
            Season {
                start: date!(2026 - 03 - 30),
                end: date!(2026 - 06 - 28),
                dates: SampledDates { weekday: Some(date!(2026 - 04 - 01)), saturday: None, sunday: None },
            },
        ],
    }
}

const TABLES: [&str; 13] = [
    "transit_loads",
    "transit_agencies",
    "transit_routes",
    "transit_stops",
    "transit_patterns",
    "transit_pattern_stops",
    "transit_pattern_timings",
    "transit_services",
    "transit_service_dates",
    "transit_trips",
    "transit_trip_headways",
    "transit_pattern_service",
    "transit_seasons",
];

const SEASONS: &str = "select concat_ws('|', season, start_date, end_date, coalesce(weekday_date::text, '-'), \
                       coalesce(saturday_date::text, '-'), coalesce(sunday_date::text, '-')) from transit_seasons order by season";

/// The rows of a query of one text column.
async fn texts(pool: &PgPool, query: &'static str) -> Vec<String> {
    sqlx::query_scalar(query).fetch_all(pool).await.unwrap()
}

/// How many rows each table holds for the version.
async fn counts(pool: &PgPool, feed: &str, sha1: &str) -> Vec<i64> {
    let mut found = Vec::new();
    for table in TABLES {
        let query =
            format!("select count(*) from {table} where version_id = (select id from transit_feed_versions where feed_id = $1 and transitland_sha1 = $2)");
        found.push(sqlx::query_scalar(sqlx::AssertSqlSafe(query)).bind(feed).bind(sha1).fetch_one(pool).await.unwrap());
    }
    found
}

const FULL: [i64; 13] = [1, 1, 2, 2, 2, 4, 3, 2, 4, 5, 2, 24, 2];
const NONE: [i64; 13] = [0; 13];

async fn save(r: &PgJobs, feed: &str, sha1: &str, loader_version: i32, network: &TransitNetwork) {
    r.save_schedule(feed, sha1, loader_version, t0(), network).await.unwrap();
}

#[sqlx::test]
async fn a_saved_schedule_is_read_back(pool: PgPool) {
    let r = PgJobs::new(pool.clone());
    store(&r, "f-a", "s1", t0(), b"PK").await;
    save(&r, "f-a", "s1", 1, &network("x")).await;

    assert_eq!(counts(&pool, "f-a", "s1").await, FULL);

    let load = sqlx::query("select loader_version, loaded_at, failed_at, error from transit_loads").fetch_one(&pool).await.unwrap();
    assert_eq!(load.get::<i32, _>("loader_version"), 1);
    assert_eq!(load.get::<Option<OffsetDateTime>, _>("loaded_at"), Some(t0()));
    assert_eq!(load.get::<Option<OffsetDateTime>, _>("failed_at"), None);
    assert_eq!(load.get::<Option<String>, _>("error"), None);

    assert_eq!(texts(&pool, SEASONS).await, ["0|2026-01-05|2026-03-29|2026-01-07|2026-01-10|-", "1|2026-03-30|2026-06-28|2026-04-01|-|-"]);
    assert_eq!(texts(&pool, "select agency_id || '|' || name from transit_agencies").await, ["ag|x agency"]);
    assert_eq!(
        texts(&pool, "select concat_ws('|', route_id, agency_id, short_name, long_name, route_type) from transit_routes order by route_id").await,
        ["10|ag|10|x line 10|3", "20|ag|20|x line 20|3"]
    );
    assert_eq!(
        texts(&pool, "select concat_ws('|', stop_id, name, lat, lon) from transit_stops order by stop_id").await,
        ["a|x a|45.5|-73.5", "b|x b|45.6|-73.5"]
    );
    assert_eq!(
        texts(&pool, "select concat_ws('|', pattern_id, route_id, direction, shape_lats::text, shape_lons::text) from transit_patterns order by pattern_id")
            .await,
        ["10:0:0|10|0|{45.5,45.6}|{-73.5,-73.6}", "20:1:0|20|1|{}|{}"]
    );
    assert_eq!(
        texts(&pool, "select concat_ws('|', pattern_id, seq, stop_id) from transit_pattern_stops order by pattern_id, seq").await,
        ["10:0:0|0|a", "10:0:0|1|b", "20:1:0|0|b", "20:1:0|1|a"]
    );
    assert_eq!(
        texts(&pool, "select concat_ws('|', pattern_id, timing, arrival_s::text, departure_s::text) from transit_pattern_timings order by pattern_id, timing")
            .await,
        ["10:0:0|0|{-60,NULL}|{0,NULL}", "10:0:0|1|{0,600}|{0,660}", "20:1:0|0|{0,300}|{0,300}"]
    );
    assert_eq!(
        texts(&pool, "select concat_ws('|', service_id, coalesce(weekdays::text, '-'), coalesce(start_date::text, '-'), coalesce(end_date::text, '-')) from transit_services order by service_id").await,
        ["HOL|-|-|-", "WK|{t,t,t,t,t,f,f}|2026-01-05|2026-12-31"]
    );
    assert_eq!(
        texts(&pool, "select concat_ws('|', service_id, date, added) from transit_service_dates order by service_id, date").await,
        ["HOL|2026-12-25|t", "WK|1999-12-31|f", "WK|2026-02-02|f", "WK|2026-07-04|t"]
    );
    assert_eq!(
        texts(&pool, "select concat_ws('|', trip_id, pattern_id, timing, service_id, start_s) from transit_trips order by trip_id").await,
        ["t1|10:0:0|0|WK|21600", "t2|10:0:0|0|WK|22200", "t3|10:0:0|1|WK|23000", "t4|20:1:0|0|HOL|90000", "t5|20:1:0|0|WK|25200"]
    );
    assert_eq!(
        texts(&pool, "select concat_ws('|', trip_id, start_s, end_s, headway_s) from transit_trip_headways order by start_s").await,
        ["t5|25200|28800|600", "t5|57600|61200|900"]
    );
    assert_eq!(
        texts(
            &pool,
            "select concat_ws('|', pattern_id, season, period, trips, buses_per_hour) from transit_pattern_service where trips > 0 \
             order by pattern_id, season, period"
        )
        .await,
        ["10:0:0|0|weekday_morning_peak|30|10", "10:0:0|1|weekday_morning_peak|20|6.666666666666667", "20:1:0|0|saturday|30|2", "20:1:0|0|sunday|15|1"]
    );
}

/// The feed the fixture network is of.
fn feed(id: &str) -> Feed {
    Feed {
        id: id.into(),
        url: format!("https://agency.example/{id}.zip"),
        agency: "Agency".into(),
        licence: "CC BY 4.0".into(),
        licence_url: "https://agency.example/licence".into(),
        credit: None,
    }
}

#[sqlx::test]
async fn a_saved_schedule_reads_back_equal(pool: PgPool) {
    let r = PgJobs::new(pool);
    store(&r, "f-a", "s1", t0(), b"PK").await;
    save(&r, "f-a", "s1", 1, &network("a")).await;
    let read = r.schedules(&[feed("f-a")]).await.unwrap();
    assert_eq!(read, [Schedule { feed: "f-a".into(), version: "sha256-of-s1".into(), fetched: date!(2027 - 01 - 15), network: network("a") }]);
}

/// Ids in the order of their bytes, which a database's collation need not keep: capitals first, and `10` before `2`.
#[sqlx::test]
async fn a_schedule_reads_back_in_the_order_of_the_ids(pool: PgPool) {
    let r = PgJobs::new(pool);
    store(&r, "f-a", "s1", t0(), b"PK").await;
    let mut ordered = network("a");
    let agency = |id: &str| Agency { id: id.into(), name: id.into() };
    ordered.agencies = vec![agency("B"), agency("a")];
    let stop = |id: &str| Stop { id: id.into(), name: id.into(), lat: 45.123_456_789_012_3, lon: -73.000_000_1 };
    ordered.stops = vec![stop("B"), stop("a"), stop("b")];
    let pattern = &mut ordered.routes[0].patterns[0];
    pattern.stops = vec!["b".into(), "B".into()];
    pattern.service_days = vec![weekday_day(vec![trip("T2", 1, 0, &[]), trip("t10", 2, 0, &[]), trip("t2", 3, 1, &[])])];
    let mut tenth = pattern.clone();
    tenth.id = "10:0:10".into();
    tenth.service_days = vec![weekday_day(vec![trip("u1", 1, 0, &[])])];
    tenth.timings.truncate(1);
    let mut second = tenth.clone();
    second.id = "10:0:2".into();
    second.service_days = vec![weekday_day(vec![trip("u2", 1, 0, &[])])];
    ordered.routes[0].patterns = vec![pattern.clone(), tenth, second];
    // A route with no trips has no pattern.
    let mut empty = ordered.routes[1].clone();
    empty.id = "B1".into();
    empty.patterns = Vec::new();
    ordered.routes.push(empty);
    save(&r, "f-a", "s1", 1, &ordered).await;

    assert_eq!(r.schedules(&[feed("f-a")]).await.unwrap()[0].network, ordered);
}

#[sqlx::test]
async fn a_feed_never_loaded_has_no_schedule(pool: PgPool) {
    let r = PgJobs::new(pool);
    assert_eq!(r.schedules(&[feed("f-a")]).await.unwrap(), []);
    store(&r, "f-a", "s1", t0(), b"PK").await;
    r.begin_load("f-a", "s1", 1, 3).await.unwrap();
    r.save_refusal("f-a", "s1", 1, t0(), "the file is not a zip").await.unwrap();
    store(&r, "f-b", "w1", t0(), b"PK").await;
    save(&r, "f-b", "w1", 1, &network("b")).await;

    let read = r.schedules(&[feed("f-a"), feed("f-b"), feed("f-c")]).await.unwrap();
    assert_eq!(read.iter().map(|s| s.feed.as_str()).collect::<Vec<_>>(), ["f-b"]);
}

#[sqlx::test]
async fn the_loaded_version_is_read_and_not_a_newer_one(pool: PgPool) {
    let r = PgJobs::new(pool);
    store(&r, "f-a", "s1", t0(), b"PK").await;
    save(&r, "f-a", "s1", 1, &network("one")).await;
    store(&r, "f-a", "s2", t0() + Duration::days(7), b"PK").await;
    r.save_refusal("f-a", "s2", 1, t0(), "the file is not a zip").await.unwrap();
    // A newer loader refuses the loaded version, whose rows stay.
    r.save_refusal("f-a", "s1", 2, t0(), "the file is not a zip").await.unwrap();

    let read = r.schedules(&[feed("f-a")]).await.unwrap();
    assert_eq!((read[0].version.as_str(), &read[0].network), ("sha256-of-s1", &network("one")));
}

/// A call has both times or neither, as `save_schedule` writes it.
#[sqlx::test]
async fn a_call_with_one_time_of_two_is_not_read(pool: PgPool) {
    let r = PgJobs::new(pool.clone());
    store(&r, "f-a", "s1", t0(), b"PK").await;
    save(&r, "f-a", "s1", 1, &network("a")).await;
    for query in [
        "update transit_pattern_timings set arrival_s = '{NULL,600}' where pattern_id = '10:0:0' and timing = 1",
        "update transit_pattern_timings set arrival_s = '{0,600}', departure_s = '{0,NULL}' where pattern_id = '10:0:0' and timing = 1",
    ] {
        sqlx::query(query).execute(&pool).await.unwrap();
        assert_eq!(r.schedules(&[feed("f-a")]).await, Err(TransitError::Store), "{query}");
    }
}

#[sqlx::test]
async fn a_schedule_larger_than_one_piece_of_the_copy_is_saved_whole(pool: PgPool) {
    let r = PgJobs::new(pool.clone());
    store(&r, "f-a", "s1", t0(), b"PK").await;
    let mut many = network("x");
    // Some 3 MiB of trips, and one shape of 2 MiB in a single field.
    many.routes[0].patterns[0].service_days[0].trips = (0..40_000).map(|i| trip(&format!("many-{i:05}"), i, 0, &[])).collect();
    many.routes[0].patterns[0].shape = (0..100_000).map(|i| (45.0, f64::from(i) / 100_000.0)).collect::<Vec<_>>().into();
    save(&r, "f-a", "s1", 1, &many).await;
    assert_eq!(counts(&pool, "f-a", "s1").await[9], 40_002);
    let points: i32 = sqlx::query_scalar("select cardinality(shape_lons) from transit_patterns where pattern_id = '10:0:0'").fetch_one(&pool).await.unwrap();
    assert_eq!(points, 100_000);
}

#[sqlx::test]
async fn saving_replaces_the_feeds_older_schedule_and_no_other_feeds(pool: PgPool) {
    let r = PgJobs::new(pool.clone());
    store(&r, "f-a", "s1", t0(), b"PK").await;
    store(&r, "f-b", "w1", t0(), b"PK").await;
    save(&r, "f-a", "s1", 1, &network("one")).await;
    save(&r, "f-b", "w1", 1, &network("other")).await;
    store(&r, "f-a", "s2", t0() + Duration::days(7), b"PK").await;
    let mut one_season = network("two");
    one_season.seasons.truncate(1);
    one_season.routes.iter_mut().flat_map(|route| &mut route.patterns).for_each(|pattern| pattern.departures.truncate(1));
    save(&r, "f-a", "s2", 1, &one_season).await;

    assert_eq!(counts(&pool, "f-a", "s1").await, NONE);
    let mut fewer = FULL;
    (fewer[11], fewer[12]) = (12, 1);
    assert_eq!(counts(&pool, "f-a", "s2").await, fewer);
    assert_eq!(counts(&pool, "f-b", "w1").await, FULL);
    assert_eq!(texts(&pool, "select name from transit_agencies order by name").await, ["other agency", "two agency"]);
}

#[sqlx::test]
async fn a_schedule_that_cannot_be_saved_leaves_the_older_one(pool: PgPool) {
    let r = PgJobs::new(pool.clone());
    store(&r, "f-a", "s1", t0(), b"PK").await;
    store(&r, "f-a", "s2", t0() + Duration::days(7), b"PK").await;
    save(&r, "f-a", "s1", 1, &network("one")).await;

    // A count that an int4 cannot hold is refused, never wrapped; it is found when most tables are already sent.
    let mut huge = network("two");
    huge.routes[1].patterns[0].departures[1][5] = u32::MAX;
    assert_eq!(r.save_schedule("f-a", "s2", 1, t0(), &huge).await, Err(TransitError::Store));
    // The database refuses a row.
    let mut twice = network("two");
    twice.stops.push(twice.stops[0].clone());
    assert_eq!(r.save_schedule("f-a", "s2", 1, t0(), &twice).await, Err(TransitError::Store));
    // There is no such version.
    assert_eq!(r.save_schedule("f-a", "s3", 1, t0(), &network("two")).await, Err(TransitError::Store));

    assert_eq!(counts(&pool, "f-a", "s1").await, FULL);
    assert_eq!(counts(&pool, "f-a", "s2").await, NONE);
    assert_eq!(r.to_load("f-a", 1).await.unwrap().as_deref(), Some("s2"));
    save(&r, "f-a", "s2", 1, &network("two")).await;
    assert_eq!(counts(&pool, "f-a", "s2").await, FULL);
}

#[sqlx::test]
async fn a_refusal_keeps_the_older_schedule(pool: PgPool) {
    let r = PgJobs::new(pool.clone());
    store(&r, "f-a", "s1", t0(), b"PK").await;
    save(&r, "f-a", "s1", 1, &network("one")).await;
    store(&r, "f-a", "s2", t0() + Duration::days(7), b"PK").await;
    r.save_refusal("f-a", "s2", 1, t0(), "the file is not a zip").await.unwrap();

    assert_eq!(counts(&pool, "f-a", "s1").await, FULL);
    let mut refused = NONE;
    refused[0] = 1;
    assert_eq!(counts(&pool, "f-a", "s2").await, refused);
    let row = sqlx::query("select loader_version, loaded_at, failed_at, error from transit_loads where error is not null").fetch_one(&pool).await.unwrap();
    assert_eq!(row.get::<i32, _>("loader_version"), 1);
    assert_eq!(row.get::<Option<OffsetDateTime>, _>("loaded_at"), None);
    assert_eq!(row.get::<Option<OffsetDateTime>, _>("failed_at"), Some(t0()));
    assert_eq!(row.get::<String, _>("error"), "the file is not a zip");
}

#[sqlx::test]
async fn a_refusal_whose_words_hold_a_nul_is_still_recorded(pool: PgPool) {
    let r = PgJobs::new(pool.clone());
    store(&r, "f-a", "s1", t0(), b"PK").await;
    r.save_refusal("f-a", "s1", 1, t0(), "a time that is not one: 1\u{0}2").await.unwrap();
    assert_eq!(texts(&pool, "select error from transit_loads").await, ["a time that is not one: 12"]);
    assert_eq!(r.save_refusal("f-a", "s9", 1, t0(), "no such version").await, Err(TransitError::Store));
}

#[sqlx::test]
async fn to_load_names_the_newest_unloaded_version(pool: PgPool) {
    let r = PgJobs::new(pool);
    assert_eq!(r.to_load("f-a", 1).await.unwrap(), None, "a feed with no version");
    store(&r, "f-a", "s1", t0(), b"PK").await;
    store(&r, "f-a", "s2", t0() + Duration::days(7), b"PK").await;
    store(&r, "f-b", "w1", t0() + Duration::days(14), b"PK").await;
    assert_eq!(r.to_load("f-a", 1).await.unwrap().as_deref(), Some("s2"), "the newest, of this feed");

    save(&r, "f-a", "s2", 1, &network("x")).await;
    assert_eq!(r.to_load("f-a", 1).await.unwrap(), None, "loaded; the older one is never asked for");
    assert_eq!(r.to_load("f-a", 2).await.unwrap().as_deref(), Some("s2"), "a newer loader loads it again");

    r.save_refusal("f-b", "w1", 1, t0(), "the file is not a zip").await.unwrap();
    assert_eq!(r.to_load("f-b", 1).await.unwrap(), None);
    assert_eq!(r.to_load("f-b", 2).await.unwrap().as_deref(), Some("w1"));
}

#[sqlx::test]
async fn saving_again_after_a_refusal_replaces_it(pool: PgPool) {
    let r = PgJobs::new(pool.clone());
    store(&r, "f-a", "s1", t0(), b"PK").await;
    r.save_refusal("f-a", "s1", 1, t0(), "first").await.unwrap();
    r.save_refusal("f-a", "s1", 2, t0(), "second").await.unwrap();
    assert_eq!(texts(&pool, "select loader_version || '|' || error from transit_loads").await, ["2|second"]);
    save(&r, "f-a", "s1", 3, &network("x")).await;
    assert_eq!(
        texts(&pool, "select concat_ws('|', loader_version, loaded_at is not null, failed_at is null, error is null) from transit_loads").await,
        ["3|t|t|t"]
    );
}

#[sqlx::test]
async fn purging_a_version_drops_its_schedule(pool: PgPool) {
    let r = PgJobs::new(pool.clone());
    store(&r, "f-a", "s1", t0() - Duration::days(900), b"PK").await;
    save(&r, "f-a", "s1", 1, &network("x")).await;
    store(&r, "f-a", "s2", t0(), b"PK").await;
    assert_eq!(r.purge(retention_cutoff(t0())).await.unwrap(), 1);
    for table in TABLES {
        let rows: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("select count(*) from {table}"))).fetch_one(&pool).await.unwrap();
        assert_eq!(rows, 0, "{table}");
    }
}

#[sqlx::test]
async fn read_writes_the_kept_bytes(pool: PgPool) {
    let r = PgJobs::new(pool);
    let scratch = std::env::temp_dir().join(format!("cityloom-read-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    let large: Vec<u8> = (0..=250u8).cycle().take(3 * 1024 * 1024 + 17).collect();
    // A whole number of pieces ends on an empty one.
    let even: Vec<u8> = vec![7; 2 * 1024 * 1024];
    for (sha1, body) in [("large", &large), ("even", &even), ("empty", &Vec::new())] {
        store(&r, "f-a", sha1, t0(), body).await;
        let into = scratch.join(sha1);
        r.read("f-a", sha1, &into).await.unwrap();
        let back = std::fs::read(&into).unwrap();
        assert!(back == *body, "{sha1}: {} came back of {}", back.len(), body.len());
    }
    assert_eq!(r.read("f-a", "none", &scratch.join("none")).await, Err(TransitError::Store));
    assert_eq!(r.read("f-a", "even", &scratch.join("no such folder").join("x")).await, Err(TransitError::Store));
    std::fs::remove_dir_all(&scratch).unwrap();
}

#[sqlx::test]
async fn a_refusal_of_a_loaded_version_keeps_what_was_loaded(pool: PgPool) {
    let r = PgJobs::new(pool.clone());
    store(&r, "f-a", "s1", t0(), b"PK").await;
    save(&r, "f-a", "s1", 1, &network("x")).await;
    // A newer loader reads the version again, and refuses it.
    r.save_refusal("f-a", "s1", 2, t0() + Duration::days(7), "the file is not a zip").await.unwrap();

    assert_eq!(counts(&pool, "f-a", "s1").await, FULL);
    let query = "select concat_ws('|', loader_version, loaded_at = $1, failed_at = $2, error) from transit_loads";
    let row: String = sqlx::query_scalar(query).bind(t0()).bind(t0() + Duration::days(7)).fetch_one(&pool).await.unwrap();
    assert_eq!(row, "2|t|t|the file is not a zip");
    assert_eq!(texts(&pool, SEASONS).await.len(), 2);
    assert_eq!(r.to_load("f-a", 2).await.unwrap(), None);

    save(&r, "f-a", "s1", 3, &network("y")).await;
    let query = "select concat_ws('|', loader_version, loaded_at is not null, failed_at is null, error is null) from transit_loads";
    assert_eq!(texts(&pool, query).await, ["3|t|t|t"]);
}

/// The row of the one version tried: the loader of its unfinished tries and how many there are, and what is finished.
async fn tried(pool: &PgPool) -> String {
    let query = "select concat_ws('|', coalesce(attempt_loader_version::text, '-'), attempts, coalesce(loader_version::text, '-'), \
                 loaded_at is not null, failed_at is not null) from transit_loads";
    sqlx::query_scalar(query).fetch_one(pool).await.unwrap()
}

#[sqlx::test]
async fn a_version_has_so_many_unfinished_tries_for_each_loader(pool: PgPool) {
    let r = PgJobs::new(pool.clone());
    store(&r, "f-a", "s1", t0(), b"PK").await;
    assert!(r.begin_load("f-a", "s1", 1, 2).await.unwrap());
    assert_eq!(tried(&pool).await, "1|1|-|f|f");
    assert_eq!(r.to_load("f-a", 1).await.unwrap().as_deref(), Some("s1"), "a try alone finishes nothing");
    assert!(r.begin_load("f-a", "s1", 1, 2).await.unwrap());
    assert!(!r.begin_load("f-a", "s1", 1, 2).await.unwrap());
    assert_eq!(tried(&pool).await, "1|2|-|f|f");

    r.undo_load("f-a", "s1", 1).await.unwrap();
    assert_eq!(tried(&pool).await, "1|1|-|f|f");
    assert!(r.begin_load("f-a", "s1", 1, 2).await.unwrap());
    // A newer loader starts over, and another loader's undo takes nothing from it.
    assert!(r.begin_load("f-a", "s1", 2, 2).await.unwrap());
    r.undo_load("f-a", "s1", 1).await.unwrap();
    assert_eq!(tried(&pool).await, "2|1|-|f|f");
    r.undo_load("f-a", "s1", 2).await.unwrap();
    r.undo_load("f-a", "s1", 2).await.unwrap();
    assert_eq!(tried(&pool).await, "2|0|-|f|f");
}

#[sqlx::test]
async fn a_try_keeps_what_was_loaded_and_a_save_or_a_refusal_finishes_it(pool: PgPool) {
    let r = PgJobs::new(pool.clone());
    store(&r, "f-a", "s1", t0(), b"PK").await;
    assert!(r.begin_load("f-a", "s1", 1, 2).await.unwrap());
    save(&r, "f-a", "s1", 1, &network("x")).await;
    assert_eq!(tried(&pool).await, "-|0|1|t|f");

    assert!(r.begin_load("f-a", "s1", 2, 2).await.unwrap());
    assert_eq!(tried(&pool).await, "2|1|1|t|f");
    assert_eq!(r.to_load("f-a", 2).await.unwrap().as_deref(), Some("s1"));
    let kept: bool = sqlx::query_scalar("select loaded_at = $1 from transit_loads").bind(t0()).fetch_one(&pool).await.unwrap();
    assert!(kept);
    assert_eq!(counts(&pool, "f-a", "s1").await, FULL);

    r.save_refusal("f-a", "s1", 2, t0(), "the file is not a zip").await.unwrap();
    assert_eq!(tried(&pool).await, "-|0|2|t|t");
    assert_eq!(r.to_load("f-a", 2).await.unwrap(), None);
}

/// Everything logged by this test binary, from the first call on.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Log {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// A global subscriber, not one of this thread's: tracing would otherwise remember that a test of another thread wanted
/// no event of a call site.
fn log() -> &'static Log {
    static LOG: OnceLock<Log> = OnceLock::new();
    LOG.get_or_init(|| {
        let log = Log::default();
        let writer = log.clone();
        tracing_subscriber::fmt().with_ansi(false).with_writer(move || writer.clone()).init();
        log
    })
}

#[sqlx::test]
async fn a_save_that_fails_is_logged_with_its_feed(pool: PgPool) {
    let log = log();
    let r = PgJobs::new(pool);
    // Ids no other test uses, so that their lines are this test's.
    store(&r, "f-log~number", "s1", t0(), b"PK").await;
    store(&r, "f-log~row", "s1", t0(), b"PK").await;
    let mut huge = network("secret");
    huge.routes[0].patterns[0].departures[0][0] = u32::MAX;
    assert_eq!(r.save_schedule("f-log~number", "s1", 1, t0(), &huge).await, Err(TransitError::Store));
    let mut twice = network("secret");
    twice.stops.push(twice.stops[0].clone());
    assert_eq!(r.save_schedule("f-log~row", "s1", 1, t0(), &twice).await, Err(TransitError::Store));

    let text = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    let lines = |feed: &str| text.lines().filter(|line| line.contains(feed)).collect::<Vec<_>>().join("\n");
    assert!(lines("f-log~number").contains("transit_pattern_service.trips"), "{text}");
    // 23505: a key that is there twice.
    assert!(lines("f-log~row").contains("23505"), "{text}");
    for value in ["secret", "agency.example", "4294967295"] {
        assert!(!text.contains(value), "{value}: {text}");
    }
}
