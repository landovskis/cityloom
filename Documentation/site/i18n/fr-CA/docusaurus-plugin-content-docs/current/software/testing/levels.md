---
title: Paliers de tests
sidebar_label: Paliers
slug: /testing/levels
---

# Paliers de tests

Cette page décrit chaque palier de tests, et les gardes. La recette et la tâche d’intégration continue qui exécutent
chaque palier, l’endroit où va un nouveau test et la racine des chemins de l’éditeur sont dans la
[vue d’ensemble](index.md).

## Tests unitaires du modèle

Chaque fichier du modèle garde ses tests à côté du code, dans un `#[cfg(test)] mod tests` : par exemple les fichiers
de `street/model/`, et `crates/streets/cityloom_streetsmodel/src/cut.rs`, `graph.rs`, `osm.rs`, `importer.rs` et `corridor.rs`. Un
modèle ne contient ni Leptos ni formulation. Une modification renvoie un `bool`, et un refus porte une raison : un test
appelle donc la règle et lit ce qu’elle renvoie. `bazel test //crates/cityloom_shell:unit --test_arg=shell::vm` exécute un seul module; le nom complet d’un
test fonctionne aussi.

`crates/streets/cityloom_streetsmodel/src/street/rules.rs` énonce des règles vraies pour toute rue, comme « un élément que personne n’a
modifié reste tel qu’il a été lu, de quelque façon que sa rue soit tournée », et essaie chacune sur 256 rues créées
au hasard avec `proptest`. Les rues sont les mêmes à chaque exécution : une demande de fusion n’échoue donc jamais à cause
d’une rue dont elle n’est pas responsable. `bazel test //crates/streets/cityloom_streetsmodel:unit --test_arg=rules --test_env=PROPTEST_CASES=100000 --test_env=PROPTEST_RNG_SEED=1`
cherche plus loin. Une règle qui dit seulement que faire une chose deux fois redonne la rue ne suffit pas : une étape
oubliée la respecte. Il faut dire ce que la faire une seule fois doit donner.

## Tests des modèles de vue

Un modèle de vue n’atteint le navigateur que par les ports : ses tests s’exécutent donc en natif contre leurs
doublures, dans `shared/ports.rs`.

- `test_ports()` donne un ensemble de ports avec un `RecordingAnnouncer` (ce qui a été dit à un lecteur d’écran) et un
  `MemoryStorage`, que le test peut lire.
- `test_ports_with_time()` y ajoute un `ManualScheduler` : le travail différé ne s’exécute que lorsque le test appelle
  `advance(ms)`.
- D’autres fonctions du même fichier ajoutent le reste, comme `test_ports_with_fetcher()`, dont le `FakeFetcher` garde
  chaque requête jusqu’à ce que le test y réponde.

Les tests des modèles de vue sont les `mod tests` de `street/vm/mod.rs`, de `junction/vm/mod.rs` et de
`map/vm/mod.rs`, entre autres. La synchronisation est testée de la même façon, contre un serveur en mémoire :
`ServerSim` et `Device` dans `sync/testing.rs`, et `device()` dans `across/sync_vm.rs`.

## Tests de composant

Un test de composant rend une vue en HTML sur l’hôte, avec `shared::testing::html` (`shared/testing.rs`), et lit le
balisage. Ils se trouvent dans le `tests.rs` de chaque tranche : `account`, `archive`, `junction/view`, `map/view`,
`presentation`, `project`, `share`, `shell`, `standards`, `street/view`, `sync` et `timeline`.

Les tests de composant des commandes partagées sont dans le code, dans `crates/cityloom_ui/src/` : les `mod tests` de
`radio.rs`, de `stepper.rs` et de `section.rs`, avec la fonction `testing::html` propre à cette caisse
(`testing.rs`). `just test-host cityloom_ui` les exécute.

## La vérification de la construction wasm32

`just test-wasm` exécute `scripts/ci/bazel.sh wasm` : un `bazel build --platforms=//bazel/triples:wasm` des cibles `web`
de l’éditeur, du générateur de PDF du rapport et des modèles cyclable et de transport collectif, et donc de toutes les
caisses sous eux. La recette n’exécute aucun test : elle vérifie les types du code sous `cfg(target_arch = "wasm32")`, que
les tests sur l’hôte ne compilent pas.

## Tests du serveur

Les tests du serveur sont répartis dans trois caisses :

- `crates/cityloom_api/tests/` : `api`, `area_api`, `areas`, `auth_flow`, `data_mount`, `providers`, `rotate`,
  `share_api`, `static_files`, `transit_api`, `unavailable` et `work_api`, avec leurs outils dans `tests/support/mod.rs`.
- `crates/cityloom_store/tests/`, la base de données : `area_db`, `db`, `no_plaintext`, `share_db`, `transit_db`,
  `transit_facts_db` et `work_db`.
