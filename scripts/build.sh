#!/bin/sh
# Builds the site with Bazel (`//:site`) and copies what a build makes into web/: web/pkg, the two WebAssembly modules,
# and web/vendor, the map's libraries, each with the compressed copies the server sends as they are.
#
#   scripts/build.sh [--quick]
#
# `--quick` leaves out the single codegen unit and takes the fastest compression (//bazel:site_quick): a faster build and a
# larger download, for one that nobody downloads.
set -eu
cd "$(dirname "$0")/.."
quick=false
case "$*" in
  "") ;;
  --quick) quick=true ;;
  *)
    echo "usage: $0 [--quick]" >&2
    exit 2
    ;;
esac
bazel build --//bazel:site_quick="$quick" //:site
# Emptied, so that no file of an earlier build is left, nor a compressed copy of one.
rm -rf web/pkg web/vendor
cp -R bazel-bin/site/pkg bazel-bin/site/vendor web/
# Bazel's outputs cannot be written to.
chmod -R u+w web/pkg web/vendor
# The server does not send a compressed copy that is older than its file (static_files.rs), and a copy of a folder, or
# Bazel's cache, gives the files their times in no particular order.
find web/pkg web/vendor \( -name '*.br' -o -name '*.gz' \) -exec touch {} +
# The editor must not carry the PDF writer (krilla): a crate that depends on `cityloom_report_pdf` would pull it in.
# `bazel query 'somepath(//crates/editor/cityloom_editor:web, @crates_web//:krilla)'` must print nothing.
if grep -q report_pdf web/pkg/cityloom_editor.js; then
  echo "web/pkg/cityloom_editor.js exports report_pdf: the editor links the PDF writer (cityloom_report_pdf)" >&2
  exit 1
fi
