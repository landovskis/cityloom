#!/bin/sh
# Copies the test-provider server just built into target/e2e, for the browser tests of this checkout (`just e2e`,
# `just e2e-archive`; running Playwright by hand needs `just server`, which builds and runs this, or it starts an older
# copy). bazel-bin points at the last build's outputs, and a later build of this checkout with other options moves or
# replaces them: a suite that runs for minutes must not start whichever one came last. Run right after the build.
set -eu
cd "$(dirname "$0")/.."
built=bazel-bin/crates/cityloom_api/cityloom_api
mkdir -p target/e2e
# Copy beside the destination and rename over it: a server still running from the old copy keeps its file. Removed first:
# Bazel's outputs cannot be written to, so neither can a copy left by an interrupted run.
rm -f target/e2e/cityloom_api.new
cp "$built" target/e2e/cityloom_api.new
grep -aq fake-login target/e2e/cityloom_api.new || {
  rm -f target/e2e/cityloom_api.new
  echo "pin-server.sh: $built has no test provider: it is not the server that 'just server' builds; run that" >&2
  exit 1
}
mv -f target/e2e/cityloom_api.new target/e2e/cityloom_api
