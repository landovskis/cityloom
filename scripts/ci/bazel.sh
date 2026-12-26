#!/usr/bin/env bash
# The Bazel commands of CI, in one place so that a pull request runs what main's cache was made with.
#
#   scripts/ci/bazel.sh tests|wasm|server-release [bazel test options]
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
  server-release)
    bazel build //crates/cityloom_server:cityloom_server_release //crates/cityloom_server:cityloom_server
    scripts/check-no-fake.sh bazel-bin/crates/cityloom_server/cityloom_server_release
    # A positive control: the check must fail on a build with the fake provider, or its markers have drifted.
    if scripts/check-no-fake.sh bazel-bin/crates/cityloom_server/cityloom_server; then
      echo "check-no-fake.sh passed a build with the fake provider" >&2
      exit 1
    fi
    ;;
  *)
    echo "usage: $0 tests|wasm|server-release" >&2
    exit 2
    ;;
esac