- `crates/cityloom_worker/tests/`, les tâches de fond : `jobs_db` (les purges contre une base de données), `transit`
  (le moment de la récupération hebdomadaire) et `facts` (les renseignements sur le transport en commun calculés, contre
  un faux site et un faux entrepôt).

- Un test qui a besoin de la base de données est un `#[sqlx::test]`. Il reçoit une base de données neuve sur le
  Postgres que nomme `DATABASE_URL`. `areas`, `data_mount`, `providers`, `static_files`, `unavailable`, `facts` et `transit` n’en ont
  aucun.
- `TestApp` (dans `tests/support/mod.rs`) est le routeur du serveur sur un `PgRepo`, avec des clés de test fixes et
  une horloge fixe. Son `Browser` garde des témoins devant le routeur, et `sign_in` le connecte par le faux
  fournisseur.
- `api`, `area_api`, `auth_flow`, `providers`, `rotate`, `share_api`, `transit_api` et `work_api` exigent la fonctionnalité
  `test-provider` du serveur. `just test-host` l’active chaque fois que le serveur est testé.

`just test-host` refuse de s’exécuter sans `DATABASE_URL`, quelles que soient les caisses qu’il teste.

## Tests de `cityloom_streetmodel_builder` et de `cityloom_streetsmodel`

