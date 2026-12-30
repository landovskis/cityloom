//! The Postgres `FactsRepo` (migrations `0012_transit_facts.sql` and
//! `0013_transit_facts_version.sql`), for the jobs, which write, and the API, which reads.
//! The facts are public data, so they are stored as they are, not sealed.
use async_trait::async_trait;
use sqlx::{PgPool, Row};
use time::{Date, OffsetDateTime};

use super::{PgJobs, PgRepo, unavailable};
use crate::accounts::RepoError;
use crate::facts::{AreaUnit, FactsRepo, KeptFacts};

async fn facts(pool: &PgPool, area: &str, tile: &str) -> Result<Option<KeptFacts>, RepoError> {
    let row = sqlx::query("select stamp, version, facts from transit_facts where area = $1 and tile = $2")
        .bind(area)
        .bind(tile)
        .fetch_optional(pool)
        .await
        .map_err(unavailable)?;
    row.map(|row| {
        Ok(KeptFacts {
            stamp: row.try_get("stamp").map_err(unavailable)?,
            version: u32::try_from(row.try_get::<i32, _>("version").map_err(unavailable)?).map_err(|_| RepoError::Unavailable)?,
            facts: row.try_get("facts").map_err(unavailable)?,
        })
    })
    .transpose()
}

async fn stamp(pool: &PgPool, area: &str, tile: &str) -> Result<Option<String>, RepoError> {
    sqlx::query_scalar("select stamp from transit_facts where area = $1 and tile = $2").bind(area).bind(tile).fetch_optional(pool).await.map_err(unavailable)
}

async fn keep_facts(pool: &PgPool, area: &str, tile: &str, kept: &KeptFacts, now: OffsetDateTime) -> Result<(), RepoError> {
    sqlx::query(
        "insert into transit_facts (area, tile, stamp, version, facts, made_at) values ($1, $2, $3, $4, $5, $6) \
         on conflict (area, tile) do update set stamp = excluded.stamp, version = excluded.version, facts = excluded.facts, made_at = excluded.made_at",
    )
    .bind(area)
    .bind(tile)
    .bind(&kept.stamp)
    .bind(i32::try_from(kept.version).map_err(|_| RepoError::Unavailable)?)
    .bind(&kept.facts)
    .bind(now)
    .execute(pool)
    .await
    .map(|_| ())
    .map_err(unavailable)
}

async fn remove_facts(pool: &PgPool, area: &str, tile: &str) -> Result<(), RepoError> {
    sqlx::query("delete from transit_facts where area = $1 and tile = $2").bind(area).bind(tile).execute(pool).await.map(|_| ()).map_err(unavailable)
}

async fn has_older(pool: &PgPool, version: u32) -> Result<bool, RepoError> {
    sqlx::query_scalar("select exists (select 1 from transit_facts where version < $1)")
        .bind(i32::try_from(version).map_err(|_| RepoError::Unavailable)?)
        .fetch_one(pool)
        .await
        .map_err(unavailable)
}

/// The keys of an area's facts are those of `facts::area_key` and its data date.
async fn areas(pool: &PgPool, only_without_facts: bool) -> Result<Vec<AreaUnit>, RepoError> {
    let rows = sqlx::query(
        "select lat_e4, lon_e4, data_date from areas a where not $1 or not exists \
         (select 1 from transit_facts f where f.area = 'at:' || a.lat_e4 || ',' || a.lon_e4 and f.tile = to_char(a.data_date, 'YYYY-MM-DD')) \
         order by lat_e4, lon_e4, data_date",
    )
    .bind(only_without_facts)
    .fetch_all(pool)
    .await
    .map_err(unavailable)?;
    rows.into_iter()
        .map(|row| {
            Ok(AreaUnit {
                lat_e4: row.try_get("lat_e4").map_err(unavailable)?,
                lon_e4: row.try_get("lon_e4").map_err(unavailable)?,
                date: row.try_get("data_date").map_err(unavailable)?,
            })
        })
        .collect()
}

async fn area_tile(pool: &PgPool, lat_e4: i32, lon_e4: i32, date: Date) -> Result<Option<Vec<u8>>, RepoError> {
    sqlx::query_scalar("select tile from areas where lat_e4 = $1 and lon_e4 = $2 and data_date = $3")
        .bind(lat_e4)
        .bind(lon_e4)
        .bind(date)
        .fetch_optional(pool)
        .await
        .map_err(unavailable)
}

/// The two databases answer alike, each over its pool.
macro_rules! facts_repo {
    ($repo:ty) => {
        #[async_trait]
        impl FactsRepo for $repo {
            async fn facts(&self, area: &str, tile: &str) -> Result<Option<KeptFacts>, RepoError> {
                facts(&self.pool, area, tile).await
            }

            async fn stamp(&self, area: &str, tile: &str) -> Result<Option<String>, RepoError> {
                stamp(&self.pool, area, tile).await
            }

            async fn keep_facts(&self, area: &str, tile: &str, kept: &KeptFacts, now: OffsetDateTime) -> Result<(), RepoError> {
                keep_facts(&self.pool, area, tile, kept, now).await
            }

            async fn remove_facts(&self, area: &str, tile: &str) -> Result<(), RepoError> {
                remove_facts(&self.pool, area, tile).await
            }

            async fn has_older(&self, version: u32) -> Result<bool, RepoError> {
                has_older(&self.pool, version).await
            }

            async fn areas(&self, only_without_facts: bool) -> Result<Vec<AreaUnit>, RepoError> {
                areas(&self.pool, only_without_facts).await
            }

            async fn area_tile(&self, lat_e4: i32, lon_e4: i32, date: Date) -> Result<Option<Vec<u8>>, RepoError> {
                area_tile(&self.pool, lat_e4, lon_e4, date).await
            }
        }
    };
}

facts_repo!(PgJobs);
facts_repo!(PgRepo);
