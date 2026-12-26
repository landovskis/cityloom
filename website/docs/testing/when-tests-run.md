---
title: When tests run
---

# When tests run

This page says what each workflow runs, and what must pass before a merge. The levels they run are in the
[overview](index.md).

## Presubmit

`.github/workflows/presubmit.yml` runs on every pull request, with `RUSTFLAGS=-D warnings`, so a new compiler warning
fails it. A change to documentation alone (`website/**`, `docs/**`, `**/*.md`, `LICENSE*`) runs only its Format job:
`changes` skips the others, and `CI` passes.

Its `changes` job runs `scripts/ci/ci_changes.py`, which decides what runs from the files the pull request changes:

- Whether the Rust jobs run: Unit tests when some crate is affected, the wasm check when a crate built for the browser
  is, the release-server check when the server is. A change to documentation or to a browser spec affects none.
  A version bump alone (the version line of `crates/cityloom_editor/Cargo.toml` and its entry in `Cargo.lock`) is not a
  change to those files.
- Which browser specs its files can affect: the first rule of `scripts/ci/spec-map.json` that matches a file
  decides, by group. A file no rule matches runs every spec.
  A page's own files in `web/` run that page's group and `@cross`, the cross-page specs. What every page loads
  (`app.css`, `boot.js`, `city.js`), the server and `crates/streets/cityloom_streetmodel_builder/**`, which makes the fixtures' tiles, run
  every spec.
- Each chosen spec runs in its tier, and a tier with no chosen spec does not run. There is no E2E job. The UI
  and integration tiers run their smoke tests, whichever of their specs were chosen: the tests tagged `@smoke`, at most
  20 for the UI tier, over two Playwright shards, and 3 for the integration tier. Presubmit is kept under 5 minutes, and
  the UI tier alone takes 50 minutes of test time. Every other test of the two tiers, a new one included, first runs in
  CI after the merge, in postsubmit, and the deploy waits for it. So run `just verify` before a pull request: by
  the same rules, but with every test and all three tiers, it builds the site and runs the specs that the branch's
  changes can affect, uncommitted ones included. `just verify --list` only names them. When `DATABASE_URL` is not set,
  it makes a database for the integration tier and removes it afterwards, which needs Docker. One spec alone is
  `just e2e tests/<name>.spec.ts`.

The jobs are Format, Unit tests, Wasm type-check, Release server has no fake provider, Build for the
browser tests, UI tests, Integration tests and Version bump, and `CI`, which gathers them.

