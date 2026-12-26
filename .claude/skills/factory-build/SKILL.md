---
name: factory-build
description: Use when the software factory has a planned CityLoom issue and its worktree and must turn the plan into tests and code - the test-writer's red commit, the red gate, the implementer, the green gate and the push - or, for a documentation issue, into pages - the writer, the docs gate and the push - or, for an issue that asks only for tests, into tests proved by faults - the test-writer, the tests gate and the push - or when the review sends findings back to the implementer, the writer or the test-writer, or the product owner rejects a feature, or when the issue's open pull request conflicts with main.
---

# Factory build: tests first, then the code, each through its gate

Takes one planned CityLoom issue from its plan to a green branch on `origin`. The tests are written first by the `test-writer`, who never sees an implementation; the code by the `implement` agent, who may not change a test. A script decides each hand-over: `gate.py red` and `gate.py green`. Read `.claude/factory/README.md` first. Below, `$F` is `$CLAUDE_PROJECT_DIR/.claude/factory`, `<wt>` the issue's worktree, and every round limit is `rounds.*` of `python3 "$F/factory.py" config`.

The flow is the `Flow:` line of the issue's `**Factory · triage: feasible**` record (none: `code`; README, **Three flows**). The steps 1 to 4 below are the code flow's; an issue of the docs flow goes to **The docs flow** instead, and one of the tests flow to **The tests flow**. An open PR that conflicts with `main`, in any flow, goes to **Resolving a conflict**.

Run the gates from the main checkout's copy of `gate.py` (`$F`), never from the worktree's: the worktree is what is judged. They need the database: `just db` prints the `DATABASE_URL` to export. The base is the commit the branch started from: `BASE=$(git -C <wt> merge-base HEAD origin/main)`. Other issues build beside this one (README, **Side by side**): run every gate with the issue's port, `E2E_PORT=$((20000 + <n>))`, in the environment, and give that port to every agent you dispatch for it.

## 1. The red commit

This step and step 2 are skipped in a round with findings (but see **A rejection round**). Skip to step 3 when a `**Factory · red**` record's sha is in `<wt>`'s history (`git -C <wt> merge-base --is-ancestor <sha> HEAD`). When `<wt>` already has commits after `BASE` but no such record (the line stopped mid-station), go to step 2 with them.

Dispatch the `test-writer` agent with `<wt>`, the issue's key, title, description and comments, and the `**Factory · plan**` record's plan. Do not write tests yourself. It returns `{ red, tests, stubs, notes }`, or `{ question }`: hand the question back (below).

## 2. The red gate

```sh
python3 "$F/gate.py" red --repo <wt> --base "$BASE"
```

- `PASS`: post `**Factory · red** \`<HEAD sha>\``, then the gate's report in a code block and the test-writer's `notes`. Go on.
- `FAIL`: dispatch the `test-writer` again with the gate's problems, quoted, and gate again; at most `rounds.red` rounds in all, then hand back with the last report.
- `REFUSED` (a dirty worktree, no database, HEAD not after the base): fix what it names if it is the environment (start the database), otherwise hand back with it.

## 3. The implementer

Skip to step 4 when a `**Factory · green**` record names `<wt>`'s HEAD, unless this round brings findings (the review's, the evidence check's gaps, or the product owner's rejection: **A rejection round**): a round with findings always dispatches, whatever record names the head.

Dispatch the `implement` agent with `<wt>`, the issue's key, title, description and comments, the plan, the red record's sha and its gate report, and on a later round the green gate's problems or the findings of the round (the `factory-review` skill sends you back here with the review's, `factory-accept` with the product owner's). Do not write the code yourself. The guard of `.claude/settings.json` refuses its edits to the tests; it may still try, and the green gate catches whatever got through.

