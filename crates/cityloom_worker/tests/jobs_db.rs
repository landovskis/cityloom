//! The worker's jobs as they are started, against a real Postgres: they reach the database and purge what has expired.
use std::time::Duration;

use cityloom_store::accounts::{self, Claims, Repo};
use cityloom_store::clock::{Clock, SystemClock};
use cityloom_store::crypto::{LookupKey, MasterKeys};
use cityloom_store::db::PgRepo;
use cityloom_store::share::{ShareRepo, Token};
use cityloom_worker::{Settings, start};
use sqlx::PgPool;
use time::OffsetDateTime;

/// The URL of the database `sqlx::test` made: that of `DATABASE_URL`, under the test database's name.
fn url_of(pool: &PgPool) -> String {
    let server = std::env::var("DATABASE_URL").expect("DATABASE_URL");
    let (base, _) = server.rsplit_once('/').expect("a database name");
    format!("{base}/{}", pool.connect_options().get_database().expect("a database"))
}

async fn count(pool: &PgPool, query: &'static str) -> i64 {
    sqlx::query_scalar(query).fetch_one(pool).await.unwrap()
}

#[sqlx::test(migrator = "cityloom_store::db::MIGRATOR")]
async fn started_it_deletes_expired_sessions_and_the_bodies_of_expired_shares(pool: PgPool) {
    let keys = MasterKeys::new(&[(1, zeroize::Zeroizing::new([1; 32]))], 1).unwrap();
    let r = PgRepo::new(pool.clone(), keys, LookupKey::new(zeroize::Zeroizing::new([3; 32])));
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
    let now: OffsetDateTime = SystemClock.now();
    let long_ago = now - time::Duration::days(200);
    r.create_session([1; 32], ada, long_ago, long_ago + time::Duration::days(30)).await.unwrap();
    r.create_session([2; 32], ada, now, now + time::Duration::days(30)).await.unwrap();
    r.create(ada, &Token::random(), br#"{"kind":"cityloom-share","format_version":1}"#, long_ago).await.unwrap();

    let settings = Settings { database_url: Some(url_of(&pool)), transit: None, temporal_address: None, port: 0 };
    let jobs = start(settings, std::sync::Arc::new(SystemClock)).unwrap();

    let expired_left = async {
        while count(&pool, "select count(*) from sessions").await != 1 || count(&pool, "select count(*) from shares where body is not null").await != 0 {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(30), expired_left).await.expect("the purges run once the database is ready");
    jobs.iter().for_each(|job| job.abort());
}
