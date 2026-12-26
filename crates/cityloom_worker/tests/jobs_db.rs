//! The worker against a real Postgres: the purges reach the database and remove what has expired, and a Temporal server
//! that does not answer is asked again while `/health` answers.
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use cityloom_store::accounts::{self, Claims, Repo};
use cityloom_store::clock::{Clock, SystemClock};
use cityloom_store::crypto::{LookupKey, MasterKeys};
use cityloom_store::db::{PgJobs, PgRepo};
use cityloom_store::share::{ShareRepo, Token};
use cityloom_worker::session_cleanup::SessionActivities;
use cityloom_worker::share_purge::ShareActivities;
use cityloom_worker::{Settings, run};
use sqlx::PgPool;
use temporalio_sdk::testing::ActivityEnvironment;
use time::OffsetDateTime;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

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
async fn the_activities_delete_expired_sessions_and_the_bodies_of_expired_shares(pool: PgPool) {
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

    let store = Arc::new(PgJobs::new(pool.clone()));
    ActivityEnvironment::builder_with_default()
        .register_activities(SessionActivities { repo: store.clone() })
        .build()
        .run(SessionActivities::delete_expired, now.unix_timestamp())
        .await
        .unwrap();
    ActivityEnvironment::builder_with_default()
        .register_activities(ShareActivities { repo: store })
        .build()
        .run(ShareActivities::purge_shares, now.unix_timestamp())
        .await
        .unwrap();

    assert_eq!(count(&pool, "select count(*) from sessions").await, 1);
    assert_eq!(count(&pool, "select count(*) from shares where body is not null").await, 0);
}

async fn health(port: u16) -> Option<(String, serde_json::Value)> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).await.ok()?;
    stream.write_all(b"GET /health HTTP/1.1\r\nhost: x\r\nconnection: close\r\n\r\n").await.ok()?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await.ok()?;
    let (head, body) = answer.split_once("\r\n\r\n")?;
    Some((head.lines().next()?.to_string(), serde_json::from_str(body).ok()?))
}

#[sqlx::test(migrator = "cityloom_store::db::MIGRATOR")]
async fn an_unreachable_temporal_is_retried_and_health_still_answers(pool: PgPool) {
    // A server that hangs up on every caller, and counts them.
    let refusing = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", refusing.local_addr().unwrap());
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = calls.clone();
    tokio::spawn(async move {
        while let Ok((stream, _)) = refusing.accept().await {
            counted.fetch_add(1, Ordering::SeqCst);
            drop(stream);
        }
    });
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let settings = Settings { database_url: Some(url_of(&pool)), transit: None, temporal_address: url::Url::parse(&address).ok(), port };
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let running = run(settings, async {
        let _ = stopped.await;
    });
    let checks = async {
        tokio::time::sleep(Duration::from_secs(2)).await;
        let early = calls.load(Ordering::SeqCst);
        assert!(early > 0, "never asked");
        let (line, body) = health(port).await.expect("an answer");
        assert_eq!(line, "HTTP/1.1 200 OK");
        assert_eq!(body, serde_json::json!({"database": "ready", "temporal": "disconnected", "jobs": []}));
        // The waits are 1 s, 2 s, 4 s: another call comes within a few seconds.
        tokio::time::timeout(Duration::from_secs(10), async {
            while calls.load(Ordering::SeqCst) == early {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        })
        .await
        .expect("asked again");
        stop.send(()).unwrap();
    };
    let ran = async { tokio::time::timeout(Duration::from_secs(20), running).await.expect("stopped").unwrap() };
    tokio::join!(ran, checks);
}
