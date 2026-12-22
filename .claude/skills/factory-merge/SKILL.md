---
name: factory-merge
description: Use when asked to run the software factory's merge loop - to merge the CityLoom factory PRs a person has approved or the product owner has accepted, as one batch, each batch only once the deploy before it is done - or to see which factory PRs wait for approval. One pass per run; /loop /factory-merge keeps it going.
---

# Factory merge: approved PRs, merged as one batch

One pass of the factory's merge loop (README, **Four loops**): it reads every factory PR whose issue is in `linear.states.review`, and has the `integrate` agent merge all the approved ones (a person's approval, or the product owner's acceptance: section 3) as one batch, each batch only once the deploy of the one before is done. A batch is one **integration PR** (head `integration/<stamp>`, opened by the App), one merge commit on `github.base` and one deploy. An integration PR is not a factory PR: its head is no issue's branch. This loop watches no deploy: once a batch is merged, its deploy is the deploy loop's (`factory-deploy`). It changes no branch itself: a PR that needs preparing again goes back to the implement loop. Read `.claude/factory/README.md` first. It keeps no state: each pass reads Linear and GitHub again.

**Unattended**: `/loop /factory-merge`, about every ten minutes (it waits on approvals, on CI and on the deploy loop), in its own session beside the other loops.

## 0. Before anything

README, **Before a pass**, steps 1 to 4: the configuration, the App's token (to read the PRs), `git fetch` and the database (the `integrate` agent runs the tests again), Linear.

If `.claude/factory/owners.json` says `"merge": "treadle"`, say so and stop this pass: Treadle owns the merge loop (README, **Four loops**).

## 1. Read where everything is

While an `integrate` agent this session dispatched is still running, a pass only reads and reports: it posts nothing, moves or hands back no issue and dispatches nothing. Take that agent's report when it ends (section 5). With none running, take these four, in order.

1. **Missing records.** A batch can merge and not be recorded: a report lost, a session stopped. List the merged integration PRs:

   ```sh
   gh pr list --repo <github.repo> --base <github.base> --state merged --limit 200 --json number,url,title,headRefName,isCrossRepository,mergeCommit,body --jq '.[] | select((.headRefName | startswith("integration/")) and (.isCrossRepository | not))'
   ```

   One counts only when `gh api repos/<github.repo>/pulls/<its number> --jq .user.type` prints `Bot`. Its body lists the PRs it holds, one line each: `- #<N> <head> CLM-<n> <level>` (a line with no issue has nothing to record). Take every issue in `linear.states.review` or `linear.states.working`, or in `linear.states.done` and updated in the last seven days, whose `**Factory · PR**` record names a `#<N>` listed there and which has no `**Factory · merged**` record for that PR, whatever its labels. Check that the listed head is in that integration PR's merge commit:

   ```sh
   if git -C "$CLAUDE_PROJECT_DIR" fetch -q origin; then git -C "$CLAUDE_PROJECT_DIR" merge-base --is-ancestor <listed head> <integration PR's merge commit>; echo "ancestor $?"; else echo "not fetched"; fi
   ```

   - `ancestor 0`: post the `merged` record (section 5), with that merge commit and the integration PR's URL. Its `<version>` is the one in the integration PR's title, `Release <version>: …`; a title `Release: …` gives the words `no version`.
   - Anything else: post nothing for it, and report it with the output.
