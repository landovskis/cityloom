# What to look for in a review

For every review of a CityLoom change, by a person or an agent. `CLAUDE.md` and the folder `CLAUDE.md` files say how the code works; this file says where its bugs have been. The tests, the guards and CI have usually passed already: look for what they cannot see.

## Checks

Answer each one that the change touches, by following the changed value or control to every place that reads it, not only the lines of the diff.

1. **Saved work.** Take a design saved before this change and open it with the new code. Does it load, still find its street or junction, and mean the same? If nobody edited it, does it still count as unedited, with no new revision? A field added to a kept type also enters every comparison of that type (`==`, "edited", "same section", the before and after): should it? When what is kept, or what the importer makes, changes, is its version raised (`VERSION` of the store, `IMPORTER_VERSION`), and is the older form still read? The same goes for exported files, share links and synced copies.
2. **Mirrored, reversed and split streets.** Does it hold where people drive on the left (`for_side`, `set_region`), on a street turned round (`reversed`), and on one with several stretches (`zones`), each with pieces of its own? Every field that has a side or a direction turns with the piece, in the base section and in each stretch. A change made to one stretch does not copy that stretch's data to the others.
3. **Real map data.** For a new rule of the importer, think of the other OpenStreetMap ways that match it: short pieces in line, one-way streets, loops, missing, contradictory or `separate` tags, `both` against one side. The small fixture passing is not evidence. Say which real case would go wrong.
4. **Every page that shares it.** For each element the change adds to, removes from or restyles in a page, take the `id` or class of what holds it and search `web/*.css` and `tests/e2e/tests/` for that name. Read every rule and assertion found, above all `:empty`, `:not(:has(…))`, `toBeHidden`, `toHaveCount` and orders of focus, and say for each whether it is still true, on a read-only page (`&view=1`) too. An assertion that the change makes false is a finding: presubmit does not run most of these specs. Look also at a phone's width and at the comparison page.
5. **Words against code.** Read each new or changed sentence, in the interface, the docs and the comments, and hold it to what the code does in every case it covers. Then the French: the same meaning, the glossary's terms (`Documentation/glossary-fr-ca.md`), numbers and units in the page's language.
6. **Server input and logs.** Can any request, signed in or not, cause a 5xx, a long query, or an error line for each call? Is what reaches Postgres checked first? Can a log line, an error or a test's output hold a key, a token, an address or a person's work? During a deploy the old and the new server run together on one database: do both still work?
7. **Tests that check less.** For each test or assertion the change removes, skips, loosens or gives more time, say what still covers what it checked. If nothing does, that is a finding.

## Severity

**Important**: saved work lost, changed or wrongly marked as edited; a street or junction drawn or read wrong; a page that breaks, or cannot be used with a keyboard; a server failure or a leak; a statement to the person that is false; a test that would pass without the change. Everything else is a nit: give at most five, and only the count of the rest.

## Leave out

- What `just format`, the compiler and the guards check: layout, warnings, wording outside the `.ftl` files, dependencies between slices, folders, shared controls.
- Generated or copied files: `third_party/*.lock`, `MODULE.bazel.lock`, `pnpm-lock.yaml`, `Documentation/site/package-lock.json`, `web/design-system/`, `web/glyphs/`, `web/licenses/`.
- Problems that were there before and that the change does not make worse.

## A finding

Give the file and line, the input or steps that make it go wrong, and what the person would see. Check it against the code around it first; if you could not, say what you did not check. When a check above found nothing, say so in one line with what you looked at.
