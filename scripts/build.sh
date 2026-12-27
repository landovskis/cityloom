#!/bin/sh
# Builds the Rust core to WebAssembly into web/pkg, with Bazel.
#
#   scripts/build.sh [--quick]
#
# `--quick` leaves out the single codegen unit (.bazelrc): a faster build and a larger download, for one that nobody
# downloads.
set -eu
cd "$(dirname "$0")/.."
config=release-wasm
case "$*" in
  "") ;;
  --quick) config=release-quick ;;
  *)
    echo "usage: $0 [--quick]" >&2
    exit 2
    ;;
esac
# Two modules: the editor, and the design-review PDF writer, which is loaded when a report is made.
bazel build --config="$config" //crates/cityloom_editor:bindgen //crates/cityloom_report_pdf:bindgen
# Emptied, so that no file of an earlier build is left, nor a compressed copy of one.
rm -rf web/pkg
mkdir -p web/pkg
for crate in cityloom_editor cityloom_report_pdf; do
  out="bazel-bin/crates/$crate/bindgen"
  cp "$out/$crate.js" "$out/${crate}_bg.wasm" web/pkg/
  # The JavaScript that a crate brings with it. When there is none, Bazel's folder holds only an empty `.empty`.
  if [ -n "$(ls "$out/snippets")" ]; then
    mkdir -p web/pkg/snippets
    cp -R "$out/snippets/." web/pkg/snippets/
  fi
done
# Bazel's outputs cannot be written to, and the next build and precompress.mjs write here.
chmod -R u+w web/pkg
# The editor must not carry the PDF writer (krilla): a crate that depends on `cityloom_report_pdf` would pull it in.
# `bazel query 'somepath(//crates/cityloom_editor:web, @crates_web//:krilla)'` must print nothing.
if grep -q report_pdf web/pkg/cityloom_editor.js; then
  echo "web/pkg/cityloom_editor.js exports report_pdf: the editor links the PDF writer (cityloom_report_pdf)" >&2
  exit 1
fi
# The map's libraries, from npm (`npm ci` at the repository root) into web/vendor. MapLibre is ES modules that
# find each other beside themselves.
[ -d node_modules/maplibre-gl ] || { echo "node_modules/maplibre-gl is missing: run 'just setup' first" >&2; exit 1; }
mkdir -p web/vendor
cp node_modules/maplibre-gl/dist/maplibre-gl.mjs node_modules/maplibre-gl/dist/maplibre-gl-shared.mjs \
  node_modules/maplibre-gl/dist/maplibre-gl-worker.mjs node_modules/maplibre-gl/dist/maplibre-gl.css web/vendor/
# The compressed copies the server sends as they are come next, from `node scripts/precompress.mjs web/pkg web/vendor`,
# which `just build` and scripts/deploy-build.sh run after this script: it needs Node, which this script does not. Until
# it runs, web/pkg has none, and one of web/vendor left by an earlier build may be beside a newer file; the server does
# not send a copy older than its file (static_files.rs), so it compresses that file on the fly instead.
