---
name: factory-implement
description: Use when asked to run the software factory's implement loop - to take planned CityLoom issues through their worktree, tests, code, review and evidence to a pull request that the product owner accepts or that waits for a person's approval - or to see what the factory is building. One pass per run; /loop /factory-implement keeps it going.
---

# Factory implement: from the plan to a PR ready to merge or to be approved

One pass of the factory's implement loop (README, **Four loops**): every planned issue moves on by as many stations as it can, side by side, from its worktree to a pull request that is green, `CLEAN`, and either accepted by the product owner or waiting for a person's approval (`factory-accept` says which). It starts at the `**Factory · plan**` record (posted by `factory-intake`) and ends when the issue is in `linear.states.review`, where the merge loop (`factory-merge`) takes it. Read `.claude/factory/README.md` first. It keeps no state: each pass reads Linear, Git and GitHub again.

**Unattended**: `/loop /factory-implement`, in its own session beside the other loops. While agents or gates run, the next pass starts when they finish; with nothing to do but wait for a person or CI, wait about ten minutes. Needs its tool permissions settled beforehand (auto mode, or an allow list) and the workspace trusted, since the guard is a project hook.

## 0. Before anything

README, **Before a pass**, steps 1 to 5: the configuration, the App's token, `git fetch` and the database, Linear, and Node.

If `.claude/factory/owners.json` says `"implement": "treadle"`, Treadle owns all three flows of the implement loop (docs, tests and code; README, **One owner per loop**): say so, leave every issue alone, and stop this pass. Their issues are placed, built, gated, reviewed, evidenced, judged (the code flow's product owner, `factory-accept`'s steps, as code) and moved to `linear.states.review` by `treadle implement once`, which does not run `factory-accept` (a deliberate departure from "only `factory-accept` moves state to review"). Treadle's live pass refuses unless `"merge"` is `"treadle"` too, since `factory-merge` merges on an `accepted` record in a person's place. The product owner's `accepted` there is advice: Treadle's merge loop merges only on a person's approval of the head (README, **One owner per loop**).

## 1. Read where everything is

List the team's issues in `linear.states.working` that have a `**Factory · plan**` record. For each, read its labels and comments and its worktree, and place it by README **Where an issue is** (steps 2 to 8), with what section 2 adds about a conflict with `main` (**The trial merge**, and the resolution review). Leave alone those waiting for a person (step 2). Write the list down before acting: key, worktree, port, place, what it waits for.

## 2. Issues in flight

Every issue that waits for no person runs down the line at once, each on its own (README, **Side by side**): start the station its place names for each of them, and keep each one going down the line while its stations pass:

| Place | Station |
| --- | --- |
| planned, no worktree | `factory-plan` step 4, then `factory-build` (from the test-writer, or the writer in the docs flow) |
| planned, worktree | `factory-build` (from the test-writer, or the writer in the docs flow) |
| red, not green | `factory-build` step 3 |
| docs flow, commits but no `docs` record at the head | `factory-build` step D2 |
| tests flow, commits but no `tests` record at the head | `factory-build` step T2 |
| green (docs flow: `docs` record; tests flow: `tests` record), not reviewed at the head | `factory-review` |
| reviewed and passed at the head, no PR | `factory-evidence` |
| PR open and issue in `linear.states.working`: rejected, not built (README **Where an issue is**, step 3a) | `factory-build`, **A rejection round** |
| the same: review findings at the head (3b) | `factory-build` step 3 with them (docs flow: D1; tests flow: T1). One exception: when one of them is a `Red commit` finding, no station: hand back again (`factory-review`, **A `Red commit` finding**) |
| the same: a review owed (3c), a resolution review among them (`factory-review`, **When a resolution review is owed**: ask it of every PR that reaches this row, whatever records are at the head) | `factory-review`, or `factory-build`'s gate first when no green record names the head; then `factory-evidence` from step 1 |
| factory PR open, issue in `linear.states.working`, none of the three rows above, and **The trial merge** shows a conflict (its PR approved or not) | `factory-build`, **Resolving a conflict** |
| the same: none of those (3d), an accepted PR not yet moved, an unfinished judgment and a deferred PR among them | `factory-evidence` step 5 (the `merge` agent, the gate and the evidence if the head needs them, then `factory-accept`) |