Unit tests, the wasm check and the release-server check build with [Bazel](https://bazel.build), by the commands of
`scripts/ci/bazel.sh`. Bazel builds, and in presubmit tests, only what its cache holds no result for: what the change
touches and what depends on it. A test runs again when something it declares in its `BUILD.bazel` has changed. So a new
crate needs a `BUILD.bazel`, and a new `src/main.rs` with tests or a new `tests/` folder needs its target there: the
`changes` job fails without (`scripts/ci/bazel_complete.py`). The tests are built with Leptos's `--cfg erase_components`,
which compiles the editor's tests in a third of the time. The site is built without it, and so are the tests that
`just test` and the SonarCloud analysis run. Leptos then puts more empty comments (`<!>`) in the HTML, so the tests'
`html` helper removes them.

Presubmit builds the site for the browser tests without link-time optimisation and compresses it at the fastest level,
which saves about a third of that job. Postsubmit builds it as it is deployed and runs every browser test on that build. A fault
that only the optimised build has is therefore found after the merge, before the deploy. The postsubmit job "Cache for
presubmit's browser build" saves the compiled dependencies that presubmit's browser build reuses, which Cargo builds. It
does nothing when they are already saved, and the deploy does not wait for it.

In postsubmit, one job, "Rust tests and checks", runs the same three commands. It runs every test, whatever the cache
holds (`--nocache_test_results`), and it saves the Bazel cache that presubmit restores. A run with no cache, after a new
toolchain image for instance, builds everything and takes much longer. `.github/workflows/bazel.yml`, also run on each push to `main`, checks that the
two build and run the same tests and features, since Cargo still builds what ships; the deploy does not wait for it.

Only runs on main save compiled dependencies, Bazel's and Cargo's; a pull request, its SonarCloud analysis included,
just reuses them. A pull request that changes a dependency therefore compiles it again at each push, which is quicker
than saving it, and its copies would push main's out of the space GitHub gives the repository.

## Postsubmit

`.github/workflows/postsubmit.yml` runs on every push to `main` (but not for a change to documentation alone)
and by hand. It runs
every check and every spec, with the UI tier in six Playwright shards, and the E2E tier through
`scripts/e2e-archive.sh`. It also sets `RUSTFLAGS=-D warnings`, and its runs are never cancelled. Its `All checks` job
fails when a job failed or was cancelled, and the deploy waits for it. The deploy runs on a push to `main` only; a run
by hand never deploys. It is two jobs: `Build for deploy`, then `Deploy to Railway`, which uploads what the first one
built and alone is given the Railway token.

Its `Changes` job decides only whether the push deploys; no check waits for it. It finds the commit `main` last
deployed (`scripts/ci/last_deploy.py`: the newest earlier run whose `Deploy to Railway` succeeded) and diffs the push
from it with `scripts/ci/ci_changes.py --event push`. The deploy runs only when a file the site is built from changed,
by the list `DEPLOY_INPUTS` of `ci_changes.py`: the crates (but their tests and guards), `web/`, `deploy/`, `cities/`,
`regions/`, the manifests, the justfile and the scripts the deploy runs. A merge of CI configuration, or of tests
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

`.github/workflows/docs.yml` runs when a change touches `website/**`, the workflow, the docs image (built by
`landovskis/build`) or `images.yml`. It checks `website/` with Prettier (from `tests/e2e/`), then builds the site in
both languages; a broken link or anchor fails the build. It publishes the site to GitHub Pages from `main`. A change to
`docs/**` or to a `*.md` outside `website/` does not start it.

## Where the jobs run

The build and test jobs of the three workflows above run in the toolchain images of
[`landovskis/build`](https://github.com/landovskis/build). Format, the browser build and the browser tiers use the e2e
image. The unit tests, the wasm check and the release-server check use the Rust image. The documentation build uses the
docs image. Each workflow's first job, `images` (`.github/workflows/images.yml`), calls the reusable workflow of
`landovskis/build` at the commit pinned in `images.yml`, and takes the images' tag from it. The tag is a hash of the
Dockerfiles and bake file of `landovskis/build` and of the versions CityLoom passes: Rust (from `rust-toolchain.toml`),
wasm-bindgen (the `wasm-bindgen` line of `crates/cityloom_editor/Cargo.toml`) and Playwright
(`tests/e2e/package-lock.json`). If GHCR already holds the four images at that tag, the job does nothing. Otherwise it
builds them and pushes them, so a pull request that changes an image is tested on its own images. A pull request from a
fork cannot push. Its run fails when its images are missing, until a maintainer's run has pushed them. The selector, the
version check and the deploys run on the runner itself.

## SonarCloud

`.github/workflows/sonar.yml` runs on pull requests and on `main`, but not for a change to
documentation alone. It runs
`just sonar-reports`: coverage from the host tests (without `cityloom_server`) and Clippy's findings with
`--cap-lints warn`. It has no `-D warnings`.

## What must pass before a merge

- **`CI`**, presubmit's last job. It fails when any job failed or was cancelled, and passes the ones `changes` skipped.
  It is the one check `main` requires: the repository's `Main` ruleset refuses a merge without it, or from a branch that
  is not up to date with `main`, and nobody bypasses it. Presubmit starts for every pull request for that reason: one
  that did not start it could never merge.
- **SonarCloud.** It is not part of `CI`, and GitHub requires it for no merge. The integrate agent
  (`.claude/agents/integrate.md`) waits for the `SonarCloud analysis` check on a batch's integration pull request whenever
  the workflow runs for it (a change beyond documentation), and merges no batch on which it fails. SonarCloud's own
  `SonarCloud Code Analysis` check, its quality gate, is not on every pull request: the integrate agent does not wait for
  one, and when one is listed, its failure stops the batch too. The merge agent (`.claude/agents/merge.md`) still
  requires no open issue and no hotspot on the pull request, and the quality gate `OK`. The gate's other conditions are
  coverage of new code of at least 80 % and duplication of at most 3 %.
- **The version.** The batch that merges a pull request raises the version in `crates/cityloom_editor/Cargo.toml`. A
  change made only of documentation and CI configuration (`CI_CONFIGURATION` in `ci_changes.py`: `.github/**`,
  `scripts/ci/**`, `scripts/check-version.sh`, `.claude/**`) needs no release, and the job is
  skipped. An edit of the description alone starts no run. `scripts/check-version.sh --pull-request` requires:
  - for a branch `integration/*`, a version above the base's;
  - for a branch `dependabot/*`, the base's version, whatever its description says (Dependabot writes no `Release:`
    line; to merge one that touches product code in a batch, a person adds the line first);
  - else, for a pull request whose description has a `Release:` line, the base's version (lines with two different
    levels fail);
  - else, a version above the base's.
- **The Documentation check**, for a change to `website/`. `CI` does not cover it.
- **The merge itself.** The integrate agent (`.claude/agents/integrate.md`) merges pull requests as one batch. It merges
  their approved heads onto a branch `integration/*`, raises the version once, by the highest level they ask for (it
  leaves out one that asks for `major` or conflicts with another of the batch), runs `just test` and
  `just format-check`, and opens one integration pull request into `main`. It merges that one with a merge commit, only
  when every check passed or was skipped (`CI` is always one of them), GitHub says `CLEAN` and
  `main`'s last Postsubmit run succeeded. Just before, it reads each pull request again, and builds the batch again
  without one that has requested changes or a new head. A failing test, format check or CI check merges nothing. The
  deploy agent (`.claude/agents/deploy.md`) then watches the batch's one deploy and checks the live site. In the
  software factory, each pull request's head is approved first: by a person or, for a feature that the factory's product
  owner agent may accept (the conditions are in `.claude/skills/factory-accept/SKILL.md`), by that agent's acceptance of
  it.
- **The factory's gates** (`.claude/factory/gate.py`, described in `.claude/factory/README.md`), for an issue the
  factory builds:
  - `red`: the new tests compile, every new test fails, and every old test passes;
  - `green`: every test passes with `-D warnings`, formatting holds, the version line is the base's, and no test file,
    `#[cfg(test)]` block, check or factory file changed since the red commit;
  - `docs`: only documentation changed, every page has its page in the other language, and the site passes Prettier
    and builds;
  - `tests`, for an issue that asks only for tests of code that already works: only tests changed, the version line is
    the base's, every existing test is as it was, every test passes as for `green`, and each new test fails under at least
    one fault of the code the plan names (mutation: the gate puts each fault in, from `.claude/factory/faults.py` and
    `cargo-mutants`, runs the new tests and takes it back);
  - `faults`: before a plan of that flow is posted, every function, message and declaration its faults name is there
    and yields a fault. It builds nothing;
  - `resolved`, after an agent rebased a pull request that conflicted with `main`: the history kept both sides' tests
    and checks, with no conflict marker and the base's version line. It runs no test: the flow's own gates run next.
