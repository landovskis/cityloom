//! The unit facts in Postgres, and the areas they are computed for: needs `DATABASE_URL`, like the other `*_db` tests.
use cityloom_storage::area::{AreaRepo, Kept};
use cityloom_storage::crypto::{LookupKey, MasterKeys};
use cityloom_storage::db::{PgJobs, PgRepo};
use cityloom_storage::facts::{AreaUnit, FactsRepo, KeptFacts, area_key};
use cityloom_streetmodel_builder::places::Position;
use sqlx::PgPool;
use time::macros::date;
use time::{Date, Duration, OffsetDateTime};

const AT: Position = Position { lat_e4: 468_139, lon_e4: -712_080 };
const DATA: Date = date!(2026 - 12 - 01);

fn repo(pool: PgPool) -> PgRepo {
    PgRepo::new(pool, MasterKeys::new(&[(1, zeroize::Zeroizing::new([1; 32]))], 1).unwrap(), LookupKey::new(zeroize::Zeroizing::new([3; 32])))
}

fn t0() -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap()
}

/// Bytes that are no text, as a gzipped file's are.
fn kept(stamp: &str, mark: u8) -> KeptFacts {
    KeptFacts { stamp: stamp.into(), version: 2, facts: vec![0x1f, 0x8b, 0, mark, 0xff] }
}

async fn found(r: &dyn FactsRepo, area: &str, tile: &str) -> Option<(String, Vec<u8>)> {
    r.facts(area, tile).await.unwrap().map(|k| (k.stamp, k.facts))
}

fn parts(k: KeptFacts) -> Option<(String, Vec<u8>)> {
    Some((k.stamp, k.facts))
}

#[sqlx::test]
async fn facts_are_replaced_by_unit(pool: PgPool) {
    let jobs = PgJobs::new(pool.clone());
    let api = repo(pool.clone());
    assert_eq!(found(&jobs, "montreal", "1_2").await, None);
    assert_eq!(jobs.stamp("montreal", "1_2").await, Ok(None));

    jobs.keep_facts("montreal", "1_2", &kept("a", 1), t0()).await.unwrap();
    jobs.keep_facts("montreal", "1_3", &kept("b", 2), t0()).await.unwrap();
    jobs.keep_facts("quebec", "1_2", &kept("c", 3), t0()).await.unwrap();
    jobs.keep_facts("montreal", "1_2", &kept("d", 4), t0() + Duration::days(7)).await.unwrap();

    assert_eq!(found(&api, "montreal", "1_2").await, parts(kept("d", 4)));
    assert_eq!(api.stamp("montreal", "1_2").await, Ok(Some("d".into())));
    assert_eq!(found(&api, "montreal", "1_3").await, parts(kept("b", 2)));
    assert_eq!(found(&api, "quebec", "1_2").await, parts(kept("c", 3)));
    let made: OffsetDateTime = sqlx::query_scalar("select made_at from transit_facts where area = 'montreal' and tile = '1_2'").fetch_one(&pool).await.unwrap();
    assert_eq!(made, t0() + Duration::days(7));

    api.remove_facts("montreal", "1_2").await.unwrap();
    api.remove_facts("montreal", "9_9").await.unwrap();
    assert_eq!(found(&jobs, "montreal", "1_2").await, None);
    assert_eq!(found(&jobs, "montreal", "1_3").await, parts(kept("b", 2)));
}

/// What `areas` gives, as comparable values.
async fn units(r: &dyn FactsRepo, only_without_facts: bool) -> Vec<(i32, i32, Date)> {
    let units: Vec<AreaUnit> = r.areas(only_without_facts).await.unwrap();
    units.into_iter().map(|u| (u.lat_e4, u.lon_e4, u.date)).collect()
}

#[sqlx::test]
async fn areas_without_facts_are_listed(pool: PgPool) {
    let jobs = PgJobs::new(pool.clone());
    let api = repo(pool);
    assert_eq!(units(&jobs, false).await, []);
    let later = date!(2027 - 01 - 01);
    let north = Position { lat_e4: AT.lat_e4 + 1, ..AT };
    for (at, data, tile) in [(north, DATA, 3), (AT, later, 2), (AT, DATA, 1)] {
        api.keep(at, data, &Kept { osm: vec![0], tile: vec![tile], importer: 1 }, t0()).await.unwrap();
    }
    let all = [(AT.lat_e4, AT.lon_e4, DATA), (AT.lat_e4, AT.lon_e4, later), (north.lat_e4, north.lon_e4, DATA)];
    assert_eq!(units(&jobs, false).await, all);
    assert_eq!(units(&jobs, true).await, all);

    assert_eq!(area_key(AT.lat_e4, AT.lon_e4), "at:468139,-712080");
    jobs.keep_facts("at:468139,-712080", "2026-12-01", &kept("a", 1), t0()).await.unwrap();
    // Facts of a metro's tile are no area's.
    jobs.keep_facts("montreal", "2027-01-01", &kept("a", 1), t0()).await.unwrap();

    assert_eq!(units(&api, false).await, all);
    assert_eq!(units(&api, true).await, all[1..]);
}

#[sqlx::test]
async fn an_areas_tile_is_read_one_at_a_time(pool: PgPool) {
    let jobs = PgJobs::new(pool.clone());
    let api = repo(pool);
    api.keep(AT, DATA, &Kept { osm: vec![0], tile: vec![0x1f, 0x8b, 0, 1], importer: 1 }, t0()).await.unwrap();
    api.keep(AT, date!(2027 - 01 - 01), &Kept { osm: vec![0], tile: vec![2], importer: 1 }, t0()).await.unwrap();

    assert_eq!(jobs.area_tile(AT.lat_e4, AT.lon_e4, DATA).await, Ok(Some(vec![0x1f, 0x8b, 0, 1])));
    assert_eq!(api.area_tile(AT.lat_e4, AT.lon_e4, date!(2027 - 01 - 01)).await, Ok(Some(vec![2])));
    // An area that is gone.
    assert_eq!(jobs.area_tile(AT.lat_e4 + 1, AT.lon_e4, DATA).await, Ok(None));
}

#[sqlx::test]
async fn facts_kept_before_the_version_column_are_older(pool: PgPool) {
    let jobs = PgJobs::new(pool.clone());
    let api = repo(pool.clone());
    assert_eq!(api.has_older(2).await, Ok(false), "no facts at all");

    // As a row was written before the column: it names no version.
    sqlx::query("insert into transit_facts (area, tile, stamp, facts, made_at) values ('montreal', '1_2', 'a', $1, $2)")
        .bind(vec![1_u8])
        .bind(t0())
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(jobs.facts("montreal", "1_2").await.unwrap().map(|k| k.version), Some(1));
    assert_eq!(jobs.has_older(2).await, Ok(true));
    assert_eq!(api.has_older(1).await, Ok(false));

    jobs.keep_facts("montreal", "1_2", &kept("b", 1), t0()).await.unwrap();
    assert_eq!(api.facts("montreal", "1_2").await.unwrap().map(|k| k.version), Some(2), "kept again, it takes the new version");
    assert_eq!(jobs.has_older(2).await, Ok(false));
}
