#!/usr/bin/env bash
# Throwaway: times presubmit's three Bazel commands after each kind of change, from a disk cache of the commit.
set -uo pipefail
git config --global --add safe.directory "$PWD"
work="${RUNNER_TEMP:?}/spike"
mkdir -p "$work"

say() { echo "$*" | tee -a "$GITHUB_STEP_SUMMARY"; }

# run <label> <output base> <disk cache> <bazel command and arguments>
run() {
  local label=$1 base=$2 disk=$3 start status=ok
  shift 3
  start=$(date +%s)
  bazel --output_base="$base" "$@" --config=ci --disk_cache="$disk" --repository_cache="$work/repo" \
    >"$work/last.log" 2>&1 || status=FAILED
  say "$label: $(($(date +%s) - start)) s $status"
  [ "$status" = ok ] || tail -60 "$work/last.log"
  if [ "$1" = test ]; then
    say "  tests from the cache: $(grep -c '(cached) PASSED' "$work/last.log"); run: $(grep -E 'PASSED|FAILED' "$work/last.log" | grep '^//' | grep -vc '(cached)')"
    grep -E '^//' "$work/last.log"
  fi
}

drop() {
  bazel --output_base="$1" shutdown >/dev/null 2>&1
  chmod -R u+w "$1" && rm -rf "$1"
}

# commands <case> <disk cache>: each in an output base of its own, as each is a job of its own.
commands() {
  local case=$1 disk=$2
  run "$case / tests" "$work/base" "$disk" test --test_summary=short --keep_going //crates/...
  drop "$work/base"
  run "$case / wasm" "$work/base" "$disk" build --platforms=//bazel/triples:wasm \
    //crates/cityloom_editor:web //crates/cityloom_report_pdf:web
  drop "$work/base"
  run "$case / server-release" "$work/base" "$disk" build \
    //crates/cityloom_server:cityloom_server_release //crates/cityloom_server:cityloom_server
  drop "$work/base"
}

pack() {
  local name=$1 dir=$2 start
  say "$name: $(du -sm "$dir" | cut -f1) MB"
  start=$(date +%s)
  tar -C "$dir" -cf - . | zstd -q -T0 >"$work/$name.tar.zst"
  say "  packed $(du -sm "$work/$name.tar.zst" | cut -f1) MB in $(($(date +%s) - start)) s"
  start=$(date +%s)
  mkdir "$work/unpack" && zstd -q -d -c "$work/$name.tar.zst" | tar -C "$work/unpack" -xf -
  say "  unpacked in $(($(date +%s) - start)) s"
  rm -rf "$work/unpack" "$work/$name.tar.zst"
}

bazel version
commands "cold (builds the base)" "$work/disk-base"
pack disk "$work/disk-base"
pack repository "$work/repo"
df -h /

version_bump() {
  local old new
  old=$(sed -n '0,/^version = /s/^version = "\(.*\)"$/\1/p' crates/cityloom_editor/Cargo.toml)
  new=${old%.*}.$((${old##*.} + 1))
  sed -i "0,/^version = \"$old\"\$/s//version = \"$new\"/" crates/cityloom_editor/Cargo.toml
  sed -i "/^name = \"cityloom_editor\"\$/{n;s/^version = \"$old\"\$/version = \"$new\"/}" Cargo.lock
}

probe() { echo 'pub fn spike_probe() {}' >>"crates/$1/src/lib.rs"; }

for case in unchanged editor feature feature-and-version shared server web lock; do
  case $case in
    editor) probe cityloom_editor ;;
    feature) probe cityloom_street ;;
    feature-and-version)
      probe cityloom_street
      version_bump
      ;;
    shared) probe cityloom_shared ;;
    server) probe cityloom_server ;;
    web) echo '// spike' >>web/app.js ;;
    lock)
      v=$(grep -A1 '^name = "itoa"$' Cargo.lock | sed -n 's/^version = "1\.0\.\([0-9]*\)"$/\1/p' | head -1)
      cargo update -p itoa --precise "1.0.$((v - 1))" || say "lock: cargo update FAILED"
      ;;
  esac
  say "--- $case: $(git diff --stat | tail -1)"
  cp -r "$work/disk-base" "$work/disk"
  commands "$case" "$work/disk"
  chmod -R u+w "$work/disk" && rm -rf "$work/disk"
  git checkout -q .
done
