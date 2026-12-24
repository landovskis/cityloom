# Evidence steps: CLM-127 (presentation mode offline)

Head SHA: 8457b718c6717fe6d4fe540acfcf3ca8cb415306

Screenshots are 1280x800, from a throwaway browser spec (deleted afterwards) with the offline worker allowed, Plateau fixture data. Home directory paths in the text captures are shortened to `~`.

1. Opened the map's Presentation panel before Make ready: status "Not ready to run offline" and the "Make ready to run offline" button — 1-not-ready-en.png
2. Pressed Make ready and waited for the keep: status "Ready to run offline (as of December 24, 2026, 01:33 UTC)" — 2-ready-en.png
3. Cleared the browser's HTTP cache, cut the network, opened present.html (answered by the worker) and stepped to the street: Before and After maps drawn, step 3 / 4 — 3-present-offline-en.png
4. Did the same with the app and presentation in French (fr-CA): "Avant" / "Après" maps drawn offline, step 3 / 4 — 4-present-offline-fr.png
5. Opened the French map panel after Make ready: "Prête à fonctionner hors ligne (en date du 24 décembre 2026, 01:33 UTC)" — 5-ready-fr.png
6. On a copy of the site, made ready, changed app.css (a newer build), refused the automatic keep's page request with a 404 and reopened the panel: "Out of date (new version)" — 6-out-of-date-en.png
7. Ran `just e2e tests/offline.spec.ts --workers=1 --reporter=list`: 12 passed, including a presentation running with the network cut — 7-offline-spec.txt
8. Ran the account-server spec's "with the offline worker installed" block against Postgres: 1 passed (sign-in and sync are not answered by the worker) — 8-worker-past-editors.txt
9. Ran `cargo test -p cityloom_editor offline`: 14 passed, 0 failed — 9-native-tests.txt
