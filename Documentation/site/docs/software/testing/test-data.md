---
title: Test data
slug: /testing/test-data
---

# Test data

This page describes the test data. The levels that use it are in [Levels of tests](levels.md).

## OpenStreetMap fixtures and tiles

The browser tests' road data are `tests/e2e/fixtures/plateau.osm.pbf`, `turbo.osm.pbf`, `open-ends.osm.pbf`
and `bus-route.osm.pbf` (a bus line along two streets, read by the importer's tests). `open-ends.osm` and `bus-route.osm`
are the OSM XML sources of the last two, with their `<bounds>` element; they are not read by the tests.
The Bazel target `//tests/e2e:fixtures` imports each `.osm.pbf` into one network tile, `fixtures/generated/<name>.json`
(`cityloom_streetmodel_builder fixture`), in Bazel's output folder. Every tier of the browser tests depends on it, so the
tiles are made again only when a fixture or the importer changes.

## The photo

`tests/e2e/fixtures/photo.jpg` is the picture `presentation.spec.ts` chooses: our own drawing of a street, so no
third-party content, stored as a phone stores a portrait (1200 × 900 pixels on their side, with EXIF Orientation 6).
`node fixtures/make-photo.mjs`, run from `tests/e2e`, makes it again.

## `fixtures.ts`

`tests/e2e/tests/fixtures.ts` is what every spec imports.

- `PLATEAU_TILE`, `TURBO_TILE` and `OPEN_ENDS_TILE` are the generated tiles, and `tileFrom(file)` answers a request
  for a tile with one.
- Every test fails on a page error or a console error. Errors from `/api/me`, `/api/providers` and `/api/work` are let
  through, and from `/api/me/*` when the test carries the `failing-account-api` annotation.
- Each test gets a fresh browser context, so storage starts empty.
- An automatic fixture serves the Plateau tile as the default metro tile, except with `E2E_ARCHIVE`, where the server
  answers from the archive.
- Storage starts with `cityloom-lang=en` and the first project.

## The fake sign-in provider

The server's `test-provider` feature (`crates/server/cityloom_api/BUILD.bazel`, which gives it to the test library and program, not to what is deployed) adds `src/fake_provider.rs`, an OpenID
provider served by the server itself. Tests choose who signs in with the `fake-login` cookie. The browser tests start
the server with `FAKE_PROVIDER=1`, and `account-server.spec.ts` uses a unique `sub` per test.

## The throwaway Postgres

`just db` starts a container named `cityloom-db` (`postgres:18`) on 127.0.0.1:55432 and prints the
`export DATABASE_URL=…` line to run; `just db-stop` removes it. Each `#[sqlx::test]` makes its own database on it. In
CI, a `postgres:18` service runs for presubmit's Rust integration tests, and for postsubmit's Rust and browser integration jobs.

## A region's places

`crates/server/cityloom_api/tests/data/places/` is a folder as `just places` makes it. Its list holds the Plateau, whose cut
is the Plateau fixture as gzipped OSM XML (the tests of `/api/area` import it), and Westmount, which names a pre-built
city and so has no cut, with another name and what it is near: the editor's gazetteer test reads the list too. The browser tests'
server serves it too (`CITYLOOM_PLACES` in `tests/e2e/playwright.config.ts`), and `sync.spec.ts` makes a project
there. Its `README.md` says how it was made.

## The e2e archive

The Bazel target `//tests/e2e:archive` takes the Plateau's tile as the one metro tile, `0_0`, and packs it with
`cityloom_streetmodel_builder pack` into `plateau.citymodel`. The E2E tier's runner copies the archive into the test's
temporary folder and runs the `e2e` project with `E2E_ARCHIVE=1`; the server unpacks it through `CITYLOOM_AREAS` and
`DATA_ROOT`, both in that folder.