`crates/streets/cityloom_streetmodel_builder/tests/` contient les tests de la chaîne (`archive`, `city`, `commands`, `ctrl_c`, `download`,
`places`, `prepare`, `progress`, `replication` et `tiles`) et ceux de l’importateur, qui forment une seule caisse de tests, `tests/importer/` :
`import.rs`, `real_city.rs`, `signs.rs`, `sources.rs` et `projection.rs`, avec de petits extraits OpenStreetMap comme
`boulevard.osm` et `split_block.osm`. Les tests de `cityloom_streetsmodel` sont dans le code (voir
[Tests unitaires du modèle](#tests-unitaires-du-modèle)). `cityloom_streetsmodel::IMPORTER_VERSION` augmente chaque fois que
ce que produit l’importateur change pour les mêmes données.

### Comparer l’importateur avec lui-même

Les tests de l’importateur vérifient des cas choisis. Pour savoir qu’un changement laisse intact tout ce que
l’importateur produit, comme une partie réécrite, comparez des réseaux entiers. Avant le changement :

```sh
just importer-snapshot
```

La commande garde les extraits OpenStreetMap du dépôt, et les réseaux que l’importateur en tire, dans
`data/importer-snapshot`. Donnez-lui des fichiers ou des dossiers pour en garder d’autres. Après le changement :

```sh
just importer-check
```

La commande importe de nouveau les mêmes fichiers et échoue dès que quelque chose diffère : une route, une voie, une
jonction, une source, l’emplacement sur la Terre ou une clé sous laquelle des modifications sont gardées. Les
positions, les longueurs et les largeurs peuvent différer de 1 cm (`--tolerance-m` change cet écart). Le code est
dans `crates/streets/cityloom_streetmodel_builder/examples/network_parity/`; ses propres tests s’exécutent avec ceux de l’outil, mais
aucune tâche de CI ne fait la comparaison.

## Tests du rapport et du PDF

- `cityloom_report` a ses tests dans le code, dans `crates/reporting/cityloom_report/src/lib.rs`.
- `crates/reporting/formats/pdf/tests/pdf.rs` écrit des PDF avec `write_pdf` et les relit avec lopdf.
- Les tests de l’éditeur écrivent le rapport par l’écrivain de PDF : `cityloom_report_pdf` est l’une des dépendances
  de développement de l’éditeur, et reste donc hors de la construction de l’éditeur lui-même. `scripts/build.sh` échoue
  si le JavaScript de l’éditeur exporte `report_pdf`.
- Dans le navigateur, `tests/e2e/tests/report.spec.ts` lit le PDF que fait une page avec `pdfjs-dist`.

## Tests dans le navigateur

Les tests dans le navigateur sont des spécifications Playwright, `tests/e2e/tests/*.spec.ts`, exécutées contre le
site que Bazel construit (`//:site`) et un serveur construit avec le faux fournisseur. `tests/e2e/tiers.json` donne à
chaque spécification un seul niveau, et chaque niveau est une cible de test de Bazel (`//tests/e2e:ui`,
`:integration`, `:e2e`) :

- **Interface** (35 spécifications) : une page, le réseau simulé, le serveur statique seulement; ni base de données ni
  archive. `just e2e-ui`.
- **Intégration** : `account-server`, `share` et `sync`, contre le vrai serveur et un Postgres (`DATABASE_URL`).
  `just e2e-integration`.
- **Bout en bout** : `archive`, `delivery` et `serve`, sur un serveur qui extrait l’archive empaquetée, et la
  livraison du site par le vrai serveur. `just e2e-archive`.
- **`archive_also`** : `map` et `street` sont des spécifications de l’interface que le niveau de bout en bout exécute
  de nouveau sur l’archive extraite.

`tests/e2e/playwright.config.ts` crée un projet Playwright par niveau, et lève une erreur quand une spécification n’est dans
aucun niveau ou dans deux. Avec `E2E_ARCHIVE=1`, seul le projet de bout en bout s’exécute, avec les spécifications
d’`archive_also` en plus. Chaque projet est Desktop Chrome en 1440 sur 900. Dans l’intégration continue, un test en
échec est repris une fois, `test.only` fait échouer l’exécution, et deux processus travaillent. Le serveur est celui
que Bazel construit avec le faux fournisseur, démarré avec `FAKE_PROVIDER=1` et des clés de test fixes sur un port
libre; aucune exécution ne réutilise un serveur.

La cible d’un niveau contient tout ce qu’il lui faut : le site, le serveur, les données d’essai changées en tuiles du
réseau (`//tests/e2e:fixtures`), un Chromium sans interface à version fixe et les paquets npm. Bazel n’exécute pas un
niveau de nouveau quand rien de cela n’a changé. Les cibles sont `manual` (`bazel test //...` les laisse de côté) et
`exclusive` (une seule à la fois). `just e2e` exécute les trois; avec des spécifications, elle exécute celles-là,
chacune dans son niveau : `just e2e tests/street.spec.ts`. Les rapports et les traces sont dans
`bazel-testlogs/tests/e2e/<niveau>/test.outputs`. `just e2e-debug tests/street.spec.ts` montre une spécification dans
une fenêtre de navigateur (`just setup` une fois).

## Les gardes

Les gardes sont des tests sur le code lui-même. Ils s’exécutent avec les tests sur l’hôte.

- **`i18n_guard.rs`** échoue sur une formulation dans les fichiers de sa liste `MIGRATED` (`LEFT_OUT` nomme les
  quelques fichiers laissés de côté, chacun avec sa raison), sur un identifiant de message utilisé qui n’est pas dans
  les deux langues, sur un fichier d’une tranche traduite qui n’est dans aucune des deux listes, et sur une entrée
  morte d’`ALLOWED_LITERALS` ou de `NOT_MESSAGE_IDS`.
- **`dependency_guard.rs`** échoue sur une utilisation d’une autre tranche que son tableau `ALLOWED` ne permet pas, sur
  un manquement à une règle des couches ou des bibliothèques que son tableau `EXCEPTIONS` ne laisse pas passer, sur une
  entrée que rien n’utilise ou qui n’a pas de raison, et sur un dossier du `src/` d’une caisse de l’éditeur qui n’est
  pas dans `SLICES`. Le code des tests en est exempté.
- **`figures_guard.rs`** échoue quand un chiffre noté comme vérifié auprès de son document (`shared::sources::FIGURES`) a
  une autre valeur dans CityLoom, et sur un chiffre du tableau auquel aucune tranche ne donne de valeur.
- **`layout_guard.rs`** garde les fichiers de `street/`, `junction/` et `map/` dans `model/`, `vm/` et `view/` : leur
  racine ne contient que `mod.rs`, `CLAUDE.md` et `i18n/`. Elle ne laisse aussi à `editor/cityloom_editor/src/` aucun dossier
  sauf `across/`.
- **`ui_guard.rs`** échoue quand une tranche dessine elle-même un groupe de boutons radio, des boutons plus et moins ou une
  section des détails avec son titre au lieu d’utiliser ceux de `cityloom_ui`, ou une question, des onglets ou un
  tableau à défilement au lieu d’utiliser ceux du système de design.
- **`atlas_contract.rs`** tient le tableau Atlas (`shared::atlas::MEASURES`) pour un contrat : chaque mesure qu’il
  énumère est construite, rien d’autre ne l’est, et chaque mesure est nommée dans les deux langues.
- **`shared/contrast.rs`** mesure les jetons de couleur du CSS selon les critères 1.4.3 (texte) et 1.4.11 (le reste)
  des WCAG.
- **`no_plaintext.rs`** (dans les tests du serveur) lit chaque colonne de `users`, `identities`, `sessions`, `work` et
  `shares` en octets bruts et n’y trouve rien de ce avec quoi la personne s’est connectée.

Les six premiers sont des modules `#[cfg(test)]` de `cityloom_editor`; `contrast.rs` est dans `cityloom_shared`.

Quelle caisse peut dépendre de laquelle n’est pas un test du code, mais une règle de la construction :
`bazel/slices.bzl` fait échouer le chargement d’un paquet dont le `BUILD.bazel` nomme une dépendance que sa table
`DEPENDS` n’énumère pas, ou qui va à l’encontre de l’ordre des tranches, et tient les bibliothèques `testing` hors de ce
qui est livré. `bazel/slices_test.bzl` porte ces règles, et `just test-host` l’exécute.
