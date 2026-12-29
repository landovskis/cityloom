# User Guide and Software Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The documentation site has a User Guide tab and a Software tab, with Map, Street and Junction guide pages.

**Architecture:** Pages move into `docs/user-guide/` and `docs/software/` (and the same under fr-CA). A `slug` in each
page's front matter keeps its address. Two sidebars replace the two there are now.

**Tech Stack:** Docusaurus 3.10.2 (`just setup-docs` once, `just docs-build`).

**Spec:** `Documentation/superpowers/specs/2026-12-29-docs-user-guide-software-design.md`

## Global Constraints

- Tab labels: **User Guide** / **Guide d’utilisation**, **Software** / **Logiciel**.
- Every address published before is still published.
- Existing text is moved, not rewritten or extended; new words are only those this plan gives.
- English and fr-CA change together. fr-CA typography follows the OQLF, as in the existing pages.

## Review Focus

- A bookmarked old address (`/testing/levels`, `/architecture`, `/fr-CA/sharing`): still opens (Task 1, step 6).
- A sentence of a long table cell lost in the split, in either language (Task 2, step 4).
- A link to a heading that moved page, above all the French anchors: the build fails on it (Tasks 1 and 2).
- A link in the repository that no build checks (`CLAUDE.md`, `README.md`): names an existing file (Task 3, step 2).

Below, `EN` is `Documentation/site/docs` and `FR` is
`Documentation/site/i18n/fr-CA/docusaurus-plugin-content-docs/current`.

---

### Task 1: Move the pages and make the two tabs

**Files:**
- Move, under both `EN` and `FR`: `intro.md`, `projects.md`, `sharing.md`, `issues.md` to `user-guide/`;
  `getting-started.md`, `project-layout.md`, `coding-style.md`, `architecture/`, `testing/` to `software/`
- Modify: `Documentation/site/sidebars.ts`, `Documentation/site/docusaurus.config.ts` (navbar items),
  `Documentation/site/i18n/fr-CA/docusaurus-theme-classic/navbar.json`, `FR/../current.json`

**Interfaces:**
- Produces: sidebar ids `userGuideSidebar` and `softwareSidebar`; doc ids prefixed `user-guide/` and `software/`.

- [ ] **Step 1: Record the addresses published now**, before any change:
  `just docs-build && (cd Documentation/site/build && find . -name '*.html' | sort) > <scratchpad>/urls-before.txt`
- [ ] **Step 2: `git mv` the files** as listed above.
- [ ] **Step 3: Give each moved page its old address** as `slug:` front matter, in both languages: `/`, `/projects`,
  `/sharing`, `/issues`, `/getting-started`, `/project-layout`, `/coding-style`, `/architecture` and
  `/architecture/<name>`, `/testing` and `/testing/<name>`. Drop an `id:` or `sidebar_position:` that no longer applies.
- [ ] **Step 4: Fix the relative `.md` links** that cross the two folders (for example `../sharing.md` from
  `software/architecture/` becomes `../../user-guide/sharing.md`), in both languages.
- [ ] **Step 5: Sidebars and top bar.** `userGuideSidebar`: intro, projects, sharing, issues. `softwareSidebar`:
  getting-started, project-layout, coding-style, the Architecture category (as now), a Testing category (the items of
  `testingSidebar`, in order). Navbar: the two labels, User Guide first. Translations: `item.label.User Guide`,
  `item.label.Software`, `sidebar.softwareSidebar.category.Architecture` (`Architecture`),
  `sidebar.softwareSidebar.category.Testing` (`Tests`); remove the entries no longer used.
- [ ] **Step 6: Verify.** `just docs-build` passes, and
  `(cd Documentation/site/build && find . -name '*.html' | sort) | comm -23 <scratchpad>/urls-before.txt -`
  prints nothing.
- [ ] **Step 7: Commit** `docs: split the site into User Guide and Software`.

### Task 2: The Map, Street and Junction pages, and the Software overview

**Files:**
- Create, under both `EN` and `FR`: `user-guide/{map,street,junction}.md`, `software/overview.md`
- Modify: `EN` and `FR` `user-guide/intro.md`, `Documentation/site/sidebars.ts`

**Interfaces:**
- Consumes: the folders and sidebars of Task 1.
- Produces: addresses `/map`, `/street`, `/junction`, `/software`.

- [ ] **Step 1: Write the three guide pages** from the cells of the intro's pages table, cut into paragraphs at
  sentence boundaries. Headings (fr-CA in brackets):
  - `map.md`, "The map" (« La carte »): the Map cell, under "The details panel", "Network checks", "Streets on the map",
    "Presentations"; then the Transit cell under "Transit" (« Transport collectif ») and the Cycling cell under
    "Cycling" (« Vélo »).
  - `street.md`, "The street editor" (« L’éditeur de rue »): the Street cell, under "Details and notes", "Transform and
    templates", "Eye level", "Zones and what lies along the street".
  - `junction.md`, "The junction editor" (« L’éditeur de jonction »): the Junction cell, without subheadings.
- [ ] **Step 2: Shorten the intro's table.** Home and About keep their cells. The others read: Map "The city's streets
  and junctions on a map, with checks across the whole city"; Transit "The map, for buses"; Cycling "The map, for
  cycling"; Street "Edit one street"; Junction "Edit one junction", each ending in a link to its page. In fr-CA:
  « Les rues et les jonctions de la ville sur une carte, avec des vérifications à l’échelle de la ville », « La carte,
  pour les autobus », « La carte, pour le vélo », « Modifier une rue », « Modifier une jonction ».
- [ ] **Step 3: Software overview.** Move the intro's first paragraph's sentences on Rust, WebAssembly, Leptos and the
  server (from "It is written in Rust" on, and the server ones) to `overview.md`, "Software" (« Logiciel »), slug
  `/software`, with the intro's "Getting started" and "Architecture" links. The intro keeps "CityLoom is a street,
  junction and city-map editor. It runs in the browser, which keeps your work." and the server's offer to the person
  (optional sign-in and storing work). Add the four pages to their sidebars: map, street, junction after intro; overview
  first in Software.
- [ ] **Step 4: Verify no sentence was lost**, with a throwaway script in the scratchpad: split the six cells of
  `git show HEAD:<intro path>` (each language, using that commit's path) into sentences, strip link targets, and
  assert each is found in the new pages. Expected: none missing.
- [ ] **Step 5: Verify** `just docs-build` passes and `build/{map,street,junction,software}.html` exist, also under
  `build/fr-CA/`.
- [ ] **Step 6: Commit** `docs: give the map, street and junction guides their own pages`.

### Task 3: Update the paths named in the repository

**Files:**
- Modify: `CLAUDE.md`, `README.md`, `PRODUCT.md`, `.env.example`, `crates/cityloom_share/src/share/CLAUDE.md`,
  `tests/e2e/CLAUDE.md`, `scripts/ci/test_ci_changes.py`, `software/getting-started.md` and
  `software/project-layout.md` (both languages)

- [ ] **Step 1: Replace each old path** with its new one. Where a page says where the docs are, name the two folders.
- [ ] **Step 2: Verify.** Every path printed by
  `git grep -ohE 'Documentation/site/docs/[A-Za-z0-9/_.-]+\.md' -- . ':!Documentation/superpowers'` exists, and
  `python3 -m unittest discover -s scripts/ci -p 'test_ci_changes.py'` passes.
- [ ] **Step 3: `just check-format`** passes (`just format` first if not), then **commit**
  `docs: point to the documentation's new folders`.