**An open factory PR is placed by the five rows for it alone**, the first that holds, in their order. The rows above them are for a branch with no open PR, whatever records are at an open PR's head: a resolution pushed by a run that stopped before posting its records may have a `red` record and no `green` one, and is not `red, not green`.

**The trial merge**, for every open factory PR whose issue is in `linear.states.working`, `<head>` its head (`gh pr view <pr> --repo <github.repo> --json headRefOid`):

```sh
git -C "$CLAUDE_PROJECT_DIR" fetch -q origin <github.base> && git -C "$CLAUDE_PROJECT_DIR" fetch -q origin refs/pull/<pr>/head && { python3 "$CLAUDE_PROJECT_DIR/.claude/factory/batch.py" conflicts --repo "$CLAUDE_PROJECT_DIR" --ours origin/<github.base> --theirs <head>; echo "exit $?"; }
```

Paths, then `exit 1`, with no `Traceback`: it conflicts. `clean`, then `exit 0`: it does not (the version line alone, which the `merge` agent settles, may differ). Anything else: leave the issue, and report the output.

The last five rows are also how a PR comes back from the merge loop. `factory-merge` moves its issue back to `linear.states.working` when its trial merge shows a conflict or a check of its failed, approved or not, or when it is `DIRTY` with neither approval, and this loop places it again. `factory-accept` moves the issue to `linear.states.review` (accepted, deferred, or not eligible) or sends it back to the build (rejected, or review findings); a deferred PR is the person's, and `factory-accept` only moves it back. Only `factory-evidence` step 5 and `factory-build`'s **A rejection round** lead to it.

**One judgment of an issue at a time.** While `factory-accept` runs for an issue, its `product-owner` agent in the background included, run no other station, agent or gate for that issue, and no second `factory-accept`. A judgment that ended with no recorded answer is never asked again: the next run defers the PR to the person.

A station that hands back ends that issue's turn; the others go on. Do not do a station's work yourself: each station's skill dispatches its own agent.

**How to run them side by side.** Subagents cannot dispatch subagents, so the issues are not handed to one agent each: you run every issue's stations yourself, interleaved. Dispatch each station's agent in the background and run each gate (`gate.py`, `just e2e`, captures) as a background command, so that no issue waits on another's agent or gate. When one finishes, take that issue's next step and dispatch it the same way. Keep track of each issue's worktree, port, station and round: the rounds a station counts are per issue. The pass ends when every issue has stopped: handed back, waiting for CI, or in `linear.states.review`.

**What the pass shows.** A person follows every issue in this one conversation. The text you write during a pass has three parts, in this order:

1. The list of section 1, once.
2. One line each time an issue changes (a gate or agent finished, a station started, a hand-back), the key first: `CLM-<n> · <station> r<round> · <what happened> → <what is next>`. A line covers one issue. After a `FAIL`, a `REFUSED`, a run with no verdict or a hand-back that came from a command, the line ends with the path of its `.out` (with no verdict, of its `.err` too). A problem of the whole pass (**Before a pass**, GitHub, Linear, the database) gets its own line, `pass · <what failed>: <its error, without any token> → <retrying or stopped>`, and what **Before a pass** says to report is reported in full. An issue that is only waiting gets no line, and a turn with no change and no new problem gets no text.
3. The report of section 3.

A station skill's `## Report` section adds no text to a pass: these three parts are all it shows.

For example:

```
CLM-12 · build r1 · green gate PASS → review
CLM-15 · review r2 · 1 finding → implementer
CLM-17 · build r3 · handed back: green gate still failing → waits for a person · <worktrees>/logs/clm-17/green-r3-1a2b3c4.out
```

