//! The Postgres `AreaRepo`. The areas are public OpenStreetMap data, so they are stored as they are, not sealed.
use async_trait::async_trait;
use cityloom_streetmodel_builder::places::Position;
use sqlx::Row;
use time::{Date, OffsetDateTime};

use super::{PgRepo, corrupt, unavailable};
use crate::accounts::RepoError;
use crate::area::{AreaRepo, Kept};

/// The importer's version as the column holds it.
fn column(importer: u32) -> Result<i32, RepoError> {
    i32::try_from(importer).map_err(corrupt)
}

#[async_trait]
impl AreaRepo for PgRepo {
    async fn find(&self, at: Position, data: Date) -> Result<Option<Kept>, RepoError> {
        let row = sqlx::query("select osm, tile, importer from areas where lat_e4 = $1 and lon_e4 = $2 and data_date = $3")
            .bind(at.lat_e4)
            .bind(at.lon_e4)
            .bind(data)
            .fetch_optional(&self.pool)
            .await
            .map_err(unavailable)?;
        row.map(|row| {
            let importer: i32 = row.try_get("importer").map_err(unavailable)?;
            Ok(Kept {
                osm: row.try_get("osm").map_err(unavailable)?,
                tile: row.try_get("tile").map_err(unavailable)?,
                importer: u32::try_from(importer).map_err(corrupt)?,
            })
        })
        .transpose()
    }

    async fn keep(&self, at: Position, data: Date, kept: &Kept, now: OffsetDateTime) -> Result<(), RepoError> {
        sqlx::query(
            "insert into areas (lat_e4, lon_e4, data_date, osm, tile, importer, created_at) values ($1, $2, $3, $4, $5, $6, $7) \
             on conflict (lat_e4, lon_e4, data_date) do nothing",
        )
        .bind(at.lat_e4)
        .bind(at.lon_e4)
        .bind(data)
        .bind(&kept.osm)
        .bind(&kept.tile)
        .bind(column(kept.importer)?)
        .bind(now)
        .execute(&self.pool)
        .await
        .map(|_| ())
        .map_err(unavailable)
    }

    async fn remake(&self, at: Position, data: Date, tile: &[u8], importer: u32) -> Result<(), RepoError> {
        sqlx::query("update areas set tile = $4, importer = $5 where lat_e4 = $1 and lon_e4 = $2 and data_date = $3 and importer < $5")
            .bind(at.lat_e4)
            .bind(at.lon_e4)
            .bind(data)
            .bind(tile)
            .bind(column(importer)?)
            .execute(&self.pool)
            .await
            .map(|_| ())
            .map_err(unavailable)
    }
}
