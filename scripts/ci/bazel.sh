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
    # `erase_components` has Leptos box its views, which compiles the editor's tests in a third of the time; what ships is
    # built without it. For the proc macros too, as RUSTFLAGS would.
    bazel test --keep_going \
      --@rules_rust//rust/settings:extra_rustc_flag=--cfg=erase_components \
      --@rules_rust//rust/settings:extra_exec_rustc_flag=--cfg=erase_components \
      "${@:2}" //crates/...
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