2. **Missing red hand-backs.** A red batch's report can be lost too. GitHub keeps the sign: for a red batch `integrate` closes the integration PR and keeps its branch, where a merge and a batch it throws away delete the branch, and a stop leaves the PR open. List every integration branch `origin` still has, however old:

   ```sh
   git -C "$CLAUDE_PROJECT_DIR" ls-remote --heads origin 'refs/heads/integration/*'; echo "ls-remote $?"
   ```

   `ls-remote 0` means it was read: each line before it ends in `refs/heads/<branch>`, and with no such line there is no kept branch. Any other number means it was not read. For each branch:

   ```sh
   gh pr list --repo <github.repo> --base <github.base> --state all --head <branch> --json number,url,state,isCrossRepository,body --jq '.[] | select(.state == "CLOSED" and (.isCrossRepository | not))'
   ```

   Each PR it prints was closed unmerged (one that succeeds and prints nothing leaves nothing to do for that branch), and counts only when `gh api repos/<github.repo>/pulls/<its number> --jq .user.type` prints `Bot`. For each `- #<N> <head> CLM-<n> <level>` line of its body (a line with no issue has nothing to hand back), run `gh pr view <N> --repo <github.repo> --json state,headRefOid --jq '"\(.state) \(.headRefOid)"'`. When it prints `OPEN <head>`, with that line's head, and no comment of CLM-<n> (every page) that begins `**Factory · handed back** (merge)` has the line `Integration PR: <that PR's url>`, **hand back** CLM-<n> (section 3), whatever its state and labels. The comment has that line, so that the issue is not handed back for the same PR again once a person removes the label, and says that the integration PR was found closed, unmerged, with its branch kept: a red batch whose report was lost, or else a person closed it and kept the branch, or `integrate`, throwing the batch away, could not delete the branch.

   If any of this cannot be read (a command fails, `ls-remote` shows another number, comments do not all answer, a counted PR's body has no `- #` line), or a hand-back cannot be posted, dispatch nothing this pass, and report it. Each later pass reads it again. A kept branch whose closed PR can never be read (its body no longer has a `- #` line, say) would so stop every dispatch for ever. The way out is a person's, and the report of such a failure says it: once the PRs that closed PR lists are dealt with, they delete the kept `integration/*` branch on `origin`, and no pass reads it again. Nothing then remembers that batch, so dealt with means that each of those PRs that must not merge as it is has been closed or fixed, or has changes requested on it: one still approved can be batched again. This loop never deletes the branch.

   This cannot see a batch that went red before it was pushed (`integrate` step 5): that leaves only a local branch, as a stop can too. If its report is lost, nothing is handed back and a later pass batches those PRs again, where a test that fails only sometimes could pass. Nor can it see a red batch whose branch was deleted before a pass read it.
3. **The open integration PR.**

   ```sh
   gh pr list --repo <github.repo> --base <github.base> --state open --limit 200 --json number,headRefName,isCrossRepository --jq '.[] | select((.headRefName | startswith("integration/")) and (.isCrossRepository | not)) | "\(.number) \(.headRefName)"'
   ```

   - It succeeds with no line: a dispatch this pass is a new batch.
   - One line: a dispatch this pass resumes that PR, `<B>` (section 4). No new batch is made while it is open.
   - Two lines or more, or the command fails: dispatch nothing this pass, and report it. Of two open integration PRs, a person closes one **and deletes its branch** (`gh pr close <its number> --repo <github.repo> --delete-branch`). With its branch kept, a closed integration PR reads as a red batch: **Missing red hand-backs** would hand back every PR it lists that is still open at the listed head.
4. **The PRs.** List the team's issues in `linear.states.review` with an open factory PR (README, **Where an issue is**, step 3). Leave alone those waiting for a person (step 2). An issue with a `**Factory · merged**` record for its PR is the deploy loop's, even while GitHub shows the PR open: leave it alone, and never batch it. Write the list down before acting: key, PR.

## 2. The deploy is clear

A merge starts a deploy to production, and the deploys go out one at a time: the merge loop dispatches `integrate`, for a new batch or a resumed one, only when the deploy before is done. The deploy is clear when all of these hold:

