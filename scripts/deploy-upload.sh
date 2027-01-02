#!/bin/sh
# The last part of a deploy: uploads what scripts/deploy-build.sh put in STAGE, less the tiles and places, to two
# services of the Railway project cityloom: STAGE/api to cityloom, then STAGE/worker to cityloom-worker. It needs the
# Railway CLI, logged in or given RAILWAY_TOKEN.
#   scripts/deploy-upload.sh STAGE
# It is the only part that is given the token (postsubmit.yml's deploy job), so it builds nothing and runs nothing
# from STAGE.
set -eu
[ "$#" -eq 1 ] || { echo "usage: $0 STAGE (a folder scripts/deploy-build.sh filled)" >&2; exit 2; }
for part in api/cityloom_api api/Dockerfile api/web worker/cityloom_worker worker/Dockerfile worker/railway.json; do
  [ -e "$1/$part" ] || { echo "$1 has no $part: scripts/deploy-build.sh did not fill it" >&2; exit 2; }
done
[ -z "$(find "$1/api/web/data" -maxdepth 1 -name 'metro*' 2>/dev/null)" ] || { echo "$1/api holds tiles, too large to upload: run scripts/deploy-tiles.sh first" >&2; exit 2; }
[ ! -e "$1/api/places" ] || { echo "$1/api holds the places, too large to upload: run scripts/deploy-tiles.sh first" >&2; exit 2; }
# The server does not start without them.
grep -q '^COPY --from=.* / places/$' "$1/api/Dockerfile" || { echo "$1/api/Dockerfile copies no places: run scripts/deploy-tiles.sh first" >&2; exit 2; }
stage=$(cd "$1" && pwd)
cd "$(dirname "$0")/.."
# postsubmit.yml carries STAGE from one job to the next as an artifact, which keeps no file modes or times. The server
# does not send a compressed copy older than its file (static_files.rs), so date every copy after the files are written.
chmod 755 "$stage/api/cityloom_api" "$stage/worker/cityloom_worker"
find "$stage/api/web" \( -name '*.br' -o -name '*.gz' \) -exec touch {} +
# A failed upload is tried again, 4 attempts in all, after 30, 60 and 120 s (scripts/retry.sh). `railway up --ci` also
# fails when the build or the deploy on Railway fails, and a retry then uploads and builds the same files again: at
# worst a second deployment of them, which replaces the first.
upload() {
  directory=$1 service=$2
  ./scripts/retry.sh 4 30 railway up "$directory" --path-as-root --ci \
    --project ae2bfc37-376c-4ff2-b11d-afa8f0c89b78 --environment production --service "$service"
}
# The API first: it is what people use. Either one migrates the database.
upload "$stage/api" cityloom
upload "$stage/worker" cityloom-worker
