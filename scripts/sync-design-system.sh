#!/usr/bin/env bash
# Copies what the pages load of the design system (https://github.com/landovskis/design-system) into web/design-system/:
# the shared Forge stylesheet (the site header, the loader), the CityLoom brand's (the pages' and the editors') and its
# fonts (the woff2 files beside their stylesheet, whose url()s are relative, and their licences). Every page loads
# fonts/cityloom.css, forge.css and cityloom.css before app.css, the street, junction and comparison pages
# cityloom-editor.css between app.css and editor.css, and <html data-brand="cityloom"> scopes them. The release is the
# `tag` of `design_system_cityloom` in crates/cityloom_editor/Cargo.toml (a test fails when a file and that crate
# differ); to move to another, change it there, run `cargo check` and run this.
#
#   scripts/sync-design-system.sh [tag]    # default: the tag in crates/cityloom_editor/Cargo.toml
set -euo pipefail
cd "$(dirname "$0")/.."
dest=web/design-system
tag="${1:-$(sed -n 's/^design_system_cityloom = .*tag = "\([^"]*\)".*/\1/p' crates/cityloom_editor/Cargo.toml)}"
[ -n "$tag" ] || { echo "no tag: pass one" >&2; exit 1; }
mkdir -p "$dest/fonts/licenses"
get() {
  curl -fsSL "https://raw.githubusercontent.com/landovskis/design-system/$tag/styles/$1" -o "$dest/$2"
}
get forge.css forge.css
get brands/cityloom.css cityloom.css
get brands/cityloom-editor.css cityloom-editor.css
get fonts/cityloom.css fonts/cityloom.css
for f in overpass overpass-mono; do
  get "fonts/$f.woff2" "fonts/$f.woff2"
  get "fonts/licenses/$f-OFL.txt" "fonts/licenses/$f-OFL.txt"
done
echo "web/design-system from design-system $tag"