- section 1's **Missing records** was done whole: its list, each author, and the issues and comments it needed all answered, no check printed `not fetched`, and every record it had to post is posted;
- every merged factory PR (one with a `**Factory · merged**` record included, whatever GitHub shows) has its `**Factory · deployed**` record: none is the deploy loop's (README, **Where an issue is**, step 1), and none has a failed deploy waiting for a person (`labels.deployFailed`);
- the newest Postsubmit run on `github.base` (`gh run list --repo <github.repo> --branch <github.base> --workflow postsubmit.yml --limit 1 --json status,conclusion,url`) is `completed` with `success`. A run still going (a person's merge) waits; a failure means `main` is red or its deploy failed, and nothing is merged until a person has made it green again.

Not clear: dispatch nothing this pass. Take every PR through section 3 all the same, so that one that needs preparing again goes back to the implement loop.

## 3. Open PRs

Read every open factory PR on section 1's list first, its head and mergeable state included (`gh pr view <pr> --json headRefOid,mergeStateStatus`). Then take each through these five, in this order, until one ends it. A PR that passes all five and is approved is on this pass's **approved list**. What ends one PR never stops the others.

**Back to the implement loop**, wherever it is said below: move the issue back to `linear.states.working` and leave it; the implement loop's next pass places it again (README, **Where an issue is**, step 3; ordinarily `factory-evidence` step 5: the `merge` agent, then the gate, the evidence and `factory-accept`) and moves it back here, where a new head needs its own approval or acceptance. **Hand back**, in this skill: add `labels.needsReview`, then post `**Factory · handed back** (merge)` with what decided it.

1. **Already in `main`?** A head that `github.base` already holds is never put in a batch.

   ```sh
   if git -C "$CLAUDE_PROJECT_DIR" fetch -q origin; then git -C "$CLAUDE_PROJECT_DIR" merge-base --is-ancestor <head> origin/<github.base>; echo "ancestor $?"; else echo "not fetched"; fi
   ```

   `ancestor 1`: go on. `ancestor 0`, or anything else: leave it, and report it with the output.
2. **Its own checks.**

   ```sh
   err=$(mktemp); gh pr checks <pr> --repo <github.repo> --json name,bucket,link --jq '.[] | "\(.bucket)\t\(.name)\t\(.link)"' 2> "$err"; echo "== standard error"; cat "$err"
   ```

   The check lines are those before `== standard error`; the exit status says nothing. Take the first that holds:
   - A check line is `fail` or `cancel`: **back to the implement loop**, approved or not.
   - A check line is `pending`: take **Before it waits**.
   - There are check lines, one of them is named `CI`, and every one is `pass` or `skipping`: go on.
   - There are check lines, every one is `pass` or `skipping`, and none is named `CI`: CI has not started. Take **Before it waits**.
   - There is no check line and standard error says `no checks reported`: CI has not started (Presubmit starts for every pull request, documentation alone included). Take **Before it waits**.
   - Anything else: leave it, and report it with the output.

   **Before it waits.** GitHub starts no `pull_request` workflow for a head that conflicts with its base, so such a wait may never end. Run step 3's trial merge now, and take the first that holds:
   - Paths, then `exit 1`, with no `Traceback`: **back to the implement loop**, approved or not. Report the paths.
   - Anything but `clean`, then `exit 0`: leave it, and report it with the output.
   - There is no check line, its mergeable state is `DIRTY`, and by step 5 it is not approved: **back to the implement loop**.
   - Otherwise it waits: leave it.
3. **Conflicts.** A trial merge with `origin/<github.base>`, every pass (step 2 runs it too, before it lets a PR wait). It alone decides whether a PR conflicts beyond the version line: `DIRTY` may be the version line only.

   ```sh
   git -C "$CLAUDE_PROJECT_DIR" fetch -q origin refs/pull/<pr>/head && { python3 "$CLAUDE_PROJECT_DIR/.claude/factory/batch.py" conflicts --repo "$CLAUDE_PROJECT_DIR" --ours origin/<github.base> --theirs <head>; echo "exit $?"; }
   ```

   - `clean`, then `exit 0`: go on.
   - Paths, then `exit 1`, with no `Traceback`: **back to the implement loop**, approved or not. Report the paths.
   - Anything else (`exit 2` with `REFUSED <why>`, a `Traceback`, a failed fetch): leave it, and report it with the output.
4. **Release level.**

   ```sh
   body=$(mktemp); if gh pr view <pr> --repo <github.repo> --json body --jq .body > "$body"; then python3 "$CLAUDE_PROJECT_DIR/.claude/factory/batch.py" level --repo "$CLAUDE_PROJECT_DIR" --base origin/<github.base> --head <head> --body-file "$body"; echo "exit $?"; else echo "body not read"; fi
   ```

   - `patch`, `minor` or `none`, then `exit 0`: go on.
   - `major`, then `exit 0`: **hand back** this PR, approved or not: a major release is not batched.
   - A line starting `the release level is none`, then `exit 1`: **hand back** this PR, approved or not: product code needs a release level.
   - Anything else: leave it, and report it with the output.
5. **Approved?** Read the reviews over REST (`gh api --paginate repos/<github.repo>/pulls/<pr>/reviews`) and the head (`gh pr view <pr> --json headRefOid,mergeStateStatus`). A head other than the one the checks above read: leave it for the next pass. Take each reviewer's latest review by `submitted_at`, ignoring `COMMENTED`. A PR is approved by a person's approval or by the product owner's acceptance. Unless one of the two holds whole, it is not approved. This loop only reads for either: it never judges, never runs `factory-accept` or `factory-review`, and posts none of their records.

   **A person's approval**, for any factory PR, whatever its records say. It is approved this way only when at least one latest review is `APPROVED` with `commit_id` equal to the head (full sha), from an `author_association` `OWNER`, `MEMBER` or `COLLABORATOR`, a `user.type` other than `Bot` and a `user.login` other than the PR's author, and no reviewer's latest is `CHANGES_REQUESTED`.

   **The product owner's acceptance**, in the person's place. A merge deploys to production with nobody looking in between, so all of these hold, each read now; one that fails, is missing, cannot be read or is unclear means not approved this way:
   - The issue is in `linear.states.review` and carries none of `labels.needsReview`, `labels.needsSetup`, `labels.deployFailed`, `labels.blocked`.
   - No reviewer's latest review is `CHANGES_REQUESTED`, whoever the reviewer.
   - The records, read by `factory-accept`, **Reading them**, from every page of `list_comments`: no comment, from anyone, begins with the `deferred` header; no `judging` record is unresolved; every comment that begins with an `accepted`, `rejected`, `judging void`, `plan` or green record's header counts; and the latest, by `createdAt`, of the `accepted` and `rejected` records that count is an `accepted` that names the PR's head, the full sha. An accepted head that has moved is not approved.
   - The issue is still eligible by all of `factory-accept` step 2: its `From:` and `Flow: code` in the triage record, its labels, and its last two checks, each run again now as that step gives it:
     - `gate.py accept-scope`, from `$CLAUDE_PROJECT_DIR/.claude/factory`, after `git fetch -q origin`, on the issue's worktree, whose HEAD must be the PR's head. Only exit 0 holds. Change nothing in the worktree to make it run: no worktree, another head, `REFUSED` or no report means not approved this way. Say which.
     - **The branch never got past a real conflict with `main`** (item 6), `<HEAD>` being the PR's head, with the `review` records as they read now. Only `none`, then `exit 0`, holds. Anything else means not approved this way, whenever the acceptance was posted. Say which.
   - The head's review, read by `factory-review`, **Reading `Changes stored data:`**: the newest `review` record of that head is a `pass` and says `Changes stored data: false`, as that section reads it.

   A person stops the merge of an accepted PR by requesting changes on it, which counts until the merge itself (`integrate` reads the reviews again just before it merges, for either approval), or by labelling its issue `labels.blocked`, which counts only until `integrate` is dispatched: it has no Linear tools.

   Approved: put it on the approved list, with its head and its approval. When both approvals hold, its approval is the person's.

   Not approved:
   - it is `DIRTY`: it needs preparing again: **back to the implement loop**;
   - otherwise it waits: leave it. `BEHIND` alone sends nothing back, since the batch brings the PR together with `main`. That includes an acceptance gone stale on a PR that is not `DIRTY` (the head moved, or a condition no longer holds): nothing judges it again while it stays in review, so it waits for the user.

## 4. Dispatch the batch

Only when the deploy is clear (section 2) and section 1 allows a dispatch. The batch is the whole approved list, in PR number order: no size limit (`caps.awaitingApproval` bounds it), and a batch of one is still a batch.

**Read the approvals again.** Just before the dispatch, for each PR of the list, read again, from fresh calls, everything the approval you merge by rests on: the head and the reviews; the issue's state and labels; and for the product owner's acceptance every point above, the comments and the eligibility, `accept-scope` and the check for a conflict the branch got past included. It must still hold, for the same head; otherwise take the PR off the list, and treat it by what you now read. Then dispatch at once.

**Dispatch** one `integrate` agent, in the background. What you send is these lines and nothing else: one for each PR of the list, in the form that fits its approval:

```
PR: #<N> head <approved head> issue CLM-<n> approval person <login>
PR: #<N> head <approved head> issue CLM-<n> approval product owner
```

`<approved head>` is the full 40-character sha, always and for either kind of approval (the `commit_id` of the person's approval, or the sha the `accepted` record names; each is the PR's head); `<login>` is that of one reviewer whose approval counts. Either approval of the head is the word to merge it. With an open integration PR `<B>`, add the line `Resume: #<B>`; the `PR:` lines are still the full approved list of this moment, not only the PRs `<B>` holds. `integrate` goes on with `<B>`, builds it again without any PR it holds that the list lacks, and adds none to it: another approved PR waits for the next batch. Never send the line `Run: by hand (the user named these PRs)`.

| Open integration PR | Approved list | Send |
| --- | --- | --- |
| none | empty | nothing: no dispatch |
| none | one PR or more | the `PR:` lines |
| `<B>` | one PR or more | the `PR:` lines and `Resume: #<B>` |
| `<B>` | empty | `Resume: #<B>` alone: `integrate` closes `<B>` and deletes its branch |

**One batch at a time**, and one dispatch a pass. Each batch moves `main` and deploys it, so a second one started meanwhile would be tested against a `main` that no longer exists, and a deploy that failed would have another merge on top of it. A PR approved after the dispatch goes in a later batch, once the deploy loop has recorded this one's deploy (section 2).

**What a person can stop once it is dispatched.** `integrate` reads GitHub again just before it merges. That takes one PR out of the batch, which is built again without it, when the person requests changes on that PR (whatever its approval, and whoever the reviewer), pushes to its branch, closes it, turns it into a draft or changes its base. That is all a person can do to it through the PR. `integrate` has no Linear tools and takes the dispatch's approvals as they were sent: until it ends, which can be hours (each wait for CI may take two, and it may build the batch again three times), it sees no `labels.blocked` or other change to an issue's labels or state, no dismissed approval and no acceptance gone stale (a new `deferred` or `rejected` record, an issue no longer eligible, a changed review record). Those count only when this loop reads the approvals again, so not for a batch that merges in this run. To stop a PR that is already dispatched, request changes on it. To hold several, or the whole batch, for good, request changes on every PR to be held: the review stays with the PR, and this loop reads it too.

The integration PR is no lasting way to stop. Changes requested on it count only while that PR lasts: `integrate` checks that `main` has not moved before it reads them, and when it builds the batch again it closes that PR without reading them; the new one has no review, so it can merge. Closing it does stop the run from merging it, since merging it, and building the batch again from it, need it open. Closing cannot stop a batch that has no integration PR open at that moment (not opened yet, or being built again). Afterwards, when the branch was kept, section 1's **Missing red hand-backs** hands back each PR it lists that is still open at the listed head; once a person removes the labels, those PRs can be batched again. When the branch was deleted too, nothing remembers it, and a later pass batches the PRs still approved again.

## 5. The report

`integrate` reports in one of three shapes, told by the first line: `Merged:` or `Red:`, each with an `Included:` line, or `Stopped at:`. It watches no deploy. The record this loop posts for a merged PR, on its issue and only when it has none for that PR:

```
**Factory · merged** <pr url> `<batch merge sha>` (batch <integration PR url>, <version>)
```

- **`Merged: #<B> (<version>, merge <sha>)`**: for each PR of `Included:` (`#<N> <head> CLM-<n> <level>`, separated by `;`; `none` names no PR), post the record, with that merge commit and `<B>`'s URL. Leave each issue in `linear.states.review` and its worktree as they are: the deploy loop owns it now, and closes it once its deploy is done.
- **`Red: <what failed>`**: nothing merged. **Hand back** every issue of `Included:`, with the whole report. When its `State left:` names the integration PR it closed, each of these comments also has the line `Integration PR: <url>` (`gh pr view <B> --repo <github.repo> --json url --jq .url`): section 1's **Missing red hand-backs** looks for it. Do not look for the faulty PR or build a smaller batch. Once a person has removed the labels, a later pass batches those PRs again.
- **`Stopped at: <step>`**: hand nothing back for the batch and record nothing for it; report it whole. A later pass resumes the integration PR it left open, or builds a new batch: the pass that takes this report dispatches nothing more.
- **Anything else** (a `Merged:` or `Red:` with no `Included:` line too), **or no report at all**: it says neither that the batch merged nor that it is red. Post nothing, move and hand back no issue on it, act on none of its lines, and report what came. The next pass reads GitHub again: section 1 posts the records of a batch that merged, hands back a red one it can see, and has one still open resumed.

A PR listed with no issue has nothing to post or hand back: report it.

**`Left out: #<N>, <reason>: <output>`**, under any of the three first lines, acts on that PR alone. A PR left in review stays as it is, and the report says why.

| Reason | Do |
| --- | --- |
| `conflicts with the batch` | Leave it in review. It conflicted with another PR of the batch and stays approved: the next pass's trial merge judges it against the new `main`. |
| `head moved` | Leave it in review: it waits for an approval of its new head. |
| `no longer approved` | Leave it in review: the next pass reads it again (section 3). |
| `major` | **Hand back** this PR. |
| `level none for product code` | **Hand back** this PR. |
| `refused` | Leave it in review, and report the output. The other PRs go on. |
| `closing failed` | `integrate` merged the batch and did not see GitHub close this PR: see below. |
| any other | Leave it in review, and report it. |

For **`closing failed`**, check whether the head your dispatch gave for it is in `main`:

```sh
if git -C "$CLAUDE_PROJECT_DIR" fetch -q origin; then git -C "$CLAUDE_PROJECT_DIR" merge-base --is-ancestor <approved head> origin/<github.base>; echo "ancestor $?"; else echo "not fetched"; fi
```

- `ancestor 0`: its code shipped. Post its `merged` record, as for an included PR. Report that the PR is still open on GitHub, with its branch kept, for a person to close. Do not close it or delete its branch.
- `ancestor 1`: its code is not in `main`. **Hand back** this PR.
- Anything else: post nothing and hand nothing back, and report the output.

**`State left:`**, under any first line, says what exists now or was not cleaned up: give it to the user as it is, and delete or close nothing it names.

## 6. Report

Every factory PR: number, issue, head, approved (by which approval) or waiting (for whom, and which condition of the product owner's acceptance failed), and what this pass did; whether the deploy was clear, and if not, what it waits for; the records section 1 posted or could not; its red hand-backs, and what it could not read; the batch: what was dispatched, whether the agent is still running, or its report's first line with its `State left:`; for a merged one the integration PR, version, merge commit and each PR with which approval it had (the person's login, or the product owner's acceptance); the PRs left out, and those still open on GitHub with their code in `main`; the PRs sent back to the implement loop and why; the hand-backs with their reasons. When nothing moved, say the merge loop is idle. Then print the status (README, **Status**) with `merge` as its loop, as the last thing of the run, also when the pass stopped before it began.

## Red flags

| Thought | Reality |
| --- | --- |
| "It was approved before the last push" | Only an approval of the current head counts. |
| "It was accepted, and the head only moved by a rebase" | An acceptance holds for the head it names, and no other. |
| "There's an `accepted` record, that's enough" | Every condition is read again, and once more just before the dispatch. |
| "That `deferred` or later `rejected` is old, the `accepted` stands" | Any `deferred` wins, and the latest counted `accepted` or `rejected` decides. |
| "I couldn't run `accept-scope`, but it passed when it was judged" | What cannot be read or run now is not approved: the PR waits for a person. |
| "Another PR was approved while the batch runs, I'll dispatch it too" | One `integrate` at a time: it goes in a later batch. |
| "The last deploy is nearly done, I'll merge now" | The deploy is clear only once the deploy loop has recorded it and `main`'s Postsubmit run succeeded. |
| "It's `BEHIND`, I'll send it back to be prepared" | `BEHIND` alone sends nothing back: the batch brings it together with `main`. |
| "It conflicts, I'll dispatch the merge agent here" | Preparing a PR is the implement loop's: move the issue back to `linear.states.working`. Two loops on one branch would race. |
| "No report came, so the batch is red" (or "so it merged") | It says neither: hand nothing back and post nothing from it. The next pass reads GitHub. |
| "The batch is red, and I can tell which PR broke it" | Every included PR is handed back. |
| "It's merged, I'll watch its deploy while I'm here" | The deploy is the deploy loop's (`factory-deploy`). |
