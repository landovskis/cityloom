---
name: factory-evidence
description: Use when a CityLoom issue's branch in the software factory has passed review and needs its evidence captured and its pull request opened, or when an open factory PR must be prepared again (a head that moved, a build after a rejection) before the product owner or a person takes it.
---

# Factory evidence: proof that it works, and the pull request

Captures the evidence for one reviewed CityLoom branch, has the `evidence-check` agent hold it against the plan, publishes it, opens the pull request as the App (or updates the open one), has the `merge` agent bring it up to date and `factory-accept` say whether the product owner accepts it. Read `.claude/factory/README.md` first. Below, `$F` is `$CLAUDE_PROJECT_DIR/.claude/factory`, and `run`, `evidence`, `github.*` and `rounds.evidence` come from `python3 "$F/factory.py" config`.

## 1. Capture

The head must be the one the latest `**Factory · review <k>: pass**` record names (the newest by `createdAt`: `k` repeats, so a higher one is not later); otherwise go back to `factory-review`. The one exception is step 5 capturing again a head that moved after that pass without owing a review (README, **Where an issue is**, step 3; `factory-review`, **When a resolution review is owed**): it is captured as it stands. Write every capture to a new scratch folder outside the worktree, numbered in order, each with a caption saying the action and the result seen:

1. **Red**: the `**Factory · red**` record's gate report, as a text file: the new tests, each failing. A rejection round may have added another red record: capture each one's report.
2. **Green**: the `**Factory · green**` record's gate report for the head, as a text file: every test passing. When the change has new Rust tests, add `cargo test <each new test>` run at the head, its output as a text file.
3. **The app**: what the plan's `## Change` says a person sees, exercised as the triage's `howToExercise` says, by `run`, captured as `evidence` says: for a browser behaviour, run its spec (`E2E_PORT=<port> just e2e tests/<spec>.spec.ts`, the issue's port: README, **Side by side**) and keep its screenshots and trace, or drive the page and take screenshots of each step and its result. A change with nothing to see (server, model) is evidenced by its tests' output alone, and the PR says so.

**The tests flow** (README, **Three flows**) has no red report and nothing new to see in the app: what it proves is that each new test passes and can fail. Its steps are:

1. **The gate**: the `**Factory · tests**` record's full report for the head, as a text file: each new test, the faults it caught, and the faults no new test caught.
2. **The tests at the head**, each new test's own output: for a Rust test, `cargo test <its name> -- --exact` in `<wt>`, as a text file; for a browser test, `E2E_PORT=<port> npx playwright test tests/<spec>.spec.ts:<line> --trace on` from `<wt>/tests/e2e`, keeping its output and the screenshots its trace holds (`npx playwright show-trace` is not needed: unzip the trace and keep its screenshots), as files.

**The docs flow** has no red and no green report. Its steps are:

1. **The gate**: the `**Factory · docs**` record's gate report for the head, as a text file: the pages changed, nothing else, and the site built.
2. **The pages**, as a reader sees them: in `<wt>`, `just docs-build`, then serve the build on the issue's port, since other issues may be serving theirs (`cd website && npx docusaurus serve --no-open --port <port>`), and for each page of the site the branch adds or changes, a full-page screenshot in English and in fr-CA (`cd tests/e2e && npx playwright screenshot --full-page http://localhost:<port>/cityloom/<page> <file>`, and `.../cityloom/fr-CA/<page>`), one capture per page and language; stop the server after. A changed file outside the site (`docs/`, a `CLAUDE.md`, a README) is evidenced by its text at the head, as a file.

## 2. Check

Dispatch the `evidence-check` agent with the key, title, description, the flow, the plan's `## Change` and the ordered steps with their local paths. Do not judge the evidence yourself. `gaps`: capture what is missing, or, if the change itself is short of a behaviour, send the gaps to `factory-build` step 3 (docs flow: step D1) as findings; then capture and check again, at most `rounds.evidence` rounds, then hand back with the gaps. Rejected evidence is never published.

## 3. Publish

As the App (README, **Acting on GitHub as the App**), add the files under `clm-<n>/<head sha>/` of the branch `github.evidenceBranch`, never the PR's branch, in a scratch worktree of that branch:

```sh
git -C <main checkout> fetch -q origin <evidenceBranch> || true
git -C <main checkout> worktree add <scratch>/evidence origin/<evidenceBranch>     # or, the first time: --detach, then checkout --orphan <evidenceBranch> and rm -rf .
# copy the files, then:
git -C <scratch>/evidence add clm-<n> && git -C <scratch>/evidence commit -m "Evidence for CLM-<n> at <head>"
git -C <scratch>/evidence push origin HEAD:<evidenceBranch>      # rejected: fetch, rebase onto origin/<evidenceBranch>, push again, up to five times
git -C <main checkout> worktree remove --force <scratch>/evidence
```

A file's link is `https://github.com/<github.repo>/raw/<evidenceBranch>/clm-<n>/<head>/<file>`.

## 4. The pull request

**One PR per branch.** First look for it (`gh pr list --repo <github.repo> --head <gitBranchName> --state open --json number,url`). When the branch already has an open factory PR (a build after a rejection or a review's findings, a conflict resolution, or a head that moved), update it and never open a second: read its body (`gh pr view <pr> --repo <github.repo> --json body`), write the body below again for the current head, with this head's Proof, keeping any `### Product owner` block under `## Reviewers` exactly as it is (only `factory-accept` writes or removes it), and `gh pr edit <pr> --repo <github.repo> --body-file <file>` as the App (with `--title` when the open PR's title is not in the form below). Post no second `**Factory · PR**` record; post it if there is none.

Otherwise open it as the App from the issue's branch, against `github.base`, titled `<what it does> (CLM-<n>)`, with no version (a tests-flow PR saying what its tests check; docs flow: `<what it documents> (CLM-<n>)`), with this body:

```
Part of CLM-<n>: <issue title>

Release: <level>

## Behavior
One line per line of the plan's Change.

## Proof
For each behaviour, its evidence steps: the step's number and caption, then the capture (an image, or the text in a code block with a link to its file). The red report shows each new test failing and the green report the same test passing: say so, test by test. Docs flow: the docs gate's report, then each page in English and fr-CA. Tests flow: a table of each new test and one fault it caught (from the gate's report), then the gate's report and each test's own output at the head; and under Unknowns, the faults no new test caught and the issues filed for bugs the tests found.

## Risk
- Surface: what the diff touches (the pages, the stored data and its version, the server, the build).
- Level: low, ordinary or high, judged from the diff.

## Unknowns
What was not checked and why, and the reviewer's testNotes. If nothing: "no unknowns identified within the checks performed".

## Rollback plan
- How to roll back: `git revert -m 1 <the PR's merge commit>`, the commit `Merge #<this PR's number> (CLM-<n>)` of the batch that merges it (and anything stored data needs). A PR being opened has no number yet: write `Merge #<PR number> (CLM-<n>)`.
- When to roll back: what, seen on the live site, would force it.

## Out of scope for this PR
The plan's Out of scope.

## Reviewers
- Intent and code: a person who approves, or, for a feature `factory-accept` finds eligible, the product owner agent, whose acceptance takes the place of that approval (its `### Product owner` block, when there is one). Built by the software factory: test-writer, implement, reviewer and evidence-check agents; the red and green gates passed. (Docs flow: writer, reviewer and evidence-check agents; the docs gate passed. Tests flow: test-writer, reviewer and evidence-check agents; the tests gate passed, each new test catching a fault.)
```

ending with the attribution lines the session gives for pull requests.

**The `Release:` line** is on a line of its own, exactly `Release: <level>`, and is the only one. It is what CI and the merge loop read; the PR never raises the version itself. A new PR's level: docs flow `none`; tests flow `patch`; code flow, the level of the plan's `## Release` (a plan posted before that heading names it under `## Version`). An open PR's body keeps the level of its `Release:` line. One with no such line takes what this prints, its body being the open one, `<head>` its head now on GitHub: `python3 "$F/batch.py" level --repo "$CLAUDE_PROJECT_DIR" --base origin/<github.base> --head <head> --body-file <file>`. Exit 0: that level (`major`: hand back). Exit 1: a new PR's level, as above. Anything else: hand back with the output. A PR is opened with its line; an edit of the description starts no CI.

Then post `**Factory · PR** <url>` on the issue. The issue stays in `linear.states.working` until step 5 is done: its state is what tells the merge loop the PR is its (README, **Four loops**).

## 5. Prepare it, then the product owner

**First, what comes before.** README **Where an issue is**, step 3, decides whether the open PR is this step's. A rejection whose findings are not built, review findings at the head, or a review the branch owes (a resolution review among them: `factory-review`, **When a resolution review is owed**, asked here of the PR's head), goes where it says: never to the `merge` agent, a capture or `factory-accept` first. This holds after a rebase too. Otherwise a PR that `factory-implement`'s **trial merge** shows in conflict goes to `factory-build`, **Resolving a conflict**, never to the `merge` agent or `factory-accept`.

Dispatch the `merge` agent with the PR's number, `<wt>` and the issue's `E2E_PORT` (README, **Side by side**), in the background: it brings the PR up to date with `main`, fixes failing checks on the branch, and hands it back green and `CLEAN`; it never merges. On a STOP from the merge agent, run `factory-implement`'s **trial merge** again: a conflict (`main` moved meanwhile) goes to `factory-build`, **Resolving a conflict**; no conflict is a hand-back, quoting its report; anything else leaves the issue for the next pass, reporting both. Once it has handed the PR back green and `CLEAN`, make these hold, in order, whether this run's agent moved the head or an earlier, stopped run did:

1. **A green record names the head** (docs flow: a `docs` record; tests flow: a `tests` record). If none does, run the green gate on it (`factory-build` step 4, which posts a new green record and pushes nothing new; docs flow: the docs gate, step D2; tests flow: the tests gate, step T2, with `--proved <sha>`, the sha of the last `**Factory · tests**` record, which keeps that proof when the rebase changed nothing it rests on and runs the faults again otherwise). The new green record carries the earlier one's `Fixes rejection:` lines by `factory-build`, **The `Fixes rejection:` lines**.
2. **The evidence is the head's**: published under `clm-<n>/<head sha>/` and linked from the PR's body. If not, capture, check and publish again (steps 1 to 3), then update the PR (step 4).
3. **Run `factory-accept`** on the PR. It decides what follows and moves the issue itself: to `linear.states.review` when the product owner accepts the PR, defers it or may not judge it; or it keeps it in `linear.states.working` and sends a rejection, or the findings of a review it ran, back to `factory-build`; or it hands back. Do not move the issue yourself, before or after, and post none of its records. One judgment of an issue at a time: while one runs, run nothing else for that issue.

If `factory-accept` stops at its step 0, having done nothing: where time or this step's next run clears the cause (a check still running, or `main` moved again so the PR is no longer `CLEAN`), leave the issue where it is for the next pass. Anything else (the heads differ, a check failed after the agent reported it ready, a record or evidence still missing after the two points above) is a hand-back, quoting what `factory-accept` reported.

Once the issue is in `linear.states.review`, the merge loop (`factory-merge`) owns the PR: it merges it once the product owner's acceptance of its head holds or a person approves that head. If the PR then conflicts with `main` or a check goes red, approved or not, or it is `DIRTY` with neither approval, the merge loop moves the issue back to `linear.states.working` and the implement loop places it again (`factory-implement` section 2; README, **Where an issue is**, step 3). Falling behind `main` alone sends nothing back.

**Hand-back**: `labels.needsReview`, `**Factory · handed back** (evidence)` with the gaps or the merge agent's report.

## Report

The evidence steps and the check's verdict, the published links, the PR's URL, the merge agent's report, what `factory-accept` reported (when it ran), and every command run.
