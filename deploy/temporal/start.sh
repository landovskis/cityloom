#!/bin/sh
# What the Temporal image runs: makes and migrates Temporal's two databases on POSTGRES_SEEDS, then starts the server
# with the image's own entrypoint. Safe to run at every start. Passwords go to the tools in the environment only.
set -eu

: "${POSTGRES_SEEDS:?}" "${POSTGRES_USER:?}" "${POSTGRES_PWD:?}"
schemas=/etc/temporal/schema/postgresql/v12

# In a subshell, so that the server does not inherit these.
(
  export PGHOST="$POSTGRES_SEEDS" PGPORT="${DB_PORT:-5432}" PGUSER="$POSTGRES_USER" PGPASSWORD="$POSTGRES_PWD"
  export SQL_PLUGIN="$DB" SQL_HOST="$PGHOST" SQL_PORT="$PGPORT" SQL_USER="$PGUSER" SQL_PASSWORD="$PGPASSWORD"

  # migrate <database> <schema folder>
  migrate() {
    found=$(psql -v ON_ERROR_STOP=1 -d postgres -Atc "select 1 from pg_database where datname = '$1'")
    [ -n "$found" ] || psql -v ON_ERROR_STOP=1 -d postgres -qc "create database $1"
    versioned=$(psql -v ON_ERROR_STOP=1 -d "$1" -Atc "select to_regclass('public.schema_version')")
    [ -z "$versioned" ] || versioned=$(psql -v ON_ERROR_STOP=1 -d "$1" -Atc "select 1 from schema_version limit 1")
    # Only on a new database: no version tables yet, or a first setup that stopped before writing the version.
    [ -n "$versioned" ] || temporal-sql-tool --database "$1" setup-schema -v 0.0
    temporal-sql-tool --database "$1" update-schema -d "$schemas/$2/versioned"
  }

  migrate temporal temporal
  migrate temporal_visibility visibility
)

exec /etc/temporal/entrypoint.sh
