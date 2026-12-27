#!/usr/bin/env bash
# The Bazel commands of CI, in one place so that a pull request runs what main's cache was made with.
#
#   scripts/ci/bazel.sh tests|wasm [crate folder...] [bazel options]
#   scripts/ci/bazel.sh browser [bazel options]
#
# `browser` builds what the browser tests' build job builds (presubmit.yml), so that main's cache holds it.
# A crate folder is one under crates/, by its path or its name (`cityloom_street`, `streets/cityloom_streetsmodel` or
# `cityloom_streetsmodel`); without one, every crate. An option starts with `-` and holds its value (`--jobs=4`).
#
# Bazel builds and tests only what its cache holds no result for.
set -euo pipefail
cd "$(dirname "$0")/../.."

usage() {
  echo "usage: $0 tests|wasm [crate folder...] [bazel options] | $0 browser [bazel options]" >&2
  exit 2
}

command="${1:-}"
[ $# -eq 0 ] || shift

options=()
folders=()
for argument; do
  case "$argument" in
    -*) options+=("$argument") ;;
    *)
      name="${argument%/}"
      name="${name#crates/}"
      found=
      for folder in "crates/$name" crates/*/"$name"; do
        if [ -f "$folder/BUILD.bazel" ]; then
          found="$folder"
          break
        fi
      done
      [ -n "$found" ] || { echo "$0: no crate folder '$argument' under crates/" >&2; exit 2; }
      folders+=("$found")
      ;;
  esac
done

targets=()
case "$command" in
  tests)
    for folder in ${folders[@]+"${folders[@]}"}; do targets+=("//$folder/..."); done
    [ ${#targets[@]} -gt 0 ] || targets=(//crates/...)
    # The crate rules' own tests (bazel/slices_test.bzl), which take a moment.
    targets+=(//bazel:all)
    # `erase`: see .bazelrc.
    bazel test --keep_going --config=erase ${options[@]+"${options[@]}"} "${targets[@]}"
    ;;
  wasm)
    for folder in ${folders[@]+"${folders[@]}"}; do targets+=("//$folder:web"); done
    # The editor and the report's PDF, with every crate under them, and the two models that neither uses yet.
    [ ${#targets[@]} -gt 0 ] || targets=(//crates/cityloom_editor:web //crates/cityloom_report_pdf:web
      //crates/cycling/cityloom_cyclemodel:web //crates/transit/cityloom_transitmodel:web)
    bazel build --platforms=//bazel/triples:wasm ${options[@]+"${options[@]}"} "${targets[@]}"
    ;;
  browser)
    [ ${#folders[@]} -eq 0 ] || usage
    # As scripts/build.sh --quick builds the site, and `just server` and `just e2e-fixtures` their programs.
    bazel build --config=release-quick ${options[@]+"${options[@]}"} \
      //crates/cityloom_editor:bindgen //crates/cityloom_report_pdf:bindgen
    bazel build --config=erase ${options[@]+"${options[@]}"} //crates/cityloom_api:cityloom_api \
      //crates/streets/cityloom_streetmodel_builder:cityloom_streetmodel_builder
    ;;
  *)
    usage
    ;;
esac
