#!/usr/bin/env sh
# Packs the e2e fixtures into a .citymodel archive and runs the E2E tier (tests/e2e/tiers.json: the archive and delivery specs,
# and the UI specs of `archive_also`, map and street) over a server that unpacks it (`just e2e-archive`). Run from the repository root, after the wasm is built, the server is built and pinned (`scripts/pin-server.sh`) and the fixtures are made into network tiles (`just e2e-fixtures`).
set -eu
work=target/e2e-archive
rm -rf "$work"
mkdir -p "$work/in/metro" "$work/areas" "$work/data"
cp tests/e2e/fixtures/generated/plateau.json "$work/in/metro/0_0.json"
printf '{"lon0":-73.6078,"lat0":45.5161,"dlon":0.0257,"dlat":0.018,"tiles":["0_0"]}\n' > "$work/in/metro/index.json"
# `bazel run` starts the program in its own folder, so the paths are absolute.
bazel run --config=erase //crates/streets/cityloom_streetmodel_builder:cityloom_streetmodel_builder -- pack \
    --metro "$PWD/$work/in/metro" --out "$PWD/$work/areas/plateau.citymodel" \
    --area plateau --source plateau.osm.pbf --created 0
cd tests/e2e
E2E_ARCHIVE=1 npx playwright test --project=e2e "$@"
