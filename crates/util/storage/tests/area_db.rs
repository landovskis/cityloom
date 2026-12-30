use cityloom_storage::accounts::{self, Claims, Repo, RepoError};
use cityloom_storage::area::{AreaRepo, Kept};
use cityloom_storage::crypto::{LookupKey, MasterKeys};
use cityloom_storage::db::PgRepo;
use cityloom_streetmodel_builder::places::Position;
use sqlx::PgPool;
use time::macros::date;
use time::{Date, OffsetDateTime};

const AT: Position = Position { lat_e4: 468_139, lon_e4: -712_080 };
const DATA: Date = date!(2026 - 12 - 01);

fn repo(pool: PgPool) -> PgRepo {
    PgRepo::new(pool, MasterKeys::new(&[(1, zeroize::Zeroizing::new([1; 32]))], 1).unwrap(), LookupKey::new(zeroize::Zeroizing::new([3; 32])))
}

fn t0() -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap()
}

/// Bytes that are no text, as a gzipped file's are.
fn kept(mark: u8, importer: u32) -> Kept {
    Kept { osm: vec![0x1f, 0x8b, 0, mark, 0xff], tile: vec![0x1f, 0x8b, mark, 0, 0x80], importer }
}

async fn found(r: &PgRepo, at: Position, data: Date) -> Option<(Vec<u8>, Vec<u8>, u32)> {
    r.find(at, data).await.unwrap().map(|k| (k.osm, k.tile, k.importer))
}

fn parts(k: Kept) -> Option<(Vec<u8>, Vec<u8>, u32)> {
    Some((k.osm, k.tile, k.importer))
}

#[sqlx::test]
async fn an_area_comes_back_byte_for_byte(pool: PgPool) {
    let r = repo(pool);
    assert_eq!(found(&r, AT, DATA).await, None);
    r.keep(AT, DATA, &kept(1, 3), t0()).await.unwrap();
    assert_eq!(found(&r, AT, DATA).await, parts(kept(1, 3)));
}

#[sqlx::test]
async fn keeping_an_area_twice_leaves_the_first(pool: PgPool) {
    let r = repo(pool);
    r.keep(AT, DATA, &kept(1, 3), t0()).await.unwrap();
    r.keep(AT, DATA, &kept(2, 4), t0()).await.unwrap();
    assert_eq!(found(&r, AT, DATA).await, parts(kept(1, 3)));
}

#[sqlx::test]
async fn each_position_and_each_date_of_the_data_has_its_own_area(pool: PgPool) {
    let r = repo(pool);
    let later = date!(2027 - 01 - 01);
    let north = Position { lat_e4: AT.lat_e4 + 1, ..AT };
    let east = Position { lon_e4: AT.lon_e4 + 1, ..AT };
    r.keep(AT, DATA, &kept(1, 3), t0()).await.unwrap();
    r.keep(AT, later, &kept(2, 3), t0()).await.unwrap();
    r.keep(north, DATA, &kept(3, 3), t0()).await.unwrap();
    r.keep(east, DATA, &kept(4, 3), t0()).await.unwrap();
    assert_eq!(found(&r, AT, DATA).await, parts(kept(1, 3)));
    assert_eq!(found(&r, AT, later).await, parts(kept(2, 3)));
    assert_eq!(found(&r, north, DATA).await, parts(kept(3, 3)));
    assert_eq!(found(&r, east, DATA).await, parts(kept(4, 3)));
}

#[sqlx::test]
async fn a_newer_importer_remakes_the_tile_and_leaves_the_roads(pool: PgPool) {
    let r = repo(pool);
    let later = date!(2027 - 01 - 01);
    r.keep(AT, DATA, &kept(1, 3), t0()).await.unwrap();
    r.keep(AT, later, &kept(2, 3), t0()).await.unwrap();
    r.remake(AT, DATA, b"a newer tile", 4).await.unwrap();
    assert_eq!(found(&r, AT, DATA).await, Some((kept(1, 3).osm, b"a newer tile".to_vec(), 4)));
    assert_eq!(found(&r, AT, later).await, parts(kept(2, 3)), "another area is not remade");
}

#[sqlx::test]
async fn an_equal_or_older_importer_remakes_nothing(pool: PgPool) {
    let r = repo(pool);
    r.keep(AT, DATA, &kept(1, 3), t0()).await.unwrap();
    r.remake(AT, DATA, b"an equal importer's tile", 3).await.unwrap();
    r.remake(AT, DATA, b"an older importer's tile", 2).await.unwrap();
    assert_eq!(found(&r, AT, DATA).await, parts(kept(1, 3)));
}

#[sqlx::test]
async fn remaking_an_area_that_is_not_kept_keeps_nothing(pool: PgPool) {
    let r = repo(pool);
    r.remake(AT, DATA, b"a tile", 4).await.unwrap();
    assert_eq!(found(&r, AT, DATA).await, None);
}

#[sqlx::test]
async fn a_version_the_column_cannot_hold_is_corrupt_and_changes_nothing(pool: PgPool) {
    let r = repo(pool.clone());
    assert_eq!(r.keep(AT, DATA, &kept(1, u32::MAX), t0()).await, Err(RepoError::Corrupt));
    assert_eq!(found(&r, AT, DATA).await, None);
    r.keep(AT, DATA, &kept(1, 3), t0()).await.unwrap();
    assert_eq!(r.remake(AT, DATA, b"a tile", u32::MAX).await, Err(RepoError::Corrupt));
    assert_eq!(found(&r, AT, DATA).await, parts(kept(1, 3)));
    sqlx::query("update areas set importer = -1").execute(&pool).await.unwrap();
    assert_eq!(r.find(AT, DATA).await.map(|k| k.map(|k| k.importer)), Err(RepoError::Corrupt));
}

#[sqlx::test]
async fn deleting_an_account_leaves_the_areas(pool: PgPool) {
    let r = repo(pool);
    let claims = Claims {
        provider: "google".into(),
        provider_name: "Google".into(),
        sub: "a".into(),
        name: Some("Ada".into()),
        preferred_username: None,
        first_time_name: None,
        label: None,
    };
    let ada = accounts::sign_in(&r, &claims).await.unwrap().0;
    r.keep(AT, DATA, &kept(1, 3), t0()).await.unwrap();
    r.delete_user(ada).await.unwrap();
    assert_eq!(r.user(ada).await.unwrap().map(|u| u.id), None);
    assert_eq!(found(&r, AT, DATA).await, parts(kept(1, 3)));
}
