//! `GET /health`: what the worker waits for and what each job last did. 200 for as long as the program runs: Railway
//! restarts a service that is not, and a restart mends neither a database nor a Temporal server that is down.

use std::sync::{Arc, Mutex, MutexGuard};

use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;

use crate::temporal::JobStatus;

#[derive(Debug, Clone, Copy, Default, Serialize)]
#[serde(rename_all = "lowercase")]
enum Database {
    #[default]
    Waiting,
    Ready,
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
#[serde(rename_all = "lowercase")]
enum Temporal {
    /// No address, so never asked.
    #[default]
    Off,
    Disconnected,
    Connected,
}

#[derive(Debug, Clone, Default, Serialize)]
struct Health {
    database: Database,
    temporal: Temporal,
    /// Empty unless connected.
    jobs: Vec<JobStatus>,
}

/// What `/health` says, shared by the server and whoever learns something.
#[derive(Debug, Default)]
pub struct Status(Mutex<Health>);

impl Status {
    fn health(&self) -> MutexGuard<'_, Health> {
        self.0.lock().expect("nothing panics while it holds the lock")
    }

    pub(crate) fn database_ready(&self) {
        self.health().database = Database::Ready;
    }

    pub(crate) fn connected(&self, jobs: Vec<JobStatus>) {
        let mut health = self.health();
        health.temporal = Temporal::Connected;
        health.jobs = jobs;
    }

    /// There is an address, and nothing to say about the jobs.
    pub(crate) fn disconnected(&self) {
        let mut health = self.health();
        health.temporal = Temporal::Disconnected;
        health.jobs = Vec::new();
    }
}

pub fn router(status: Arc<Status>) -> Router {
    Router::new().route("/health", get(health)).with_state(status)
}

async fn health(State(status): State<Arc<Status>>) -> Json<Health> {
    Json(status.health().clone())
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::Arc;

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};

    use super::*;
    use crate::temporal::{JobStatus, Run};

    /// The status line and the body of `GET /health` on this machine's `port`.
    pub(crate) async fn get_health(port: u16) -> std::io::Result<(String, serde_json::Value)> {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).await?;
        stream.write_all(b"GET /health HTTP/1.1\r\nhost: x\r\nconnection: close\r\n\r\n").await?;
        let mut answer = String::new();
        stream.read_to_string(&mut answer).await?;
        let (head, body) = answer.split_once("\r\n\r\n").expect("a head and a body");
        Ok((head.lines().next().expect("a status line").to_string(), serde_json::from_str(body).expect("JSON")))
    }

    async fn served(status: Arc<Status>) -> (String, serde_json::Value) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(axum::serve(listener, router(status)).into_future());
        get_health(port).await.unwrap()
    }

    #[tokio::test]
    async fn health_is_200_and_says_what_is_missing() {
        let (line, body) = served(Arc::default()).await;
        assert_eq!(line, "HTTP/1.1 200 OK");
        assert_eq!(body, serde_json::json!({"database": "waiting", "temporal": "off", "jobs": []}));
    }

    #[tokio::test]
    async fn health_lists_each_jobs_last_and_next_run() {
        let status = Arc::new(Status::default());
        status.database_ready();
        status.connected(vec![
            JobStatus {
                id: "share-purge",
                last_run: Some(Run { at: "2026-12-26T00:00:00Z".into(), succeeded: Some(true) }),
                next_run: Some("2026-12-27T00:00:00Z".into()),
            },
            JobStatus { id: "transit-refresh", last_run: None, next_run: None },
        ]);
        let (_, body) = served(status.clone()).await;
        assert_eq!(
            body,
            serde_json::json!({"database": "ready", "temporal": "connected", "jobs": [
                {"id": "share-purge", "last_run": {"at": "2026-12-26T00:00:00Z", "succeeded": true}, "next_run": "2026-12-27T00:00:00Z"},
                {"id": "transit-refresh", "last_run": null, "next_run": null},
            ]})
        );
        // Absent while not connected.
        status.disconnected();
        let (_, body) = served(status).await;
        assert_eq!(body, serde_json::json!({"database": "ready", "temporal": "disconnected", "jobs": []}));
    }
}