It returns `{ head, commits, checks, notes }`, or `{ dispute }`: a test it believes is wrong, or a dependency between slices the plan did not name, which the dependency guard refuses. A dispute is handed back, quoting it whole: a person decides whether the test or the implementer is right, and changes the test (or the guard's table) in `<wt>` if it is the test (a new commit with the `Factory-Red` trailer, then a new red record by hand or by running step 2).

## 4. The green gate

```sh
python3 "$F/gate.py" green --repo <wt> --base "$BASE" --red <red sha>
```

`<red sha>` is the latest red record's sha while it is in `<wt>`'s history. After a rebase (the `merge` agent brings the PR up to date with `main`, or **Resolving a conflict**) the red commit has a new sha: it is then the last commit of the branch carrying the trailer, `git -C <wt> log -1 --format=%H --grep '^Factory-Red: CLM-<n>$' "$BASE"..HEAD`; say so in the green record. No such commit means the history lost the red commit: hand back.

- `PASS`: push the branch as the App (README, **Acting on GitHub as the App**): `git -C <wt> push -u origin HEAD` with the App's credential helper. The red commit goes up with the green ones, so the branch shows the tests failing and then passing. Then post `**Factory · green** \`<HEAD sha>\``, directly under it the record's `Fixes rejection:` lines if it has any (below), then the gate's report and the implementer's `notes`. The issue goes on to `factory-review`. (When `factory-evidence` step 5 runs this gate again on a head that moved, the issue goes on as that step says.)
- `FAIL`: back to step 3 with the gate's problems, quoted; at most `rounds.green` rounds in all, then hand back with the last report. A problem that says a test or a guarded file changed since the red commit is never fixed by the implementer changing it back by hand: send it back, and if it comes again, hand back.
- `REFUSED`: as for the red gate. A red commit not in the history means the history was rewritten: hand back.

A push that git rejects (someone else pushed to the branch) is a hand-back: never force-push. (The one force-push of this skill is **Resolving a conflict**'s, after its own rebase.)

## The `Fixes rejection:` lines

They are what lets the product owner judge a rejected feature again (`factory-accept` step 4), so they are written by these rules alone. They are the lines of a `**Factory · green**` record directly under its header, before anything else, each exactly `Fixes rejection: <k>`. Only lines there count: the same text anywhere else in a record (the gate's report, anyone's notes) is not one.

- **Added** in one case: on the green record of a rejection round (below) in which the implementer made new commits for rejection `<k>`'s findings.
- **Carried**: once written, a line is on every later green record of the branch, whoever posts it: after a later build round (this skill), or after the gate runs again on a rebased head (this skill, **Resolving a conflict** included, or `factory-evidence` step 5). Copy every such line from the newest green record before the new one that counts (`factory-triage`, **Whose records count**), as long as the branch keeps the fix commits: they are still in it, rebased or built upon. A history that dropped one, or one where you cannot tell, gets none.
- **Never otherwise**: not from your reading of the diff, and not added to a record afterwards. A newer rejection needs a line of its own `<k>`: an earlier line says nothing about it.

## A rejection round

The product owner rejected the feature (`**Factory · rejected <k>**`). `factory-accept` step 9 sends you here, or README **Where an issue is**, step 3, does in a later pass. The PR is open and its issue stays in `linear.states.working`. The round's input is the `findings` of the newest `rejected` record that counts (criterion, what was observed, the steps; nothing else of that verdict), given as findings and as rejection `<k>`'s. If they cannot be read, build nothing: run `factory-accept`, which defers (its step 0).

- **A finding that needs a new test** (a behaviour a test of the repository can check, and none does): the implementer may not write it, so the `test-writer` goes first. Where a red record already says it is for rejection `<k>` and its commit is in the branch (its sha, or after a rebase the trailer), that is done: go to step 3. Take `START`, the sha of the newest green record that counts: the last head the gates passed, never the worktree's HEAD, so that test commits a failed or stopped red gate left count as new, not as old tests, when it runs again. It must be `HEAD` or an ancestor of it; otherwise hand back. Dispatch it with what step 1 gives it, the findings, and that this is a rejection round: the branch already holds the change; it adds failing tests for these findings alone, as a new commit with the `Factory-Red` trailer, and changes no existing test. Then run step 2's gate with `--base "$START"`, not `"$BASE"` (the earlier tests pass by now). On `PASS`, post a new red record, saying it is for rejection `<k>`, and go to step 3 with its sha. Its `FAIL`, `REFUSED` and `question` are as in steps 1 and 2.
- **A finding against an existing test or the plan** (a test asserts what was rejected, or the fix needs a dependency or a behaviour the plan does not allow): that is the implementer's dispute (step 3), and a hand-back. A person changes the test or posts a new plan. A person who holds that the finding is wrong takes the PR over instead, with a comment that begins `**Factory · deferred**`; say both in the hand-back.
- Otherwise go to step 3.

Steps 3 and 4 run with their own rounds. The implementer **made new commits for the findings** when this round's green gate passes and commits it made in this round, after its first dispatch, are in the branch: the green record then adds `Fixes rejection: <k>` (above). A test-writer's commit or the merge agent's is not the implementer's.

When the implementer ends the round with no new commit (and no dispute), post no green record and never write the line:

- the worktree's HEAD is the PR's head (`gh pr view <pr> --repo <github.repo> --json headRefOid`): run `factory-accept`, saying the build for rejection `<k>` ended with no new commit. It defers the PR to the person (its step 0);
- otherwise the branch holds commits the PR does not (a red commit, or what a stopped run left): hand back, naming them. A person decides what becomes of them, or takes the PR over with a `**Factory · deferred**` comment.

## The docs flow

Its build is one agent and one gate. In a round with findings, always start at step D1. Otherwise, skip to step D2 when `<wt>` already has commits after `BASE` and no `**Factory · docs**` record names its HEAD (the line stopped mid-station); skip the station when one does.

**D1. The writer.** Dispatch the `writer` agent with `<wt>`, the issue's key, title, description and comments, the `**Factory · plan**` record's plan, and on a later round the docs gate's problems or the findings of the round (the `factory-review` skill sends you back here with them). Do not write the pages yourself. It returns `{ head, commits, pages, checks, notes }`, or `{ question }`: hand the question back (below).

**D2. The docs gate.** It needs no database.

```sh
python3 "$F/gate.py" docs --repo <wt> --base "$BASE"
```

- `PASS`: push the branch as the App (README, **Acting on GitHub as the App**): `git -C <wt> push -u origin HEAD` with the App's credential helper. Then post `**Factory · docs** \`<HEAD sha>\``, the gate's report in a code block and the writer's `notes`. The issue goes on to `factory-review`.
- `FAIL`: back to D1 with the gate's problems, quoted; at most `rounds.green` rounds in all, then hand back with the last report. A problem that names a file that is not documentation, or a guarded one, is never fixed by you: send it back, and if it comes again, hand back.
- `REFUSED`: as for the red gate (a site not set up: `npm ci` in `tests/e2e/` and `just setup-docs` in `<wt>`, then gate again).

A push that git rejects is a hand-back: never force-push.

## The tests flow

Its build is one agent and one gate, and no implementer: the code already works. The plan is the latest `**Factory · plan**` record; write it to a scratch file outside the worktree, `<plan file>`, for the gate, which reads its `## Faults`. In a round with findings, always start at step T1. Otherwise, skip to step T2 when `<wt>` already has commits after `BASE` and no `**Factory · tests**` record names its HEAD; skip the station when one does.

**T1. The test-writer.** Dispatch the `test-writer` agent with `<wt>`, the flow (`tests`), the issue's key, title, description and comments, the plan, the port, and on a later round the tests gate's brief report (never the full one: the test-writer does not see the faults) or the review's findings. It returns `{ head, tests, bugs, notes }`, or `{ question }`: hand the question back (below).

Each of `bugs` is a test that fails on today's code, which the test-writer left out: the code has a bug. File each as a new issue in Linear (`save_issue`: `linear.team`, state `Triage`, `relatedTo` this issue, a title saying what is wrong, and a description with the test's name and code and its failure, quoted), and keep their keys for the tests record and the PR's Unknowns. If `tests` is empty, nothing is left to prove: hand back, naming the issues filed.

**T2. The tests gate.** It needs the database and the main checkout's `cargo-mutants` (README, **Three flows**).

```sh
python3 "$F/gate.py" tests --repo <wt> --base "$BASE" --faults <plan file> --brief --report <scratch>/clm-<n>/tests-r<round>-<short head>.report
```

It prints the brief report, for the test-writer, and writes the full one, for everyone else. Make `<scratch>/clm-<n>/` first (the gate does not), and never write over a report: add `-2`, `-3` to the name. It takes minutes: a build of the tests, then a rebuild and a run for each fault.

- `PASS`: push the branch as the App (README, **Acting on GitHub as the App**): `git -C <wt> push -u origin HEAD` with the App's credential helper. Then post `**Factory · tests** \`<HEAD sha>\``, the full report in a code block, the test-writer's `notes` and the issues filed from its `bugs`. The issue goes on to `factory-review`.
- `FAIL`, every problem but a test that catches nothing: back to T1 with the brief report's problems, quoted.
- `FAIL` because a new test catches none of the faults run: back to T1 once, with the brief report. If the same tests still catch nothing, send the planner (`factory-plan`'s `planner` agent) the plan and the full report, never a test's source: it may replace `## Faults` once. Check its reply as `factory-plan` step 3 does (`gate.py faults` included), post it as a new `**Factory · plan**` record saying the faults were revised, write it to `<plan file>`, and run the gate again; a `QUESTION:` from it is a hand-back. A test that still catches nothing after that, or one that caught nothing because the limit left faults out (the full report's `left out by the limit`), is a hand-back with the full report.
- These rounds, and every other `FAIL`, count in `rounds.green`; past it, hand back with the full report.
- `REFUSED`: as for the red gate. `cargo-mutants` missing: hand back with `labels.needsSetup` and the command the gate gives. A note left by a gate that was stopped while it held a fault: do what the refusal says (put the named file back with `git -C <wt> checkout -- <file>`, `just build` in `<wt>`, delete the note), then run the gate again.

A push that git rejects is a hand-back: never force-push.

## Resolving a conflict

For an open factory PR whose issue is in `linear.states.working` and that the trial merge shows in conflict with `origin/<github.base>` (`factory-implement`, **The trial merge**), approved or not, in every flow. The `resolve` agent rebases the branch; the gates judge from history what it did, never its reply; the reviewer reads the new head; and the PR needs a person's approval: its head moved, and the product owner may not accept a head that got past a conflict (`factory-accept` step 2). Below, `<pr>` is the PR, `<branch>` its branch (`gh pr view <pr> --repo <github.repo> --json headRefName --jq .headRefName`), and `<red'>` a rewritten red commit.

### Restoring the old head

Wherever **restore** is said below. It sets the rewritten commits aside under a name of their own and makes the branch again at `<old>`, so nothing is lost. When `test -d "$(git -C <wt> rev-parse --git-path rebase-merge)" || test -d "$(git -C <wt> rev-parse --git-path rebase-apply)"` exits 0, first `git -C <wt> rebase --abort`. Then `git -C <wt> status --porcelain --untracked-files=all` must print nothing: otherwise hand back, leaving the worktree as it is. Then, when `git -C <wt> rev-parse --abbrev-ref HEAD` prints `HEAD`, `git -C <wt> checkout -q <branch>`. When `git -C <wt> rev-parse HEAD` prints `<old>`, it is restored. Otherwise, these three, in order (`<short>` is `git -C <wt> rev-parse --short HEAD`; a name already taken gets `-2`, `-3`):

```sh
git -C <wt> branch -m <branch> resolve-set-aside/clm-<n>-<short>
git -C <wt> checkout -q --no-track -b <branch> <old>
git -C <wt> branch -q --set-upstream-to=origin/<branch> <branch>
```

A run stopped between the first and the second leaves `HEAD` on a `resolve-set-aside/` branch with no `<branch>`: run the last two. A command that fails or is refused is a hand-back with its output: never try another command or form that does the same thing.

### R1. The worktree, the old head and the new base

1. When one of the two rebase folders above exists, `git -C <wt> rebase --abort`.
2. `git -C <wt> rev-parse --abbrev-ref HEAD` prints `<branch>`. `HEAD` (a stopped run left it detached): `git -C <wt> checkout -q <branch>`. A `resolve-set-aside/` name: finish the restore above, once `<old>` is read (item 4). Any other name: hand back.
3. `git -C <wt> status --porcelain --untracked-files=all` prints nothing; otherwise hand back, discarding nothing.
4. `git -C "$CLAUDE_PROJECT_DIR" fetch -q origin`, then `git -C "$CLAUDE_PROJECT_DIR" fetch -q origin refs/pull/<pr>/head`. **`<old>`** is the PR's head, read now, before any agent is dispatched: `gh pr view <pr> --repo <github.repo> --json headRefOid --jq .headRefOid`. **`<new>`**, the new base, is `git -C <wt> rev-parse origin/<github.base>`. Keep both for the whole resolution: never take either from the agent, and never read them again.
5. The worktree's `HEAD` is `<old>`. When it is not: `git -C <wt> merge-base --is-ancestor <old> HEAD` exit 0 (commits the PR does not have), or `git -C <wt> merge-base --is-ancestor HEAD <old>` exit 0 (someone else pushed to the branch): hand back, naming the commits. Both exit 1 (a rewrite a stopped run left): **restore**.
6. The conflict is still there: `python3 "$F/batch.py" conflicts --repo "$CLAUDE_PROJECT_DIR" --ours <new> --theirs <old>; echo "exit $?"`. Paths, then `exit 1`, with no `Traceback`: go on with them. `clean`, then `exit 0`: there is nothing to resolve: `factory-evidence` step 5. Anything else: leave the issue and report the output.
7. **The reviewed head conflicts too.** The review the resolution is owed is read from `<passed>`, the last head a review passed (`factory-review`, **When a resolution review is owed**), so it is seen only when that head conflicts with `<new>`: `python3 "$F/batch.py" conflicts --repo "$CLAUDE_PROJECT_DIR" --ours <new> --theirs <passed>; echo "exit $?"` (`<passed>` fetched, when it is gone, as that section says; not run when `<passed>` is `<old>`, which item 6 has shown to conflict).
   - Paths, then `exit 1`, with no `Traceback`, or `<passed>` is `<old>`: item 8.
   - `clean`, then `exit 0` (the conflict is only with commits no review has passed), or no review pass counts: have `<old>` reviewed before it is rewritten: `factory-review`, after the flow's gate when no green (docs flow: `docs`; tests flow: `tests`) record names `<old>` (step 4, D2 or T2). A `pass` makes `<passed>` `<old>`: item 8. Findings go where `factory-review` sends them, and this resolution ends there: a later pass resolves.
   - Anything else: hand back with the output.

8. **Code flow: the old red report** (docs and tests flows: go on to R2), once for the resolution, made now, from the history, before any agent runs. R5 holds the rebased red commit's tests against it. Never take it from a record, an agent's reply or a rewritten commit. `<old red>` is, of `<old base>..<old>` (`<old base>` is `git -C <wt> merge-base <new> <old>`), oldest first, the last of the unbroken run of commits at its start that carry the trailer:

   ```sh
   git -C <wt> rev-list --reverse --topo-order --no-merges <old base>..<old> | while read c; do git -C <wt> log -1 --format=%B $c | grep -qx 'Factory-Red: CLM-<n>' || break; echo $c; done | tail -n 1
   ```

   Nothing printed: hand back. Otherwise `git -C <wt> checkout -q --detach <old red>`, then `python3 "$F/gate.py" red --repo <wt> --base "$(git -C <wt> merge-base <new> <old red>)"` with its standard output in `<old report>`, a file of the issue's `logs/` folder (`red-old-<short old red>.out`), then, whatever it said, `git -C <wt> checkout -q <branch>` (it fails: hand back with the output). The report's first line must be `PASS red gate` (a `REFUSED` for the environment is fixed and the gate run again, as step 2 says). Anything else: hand back with the report: without the whole list, nothing shows that the rebased red commit still builds every test.

### R2. The `Release:` line

A PR's description says its release level in a `Release:` line, and an edit of the description starts no CI: it is written before the push. A PR with none (opened before there was one) raised the version itself, which the resolution undoes, so the level is read now, from `<old>`. One command:

```sh
body=$(mktemp)
if ! gh pr view <pr> --repo <github.repo> --json body --jq .body > "$body"; then echo "body not read"
elif LC_ALL=C grep -qE '^Release: (none|patch|minor|major)[[:space:]]*$' "$body"; then echo "has its line"
elif level=$(python3 "$F/batch.py" level --repo "$CLAUDE_PROJECT_DIR" --base <new> --head <old> --body-file "$body") && [ "$level" != major ]; then { printf 'Release: %s\n\n' "$level"; cat "$body"; } > "$body.new" && gh pr edit <pr> --repo <github.repo> --body-file "$body.new" && echo "added Release: $level"
else echo "no level: $level"; fi
```

`has its line`, or `added Release: <level>`: go on. Anything else: hand back with the output.

### R3. The resolve agent

Rounds: at most `rounds.resolve` for this resolution, counted from 1. A later conflict of the same PR is a new resolution, with its own rounds. Each round starts with the worktree at `<old>`.

Dispatch the `resolve` agent with `<wt>`, the issue's key, title, description and comments, the latest `**Factory · plan**` record's plan, the flow, the PR's number, `<old>`, `<new>` as the base, the conflicting paths, the port, and on a later round the failed check and its problems, quoted (tests flow: the tests gate's brief report, never the full one, and no path of a report). Do not resolve a conflict yourself.

- `{ "handback": { why, files } }`: **restore**, then hand back, quoting it.
- `{ old, head, base, conflicts, notes }`: check it against your own values. All must hold: `old` is `<old>`; `base` is `<new>`; `head` is what `git -C <wt> rev-parse HEAD` prints; `git -C <wt> rev-parse --abbrev-ref HEAD` prints `<branch>`; `git -C <wt> status --porcelain --untracked-files=all` prints nothing; neither rebase folder exists; and `git -C <wt> merge-base --is-ancestor <new> HEAD` exits 0. All hold, and `HEAD` is `<new>` (every commit was dropped: `main` already holds the change): **restore**, then hand back. All hold otherwise: R4.
- A check that does not hold, or a reply that is neither object: a **failed round**, its problem what did not hold.

**A failed round** (here, or a `FAIL` in R4 or R5): **restore**, so the next attempt starts from the old head. Below `rounds.resolve` rounds: back to R3 with the problems. At the last: hand back with the last report. A failed green gate comes back here too, never to the implementer. These gate runs count only in `rounds.resolve`.

### R4. The resolved gate

It judges the history, never the agent's word. It holds `HEAD` to both sides: every test, the guarded files, the `#[cfg(test)]` code and the checks, no conflict marker, and the base's version line. It also holds every red commit (one with a `Factory-Red:` line), since the red gate runs at one and the green gate compares from the last: the branch has no merge commit; as many red commits as before the rebase, and as many at its start; and each, in order, has the same `Factory-Red:` line and the tests, guarded files, test code and checks the one it was had, with `main`'s changes. So a red commit cannot hold another test that a later commit puts back. It holds no other commit. `gate.py resolved` does not compare product code in red commits, so the `resolve` agent's instructions and the reviewer's reading are what hold it. It reads Cargo manifests with `tomllib`, so run it with Python 3.11 or later where there is one (this command picks one; without any, the gate runs and refuses what it cannot read). `<old>` and `<new>` are R1's:

```sh
PY=; for p in python3 /opt/homebrew/bin/python3 /usr/local/bin/python3 python3.14 python3.13 python3.12 python3.11; do "$p" -c 'import tomllib' 2>/dev/null && { PY=$p; break; }; done; "${PY:-python3}" "$F/gate.py" resolved --repo <wt> --base <new> --old <old>
```

- `PASS`: R5.
- `FAIL`: a failed round.
- `REFUSED` naming `tomllib` (no such Python on this machine): **restore**, then hand back with `labels.needsSetup` and the report. Any other `REFUSED`, or no verdict: **restore**, then hand back with the output.

### R5. The flow's own proof, from the start

`<new>` is the base of every gate here.

- **Code flow.** First the red gate says whether the tests still fail without the change, on the new `main`. Nothing is ever arranged so that they do: tests that pass are its answer. `<red'>` is, of `<new>..HEAD`, oldest first, the last of the unbroken run of commits at its start that carry the trailer (a later one, a rejection round's, comes after the code it was written against, so the earlier tests pass there):

  ```sh
  git -C <wt> rev-list --reverse --topo-order <new>..HEAD | while read c; do git -C <wt> log -1 --format=%B $c | grep -qx 'Factory-Red: CLM-<n>' || break; echo $c; done | tail -n 1
  ```

  Nothing printed: **restore**, then hand back: the history lost the red commit. Otherwise `git -C <wt> checkout -q --detach <red'>`, then `python3 "$F/gate.py" red --repo <wt> --base <new>` with its standard output in `<new report>`, a file of the same folder, then, whatever it said, `git -C <wt> checkout -q <branch>` (it fails: hand back with the output).
  - `PASS`: first, every test the old red report (R1, item 8) listed is listed again: a `mod` line or a target left out of `<red'>` and restored later would pass every gate with its tests never seen to fail. One command:

    ```sh
    if [ "$(head -n 1 <old report>)" = "PASS red gate" ] && [ "$(head -n 1 <new report>)" = "PASS red gate" ]; then
      names() { sed -n 's/^  new test: //p' "$1" | sed -E '/^doc /s/ \(line [0-9]+\)( - compile( fail)?)?$//' | LC_ALL=C sort; }
      if [ -n "$(names <old report>)" ]; then LC_ALL=C comm -23 <(names <old report>) <(names <new report>); echo compared; else echo "not compared"; fi
    else echo "not compared"; fi
    ```

    It prints `compared` alone: go on. Names, then `compared`: a failed round, its problem those names, as tests the old red gate listed and the one at `<red'>` does not. No name is excused here: what a side may take away (the spec's test that the branch or `main` itself removed or ignored) is either the same at both red commits, still listed (an ignored one), or `main`'s doing, which `resolve` hands back for a person. Anything else: **restore**, then hand back with the output. `not compared` is among these. It also comes of an old report no test is read from, though a red gate that passed lists some: the block then no longer reads `gate.py`'s report, and an empty list would excuse every test.

    Then the green gate, step 4's command alone (its push and record are R6's), with `--base <new>` and `--red <sha>`, `<sha>` being the **last** commit with the trailer, `git -C <wt> log -1 --format=%H --grep '^Factory-Red: CLM-<n>$' <new>..HEAD`, which may be `<red'>`. `PASS`: R6. `FAIL`: a failed round. `REFUSED`: as step 4 says, after a **restore**.
  - `FAIL` with a problem that a new test `already passes`, or `the red commit adds no test`: `main` already does it. **Restore**, then hand back with the report.
  - Any other `FAIL`: a failed round.
  - `REFUSED`: as step 2 says; where that is a hand-back, **restore** first.
- **Docs flow.** Step D2's gate command alone (its push and record are R6's), with `--base <new>`. `PASS`: R6. `FAIL`: a failed round. `REFUSED`: as step D2 says, with a **restore** before a hand-back.
- **Tests flow.** Step T2's gate command alone (its push and record are R6's), with `--base <new>` and without `--proved`: the faults run again. `PASS`: R6. Every `FAIL`: a failed round (no planner revision here). `REFUSED`: as step T2 says, with a **restore** before a hand-back.

### R6. Push and record

Push as the App (README, **Acting on GitHub as the App**), with the lease on the old head spelled out:

```sh
git -C <wt> -c credential.helper= -c 'credential.helper=!f() { echo username=x-access-token; echo password=$GH_TOKEN; }; f' -c url.https://github.com/.pushInsteadOf=git@github.com: push --force-with-lease=<branch>:<old> -u origin HEAD:refs/heads/<branch>
```

Refused, by git, GitHub or a hook: **restore**, then hand back with the output. Nothing was pushed: never push with `--force`, and never try another form.

Then post the records at once. Each green, docs or tests record here holds, under its header (and, for a green record, directly under any `Fixes rejection:` lines, carried by **The `Fixes rejection:` lines**), its gate's report, then that this is a conflict resolution from `<old>` onto `<new>`, with the agent's `conflicts` and `notes`. Nothing reads that: a run stopped here, before or between the records, still owes the review (`factory-review`, **When a resolution review is owed**).

- Code flow: when `<red'>` is also the last commit with the trailer, first `**Factory · red** \`<red'>\`` with the red gate's report. When it is not, post no red record (it would be taken for the green gate's `--red`): the red gate's report goes in the green record. Then `**Factory · green** \`<HEAD sha>\``.
- Docs flow: `**Factory · docs** \`<HEAD sha>\``. Tests flow: `**Factory · tests** \`<HEAD sha>\``, with the full report.

### R7. Review, evidence, approval

Run `factory-review` on the new head: it finds from the history that a resolution review is owed (**When a resolution review is owed**). Its findings go where it says: to the flow's usual agent, but one against a red commit is a hand-back. Once it passes, `factory-evidence` from step 1, which updates the PR and, in its step 5, has the `merge` agent prepare it and runs `factory-accept`. The issue returns to `linear.states.review` there and needs a person's approval: `factory-accept` finds the PR not eligible, on this head and every later one (its step 2).

**Hand-back**: `labels.needsReview` (`save_issue`, `addLabels`), `**Factory · handed back** (build)` with the station, the round, and the exact output that blocked it. The worktree and its commits stay as they are.

## Report

Each step taken, each gate's verdict with its report, the red and green shas (docs flow: the docs record's sha; tests flow: the tests record's sha), the push, the records posted, the issues filed for bugs the tests found, and any hand-back with its reason. Resolving a conflict: `<old>` and `<new>`, each round with the agent's reply and each gate's verdict, and any `resolve-set-aside/` branch left.
