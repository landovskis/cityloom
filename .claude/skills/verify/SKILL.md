---
name: verify
description: Use before opening or updating a CityLoom pull request, before calling a change done, fixed or ready to merge, or when asked whether a change was verified. Also when a browser test fails locally and it must be settled whether the change broke it.
---

# Verify a change before its pull request

Presubmit runs only the browser tests tagged `@smoke`. Whatever else a change breaks shows after the merge, on `main`, and stops the deploy. So the whole selection runs here first, and someone uses the change once.

Not for the software factory's pull requests: `factory-evidence` and `factory-accept` cover those.

## 1. Run the tests

```sh
just test            # needs DATABASE_URL: `just db` prints it
just format-check
just test-scripts    # when scripts/, .claude/, website/ or the issue system changed
just verify          # the browser tests the change needs, in all three tiers; `--list` says which
```

Run `just verify` as it is. Its list comes from the files changed, by CI's own rules, and a test often breaks on a page the change does not name: a button added to the junction's tools broke `editors.spec.ts`. It counts uncommitted files, takes a free port and makes its own database. The full list takes minutes, so run it in the background. After a fix, run the failed spec alone (`just e2e tests/<name>.spec.ts`), then `just verify` once more on the final code.

When it says no browser test covers the change, go on to step 2 if the change can be seen in the app at all.

## 2. Use the change

Do in a real browser what the person the change is for would do, from the page they start on. A passing spec, or a screenshot of a page that loaded, is not this step.

- Real streets: a worktree has no city data. Link the main checkout's: `mkdir -p web/data && ln -sn <main checkout>/web/data/metro web/data/metro`. Then `E2E_PORT=<free port> just serve`, after `just build`.
- Try one case likely to break: an empty project, a read-only link, undo, a reload, a phone's width.
- When wording changed, switch to French and look again.
- After a rebuild, reload past the cache (`CLAUDE.md`, "Real-browser checks").

A change with nothing to see (CI, a script, a refactoring) is exercised by running the thing itself, such as the command that changed.

## 3. A failing test

It is this change's until shown otherwise. "Already broken" needs the same test failing on `origin/main` without the change: run it there, in a worktree of its own, or cite the postsubmit run that shows it. If it passes there, fix the change, or the test when the new behaviour is intended, and say so in the pull request.

Passing on a second run is a flaky test, not a pass: name it in the pull request.

## 4. Write the Proof section

In the pull request's body, from output you have seen, never in advance:

```markdown
## Proof

- `just verify`: ui (every spec), integration, e2e passed at <commit>.
- `just test`, `just format-check`: passed.
- Used it: <what was done, on which page, and what was seen>. <screenshot, for a visual change>
- Not checked: <what, and why>.
```

All four lines are always there. A step that was skipped goes under "Not checked", with the reason. If the code changed after a run, run it again or give the commit that was tested.
