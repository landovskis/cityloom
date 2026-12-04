---
name: factory-deploy
description: Use when asked to run the software factory's deploy loop - to watch the deploys of the batches of CityLoom factory PRs the merge loop merged, check the live site and close their issues - or to see which factory merges wait for their deploy. One pass per run; /loop /factory-deploy keeps it going.
---

# Factory deploy: merged PRs, deployed and closed

One pass of the factory's deploy loop (README, **Four loops**): for every factory PR the merge loop merged and whose deploy is not yet recorded, it has the `deploy` agent watch the deploy and check the live site, and closes the issue, or hands it back when the deploy failed. The PRs of a batch share one merge commit and one deploy, watched once and recorded on each of their issues. It merges nothing and changes no branch: merging is the merge loop's (`factory-merge`), which merges the next batch only once this loop has recorded the deploy of the one before. Read `.claude/factory/README.md` first. It keeps no state: each pass reads Linear and GitHub again.

**Unattended**: `/loop /factory-deploy`, about every five minutes (a deploy takes minutes, and the merge loop waits on its record), in its own session beside the other loops, on the machine that holds the worktrees (it removes them).

## 0. Before anything

README, **Before a pass**, steps 1, 2 and 4: the configuration, the App's token (to read the PRs and runs) and Linear. It runs no test, so it needs no database; `git fetch -q origin` is needed only for the worktree's removal.

If `.claude/factory/owners.json` says `"deploy": "treadle"`, say so and stop this pass: Treadle owns the deploy loop (README, **Four loops**).

## 1. Read where everything is

Read in the order of these three steps.

1. **The issues.** List the team's issues in `linear.states.review` and `linear.states.working`, and those in `linear.states.done` updated in the last seven days (Linear may close an issue itself when its PR merges), that have no `**Factory · deployed**` record and carry either a `**Factory · merged**` record or a `**Factory · PR**` record. One with a `merged` record is this loop's.
2. **Their PRs.** For each of the others, read the PR its `PR` record names: `gh pr view <pr> --repo <github.repo> --json state,mergeCommit,mergedAt`. One that is not `MERGED` is not this loop's. Read them all before step 3.
3. **The batches, read last**, after every read of step 2, and never from an earlier read. A batch can merge between two reads: with the list read after the PRs, every PR that step 2 saw merged in a batch is in it. Read the other way round, such a PR would be taken for one merged on its own, and recorded under a merge commit that has no Postsubmit run. This prints a line `<integration PR> #<N>` for each PR that a merged integration PR lists:

   ```sh
   gh pr list --repo <github.repo> --base <github.base> --state merged --limit 200 --json number,headRefName,isCrossRepository,body --jq '.[] | select((.headRefName | startswith("integration/")) and (.isCrossRepository | not)) | .number as $batch | .body | split("\n")[] | select(test("^- #[0-9]+ ")) | "\($batch) \(split(" ")[1])"'
   ```

   As in `factory-merge` section 1 (**Missing records**), an integration PR counts only when `gh api repos/<github.repo>/pulls/<its number> --jq .user.type` prints `Bot`: ask it for each one whose line names a PR of step 2, and ignore the lines of one that prints anything else. If either command fails, take no issue by its `PR` record this pass.

A PR of step 2 that is `MERGED` and on no line of an integration PR that counts is this loop's: a person merged it, or it was merged before the merge loop wrote `merged` records, and its merge commit is the one step 2 read. A PR on such a line was merged in a batch, and is this loop's only once the merge loop has posted its `merged` record (`factory-merge` section 1).

**Group this loop's issues by merge commit** (the sha of the `merged` record, or the one step 2 read from the PR): each group is one merge with one deploy. Its PR is the integration PR, named in the record's `(batch <integration PR url>, <version>)`; for a record without that, the issue's own PR. Then, by the waiting labels (README, **Where an issue is**, step 2):

- A group with any issue labelled `labels.deployFailed` waits: its one deploy waits for a person.
- A group whose every issue carries a waiting label waits too.
- Every other group is watched, with all its issues, one with another waiting label included.

Write the list of groups to watch down before acting: PR, merge commit, issues.

## 2. Watch the deploys

Dispatch the `deploy` agent in the background with every group to watch, oldest first, each once: its PR (a batch's integration PR) and merge commit, and **after a cleared failure** for a group in which an issue has a `**Factory · handed back** (deploy)` record (no issue of it carries `labels.deployFailed` any more: a person made `main` green again and gave them back). It finds each merge's Postsubmit run (and Documentation run, for `website/**`), watches it, follows a deploy that a later run replaced, and checks the site; it merges, re-runs and changes nothing. Do not watch the runs yourself. It reports one line per merge. While a `deploy` agent this session dispatched is still running, dispatch no other: take its report when it ends.

## 3. Record

Each line of the agent's report is one merge: apply it to every issue of its group, a labelled one too.

- `deployed, <run url>` (also `deployed with #<m>'s run`): post `**Factory · deployed** <run url>`, move the issue to `linear.states.done` (if it is not there already), remove the label `labels.feasible`, and remove the worktree and local branch (`git worktree remove <wt>`, `git branch -D <branch>`; touch no remote branch: the merge side deleted it, or kept it and said so), taking their turn on the main checkout's git (README, **Side by side**).
- `nothing to deploy, <run url>` (its run passed every check and skipped both `Build for deploy` and `Deploy to Railway`: nothing the site is built from changed since the last deploy): record and close it exactly as for `deployed`, with the record `**Factory · deployed** <run url> (nothing to deploy)`. The merge loop's **The deploy is clear** then holds as for a deploy: the record exists and the run concluded `success`.
- `FAILED`: add `labels.deployFailed`, post `**Factory · handed back** (deploy)` with the agent's line and the output it quoted, and move the issue back to `linear.states.working`. While any issue carries the label, the merge loop merges nothing (`factory-merge`, **The deploy is clear**), so the line waits for a person: once `main` is green again, they remove the label from every issue of the group, and the next pass gives the merge to the agent again, after a cleared failure. Never re-run a job, retry the deploy or fix it here.
- A merge the report leaves out, or a report not in the agent's shape: record nothing for it; the next pass gives it to the agent again.

## 4. Report

Every merge given to the `deploy` agent: PR, merge commit, its line of the report, and each of its issues with its own PR and what this pass recorded; the hand-backs with their reasons; whether the agent is still running. When there was nothing to watch, say the deploy loop is idle. Then print the status (README, **Status**) with `deploy` as its loop, as the last thing of the run, also when the pass stopped before it began.

## Red flags

| Thought | Reality |
| --- | --- |
| "The deploy job failed on a flaky step, I'll re-run it" | Never re-run, cancel or retry. Label, hand back. |
| "The agent is slow, I'll watch the run myself" | The `deploy` agent watches; the loop records its report. |
| "The run succeeded, the site check is a formality" | The issue is deployed only once the agent's line says `deployed`, site checked. |
| "An approved PR is waiting and nothing is deploying, I'll merge it" | Merging is the merge loop's: this loop merges nothing. |
