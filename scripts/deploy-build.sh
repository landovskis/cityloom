#!/bin/sh
# The first half of a deploy: builds the site, the API and the worker and copies what is uploaded into STAGE, an
# empty or new folder: STAGE/api, for scripts/deploy-tiles.sh, and STAGE/worker; then scripts/deploy-upload.sh.
#   scripts/deploy-build.sh STAGE
# `railway up` skips what git ignores, as web/pkg, web/vendor and the tiles are, so STAGE is a folder outside the
# repository. The programs are built here for Linux (musl, so it runs on a bare Alpine image); no Rust is compiled on
# Railway. It needs cargo-zigbuild with zig (`just setup-deploy`), every city's tiles (`just prepare <city>`) and
# the metropolitan areas' places (`just places metro-areas`).
set -eu
# What is compiled can read its build's environment (env!, include_str!) and ship it in the public wasm.
unset RAILWAY_TOKEN RAILWAY_API_TOKEN
[ "$#" -eq 1 ] && [ -n "$1" ] || { echo "usage: $0 STAGE" >&2; exit 2; }
mkdir -p "$1"
[ -z "$(ls -A "$1")" ] || { echo "$1 is not empty" >&2; exit 2; }
stage=$(cd "$1" && pwd)
cd "$(dirname "$0")/.."
PATH="$PWD/.tools/bin:$PATH"
# Fail before the long wasm build if the server cannot be cross-built.
missing=
command -v cargo-zigbuild >/dev/null || missing="$missing cargo-zigbuild"
command -v zig >/dev/null || python3 -m ziglang version >/dev/null 2>&1 || missing="$missing zig"
rustup target list --installed 2>/dev/null | grep -qx x86_64-unknown-linux-musl || missing="$missing x86_64-unknown-linux-musl-target"
[ -z "$missing" ] || { echo "missing:$missing: run 'just setup-deploy' (it says how to get zig)" >&2; exit 1; }
# Every city the editor offers has its tiles, in the folder its config names (`metro` when it names none). A city
# whose config says it is not pre-built has none: its places' streets are fetched when asked for.
for config in cities/*.toml; do
  if grep -q '^prebuilt *= *false' "$config"; then continue; fi
  city=$(basename "$config" .toml)
  folder=$(sed -n 's/^tiles *= *"\(.*\)".*/\1/p' "$config")
  index="web/data/${folder:-metro}/index.json"
  [ -f "$index" ] || { echo "$index is missing: run 'just prepare $city' first" >&2; exit 1; }
done
# The places new areas are imported from, without which the server does not start.
for part in data/metro-areas/places.json data/metro-areas/cuts; do
  [ -e "$part" ] || { echo "$part is missing: run 'just places metro-areas' first" >&2; exit 1; }
done
./scripts/build.sh
node scripts/precompress.mjs web/pkg web/vendor
target=x86_64-unknown-linux-musl
cargo zigbuild --release --target "$target" -p cityloom_api -p cityloom_worker
dir=$(./scripts/target-dir.sh)
api="$stage/api"
worker="$stage/worker"
mkdir "$api" "$worker"
cp -R web "$api/web"
# Beside web/, which is public. The image's server runs as a user of its own, and a COPY keeps the files' modes.
mkdir "$api/places"
cp data/metro-areas/places.json "$api/places/places.json"
cp -R data/metro-areas/cuts "$api/places/cuts"
chmod -R a+rX "$api/places"
# The target directory may be shared with other checkouts, which can replace a binary at any time: check the copy that is uploaded.
cp "$dir/$target/release/cityloom_api" "$api/cityloom_api"
./scripts/check-no-fake.sh "$api/cityloom_api"
cp deploy/Dockerfile "$api/Dockerfile"
cp "$dir/$target/release/cityloom_worker" "$worker/cityloom_worker"
cp deploy/worker.Dockerfile "$worker/Dockerfile"
cp deploy/worker.railway.json "$worker/railway.json"
find "$stage" -name .DS_Store -delete
