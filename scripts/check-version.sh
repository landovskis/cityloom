#!/bin/sh
# Fails unless version.bzl's VERSION, the product's version, is what the change must have, compared with the base branch's
# (major for a breaking change, minor for a feature, patch for a fix).
#   scripts/check-version.sh [--unchanged | --pull-request] [base-ref]   (default origin/main)
#   (no flag)       a semantic version higher than the base's
#   --unchanged     the base's version: for a change that leaves the bump to its integration branch
#   --pull-request  presubmit's, reading the environment's HEAD_REF (the pull request's branch) and PR_BODY (its
#                   description). An integration/* branch: a higher version. A dependabot/* branch: the base's, whatever
#                   the description. Else a description with a line "Release: patch|minor|major|none": the base's; two
#                   different levels fail. Else: a higher version.
set -eu
cd "$(dirname "$0")/.."
mode=higher
case "${1:-}" in
  --unchanged) mode=unchanged; shift ;;
  --pull-request) mode=pull-request; shift ;;
  *) ;;
esac
base_ref="${1:-origin/main}"
if [ "$mode" = pull-request ]; then
  mode=higher
  case "$HEAD_REF" in
    integration/*) ;;
    # Dependabot can neither raise the version nor write a Release: line, and its description quotes release notes. To
    # batch one that touches product code, a person adds the line first: batch.py's level asks for it.
    dependabot/*) mode=unchanged ;;
    *)
      # GitHub may end the description's lines with CR LF: [[:space:]] takes the CR. In the C locale it takes ASCII's
      # spaces alone, whatever the machine's locale, as the factory's batch.py does.
      levels=$(printf '%s\n' "$PR_BODY" | LC_ALL=C sed -n 's/^Release: \([a-z]*\)[[:space:]]*$/\1/p' |
        { grep -Ex 'patch|minor|major|none' || :; } | sort -u)
      case "$levels" in
        "") ;;
        *[[:space:]]*) echo "The description has Release: lines with different levels: $(echo "$levels" | paste -s -d ' ' -)" >&2; exit 1 ;;
        *) mode=unchanged ;;
      esac
      ;;
  esac
fi
version_of() { sed -n 's/^VERSION = "\(.*\)"$/\1/p' | head -n 1; }
manifest_version_of() { sed -n 's/^version = "\(.*\)"$/\1/p' | head -n 1; }
[ -f version.bzl ] || { echo "version.bzl is missing: it holds the product's version" >&2; exit 1; }
head_version=$(version_of < version.bzl)
# A base from before version.bzl has the version in the editor's manifest, and before that in the root one.
if base_file=$(git show "$base_ref:version.bzl" 2>/dev/null); then
  base_version=$(printf '%s\n' "$base_file" | version_of)
else
  base_file=$(git show "$base_ref:crates/cityloom_editor/Cargo.toml" 2>/dev/null || git show "$base_ref:Cargo.toml")
  base_version=$(printf '%s\n' "$base_file" | manifest_version_of)
fi
# While Cargo builds the editor too, its manifest says the same version.
if [ -f crates/cityloom_editor/Cargo.toml ]; then
  cargo_version=$(manifest_version_of < crates/cityloom_editor/Cargo.toml)
  [ "$cargo_version" = "$head_version" ] ||
    { echo "crates/cityloom_editor/Cargo.toml has version '$cargo_version' and version.bzl '$head_version': they must be the same" >&2; exit 1; }
fi
for v in "$head_version" "$base_version"; do
  printf '%s\n' "$v" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+$' || { echo "version '$v' is not MAJOR.MINOR.PATCH" >&2; exit 1; }
done
if [ "$mode" = unchanged ]; then
  if [ "$head_version" != "$base_version" ]; then
    echo "Leave the version in version.bzl as it is (the integration branch raises it): $head_version is not $base_ref's $base_version" >&2
    exit 1
  fi
  echo "version $base_version unchanged"
  exit 0
fi
if [ "$head_version" = "$base_version" ] || [ "$(printf '%s\n%s\n' "$base_version" "$head_version" | sort -V | tail -n 1)" != "$head_version" ]; then
  echo "Bump the version in version.bzl: $head_version is not above $base_ref's $base_version" >&2
  exit 1
fi
echo "version $base_version -> $head_version"
