#!/bin/sh
# The last part of a deploy: uploads what scripts/deploy-build.sh put in STAGE, less the tiles and places, to the cityloom service of the Railway
# project of the same name. It needs the Railway CLI, logged in or given RAILWAY_TOKEN.
#   scripts/deploy-upload.sh STAGE
# It is the only part that is given the token (postsubmit.yml's deploy job), so it builds nothing and runs nothing
# from STAGE.
set -eu
[ "$#" -eq 1 ] || { echo "usage: $0 STAGE (a folder scripts/deploy-build.sh filled)" >&2; exit 2; }
for part in cityloom_server Dockerfile web; do
  [ -e "$1/$part" ] || { echo "$1 has no $part: scripts/deploy-build.sh did not fill it" >&2; exit 2; }
done
[ -z "$(find "$1/web/data" -maxdepth 1 -name 'metro*' 2>/dev/null)" ] || { echo "$1 holds tiles, too large to upload: run scripts/deploy-tiles.sh first" >&2; exit 2; }
[ ! -e "$1/places" ] || { echo "$1 holds the places, too large to upload: run scripts/deploy-tiles.sh first" >&2; exit 2; }
# The server does not start without them.
grep -q '^COPY --from=.* / places/$' "$1/Dockerfile" || { echo "$1/Dockerfile copies no places: run scripts/deploy-tiles.sh first" >&2; exit 2; }
stage=$(cd "$1" && pwd)
cd "$(dirname "$0")/.."
# postsubmit.yml carries STAGE from one job to the next as an artifact, which keeps no file modes or times. The server
# does not send a compressed copy older than its file (static_files.rs), so date every copy after the files are written.
chmod 755 "$stage/cityloom_server"
find "$stage/web" \( -name '*.br' -o -name '*.gz' \) -exec touch {} +
# A failed upload is tried again, 4 attempts in all, after 30, 60 and 120 s (scripts/retry.sh). `railway up --ci` also
# fails when the build or the deploy on Railway fails, and a retry then uploads and builds the same files again: at
# worst a second deployment of them, which replaces the first.
./scripts/retry.sh 4 30 railway up "$stage" --path-as-root --ci \
  --project ae2bfc37-376c-4ff2-b11d-afa8f0c89b78 --environment production --service cityloom
