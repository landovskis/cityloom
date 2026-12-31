# Working on CityLoom

CityLoom edits streets, junctions and city maps. Rust owns the application logic.
Leptos renders the editor in the browser using WebAssembly. Bazel builds the
workspace, and `just` lists the supported development commands.

## Start with the change

1. Check `git status --short` and preserve unrelated work. Identify the behaviour
   to change and how to demonstrate it. For a bug, write a failing test first.
2. Find the owning crate and read its nearby tests. Use
   `git ls-files '*CLAUDE.md'` to find area notes. A slice's notes also cover
   its separate model crate. See the [coding guide](Documentation/site/docs/software/coding-style.md)
   for language and test conventions.
3. Make the smallest change that solves the problem. Follow existing patterns,
   keep unrelated cleanup separate and check the diff before handing it back.
   Report what you verified and any checks you could not run.

## Find the owner

| Task | Start here |
| --- | --- |
| Trace a page from startup | Start with the script in `web/`. The editor wires slices together in `crates/editor/cityloom_editor/src/lib.rs`. Street and junction pages open there and mount in each slice’s `mod.rs`. |
| Change a feature | Look for `cityloom_<slice>/src/<slice>/` under `crates/`. Some crates are grouped by domain, such as `crates/streets/` and `crates/projects/`. Check the matching `_model` crate for pure logic. |
| Change shared controls or navigation | See `crates/editor/cityloom_ui/` for reusable controls, `crates/editor/cityloom_shell/` for page chrome and `crates/util/` for common helpers. |
| Change a browser port | See `crates/util/cityloom_util_ports_model/src/ports.rs` for contracts and `crates/util/cityloom_util_browser/src/platform.rs` for browser implementations. |
| Change street data | In `crates/streets/`, the importer lives in `cityloom_streetmodel_builder`, the road and street types in `cityloom_streetsmodel`, and editing rules in `cityloom_street_model`. |
| Change server behaviour | Start in `crates/server/cityloom_api/` for HTTP, `crates/server/cityloom_worker/` for jobs and `crates/util/storage/` for shared persistence. |
| Change browser tests | Read [the Playwright notes](tests/e2e/CLAUDE.md). Specs live in `tests/e2e/tests/`. |

## Keep the boundaries intact

- Put editing rules and calculations in the model. Keep it independent of
  Leptos, browser APIs and UI wording. Keep SVG generation pure in `draw/`.
- Let the view-model expose ready-to-render values and commands. Access browser
  services through ports so native tests can supply fakes. Views bind values and
  forward events. Keep page JavaScript thin. `web/mapcanvas.js` owns the MapLibre
  adapter and `web/sw.js` handles offline requests.
- Use another slice's public model or an explicitly allowed interface. If a
  lower slice needs a higher one, define a port and supply it at the composition
  root. Put tests spanning those slices in `crates/editor/cityloom_editor/src/across/`.
- Check [crate and plugin rules](bazel/slices.bzl) and the
  [source guards](crates/editor/cityloom_editor/src/) before changing dependencies or
  layout. Register new test targets in the owning `BUILD.bazel`. For a new
  editor crate, update the guard inputs and crate list too.
- Declare Rust dependencies in `third_party/crates.MODULE.bazel`. Use the latest
  version unless instructed otherwise. Run `just repin` after changing declarations
  and include the resulting lockfile changes. Use `just repin <crate>` for a
  targeted update.

## Protect existing work and UI behaviour

- Check that older saved designs still load without acquiring edits or revisions.
  Trace changes through project-scoped storage, sync, shares and exports. Check
  store and importer versions when formats or imported data change.
- For street changes, test reversal, left-hand traffic and streets with multiple
  zones. For imports, include incomplete or conflicting OpenStreetMap tags.
  Catalogue rates and thresholds are synthetic placeholders.
- Reuse the design system and shared controls. Check keyboard focus, accessible
  names, narrow screens and read-only mode (`&view=1`). Search for other pages,
  CSS selectors and browser tests that depend on changed markup.
- Add UI messages to the owning slice's `i18n/en.ftl` and `i18n/fr.ftl` with
  matching IDs and variables. Follow the [fr-CA glossary](Documentation/glossary-fr-ca.md).
  Use locale-aware unit formatting and `parse_number` for numeric input.
- Document new slices, storage keys and database tables in the corresponding
  [architecture tables](Documentation/site/docs/software/architecture/) in
  English and fr-CA.

## Verify the change

Run the narrowest useful check while iterating. From the repository root,
`just db` starts a local Postgres in Docker. Export the `DATABASE_URL` it prints
before any `just test-host` invocation or integration test.

```sh
# One module, then the affected crate and editor guards
bazel test --config=erase //crates/editor/cityloom_shell:unit --test_arg=shell::vm
just test-host cityloom_shell
just test-host editor/cityloom_editor

# Host tests skip wasm-only paths
just test-wasm cityloom_shell

# Spec paths are relative to tests/e2e/
just e2e tests/street.spec.ts
```

- Before committing Rust, run host tests for each touched crate and the guards.
  Check each affected wasm target. Run `just format` and inspect the diff.
  `just check` checks formatting and runs Clippy. CI treats warnings as errors.
- For manual checks, run `just build` then `just serve` and open
  <http://127.0.0.1:8137/>. Local map coverage needs prepared data.
  `just prepare montreal` can download a large extract and requires osmium-tool.
- Assign each new browser spec to one tier in `tests/e2e/tiers.json` and a group
  in `scripts/ci/spec-map.json`. Add selection rules for new source folders.
  Use `just verify --list` to inspect which tests the branch selects.
- Before a code PR, run `just test` for the full host and wasm checks and
  `just verify` for affected browser tests. Presubmit runs only a subset.
  See the [testing guide](Documentation/site/docs/software/testing/index.md).
- Documentation-only changes need no Rust or browser tests. For changes under
  `Documentation/site/`, run `just setup-docs` once and `just docs-build` to
  check both languages and links.

## Reviews and releases

Read [REVIEW.md](REVIEW.md) before reviewing. Trace each changed value to its
consumers and describe concrete failures with reproduction steps.

Leave `version.bzl` unchanged on ordinary PRs. Include one release line in the
description, choosing `Release: patch` for fixes, `Release: minor` for features,
`Release: major` for breaking changes or `Release: none` for documentation and
CI configuration alone. The integration PR raises the version once per batch.
