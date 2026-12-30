//! What the background jobs do in the database. They read and delete nothing sealed, so this takes no key.
use async_trait::async_trait;
use sqlx::PgPool;
use time::OffsetDateTime;

use super::unavailable;
use crate::accounts::{RepoError, SessionPurge};

/// The database for the jobs. `SharePurge` is in `db/share.rs`, `TransitRepo` in `db/transit.rs`,
/// `FactsRepo` in `db/facts.rs`.
pub struct PgJobs {
    pub(super) pool: PgPool,
}

impl PgJobs {
    pub fn new(pool: PgPool) -> PgJobs {
        PgJobs { pool }
    }
}

#[async_trait]
impl SessionPurge for PgJobs {
    async fn delete_expired_sessions(&self, now: OffsetDateTime) -> Result<u64, RepoError> {
        sqlx::query("delete from sessions where expires_at <= $1").bind(now).execute(&self.pool).await.map(|d| d.rows_affected()).map_err(unavailable)
    }
}
