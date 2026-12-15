#!/usr/bin/env bash
# Copies the CityLoom brand stylesheets (the pages' and the editors') from the design system (https://github.com/landovskis/design-system) into
# web/design-system/. Every page loads cityloom.css before app.css, the street, junction and comparison pages
# cityloom-editor.css between app.css and editor.css, and <html data-brand="cityloom"> scopes them. The commit is
# the `rev` of `design_system_cityloom` in crates/cityloom_editor/Cargo.toml (a test fails when the file and that
# crate differ); to move to another, change it there and run this.
#
#   scripts/sync-design-system.sh [rev]    # default: the rev in crates/cityloom_editor/Cargo.toml
set -euo pipefail
cd "$(dirname "$0")/.."
dest=web/design-system
rev="${1:-$(sed -n 's/^design_system_cityloom = .*rev = "\([0-9a-f]*\)".*/\1/p' crates/cityloom_editor/Cargo.toml)}"
[ -n "$rev" ] || { echo "no rev: pass one" >&2; exit 1; }
for f in cityloom cityloom-editor; do
  curl -fsSL "https://raw.githubusercontent.com/landovskis/design-system/$rev/styles/brands/$f.css" -o "$dest/$f.css"
done
echo "cityloom.css and cityloom-editor.css from design-system $rev"
