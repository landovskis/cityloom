# A street's step (`streets/cityloom_presentation_street/src/presentation_street/`)

Loaded when working in this folder; the root `CLAUDE.md` has the project-wide rules.

A plugin of the presentation: the `StepKind` for a street. A street's step shows two maps in plan, framed to its box.

- A street's drawing carries `alts`, what its two maps are said to draw: the street seen from above, piece by piece with widths, stretch by stretch, then the raised elements (`Seen`, compared between the street editors, not the GeoJSON); Lists are joined two at a time by messages (`presentation-map-list`, `-stretches`). After says it is the same as Before where it is. Not `drawing::alt`, which speaks of the 2.5D figures.
- Its words are `presentation-map-*`, in its `i18n/`.
