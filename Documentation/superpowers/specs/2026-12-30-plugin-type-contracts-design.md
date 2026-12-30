# A contract library for each plugin type

Date: 2026-12-30. Status: approved.

## Intent

`crates/editor/plugins/` holds a library for each plugin type, page plugin and map plugin. Each defines the type's
contract; features such as transit implement it.

The work began as a way to shorten build time. This design does not do that. It separates the contracts, and nothing
else.

## Approaches

| Approach | Trade-off |
|---|---|
| **Contracts only** (chosen by the owner) | Small. Clear types. No faster build. |
| The pages' code in a WebAssembly module for each type | Could speed up local rebuilds after a map edit. Much larger, and CI and the deploy could get slower. |
| Contracts first, then modules | Both, in two changes. |

## Design

| Library | Folder | Holds |
|---|---|---|
| `cityloom_plugin` (exists) | `crates/cityloom_plugin` | What every plugin has: `Plugin` with `id`, `kind` and `words`, and the registry. `Page`, `MapTools` and `page()` leave it. |
| `cityloom_page_plugin` | `crates/editor/plugins/page` | `trait PagePlugin: Plugin`: the page's file in `web/`. |
| `cityloom_map_plugin` | `crates/editor/plugins/map` | `MapTools`, and `trait MapPlugin: PagePlugin`: its goals, network checks and window title. |

| Feature | Page plugin | Map plugin |
|---|---|---|
| transit, cycling | yes | yes |
| street, junction, presentation_screen | yes | no |

`cityloom_editor` lists the page plugins and the map plugins beside `PLUGINS`, since a `&dyn Plugin` cannot be asked
whether it is also one of them. `map_page` reads those lists. A test fails on an implementation that is not listed.

The two new folders are not named for their crates, so each gets a `RENAMED_FOLDERS` entry in `bazel/slices.bzl`.
`scripts/ci/features.json`, `spec-map.json`, `CLAUDE.md` and the architecture pages (English and fr-CA) name them.

The copy of the editor now in `crates/editor/plugins/` (its `BUILD.bazel` and `src/`) is deleted. It is untracked, so
git cannot bring it back.

## Non-goals

No new WebAssembly module, no change to what any page shows or loads, no contract for other kinds of plugin.

## Left to the builder

Method names, the order of commits, and how the listing test finds the implementations.

## Amendment: the streets map (approved)

This replaces the tables above where they differ. The streets map, `map.html`, is declared by the street plugin instead
of being what no other plugin takes. Street keeps `street.html` as its page.

| Approach | Trade-off |
|---|---|
| **Street declares it** (chosen by the owner) | A map plugin names its own map file, so it need not be a page plugin. |
| A separate streets-map plugin | Traits unchanged, but streets would have two entries where each feature has one plugin. |

- `MapPlugin: Plugin` gives `map_file()` and `tools()`. `MapTools` also says whether the page has "Does it work?".
- Map plugins: street (`map.html`), transit, cycling. Page plugins: street, junction, presentation_screen.
- Each map page shows what its plugin lists. A test fails on a goal or check that no map plugin lists.
- No change to what any page shows.
