# Presentation slice (`src/presentation/`)

Loaded when working in this folder; the root `CLAUDE.md` has the project-wide rules.

Presentation mode (CLM-124, CLM-125): one presentation per project, a title step, a step per place with the advocate's own words and photos, and a closing step.

- `model.rs` (no I/O, no wording, serde): `Presentation { language, title, presenter, closing, after, steps }` and `Step { place, title, line, photos }`, the document as the spec gives it (`language` is kept as `en` / `fr`). Each edit (`set_title`, `set_presenter`, `set_closing`, `set_after`, `add_step`, `remove_step`, `move_step`, `set_step_title`, `set_step_line`, `add_photo`, `remove_photo`) returns `Result<(), Refused>` and changes nothing when it refuses. `Refused` is data only (`TooLong`, `TooMany`, `Duplicate`, `Unknown` for an index out of range, `Unusable`, `ReadOnly`, `PhotoFull`); `said()` gives its message key `presentation-refused-<kebab>`. The limits are constants (`MAX_STEPS` 20 is a hard limit, `WARN_STEPS` 5 a soft one: `too_long_to_speak`). `shown` lists what the presentation shows (`Shown::Title`, a `Place` per step whose place the caller's resolver finds, `Closing`) and the indices of the steps whose place is gone.
- May use `shared` only. Never another slice, a view-model or a view.
