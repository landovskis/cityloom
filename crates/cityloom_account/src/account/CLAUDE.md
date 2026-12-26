# Account slice (`cityloom_account/src/account/`)

A crate of its own, `cityloom_account`, which `cityloom_editor` re-exports (`crate::account::…` there). `text`, `view` and `vm` are private outside tests: the root uses `draw_page` and `AccountPage`. Its `testing` feature, a dev-dependency only, opens the private modules. The test of a merge over the real records is the editor's, `src/across/account_vm.rs`.

Loaded when working in this folder; the root `CLAUDE.md` has the project-wide rules.

- Account page: `web/account.html`, `web/account.js`, `mount_account` (first `project::migrate::move_legacy_work`, before the view-model, the archive or the shell's sync are built: the page syncs as soon as it knows who is signed in). `vm.rs`: linked sign-ins, link/unlink, storage choice (`cityloom_ui`'s `RadioGroup` as two cards with their help line, checked only once the server has answered; shown and focused first until made; server choice merges and reports places sent/received, see `sync/`; turning off is confirmed, deletes the server copy, keeps the browser's; lists what is stored and what is encrypted), in-page deletion confirmation. `view.rs`, `text.rs`, `i18n/{en,fr}.ftl` (`account-*`).
- Header Sign in button/menu is the shell's `session` (`shell/session.rs`, `session_view.rs`, `session-*`, slot `#session-slot` on all app pages and Account). Shell "account" (`#account-btn`, `.account`) is the SETTINGS menu.
- `Ports.account` is the `Account` port (`me`, `providers`, `set_storage`, `unlink`, `delete`, `sign_out`; `AccountError` keeps the status; `FakeAccount`, `test_ports_full()`). `Page` has `path()` and `take_fragment()` (callback outcome read once, removed from the address).
