# Design: the design review report is made by the worker

Date: 2026-12-29. Status: draft, not approved.

## Intent

All of the logic that makes the design review report moves out of the browser and into `cityloom_worker`. The browser
asks for a report, waits and downloads the PDF. The person asking sees the same report as today.

The user asked for the move and chose the worker and the crate split. They did not say what they want to gain from it,
so this design does not claim a goal such as a smaller download.

## Goals

- `cityloom_worker` builds `ReportData` and the PDF. No report logic and no PDF writer in the wasm the site serves.
- The server's programs link no UI framework and no browser crate (no Leptos, `web-sys`, `js-sys`, `wasm-bindgen`).
- The report's content is the same as the browser's for the same documents, in English and fr-CA, both unit systems.
- A signed-out person can still get a report.

## Non-goals

Changing the report's content or layout; keeping reports in an account; a report link to share; a report without the
map open; moving presentation, or any other logic, to the server.

## Anti-goals

- A report that differs from what the map shows (a second reading of the streets, different data, different rules).
- A person's design kept on the server longer than it takes to hand them the PDF, or readable in the database, in
  logs or in Temporal's history.
- The worker holding a key that opens account data.

## Accepted consequences

- A report needs the server: none offline, and none on a server without its database, Temporal or the worker.
- A signed-out person's design reaches the server for the first time. The page says so where the report is asked for,
  in both languages.

## Approaches

1. **The worker links the existing crates.** Least work, but needs an exception to the crate rules and puts Leptos in
   the worker.
2. **Browser-free model crates, then the worker uses them (chosen by the user).** Most refactoring; leaves a clean line
   between what runs anywhere and what needs a browser.
3. **The browser works out `ReportData`, the worker only renders the PDF.** Small, but the logic stays in the browser.

## How it works

### The request

The browser sends what the report is made from, as it has it, gzipped:

- the stored documents the city is opened from: the area's kept street network, the edits, the area rules and the
  standards profile, each under its storage key, as text;
- the area (name and position), the language, the units and the region;
- the transit routes the map's network checks were given.

The worker puts the documents in an in-memory `Storage` and opens the city with the same code the map uses. So the
worker never fetches tiles, and reads exactly the streets the person sees. The request is capped (the builder sizes the
cap from the largest area the app allows) and is refused above it.

### API (`cityloom_api`)

- `POST /api/report` (Origin-checked, no sign-in, rate-limited): keeps the request, starts the workflow, answers `202`
  with a random token.
- `GET /api/report` with the token in a `Report-Token` header (never in a path or query): pending, failed, or the PDF.
- Without a database, a `REPORT_KEY` or Temporal: `503`.
- The token is handled as a share token is: never stored or logged, the row found by its hash.

### Storage and privacy

- A new table (migration) holds the request and then the PDF, both sealed with `REPORT_KEY`, a key of their own that the
  API and the worker hold. It opens nothing else.
- The request is deleted when the report is built or has failed. The PDF is deleted once downloaded, and after one hour
  in any case (the worker's purge).
- Temporal is given the job's id only.
- Logs hold no design content, area position or token.

### Worker

- One Temporal workflow per report with one activity: read, build, write the PDF, keep it. A few attempts, a time limit,
  and a limit on reports built at once.
- The standards profile in force and some city caches are per thread: a report is built from start to end on one
  blocking thread, which activates its profile before anything else.
- A document that cannot be read, or is from a newer version, fails the job; the browser says the report failed.

### Browser

The `reporting` plugin keeps its menu item and notices. It collects the request, posts it, polls, and saves the PDF
under the same file name. It says that the report is being made, and keeps today's "report failed" notice. A request
made while one is under way is ignored, as today.

### Crates

A browser-free crate is split from each crate the report needs. Each holds that slice's model and the pure functions
the report uses (figure drawing included), with its words; the slice's crate keeps views, view-models and browser code,
and re-exports the model so that its users change little.

- From `cityloom_shared`: the kernel (ports, words, catalogue, claims, sources, units, diagrams).
- From `sync`, `standards`, `street`, `junction`, `city`, `restriction` and `map`: their models.
- From `reporting`: the report builder.
- `cityloom_i18n` and `cityloom_cyclemodel`-style data crates that are already browser-free stay as they are, except
  that `cityloom_i18n` takes its signal from `reactive_graph`, which needs no browser, instead of `leptos`.
- The map's assembly of the report's input (today `MapVm::with_report_input`) moves into the model crate, so the map and
  the worker call the same function.

`bazel/slices.bzl` and the guards learn the new crates: a model crate depends only on model crates, and a guard fails a
server program that reaches Leptos or a browser crate.

### A page and a worker of different builds (open: the user's call)

A tab left open, or a page from the offline cache, can ask a newer worker for a report, which would then follow rules,
thresholds or words the map on screen does not. Proposed: the request names the page's build, the API refuses another
one (`409`), and the page asks the person to reload, in both languages. `VERSION` alone is too coarse, since a merge can
ship without raising it: the identifier is a hash of the build. The other choice is to accept the difference, and to
say so under the anti-goals.

## Delivery, in three pull requests

1. **Split the crates.** No behaviour change. Done when a native program outside the editor can open a city from stored
   documents and build the same `ReportData` as the map (a test).
2. **Server side.** Table, API, workflow, purge, deploy variables, local development (`just` runs Temporal), end-to-end
   test of the API and worker. The browser is unchanged.
3. **Switch the browser over** and remove its report builder and `cityloom_report_pdf` from the site. Documentation,
   feature list, browser specs, the privacy sentence.

Between 2 and 3 the deployed site needs, set up by hand by the maintainer: `REPORT_KEY` on the API and the worker,
the Temporal server's address on **both** (the API starts the workflows), the `cityloom-temporal` service running, and
its namespace, which `deploy/temporal/start.sh` does not create today: pull request 2 makes it create it.

## Constraints

The project's rules (`CLAUDE.md`): test first, both languages, no wording in models, the crate and dependency guards,
`just verify` before each pull request.

## Left to the builder

Crate names, the size cap, attempt and time limits, how often the browser polls, and the shape of the table.
