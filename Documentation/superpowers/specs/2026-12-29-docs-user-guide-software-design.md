# Design: the documentation site as User Guide and Software

## Intent

The site's one Documentation tab mixes pages for people who use CityLoom with pages for people who work on it. Give each
reader a tab of their own.

## Goals

- Two top-bar tabs, **User Guide** and **Software**, in English and fr-CA (**Guide d’utilisation**, **Logiciel**).
- The folders match the tabs: `docs/user-guide/` and `docs/software/`, the French pages likewise.
- Every published address stays what it is, by a `slug` on each moved page.
- Map, Street and Junction pages in the User Guide, made from the text of the Introduction's pages table.

## Non-goals

- No new how-to content: the text is rearranged, not extended.
- `Documentation/` itself keeps its name; `superpowers/` and the glossary stay.

## The pages

| User Guide (`user-guide/`)                  | Software (`software/`)                             |
| ------------------------------------------- | -------------------------------------------------- |
| `intro` (`/`)                               | `overview` (new, `/software`)                      |
| `map` (new, `/map`; with Transit, Cycling)  | `getting-started`, `project-layout`, `coding-style` |
| `street` (new, `/street`)                   | `architecture/*`                                   |
| `junction` (new, `/junction`)               | `testing/*`                                        |
| `projects`, `sharing`, `issues`             |                                                    |

The Introduction keeps what CityLoom is and a short table of its pages, each row linking to its page. Its paragraph on
Rust, WebAssembly and the server moves to the Software overview. The Testing tab goes: its pages become a category of
the Software sidebar.

## Approaches

- **Sidebars only:** smallest, but the folders would not say who a page is for.
- **Folders, same addresses:** files and site agree and web links keep working; the repository's paths need updating.
- **Folders plus the split of the pages table (chosen):** the second, and the User Guide gets pages that can be read,
  in place of very long table cells.

## Done when

`just docs-build` passes for both languages (it fails on a broken link or anchor), every address published before is
still built, and no file of the repository names an old path (dated specs and plans aside).
