# Archive slice (`src/archive/`)

Loaded when working in this folder; the root `CLAUDE.md` has the project-wide rules.

- Portable design archive (#74; format and choices UNVERIFIED): Export/Import design on the Account page (`#archive-slot`, mounted by `mount_account`; works signed out).
- `model.rs` (no I/O): ONE JSON document: `kind: "cityloom-design"`, integer `format_version` (1; higher refused), `app_version`, `created_at`, `source` (area key, tile checksum, importer version; informational), `area` (informational; import never changes the chosen area), `edits` (raw `cityloom-edits`, written by `Draft::to_json`, read `edits::VERSION - 1`..`NEWEST`), `restrictions` (raw `cityloom-restrictions`, v1), `presentation` (raw `cityloom-presentation`, optional, left out where there is none; one `PresentationStore::can_keep` refuses is ignored on read, not an error).
- Unknown fields ignored; `notes`, `scenarios` reserved, neither read nor written.
- NOT exported: `cityloom-sync`, account/session, `cityloom-lang`, theme, `cityloom-network:<key>`.
- File: `cityloom-<day>.cityloom-design.json`, never a bare `.citymodel` (that is `citymodel_builder`'s).
- `parse_and_validate` checks all before keeping anything. Refuses: over `MAX_BYTES` (10 MB), not JSON, wrong `kind`, damaged header/edits/rules, newer format, edits newer than `NEWEST` or older than 4, rules newer than 1, non-object record, key sync cannot carry (including one that starts with another project's id and `:`, which in `first` would travel as that project's: `shared::project_id::round_trips`). A presentation is not checked this way (see above). Each is an `ArchiveError` as `Said` (`archive-error-*`, ending "Nothing on this device was changed.").
- A stale street or junction record (`city::edits::is_stale`: unstamped or `import` below 11) is dropped when the archive is read (`fresh` in `read_edits`), so it is never counted, planned or applied; `Archive::stale()` counts them, and an import that left nothing (`Archive::is_empty`) because of them says `Outcome::StaleOnly` (`archive-stale-only`), not "already on this device".
- `plan_import` per place key, and the presentation as one more (key `current`): `New`, `Same`, `Conflict` (JSON equality of raw record). `apply(Choice::KeepMine | UseArchive)`: new records always; conflicts only with `UseArchive`, chosen once for the whole import.
- Writes: `edits::Draft::put_raw` (one write; unreadable records untouched) and `RestrictionStore::put_raw`, not `CityStore::write_street` (needs network loaded); then the presentation by `PresentationStore::put_raw` (written last); then `sync::model::mark` per record. Failed write restores the documents written before it.
- Damaged/newer local edits, rules or presentation stop import (`LocalEdits`/`LocalRules`/`LocalPresentation`) only if the archive has records for them; no copy aside, no write. Export refuses where one of them is unreadable; no file when no work.
- Port `ArchiveFiles` (`save`, `pick` with callback; `FakeArchiveFiles`; `BrowserFiles` in `platform.rs`: Blob download, never-attached `<input type=file>`).
- Per project: the pages build it with `ArchiveVm::for_page(root ports)`, over the project `project::context::peek` resolves (the page's, else the one opened last); with none, every command (export, import) does nothing and nothing is written. Export holds only that project's work; import writes only its documents (`<key>@<project>`) and marks only its records (tests `an_export_from_a_project_…`, `an_import_into_a_project_…`).
- `ArchiveVm`: conflict question focused on "Keep mine", `Escape` cancels, result focused and announced. E2E: `tests/e2e/tests/design-archive.spec.ts` (`archive.spec.ts` is the area archive's).
- Known limits:
  - Conflict decided for the whole import, not per place.
  - Rule ids `r<n>` of devices that never synced collide as conflicts (random ids avoid it).
  - Archive unsigned, unencrypted.
  - Area recorded but not applied: work for another area is an orphan until that area is opened.
  - Records the build cannot read pass through unread.
