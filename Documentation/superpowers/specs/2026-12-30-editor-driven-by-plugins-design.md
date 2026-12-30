# Add a feature without editing `cityloom_editor`

Date: 2026-12-30. Status: approved.

## Intent

A new feature is a new crate, its entries in `bazel/slices.bzl` and the guards' lists and, if it has a page, its HTML.
`cityloom_editor` does not change. Today it names features in about 90 places of `lib.rs`, lists every plugin in its `BUILD.bazel`, and holds the
guards whose lists name every slice.

A **feature** here is a plugin. The core (city, map, project, shell and the rest) is not one.

## Goals

- A new plugin can add: a page, a map page with its tools, a map panel, a Share menu item, a section on a street's or
  junction's page, a presentation extension, records that sync and a design standard, with no edit of `cityloom_editor`.
- A guard fails when `cityloom_editor`'s sources or `BUILD.bazel` name a plugin. This is the test of the whole design.
- What every page shows, loads and stores stays as it is.

## Non-goals

- No second WebAssembly module, and nothing about build time or download size.
- Not every edit of the core goes away. A new travel category still edits `cityloom_plugin`; a new goal or network check,
  the map's model; a new kind of synced record, `sync` and the server.
- The core's own pages (home, about, account, share, timeline, compare) keep their entry points in the editor.
- The map is not made generic. A new map panel needs no edit of the editor, but the map still writes the presentation's
  level, rows, button and slot itself, and so do its HTML pages: a second panel edits them. Chosen by the owner; a later
  change can undo it.
- A feature that needs a kind of place this design does not offer adds that place first, which may edit the editor once.

## Approaches

| Approach | Trade-off |
|---|---|
| **The build writes the list** (chosen by the owner) | Explicit order, checked when compiled. One build rule. |
| Features register themselves (`inventory`) | No list to write, but no order, a feature can go missing silently, and each crate probably still has to be referenced. |
| A crate that lists the plugins by hand (noticed while writing) | No build rule. A new feature edits its list and its `BUILD.bazel` as well as `slices.bzl`. |

## Design

### The list

A rule in `crates/editor/registry/` reads `PLUGINS` of `bazel/slices.bzl` and writes the crate `cityloom_registry`: its
source (one `&<crate>::PLUGIN` to a plugin) and its dependencies. `PLUGINS` is written in the order the features are
wanted, and the list keeps it. `cityloom_editor` depends on `cityloom_registry` and on no plugin.

### What a plugin provides

Each place has a contract library of its own in `crates/editor/plugins/`, as pages and maps have now. Each ranks just
above what its types name, so that a plugin below the map is not made to depend on it (one library for every place would
close a cycle: `street` to the library, to `map`, to `street`). `PLUGINS` says which places each plugin provides, and the
registry writes one list to a place. These take the place of `PAGES`, `MAPS` and `STANDARDS`. (My call.)

| Place | The plugin gives | Today in `lib.rs` |
|---|---|---|
| Page | its file, and how to open it from a page context | `open_street`, `open_junction`, `mount_present` |
| Comparison of a place | its half of the comparison page | `mount_compare` |
| Facts for a place | what the place's editor is built with, before it is built | `PlaceOnCity` |
| Travelling document | what goes with a project's design; at most one, as now | `presentation_document` |
| Map page | its file and tools (`MapPlugin`, unchanged) | `MAPS` |
| Map page part | something to mount when a map page is drawn, handed the page | the report, the transit notice |
| Map panel | a panel in the details, told when shown and what was picked | `presentation_panel` |
| Share menu | its items | `REPORT_ITEM` |
| Records | what of its own syncs | `record_sources` |
| Standard | its figures | `STANDARDS` |

The **page context** is what the editor hands over: the page's ports and root ports, the words, the shell's ports and
the version. The editor keeps opening the project and building the context.

`shell::ShellPorts.share_item` becomes a list. The editor no longer fills the presentation's fields of
`sync::source::Sources`: the plugin that keeps the records gives them, in the fields there are.

The plugin that opens a page declares its file: `street.html` moves from `street` to `street_page`, and
`intersection.html` to `junction_page`. (My call.)

### Extensions of a plugin

A host plugin declares its own trait (the presentation's step kinds and formats). The build writes, from the
`extension:<host>` kind, a call that hands the host its extensions. They are typed, so a wrong one does not compile.

### Code that joins two features

A plugin may not depend on a higher slice or, for a travel plugin, on another category. So the joining code of `lib.rs`
goes to new extension crates, above what they join:

| Crate | Joins |
|---|---|
| `street_page`, `junction_page` | the editor of the place to the city, the areas and the standards |
| `transit_streets`, `transit_junctions`, `transit_map` | the transit facts to each page, as the data the page reads |

The crate rules learn a new kind, `bridge:<plugin>,…`: it may depend on what it names and on the core, and only the
registry depends on it. The presentation screen's maps (`Plan`) move into `presentation_screen`.

### Pages in the browser

One script, `web/page.js`, asks the module to open the page it is on; the module finds the plugin by file. A page that
needs a step of its own (the hatches, two map canvases) says so in what it gives. The scripts it replaces go. The list
of pages that open inside a project is built from the plugins' files.

### Guards and tests

The guards move from `cityloom_editor` to a test crate of their own, `crates/editor/guards/`, so their lists are not the
editor's. The naming guard reads the editor's shipped code and its library's dependencies. Its tests may name plugins (they stay
where they are, about 13,000 lines), so the registry has a `testing` variant too. A new feature's tests go in its own
crate. (My call.)

## Stages

Each stage is a pull request, leaves every page as it is, and passes every test.

0. Spike: a generated crate, linked into the module, exporting one function the browser can call.
1. The registry and the contract library, serving words, maps and standards. The guards move.
2. Records, Share menu items and map page parts: the report leaves `lib.rs`.
3. Map panels and typed extensions: the presentation leaves `lib.rs`.
4. Pages and `web/page.js`, with the present page first.
5. `street_page`, `junction_page` and the three transit bridges. The naming guard is switched on.

A new feature needs no editor edit for records, Share items and map parts after stage 2, and for panels after stage 3.
Pages and sections take stages 4 and 5.

## Risks

- A crate the module links but nothing calls may lose its exports. Stage 0 settles this before anything depends on it.
- Stage 5 moves the most code (street, junction and transit joins, with their tests).
- The order of `PLUGINS` comes to matter. A test pins the order of what is shown.

## Left to the builder

Trait and method names, the generating rule, and how the guard reads "names a plugin".
