#!/usr/bin/env bash
# The Bazel commands of CI, in one place so that a pull request runs what main's cache was made with.
#
#   scripts/ci/bazel.sh tests|wasm [bazel test options]
#
# Bazel builds and tests only what its cache holds no result for.
set -euo pipefail
cd "$(dirname "$0")/../.."

case "${1:-}" in
  tests)
    # `erase`: see .bazelrc.
    bazel test --keep_going --config=erase "${@:2}" //crates/...
    ;;
  wasm)
    bazel build --platforms=//bazel/triples:wasm //crates/cityloom_editor:web //crates/cityloom_report_pdf:web
    ;;
  *)
    echo "usage: $0 tests|wasm" >&2
    exit 2
    ;;
esac
