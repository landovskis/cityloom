# Sync slice (`crates/util/storage/src/sync/`)

The editor library of `crates/util/storage`, `cityloom_storage`, which `cityloom_editor` re-exports (`crate::sync::…` there); paths below that start with `src/` are the editor's. Its `testing` feature, a dev-dependency only, opens `vm`, `testing.rs` (the server stand-in and the browser that syncs with it) and `hub::reset`. The tests that run the view-model over the real records are the editor's, in `src/across/`.

Loaded when working in this folder; the root `CLAUDE.md` has the project-wide rules.

Keeps a signed-in person's work on the server when they chose "Store my work on the server"; browser storage stays the working copy. Server side: `cityloom_api`'s `work` table and `/api/work`.

## Modules

- `model.rs` (no I/O): `cityloom-sync` document, `mark`, `decide`, `next_batch`.
- `repository.rs` coordinates local edits, incoming merges and outgoing batches. `save` and `save_edit` queue a record after a successful write. `queue` groups related puts and removals in one write of the sync document.
- `source.rs`: the ports the records come through: `RecordSource` (one kind in one project's storage), `ProjectSet` (the list, the work from before projects, the numbered rules' rename, a removed project's photos), `PhotoRecords` (what a photo is and whether a presentation names it) and `Sources`, one field for each. Every kind's source is in the slice that keeps it (`records.rs` of `city` (streets, junctions, area), `restriction`, `timeline`, `presentation`, `standards`, `project` (the `ProjectSet`)); `lib.rs::record_sources` puts them together, `shell::ShellPorts::records` hands them to the shell, which gives them to `SyncVm::new`. A new kind gets a source there; a photo has none: the photo store keeps it and answers later, so `local::Photos` reads, writes and removes it there (`presentation::records::PresentationPhotos` says what one is). The sync uses no slice above it.
- `local.rs`: stores' records as raw JSON by kind and wire key, through `Sources`; takes the ROOT storage and reads the project from the key (`split_key`), keeping each record in that project's documents (`ScopedStorage`). `ids` lists every project's records (`first` always, plus the listed ones, via `ProjectSet::records`, `project::store::records`, which includes the photos a presentation names) and each listed project's own record; a wire key the server would refuse is not listed but stays readable. A kind whose document is damaged or from a newer build in any project is not `usable` (`project`: the list's document): nothing read, listed, written or replaced; syncing says once it is paused. No place kind is `usable` either while work from before projects waits under the bare keys (`ProjectSet::legacy_waiting`, `project::migrate::legacy_waiting`): it would be read from `first`'s documents, which do not hold it yet, and go up as removals. Where the move can no longer run (it failed, then another project came) the pause lifts, so each push (`Run::push` and the keepalive `leave`) also leaves out (`repository::next_batch`, on a copy: the entry stays pending) any pending first-project record that `first`'s documents lack and the bare legacy document still holds (`local::legacy_hold`, read once per push, and only while a move is unfinished: a legacy edits or restrictions key kept, `project::migrate::legacy_kept`; the area only where the move would take it, `migrate::area_moved`: one outside Montreal stays under the bare key by design and holds nothing). A legacy document that cannot be read holds every record of its kinds (edits: streets and junctions; restrictions: rules). A record neither holds was removed, and its removal goes up.
- `hub.rs`: thread-local. Editors hook up with `watch`; stores' marks reach the sync through it; `enable`/`disable`/`stop` serve the Account page. Names a storage by `Storage::identity()`.
- `vm.rs` (`SyncVm`, built by the shell over the ROOT storage, never a project's: `new` panics on a `ScopedStorage`, release builds too), `text.rs`. Port: `WorkSync` (`pull`, `push`, `clear`; `FakeWorkSync`).

## Record

`kind` (`street`, `junction`, `rule`, `area`, `project`, `milestone`, `presentation`, `photo`, `standards`), `key` (wire key: place key, rule id, photo id, or `current` for the area, a project's presentation and its standards profile, bare for the `first` project and `<project>:<key>` for any other; a `project` record's key is the project id; max 200 chars of letters, digits, `~_.:-`), `rev` (account counter), `edited_at` (UTC to the ms, compares as text; server caps a future time at its clock), `deleted` tombstone (purged after 90 days), `body` (JSON sealed with AD `work.<kind>.<key>.<user_id>`). Keys, times, revisions are unsealed: the server matches and sorts on them.

A stale street or junction record (`city::edits::is_stale`) is not listed or read; one pulled (or answering a push as `superseded`) is not written: a stamped local copy, waiting or synced, is kept and resent on top of its revision; otherwise any local copy is removed and the record answered with a tombstone.

## Projects

- A `project` record's body is the list entry `{id, name, area, created_at}`; written by `ProjectStore::put_raw` (in place, or appended), removed by `ProjectStore::remove_raw` (entry, scoped keys, last-opened id), neither marking. The key names the project, whatever the body's `id`.
- A pulled record of a project the list lacks adds a placeholder (`ProjectStore::ensure`: name `PLACEHOLDER_NAME`, default area, `created_at` now, `placeholder: true`) so its places are reachable. A placeholder is never sent (`ids` skips it, `read` gives none), so it cannot replace the project's name elsewhere; the project's record replaces it, a rename makes it the person's. Removing a record of an unlisted project writes nothing.
- A copy of a shared design (`project::copies`, #221) is no project of the person's: `ProjectStore::list` does not hold it, so `projects`, `ids` and `read` never name it or its records, and nothing marks it.
- `ProjectStore::delete` marks deleted the project record and every record of the project (its documents' and those the sync document knows), in one `repository::queue`.
- `mark` refuses a key whose wire key the server would refuse (a 190-character key under a 14-character project id), or one whose wire key would name another project (`p-abc:w1` in `first`, `cityloom_util_ports_model::project_id::round_trips`): the edit stays on the device.
- Numbered rules are renamed per project, the old id going as `<project>:r<n>`.
- Removing a pulled `project` record removes that project's places, the device's waiting edits there too (the project was deleted elsewhere).

## Photos

`Kind::Photo`, one record per photo, key the photo id (wire key), body `{id, alt, mime, data}` (`data` base64, about 400 KB). A pulled body is kept only if it passes the checks a link's or a file's photo does (`PhotoRecords::photo`, which is `presentation::model::read_photo`: JPEG, a description of at most `MAX_ALT_CHARS`, at most 300 KB); else `local::keeps` says no and it is left on the server. The store (`PhotoStore`, keys `<project>:<photo id>`, `first:` included) answers later, so `local::Photos` carries them, not `local::read` / `write` / `remove`.

- Sending: each `Run::push` first asks the store for the waiting photos it has not read (`SyncVm::load_photos`) and keeps their bodies by wire key. **No run waits for that answer**: the other kinds go on; an answer that comes later calls `touch`, and the next run sends them. `next_batch` sends photos last, each alone, never in a `keepalive` batch.
- Only an entry's own `deleted` sends a removal. A waiting photo with no body (not read yet, not on this device, no store) is left out and stays pending. One the store does not give and no step names (`local::named`; a presentation that cannot be read counts as naming it) is dropped from the sync document: it could never go. A store that cannot be read at that moment counts as not giving it.
- Pulled: `put` (or `remove`), and the entry says so only once that is done (`Run::take_answers`). The revision (`doc.rev`) stays below a photo the store has not answered for or refused, so a pull brings it again; after a full pull it goes to 0. That saved pin is for the next page open: on this page, once the store has failed to take a photo, later runs pull from where the revision would have gone (`SyncVm::retry_at_next_page`, in memory, of that account and epoch), so a full or unusable store does not repeat the whole pull at every run. An entry already at the record's revision is not written again. A waiting live entry does not stand against a live record (a photo never changes under its id); a removal on either side competes by time as usual.
- **A removal can be taken back until the server has it.** A step or photo removed here can lose to a later presentation from another device that still names the photo, so (a) where an account is synced (`SyncDoc::user`) a removal keeps the bytes (`SyncDoc::removal_waits`: the panel, the archive import and the sweep leave them) and `absorb` removes them when the server accepts the removal; a refused or failed push keeps them; (b) a removal of a photo the presentation here names is never sent, whether the server's presentation stood or this device's was edited meanwhile: before a batch is built (`Run::withhold_named_removals`; a `keepalive` push carries no photo) it is taken back (`SyncDoc::withdraw_removal`: synced again, or waiting to go up where the server never had it). Where nothing is synced the bytes go at once. A project's deletion still removes its photos at once. The removal is taken back only once the store has answered whether it has the bytes (`Run::settle_withdrawn`), and is held back from the push until then, so a page closed meanwhile asks again at its next push. Without the bytes the entry is forgotten and the revision goes to 0, so the next pull brings the photo again.
- **A photo the kept presentation still names outlives its tombstone** (the other order: the removal was synced before this device's later presentation change). A pull's photo records are applied after all the others (`Run::merge`), so `local::named` answers for what stands (a presentation edited after the removal has a later revision than the tombstone). Where a tombstone, or a full pull that no longer lists the photo, meets a named one, the store is asked (`Run::ask_photo`, `Answer::Named`): with the bytes, they stay and the entry is marked live again at the tombstone's revision, edited now, so the photo goes back up; without them the removal is taken.
- A full pull's ghosts (a photo still named aside, above): the entry is forgotten and the photo removed from the store (whether it was there is not asked).
- A project removed here or by the sync loses its photos from the store (`ProjectSet::forget_photos`, which is `project::store::remove_photos`); `ProjectStore::delete` marks them as it does the other records.
- 413 for a photo, whatever the limit, blocks that photo alone and says `sync-too-large-photo`: the account is not held to be full, and the rest goes on.

## `/api/work`

- `GET ?since=<rev>&start=<rev>&epoch=<uuid>` -> `{user, epoch, rev, more, records}`, revision order, 500 a page.
  - `since` moves page to page; `start` is where the pull began (the server judges the device's right to its revisions by it); `epoch` is the copy last read (`users.work_epoch`, new each time storage is turned on). A pull from 0 gets live records only, no tombstones.
  - `user` differing from the page's account: stop and ask `/api/me` again (`SyncVm::on_account_changed`). The document switches account only after the first page proves the session's, so two tabs on two accounts do not flip it.
  - `error: "corrupt"` with no body: leave the record alone.
- `410 resync` (`start` older than a purged tombstone, or `since` above the account's rev): pull everything, drop what the server no longer lists. `410 reset` (other epoch): storage was turned off and on meanwhile.
- `PUT {records: [{kind, key, base_rev, edited_at, deleted, body}]}` (max 100, body max 1 MiB) -> `{rev, results: [{kind, key, status, rev, record?}]}`; `status` `accepted` | `superseded` (server's newer record comes back).
- `413 {"error": "too-large", "limit": "record"|"records"|"bytes"|"batch"}`: batch refused whole (account cap 5,000 records, 16 MiB sealed). `400` bad JSON/key/time. `409 storage-off` any call while storage is not on the server. `401 signed-out`.
- `DELETE`: removes the server copy, new epoch (other devices reset, keep their places). The app never calls it.

## `cityloom-sync` document (version 1)

- A photo's entry is named `picture/<key>`, not by its wire kind `photo` (`Id::name`): the build before photos (Part A) shares the document through local storage, has no photo store, and would send a `photo/` entry as a removal from any tab left open over the deploy. It cannot read `picture/`, so it skips these entries and keeps them when it saves. Do not rename it back.
- Per `<kind>/<key>`: `edited_at`, `pending`, `deleted`, `rev` (last seen), `blocked`. Plus `user`, revision pulled up to, `epoch`.
- Another account starts at rev 0, keeps pending, drops what was synced to the other.
- Unreadable: copied once to `cityloom-sync-damaged`, replaced by an empty one with `unmarked_at` = epoch (`stamp(0)`), so the stores' records count as edited then and the server's copy wins (they go up only where the server has none; `claim_unmarked` clears it).
- Newer version: neither read nor written.
- `kinds` (CLM-113, `model::KINDS`, 3: `presentation`, `photo` and `standards`, the kinds past the first six): the record kinds the revision accounts for. Keeping photos (CLM-125) needed no new value: `photo` was already counted, and a build that knew the kind but could not keep one (`local::keeps` said no) left its revision before it, so it is pulled again. An older build moved its revision past records of a kind it did not know without keeping them, so a run on a document below `KINDS` (one an older build wrote: the field is absent) pulls from 0 once, as a resync does (pending work kept; synced ghosts dropped), and a full pull sets it, a skipped record included (the revision stops before it, so it is pulled again). A new document starts at `KINDS`.

## Marking

- The stores use `sync::repository` after saving local changes. A selection that leaves the design unchanged keeps the original timestamp. Moving a place to another key queues the old key for removal with the replacement.
- A refused mark leaves the local edit in place. The editor or the sync view-model reports it. The page tracks the affected records until a later save queues them or the browser saves a mark for a newly discovered record. A reply to an earlier push cannot clear a later failure.
- The sync's own writes (`RestrictionStore::{put_raw, remove_raw, rename_numbered}`, `edits::Draft::{put_raw, remove_raw}`, `ProjectStore::{put_raw, ensure, remove_raw}`) never mark.
- Latest `edited_at` wins per place; a pulled record replaces the local one unless the local waits with a later time.

## When it runs

Page open with storage on the server; 250 ms after a write (not within 2 s of the last run); tab shown again; `online` (these two also ask `/api/me` again if the page could not learn who is signed in: `ShellVm::network_back`, `SessionVm::recheck`); `pagehide` as a `keepalive` push cut to 60,000 bytes (`sync::model::KEEPALIVE_BYTES`). The shell's `pagehide` calls `hub::flush()` first so the last edit is marked whatever the handler order.

## Failures

- `410 resync`: full pull. `410 reset`: turn-on merge `SyncDoc::restart` (every record competes again with its own time; nothing removed locally).
- `409 storage-off`: stop. `SyncVm::disable` forgets the server's numbers (`user`, `epoch`, `rev`, each record's `rev`) but keeps every record pending with its `edited_at`, so a stale copy cannot beat a later edit when storage is turned on again.
- A batch (`next_batch`) takes the places first, then milestones, then photos, each milestone and photo alone: they are large, so a full account (16 MiB) or an oversized request holds back history and pictures, never the work they describe.
- `413`: retry one record at a time; the one refused alone is `blocked` (local, out of batches until the place is edited again), its limit said once.
- A skipped record (paused kind, or `corrupt`, which goes through `decide`, or a live one this build cannot keep: `local::keeps`, a photo or a presentation of an unreadable shape, a presentation of a newer version, a standards profile from a newer build or with figures it refuses) stops `rev` just before the lowest such record (`Run::skip`), so it comes back and only it and what follows are pulled again; it is never a failed apply and never stops the run before its push. One this build cannot keep gives the status `Newer`, "Some work on the server cannot be read by this version of CityLoom", shown where the status is, unless work still waits to be sent. A place superseded by a record that cannot be applied stays marked but is not resent in that run. The cost, accepted rather than keep a per-record skip list: while such a record is on the server, every run pulls everything from it on again, photo bytes included, until this device can read it or the record changes.

## Rules, editors, account

- Area rules get ids `r-<32 hex>` where storage has randomness (`Storage::random_hex`; test fake has none unless asked, so tests' `r1` stay); existing `r<n>` are renamed once at first sync.
- Editors reload a place a sync changed (`StreetVm::watch_sync`, `JunctionVm::watch_sync`) and say "Updated from another device." or "Your change to this place was replaced by a later one."
- Opt in (`hub::enable`): merges, says places sent/received (`Report`: streets, junctions, rules, the area; a `project` record, a `milestone`, a presentation, a photo and a project's `standards` profile are no place, `Kind::is_place`). Opt out: confirmed; the server deletes its copy in the transaction that records the choice (`set_storage`); the page forgets the server's numbers, the browser's work stays. Storage off -> on gives a new `work_epoch`; choosing it when already on changes nothing. Deleting the account removes the rows.

## Known limits

- A photo store that never answers holds back the removal of a photo the presentation names (`withhold_named_removals`), and so the status stays "not synced", until it does.
- A step that names a photo this device cannot get (never uploaded, or a presentation synced from a device that lacked them; "Edit a copy" and an archive import drop such references instead) leaves that photo waiting, so the status stays "not synced" until the photo arrives or no step names it.
- A device with no photo store (no IndexedDB) never takes pulled photos, so its saved revision stays below the first of them and each page open pulls from there again.
- An editor reloaded by a sync keeps no undo history for that place.
- The map page does not redraw a place a sync changed (reads the city on open).
- The area chosen on one device replaces another's when its page next opens.
- Rules list is in id order, so a random-id rule can land anywhere.
- Work held after a failed move from before projects is not retried once another project is listed: the migration runs only where the list is empty or holds nothing but `first`, so that work stays pending and unsent (never a removal) until the person deletes the other projects or a later change lets the migration merge into `first` beside other projects.
- "Received" at opt-in is 0 in normal use (server copy is per account; turning storage off empties it).
- **A project's profile (`Kind::Standards`, CLM-113):** `standards::records` keeps `cityloom-project-standards` (`standards::per_project`) as the document, checked by `per_project::parse`; a damaged or newer one pauses the kind. A profile record of a project the list does not hold is kept under that project's keys and adds no placeholder project (it waits for the project's own record; a project an older build deleted never comes back for it). Removing it blanks the document: the project follows the browser's choice again.