**Where command output goes.** In every station this pass runs, each `gate.py` run and each `just` recipe that builds, tests or serves (`factory-evidence`'s captures excepted: they go in its scratch folder, as it says) writes to files under `<worktrees>/logs/clm-<n>/` (`<worktrees>` as in `factory-plan` step 4), outside the issue's worktree, which a gate requires to be clean. The exception is `gate.py tests` and `gate.py faults`, whose output shows what is faulted, which the test-writer must not see: all their files, the `--report` file included, go under `<scratch>/clm-<n>/` in your scratch folder, never under `logs/`, which sits beside the worktrees, and no agent is given their paths. Name them `<command>-r<round>-<short head>`, adding `-2`, `-3` rather than writing over a file. The files under `logs/` are kept until a person clears them. Standard output, where the gate's report is, goes to `.out`; standard error, where the commands it runs are listed, goes to `.err`:

```sh
mkdir -p <worktrees>/logs/clm-12
E2E_PORT=20012 python3 "$F/gate.py" green --repo <wt> --base "$BASE" --red <sha> > <worktrees>/logs/clm-12/green-r1-1a2b3c4.out 2> <worktrees>/logs/clm-12/green-r1-1a2b3c4.err
```

When it finishes, read the exit status. A gate's `.out` is only its report, so read it whole: its first line is the verdict (`PASS …`, `FAIL …` or `REFUSED …`), and records and hand-backs quote the report exactly. For a failed command with no report, and for a gate with no verdict, read the end of `.err` and `.out`, and more if the cause is above. After any other command succeeds, read its output only if the station needs it (the `DATABASE_URL` of `just db`).

**Opening PRs.** `factory-evidence` opens a PR only while fewer than `caps.awaitingApproval` factory PRs are open; an issue reviewed and passed beyond that waits at its place for the next pass.

## 3. Report

The table of every issue: key, title, where it is, what it waits for and what this pass did to it; each conflict resolution, with its rounds and what the `resolve` agent said it resolved; the PRs opened or prepared again, each with what `factory-accept` said (accepted, rejected, deferred, not eligible and why) and every idea of its verdict; where each issue now is; the hand-backs with their reasons; the bugs filed by the tests flow; for each PR the `merge` agent prepared, its report in full (what it fixed, rebased or re-ran, and why). When nothing moved and nothing is running, say the implement loop is idle. Then print the status (README, **Status**) with `implement` as its loop, as the last thing of the run, also when the pass stopped before it began.

## Red flags

| Thought | Reality |
| --- | --- |
| "The gate is wrong here, I'll pass it on" | Only `PASS` goes on. A gate you believe is wrong is a hand-back with its output. |
| "It's a one-line fix, I'll make it myself" | Stations dispatch their agents. The orchestrator writes no test and no code. |
| "The test is clearly wrong, let the implementer fix it" | A dispute goes to a person. Nobody but the test-writer changes a test. |
| "It's documentation, it needs no gate" | The docs flow has its own: only the docs gate's `PASS` goes on. |
| "This doc issue also needs a small code change" | Then it is the code flow's. The docs flow changes only documentation. |
| "This test caught no fault; the faults are wrong, I'll pass it" | Only the tests gate's `PASS` goes on. The planner may revise the faults once; after that it is a hand-back. |
| "The PR is open, I'll move the issue to review now" | Only `factory-accept` moves it, run once the `merge` agent has handed it back green and `CLEAN` (`factory-evidence` step 5): the state tells the merge loop it may take it. |
| "The product owner accepted it, so it can merge" | An `accepted` record does not move an issue to review by itself: the PR moves to review through the pass (`factory-accept`, or Treadle's pass), and under Treadle's merge loop `accepted` is advice and a person approves the head. |
| "It was rejected, but the rebase made a new head, so I'll prepare it and have it judged" | A rejection holds on every head until its findings are built: they go to the build first. |
| "The conflict is two lines, I'll resolve it myself" | The `resolve` agent resolves, and only the gates' `PASS` pushes it. |
| "This issue has no plan yet, I'll plan it here" | Triage and plan are the intake loop's. |
| "This issue's e2e can use the usual port" | Every issue has its own `E2E_PORT`: a server on another's port would be reused, serving the wrong build. |
