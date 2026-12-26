#!/bin/sh
# Builds, then uploads the site, the API and the worker to Railway: `just deploy`. postsubmit.yml runs the build in a job of
# its own, so that nothing that builds can see the Railway token or publish the tiles.
set -eu
cd "$(dirname "$0")/.."
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
./scripts/deploy-build.sh "$stage"
./scripts/deploy-tiles.sh "$stage/api"
./scripts/deploy-upload.sh "$stage"
