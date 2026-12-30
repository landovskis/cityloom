---
title: When tests run
slug: /testing/when-tests-run
---

# When tests run

This page says what each workflow runs, and what must pass before a merge. The levels they run are in the
[overview](index.md).

## Presubmit

`.github/workflows/presubmit.yml` runs on every pull request, with compiler warnings denied (Bazel's `--config=ci`), so a new
compiler warning fails it. A change to documentation alone (`Documentation/**`, `**/*.md`, `LICENSE*`) runs only its Format job:
`changes` skips the others, and `CI` passes.

Its `changes` job runs `scripts/ci/ci_changes.py`, which decides what runs from the files the pull request changes:

- Whether the Rust jobs run: Unit tests when some crate is affected, Rust integration tests when a crate to be tested has database tests, the wasm check when a crate built for the browser
  is. A change to documentation or to a browser spec affects neither.
  A version bump alone (the `VERSION` line of `version.bzl`) is not a
  change to that file.
- Which browser specs its files can affect: the first rule of `scripts/ci/spec-map.json` that matches a file
  decides, by group. A file no rule matches runs every spec.
  A page's own files in `web/` run that page's group and `@cross`, the cross-page specs. What every page loads
  (`app.css`, `boot.js`, `city.js`), the server and `crates/streets/cityloom_streetmodel_builder/**`, which makes the fixtures' tiles, run
  every spec.
- Each chosen spec runs in its tier, and a tier with no chosen spec does not run. There is no E2E job. The UI
  and integration tiers run their smoke tests, whichever of their specs were chosen: the tests tagged `@smoke`, at most
  20 for the UI tier, and 3 for the integration tier, both in one job, Browser tests. Presubmit is kept under 5 minutes, and
  the UI tier alone takes 50 minutes of test time. Every other test of the two tiers, a new one included, first runs in
  CI after the merge, in postsubmit, and the deploy waits for it. So run `just verify` before a pull request: by
  the same rules, but with every test and all three tiers, it runs the specs that the branch's
  changes can affect, uncommitted ones included. `just verify --list` only names them. When `DATABASE_URL` is not set,
  it makes a database for the integration tier and removes it afterwards, which needs Docker. One spec alone is
  `just e2e tests/<name>.spec.ts`.

The jobs are Format, Unit tests, Rust integration tests, Wasm type-check, Browser tests
and Version bump, and `CI`, which gathers them. Rust integration tests are the tests that take a Postgres (tagged
`resources:postgres:1` in their `BUILD.bazel`); Unit tests are the others, with no database. The job runs only when a
crate to be tested has such a test.

Unit tests and the wasm check build with [Bazel](https://bazel.build), by the commands of
`scripts/ci/bazel.sh`. Bazel builds only what its cache holds no result for. Presubmit builds and tests only the crates whose
files the change touches, not those that depend on them, which postsubmit checks (but a change in a model crate also builds and tests the slice's
crate split from it, which holds tests of it, a change in `cityloom_editor` the guards, `editor/guards`, and `bazel/slices.bzl` or `bazel/registry.bzl`
brings both); any other change in no crate (`MODULE.bazel`, `bazel/`,
`web/`) runs neither, and postsubmit is the first to run them; the browser tests still build the site. Such a file changed beside a crate's takes every crate. A test runs again when something it declares in its `BUILD.bazel` has changed. So a new
crate needs a `BUILD.bazel`, and a new `src/main.rs` with tests or a new `tests/` folder needs its target there, since
without one its tests do not run. The tests are built with Leptos's `--cfg erase_components`,
which compiles the editor's tests in a third of the time. `just test` and the SonarCloud analysis use it too; the site
is built without it. Leptos then puts more empty comments (`<!>`) in the HTML, so the tests'
`html` helper removes them.

Presubmit builds the site for the browser tests without link-time optimisation and compresses it at the fastest level
(`--//bazel:site_quick`). Postsubmit builds it as it is deployed and runs every browser test on that build. A fault
that only the optimised build has is therefore found after the merge, before the deploy. Postsubmit's `Rust tests and checks` job also builds what presubmit's browser tests take
(`scripts/ci/bazel.sh browser`), so that the cache holds it.

In postsubmit, the browser tests are built once, by the job "Build for the browser tests", which saves Bazel's cache for
that run alone. The six UI shards, the integration job and the E2E job restore it and run `bazel test`, with
`--nocache_test_results`. The cache is removed once the tiers passed.

In postsubmit, one job, "Rust tests and checks", runs `scripts/ci/bazel.sh tests`, `wasm` and `browser`. It runs the
tests twice: once as usual, which records their results, then with `--nocache_test_results`, so that every test runs
whatever the cache holds. It saves the Bazel cache that presubmit restores. A run with no cache, after a new toolchain
image for instance, builds everything and takes much longer.

A crate lock in `third_party/` that is not up to date fails any job that builds: `just repin` updates it.

Only runs on main save Bazel's cache; a pull request just reuses it. A pull request
that changes a dependency therefore compiles it again at each push, which is quicker than saving it, and its copies would
push main's out of the space GitHub gives the repository.

## Postsubmit

`.github/workflows/postsubmit.yml` runs on every push to `main` (but not for a change to documentation alone)
and by hand. It runs
every check and every spec, with the UI tier in six Playwright shards. It denies compiler warnings too, and its runs are never cancelled. Its `All checks` job
fails when a job failed or was cancelled, and the deploy waits for it. The deploy runs on a push to `main` only; a run
by hand never deploys. It is two jobs: `Build for deploy`, then `Deploy to Railway`, which uploads what the first one
built and alone is given the Railway token.

Its `Changes` job decides only whether the push deploys; no check waits for it. It finds the commit `main` last
deployed (`scripts/ci/last_deploy.py`: the newest earlier run whose `Deploy to Railway` succeeded) and diffs the push
from it with `scripts/ci/ci_changes.py --event push`. The deploy runs only when a file the site is built from changed,
by the list `DEPLOY_INPUTS` of `ci_changes.py`: the crates (but their tests and guards), `web/`, `deploy/`, `cities/`,
`regions/`, `third_party/`, `version.bzl`, Bazel's files, the justfile and the scripts the deploy runs. A merge of CI configuration, or of tests
in their own files (the specs, `tests.rs`, `crates/*/tests/`), passes every check and skips the deploy. So does a test added inside a
source file: a changed Rust file counts only when it differs outside its `#[cfg(test)]` items (`outside_tests`, which
compares the two sides' tokens without whitespace, comments or those items). A file that scanner cannot read with
confidence (a marked field, argument or match arm, a string that does not end), a new or deleted file, and any other
condition (`cfg(all(test, …))`, the `test-provider` feature) count as changed. A site change whose own run failed is
still in the next push's diff, and goes out with it.
When the last deploy cannot be found, the push deploys. Every file git tracks is in `DEPLOY_INPUTS` or in
`NOT_SERVED`. A pull request that adds a new kind of file
should put it on one side.

## Documentation

`.github/workflows/docs.yml` runs when a change touches `Documentation/site/**`, the workflow, the docs image (built by
`landovskis/build`) or `images.yml`. It builds the site in
both languages (the Format job checks its formatting); a broken link or anchor fails the build. It publishes the site to GitHub Pages from `main`. A change to
`Documentation/**` or to a `*.md` outside `Documentation/site/` does not start it.

## Where the jobs run

The build and test jobs of the three workflows above run in the toolchain images of
[`landovskis/build`](https://github.com/landovskis/build). Format and the browser tests use the e2e
image. The Rust tests and the wasm check use the Rust image. The documentation build uses the
docs image. Each workflow's first job, `images` (`.github/workflows/images.yml`), calls the reusable workflow of
`landovskis/build` at the commit pinned in `images.yml`, and takes the images' tag from it. The tag is a hash of the
Dockerfiles and bake file of `landovskis/build` and of the versions CityLoom passes: Rust (`RUST` of `MODULE.bazel`),
wasm-bindgen (`WASM_BINDGEN` of `MODULE.bazel`) and Playwright
(`pnpm-lock.yaml`). If GHCR already holds the four images at that tag, the job does nothing. Otherwise it
builds them and pushes them, so a pull request that changes an image is tested on its own images. A pull request from a
fork cannot push. Its run fails when its images are missing, until a maintainer's run has pushed them. The selector, the
version check and the deploys run on the runner itself.

## SonarCloud

`.github/workflows/sonar.yml` runs on `main`, after the merge, but not for a change to documentation
alone. It does not run on pull requests. It runs
`just sonar-reports`: coverage from the host tests (without `cityloom_api`, `cityloom_store` and `cityloom_worker`) and Clippy's findings with
lints capped at warnings. It does not deny warnings.

## CodeQL

`.github/workflows/codeql.yml` runs on `main`, after the merge, and once a week. It does not run on pull requests.

## What must pass before a merge

- **`CI`**, presubmit's last job. It fails when any job failed or was cancelled, and passes the ones `changes` skipped.
  It is the one check `main` requires: the repository's `Main` ruleset refuses a merge without it, or from a branch that
  is not up to date with `main`, and nobody bypasses it. Presubmit starts for every pull request for that reason: one
  that did not start it could never merge.
- **The version.** The batch that merges a pull request raises the version in `version.bzl`. A
  change made only of documentation and CI configuration (`CI_CONFIGURATION` in `ci_changes.py`: `.github/**`,
  `scripts/ci/**`, `scripts/check-version.sh`, `.claude/**`) needs no release, and the job is
  skipped. An edit of the description alone starts no run. `scripts/check-version.sh --pull-request` requires:
  - for a branch `integration/*`, a version above the base's;
  - for a branch `dependabot/*` or `renovate/*`, the base's version, whatever its description says (neither writes a
    `Release:` line; to merge one that touches product code in a batch, a person adds the line first);
  - else, for a pull request whose description has a `Release:` line, the base's version (lines with two different
    levels fail);
  - else, a version above the base's.
- **The Documentation check**, for a change to `Documentation/site/`. `CI` does not cover it.
- **The merge itself.** The integrate agent (`.claude/agents/integrate.md`) merges pull requests as one batch. It merges
  their approved heads onto a branch `integration/*`, raises the version once, by the highest level they ask for (it
  leaves out one that asks for `major` or conflicts with another of the batch), runs `just test` and
  `just check-format`, and opens one integration pull request into `main`. It merges that one with a merge commit, only
  when every check passed or was skipped (`CI` is always one of them), GitHub says `CLEAN` and
  `main`'s last Postsubmit run succeeded. Just before, it reads each pull request again, and builds the batch again
  without one that has requested changes or a new head. A failing test, format check or CI check merges nothing. The
  deploy agent (`.claude/agents/deploy.md`) then watches the batch's one deploy and checks the live site.
