---
title: Inventaire des tests
slug: /test-inventory
---

# Inventaire des tests

Cette page compte les tests de CityLoom par palier, par caisse et par niveau, et par fonctionnalité, et dit quels tests
n’appartiennent à aucune fonctionnalité. Les paliers eux-mêmes sont décrits dans [Paliers de tests](levels.md). Les nombres sont
ceux du commit `0d9cb8b9` (version 0.113.0). À ce commit, le serveur était une seule caisse, `cityloom_server`; elle a depuis été divisée en
`cityloom_api`, `util/storage` et `cityloom_worker`. Aucun script ne produit ni ne vérifie ces nombres : ils restent donc
ceux de ce commit jusqu’au prochain décompte.

Il y a 5 159 tests : 4 552 tests Rust et 607 tests Playwright. Ce sont les tests qu’énumèrent ces
commandes :

```sh
bazel test //crates/... --test_arg=--list --test_output=all   # Rust : 4 552
bazel test --config=erase //tests/e2e:ui //tests/e2e:integration //tests/e2e:e2e --test_arg=--list --test_output=all   # Playwright : 607
```

La liste de Rust n’exige pas de base de données. La cible d’intégration demande `DATABASE_URL` même pour énumérer. La
cible de bout en bout énumère une seconde fois les tests de `map` et de `street` (`archive_also`) : comptez-les une
fois. Au commit de ces nombres, les tests étaient énumérés par `npx playwright test --list`.

Les fichiers sont indiqués là où ils se trouvent maintenant. À ce commit, l’éditeur était la seule caisse
`cityloom_editor`, comme le montrent les nombres par caisse; depuis, chaque tranche a sa propre caisse, certains tests
sont passés dans `crates/editor/cityloom_editor/src/across/`, `cityloom_model` est devenue `cityloom_streetsmodel`, et
`shell/popover.rs` et `shell/share.rs` n’existent plus, pas plus que le fichier de test `clip_agrees.rs` de
l’importateur. « L’éditeur » désigne ci-dessous toutes ses caisses.

La répartition des tests de chaque fonctionnalité entre les paliers est dans la [matrice de couverture](coverage-matrix.md).

## Tests ajoutés depuis ce commit

Ils ne figurent dans aucun nombre de cette page ni dans la matrice de couverture.

| Fichier ou spécification de test                             | Niveau                | Tests | Fonctionnalités                |
| ------------------------------------------------------------ | --------------------- | ----: | ------------------------------ |
| `crates/editor/cityloom_editor/src/across/category_pages.rs` | Modèle                |     9 | `transit.page`, `cycling.page` |
| `crates/map/cityloom_map_model/src/map/model/tools.rs`       | Modèle                |     4 | `map.network-checks`           |
| `tests/e2e/tests/street.spec.ts`                             | Niveau de l’interface |     5 | `street.transit`               |
| `tests/e2e/tests/junction.spec.ts`                           | Niveau de l’interface |     6 | `junction.transit`             |

Les pages de catégorie ont aussi ajouté des tests de navigateur aux spécifications `network`, `a11y`, `language` et
`footer` : le rail, les vérifications de chaque page, leur accessibilité dans les deux thèmes et leur place sur un
téléphone.

## Comment les tests sont comptés

### Un test

- **Rust** : une ligne de la liste qui se termine par `: test`. Les deux tests `#[ignore]` de
  `crates/streets/cityloom_street_model/src/street/draw/iso/mod.rs` (`markup_size` et `preview`) sont dans la liste, donc comptés.
  Elle ne contient aucun test de documentation.
- **Playwright** : une ligne de la liste, c’est-à-dire un test d’un projet d’`tests/e2e/playwright.config.ts`. Un test déclaré
  dans une boucle compte une fois par tour. Avec `E2E_ARCHIVE=1`, le projet de bout en bout énumère aussi les
  spécifications d’`archive_also` dans `tests/e2e/tiers.json` : `map` (38 tests) et `street` (71 tests). Ces 109 tests sont
  ceux du niveau de l’interface exécutés de nouveau, et ne sont pas comptés une seconde fois.

La [vérification de la construction wasm32](levels.md#la-vérification-de-la-construction-wasm32) n’exécute aucun test :
elle n’est donc pas ici.

### Le fichier d’un test

Le fichier d’un test Rust est le fichier le plus profond que nomme le chemin de son module sous le `src/` de sa caisse :
`a/b.rs`, `a/b/mod.rs` ou `a/tests.rs`, et `lib.rs` quand le chemin n’en nomme aucun. Un test de
`crates/*/tests/<nom>.rs` a ce fichier. Les tests de l’importateur forment une seule caisse de tests
(`crates/streets/cityloom_streetmodel_builder/tests/importer/main.rs`), et chacun a le fichier de son module, à côté de `main.rs`. Le
fichier d’un test Playwright est sa spécification. Un fichier sans test n’est pas énuméré.

### Le palier d’un test

Le palier d’un test Rust vient de l’endroit où se trouve son fichier. La première règle qui correspond décide :

1. **Garde** : `i18n_guard.rs`, `layout_guard.rs`, `atlas_contract.rs` et `crates/util/cityloom_util_draw_model/src/contrast.rs` (alors tous dans `cityloom_editor`), et `crates/cityloom_server/tests/no_plaintext.rs`.
2. **Serveur** : `crates/cityloom_server/`.
3. **`cityloom_streetmodel_builder` et `cityloom_model`** : `crates/streets/cityloom_streetmodel_builder/` et `crates/streets/cityloom_streetsmodel/`.
4. **Rapport et PDF** : `crates/reporting/cityloom_report/` et `crates/reporting/formats/pdf/`.
5. **Composant** : dans l’éditeur, un fichier nommé `tests.rs`. `sync/tests.rs`, qui teste la
   synchronisation, est donc ici.
6. **Modèle de vue** : dans l’éditeur, un fichier sous un dossier `vm/`, ou nommé `vm.rs`.
7. **Modèle** : tout autre test unitaire de l’éditeur. Il comprend les fonctions pures qui rendent le SVG dans `view/`
   et `crates/util/` (comme `street/draw/iso/`, `street/view/drawing.rs` et `crates/util/cityloom_util_draw_model/src/iso/`), et les autres fichiers de
   `crates/util/`.

Le palier d’un test Playwright est le niveau de sa spécification dans `tests/e2e/tiers.json` : interface, intégration ou bout
en bout.

### Les fonctionnalités d’un test

Les 45 fonctionnalités sont celles de `scripts/ci/features.json`.

- Un test Rust appartient à chaque fonctionnalité dont un motif de `code` correspond à son fichier. Dans un motif, `*`
  reste dans un seul dossier et `**` traverse les dossiers.
- Un test Playwright appartient à chaque fonctionnalité qui nomme sa spécification dans `specs`.
- Un test peut appartenir à plusieurs fonctionnalités, et compte dans chacune : la somme des nombres des
  fonctionnalités dépasse donc celui des tests.
- Un test qui n’appartient à aucune est dans [Non associés](#non-associés).

## Par palier

| Palier                                             | Exécuté par  | Fichiers                                                                                                                                                                        |     Tests |
| -------------------------------------------------- | ------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------: |
| Modèle                                             | `bazel test` | Tout autre test unitaire de l’éditeur                                                                                                                                           |     2 328 |
| Modèle de vue                                      | `bazel test` | Dans l’éditeur, un fichier sous un dossier `vm/` ou nommé `vm.rs`                                                                                                               |       664 |
| Composant                                          | `bazel test` | Dans l’éditeur, un fichier nommé `tests.rs`                                                                                                                                     |       871 |
| Garde                                              | `bazel test` | Dans l’éditeur, `i18n_guard.rs`, `layout_guard.rs`, `atlas_contract.rs`, `crates/util/cityloom_util_draw_model/src/contrast.rs`, `crates/cityloom_server/tests/no_plaintext.rs` |        53 |
| Serveur                                            | `bazel test` | `crates/cityloom_server/`, sans `no_plaintext.rs`                                                                                                                               |       264 |
| `cityloom_streetmodel_builder` et `cityloom_model` | `bazel test` | `crates/streets/cityloom_streetmodel_builder/`, `crates/streets/cityloom_streetsmodel/`                                                                                         |       348 |
| Rapport et PDF                                     | `bazel test` | `crates/reporting/cityloom_report/`, `crates/reporting/formats/pdf/`                                                                                                            |        24 |
| Niveau de l’interface                              | Playwright   | Les spécifications de `ui` dans `tests/e2e/tiers.json`                                                                                                                          |       552 |
| Niveau d’intégration                               | Playwright   | Les spécifications d’`integration` dans `tests/e2e/tiers.json`                                                                                                                  |        34 |
| Niveau de bout en bout                             | Playwright   | Les spécifications d’`e2e` dans `tests/e2e/tiers.json`                                                                                                                          |        21 |
| **Total**                                          |              |                                                                                                                                                                                 | **5 159** |

## Par caisse et par niveau

### Tests Rust par caisse

Une ligne par binaire de test, nommé par son fichier racine dans le dossier de la caisse. La bibliothèque de
`cityloom_report_pdf` et les programmes de `cityloom_server` et de `cityloom_streetmodel_builder` (`src/main.rs`) sont aussi des
binaires de test, sans aucun test.

| Caisse                             | Binaire de test          |     Tests |
| ---------------------------------- | ------------------------ | --------: |
| `cityloom_editor`                  | `src/lib.rs`             |     3 915 |
| `cityloom_streetmodel_builder`     | `src/lib.rs`             |       101 |
| `cityloom_streetmodel_builder`     | `tests/archive.rs`       |        33 |
| `cityloom_streetmodel_builder`     | `tests/commands.rs`      |        14 |
| `cityloom_streetmodel_builder`     | `tests/ctrl_c.rs`        |         2 |
| `cityloom_streetmodel_builder`     | `tests/download.rs`      |        17 |
| `cityloom_streetmodel_builder`     | `tests/importer/main.rs` |        71 |
| `cityloom_streetmodel_builder`     | `tests/prepare.rs`       |         7 |
| `cityloom_streetmodel_builder`     | `tests/progress.rs`      |        14 |
| `cityloom_streetmodel_builder`     | `tests/tiles.rs`         |         9 |
| **`cityloom_streetmodel_builder`** | **Total**                |   **268** |
| `cityloom_server`                  | `src/lib.rs`             |        96 |
| `cityloom_server`                  | `tests/api.rs`           |        10 |
| `cityloom_server`                  | `tests/areas.rs`         |         4 |
| `cityloom_server`                  | `tests/auth_flow.rs`     |        25 |
| `cityloom_server`                  | `tests/data_mount.rs`    |         9 |
| `cityloom_server`                  | `tests/db.rs`            |        10 |
| `cityloom_server`                  | `tests/no_plaintext.rs`  |         1 |
| `cityloom_server`                  | `tests/providers.rs`     |         8 |
| `cityloom_server`                  | `tests/rotate.rs`        |         4 |
| `cityloom_server`                  | `tests/share_api.rs`     |        13 |
| `cityloom_server`                  | `tests/share_db.rs`      |        10 |
| `cityloom_server`                  | `tests/static_files.rs`  |        27 |
| `cityloom_server`                  | `tests/unavailable.rs`   |         3 |
| `cityloom_server`                  | `tests/work_api.rs`      |        20 |
| `cityloom_server`                  | `tests/work_db.rs`       |        25 |
| **`cityloom_server`**              | **Total**                |   **265** |
| `cityloom_model`                   | `src/lib.rs`             |        80 |
| `cityloom_report_pdf`              | `tests/pdf.rs`           |        23 |
| `cityloom_report`                  | `src/lib.rs`             |         1 |
| **Total**                          |                          | **4 552** |

Les paliers de chaque caisse :

| Caisse                         | Tests par palier                                                 |
| ------------------------------ | ---------------------------------------------------------------- |
| `cityloom_editor`              | 3 915 (modèle 2 328, modèle de vue 664, composant 871, garde 52) |
| `cityloom_streetmodel_builder` | 268 (`cityloom_streetmodel_builder` et `cityloom_model`)         |
| `cityloom_server`              | 265 (garde 1, serveur 264)                                       |
| `cityloom_model`               | 80 (`cityloom_streetmodel_builder` et `cityloom_model`)          |
| `cityloom_report_pdf`          | 23 (rapport et PDF)                                              |
| `cityloom_report`              | 1 (rapport et PDF)                                               |

### Tests Playwright par niveau

Une ligne par projet Playwright, avec ses spécifications (`tests/e2e/tests/<nom>.spec.ts`) et les tests de chacune.

| Projet        | Nombre de spécifications | Tests de chaque spécification                                                                                                                                                                                                                                                                                                                                                                                                                                                              |   Tests |
| ------------- | -----------------------: | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------: |
| `ui`          |                       35 | `a11y` 21, `about` 16, `account` 7, `calming` 10, `compare` 8, `curb` 5, `design-archive` 4, `editors` 26, `edits` 6, `focus-touch` 10, `footer` 11, `green` 7, `home` 5, `impact` 11, `junction` 81, `junction-a11y` 21, `language` 21, `map` 38, `network` 8, `projects` 12, `read-only` 5, `report` 7, `restrictions` 18, `scenarios` 9, `search` 13, `shell` 47, `speed` 10, `standards` 7, `stops` 6, `street` 71, `street-iso` 14, `templates` 5, `timeline` 7, `webgl` 1, `world` 4 |     552 |
| `integration` |                        3 | `account-server` 12, `share` 9, `sync` 13                                                                                                                                                                                                                                                                                                                                                                                                                                                  |      34 |
| `e2e`         |                        3 | `archive` 3, `delivery` 14, `serve` 4                                                                                                                                                                                                                                                                                                                                                                                                                                                      |      21 |
| **Total**     |                   **41** |                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            | **607** |

## Par fonctionnalité

Les fonctionnalités sont dans l’ordre de `scripts/ci/features.json`. Chacune mène à ses fichiers de test et à ses
spécifications.

| Fonctionnalité                                            | Nom                                                                                                                                                                                                            | Tests Rust | Tests Playwright |
| --------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------: | ---------------: |
| [`street.pieces`](#streetpieces)                          | La coupe d’une rue se compose d’éléments qu’on ajoute, retire, redimensionne et réorganise, avec Annuler et Recommencer                                                                                        |        361 |               97 |
| [`street.drawing`](#streetdrawing)                        | Une rue est dessinée en 2,5D, et on choisit un élément en appuyant dessus dans le dessin                                                                                                                       |        240 |               14 |
| [`street.stretches`](#streetstretches)                    | Une rue se divise en tronçons, chacun avec sa propre disposition, dont on glisse les limites sur le plan de la rue                                                                                             |        118 |               92 |
| [`street.speed`](#streetspeed)                            | Une rue et chacun de ses tronçons ont une limite de vitesse, importée d’OpenStreetMap et modifiée par le concepteur                                                                                            |         15 |               10 |
| [`street.curbside`](#streetcurbside)                      | Les usages du bord de rue (stationnement, livraison, arbres, terrasses, stationnement pour vélos, quais) se placent le long de la bordure                                                                      |         68 |                5 |
| [`street.stops`](#streetstops)                            | Des arrêts d’autobus s’ajoutent le long d’une rue, en bordure, sur une avancée ou sur un îlot, avec ou sans abri                                                                                               |         52 |                6 |
| [`street.calming`](#streetcalming)                        | Des éléments surélevés apaisent la circulation : plateaux surélevés, passages piétons surélevés, chicanes et filtres modaux                                                                                    |         58 |               10 |
| [`street.green`](#streetgreen)                            | Des arbres et des infrastructures vertes (fosses d’arbre, plates-bandes, jardins de pluie, noues végétalisées) se placent dans une rue                                                                         |         64 |                7 |
| [`street.checks`](#streetchecks)                          | Les vérifications d’une rue disent si ses éléments tiennent et respectent les normes, et la carte Impact dit ce qu’a changé la dernière modification                                                           |         32 |               82 |
| [`street.templates`](#streettemplates)                    | Une rue se transforme d’un coup selon un modèle, comme une rue de transport en commun ou une rue scolaire, et Annuler le défait                                                                                |         50 |                5 |
| [`street.standards`](#streetstandards)                    | Un profil de normes remplace les seuils intégrés que lisent les vérifications d’une rue                                                                                                                        |         36 |                7 |
| [`junction.layout`](#junctionlayout)                      | Les branches, voies, virages, passages pour piétons et la signalisation d’une jonction sont dessinés et modifiés, et chaque partie s’atteint au clavier ou d’une touche                                        |        797 |              112 |
| [`junction.roundabout`](#junctionroundabout)              | Une jonction devient un carrefour giratoire ou un giratoire turbo                                                                                                                                              |         40 |               81 |
| [`junction.signal.phases`](#junctionsignalphases)         | Les phases d’une jonction à feux se choisissent parmi des modèles tout faits ou se règlent à la main, avec leur minutage                                                                                       |         46 |               81 |
| [`junction.signal.plans`](#junctionsignalplans)           | Des feux suivent des plans selon l’heure, d’après l’horaire de la semaine                                                                                                                                      |         14 |               86 |
| [`junction.signal.calls`](#junctionsignalcalls)           | Des feux servent les piétons sur appel, par bouton-poussoir ou par détection passive                                                                                                                           |         33 |               86 |
| [`junction.signal.actuation`](#junctionsignalactuation)   | Le vert des feux répond à la demande des véhicules (à la demande)                                                                                                                                              |         16 |               86 |
| [`junction.signal.bicycles`](#junctionsignalbicycles)     | Des feux détectent les vélos et leur donnent leur vert                                                                                                                                                         |         14 |               86 |
| [`junction.signal.transit`](#junctionsignaltransit)       | Des feux donnent la priorité au transport en commun par vert hâtif ou prolongation du vert                                                                                                                     |         16 |               86 |
| [`junction.signal.preemption`](#junctionsignalpreemption) | Les feux d’une jonction accordent la préemption aux appels d’urgence                                                                                                                                           |         19 |               86 |
| [`design.scenarios`](#designscenarios)                    | Une rue ou une jonction a des scénarios nommés à côté de sa référence, qu’on crée, renomme, duplique, supprime et entre lesquels on passe                                                                      |         10 |                9 |
| [`design.compare`](#designcompare)                        | Deux aménagements d’une même rue ou jonction se comparent côte à côte, avec ce qui diffère dans le second                                                                                                      |         65 |                8 |
| [`map.city`](#mapcity)                                    | La carte de la ville montre la zone du projet avec ses rues et ses jonctions, et ouvre chacune dans son éditeur                                                                                                |        197 |               39 |
| [`map.search`](#mapsearch)                                | Les lieux de la carte se trouvent par leur nom dans la boîte de recherche                                                                                                                                      |          2 |               13 |
| [`map.goals`](#mapgoals)                                  | Un objectif de planification choisi sur la carte se suit sur les pages de rue et de jonction                                                                                                                   |         13 |               38 |
| [`map.network-checks`](#mapnetwork-checks)                | Les vérifications du réseau repèrent culs-de-sac, passages pour piétons manquants, liens cyclables rompus et axes de transport en commun dans la zone                                                          |         34 |                8 |
| [`map.area-rules`](#maparea-rules)                        | Des règles se déclarent sur une zone tracée sur la carte (sans voitures, autobus et vélos seulement, limite de vitesse, stationnement et chargement interdits), et les rues qui les enfreignent sont signalées |        108 |               18 |
| [`map.report`](#mapreport)                                | Le rapport d’examen de l’aménagement se télécharge en PDF, dans la langue de la page                                                                                                                           |         13 |                7 |
| [`city.area`](#cityarea)                                  | La zone d’un projet est tirée de ses tuiles, découpée et transformée en une ville de rues et de jonctions, puis refaite quand sa tuile change                                                                  |        185 |                4 |
| [`city.edits`](#cityedits)                                | Les modifications d’une rue ou d’une jonction sont conservées dans le navigateur sous ses identifiants OpenStreetMap, et survivent au rechargement                                                             |        160 |               10 |
| [`data.importer`](#dataimporter)                          | Les routes d’OpenStreetMap deviennent le réseau de rues que lit l’éditeur                                                                                                                                      |        114 |                0 |
| [`data.archive`](#dataarchive)                            | Le réseau est découpé en tuiles et regroupé dans l’archive de la ville, que le serveur sert                                                                                                                    |         50 |                3 |
| [`projects.list`](#projectslist)                          | La page d’accueil liste les projets de la personne; un projet se crée dans une ville ou un village et s’ouvre sur sa carte                                                                                     |        139 |               17 |
| [`projects.timeline`](#projectstimeline)                  | Les jalons d’un projet conservent son travail à un moment donné, et se comparent au travail actuel                                                                                                             |         43 |                7 |
| [`projects.design-archive`](#projectsdesign-archive)      | L’aménagement d’un projet s’exporte en un seul fichier et s’importe sur un autre appareil                                                                                                                      |         29 |                4 |
| [`projects.share`](#projectsshare)                        | Un projet se partage par un lien qui l’ouvre en lecture seule, et un aménagement partagé se copie dans ses propres projets                                                                                     |         60 |                9 |
| [`projects.read-only`](#projectsread-only)                | Un aménagement ouvert en lecture seule se consulte et on peut y choisir des éléments, mais aucune commande ne le modifie                                                                                       |          1 |                5 |
| [`account.sign-in`](#accountsign-in)                      | Une personne se connecte par un fournisseur, associe ou dissocie des connexions, choisit où conserver son travail et supprime son compte                                                                       |        105 |               19 |
| [`account.sync`](#accountsync)                            | Le travail d’une personne connectée est conservé sur le serveur et fusionné entre ses appareils, même après un travail hors ligne                                                                              |        113 |               13 |
| [`shell.settings`](#shellsettings)                        | Chaque page a la barre du haut, le menu des réglages (thème, unités, région, raccourcis clavier), le panneau des détails et le tiroir des notes                                                                |        118 |               84 |
| [`shell.language`](#shelllanguage)                        | Chaque page de l’application se lit en anglais ou en français canadien, et le choix est conservé                                                                                                               |         23 |               21 |
| [`shell.accessibility`](#shellaccessibility)              | Chaque page s’utilise au clavier et avec un lecteur d’écran, à tout zoom et toute largeur, et ses couleurs respectent les WCAG 2.2 AA                                                                          |         28 |               31 |
| [`pages.about`](#pagesabout)                              | La page À propos dit à quoi sert CityLoom, sur la ville du dernier projet ouvert                                                                                                                               |         14 |               16 |
| [`pages.credits`](#pagescredits)                          | La page des remerciements nomme les données et les logiciels dont CityLoom est fait                                                                                                                            |          0 |                0 |
| [`server.delivery`](#serverdelivery)                      | Le serveur livre rapidement le site et les données de la ville : adresses versionnées, compression et plages d’octets                                                                                          |         22 |               18 |
| **Somme sur les fonctionnalités**                         |                                                                                                                                                                                                                |  **3 735** |        **1 526** |
| **Tests associés distincts**                              |                                                                                                                                                                                                                |  **3 666** |          **607** |

Les sommes dépassent les tests associés distincts, parce que 9 fichiers Rust et 8 spécifications appartiennent à plusieurs
fonctionnalités :

| Fichier de test ou spécification                                        | Tests | Fonctionnalités                                                                                                                                                                                                                        |
| ----------------------------------------------------------------------- | ----: | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `crates/streets/cityloom_junction_model/src/junction/draw/phase_svg.rs` |     9 | `junction.layout`, `junction.signal.phases`                                                                                                                                                                                            |
| `crates/streets/cityloom_junction/src/junction/view/signal_folds.rs`    |     8 | `junction.layout`, `junction.signal.phases`                                                                                                                                                                                            |
| `crates/streets/cityloom_junction/src/junction/view/turns.rs`           |     1 | `junction.layout`, `junction.signal.phases`                                                                                                                                                                                            |
| `crates/streets/cityloom_junction/src/junction/vm/compare.rs`           |    11 | `junction.layout`, `design.compare`                                                                                                                                                                                                    |
| `crates/projects/cityloom_project/src/project/copies.rs`                |    13 | `projects.list`, `projects.share`                                                                                                                                                                                                      |
| `crates/editor/cityloom_shell/src/shell/session.rs`                     |    20 | `account.sign-in`, `shell.settings`                                                                                                                                                                                                    |
| `crates/streets/cityloom_streetsmodel/src/catalogue.rs`                 |     2 | `street.pieces`, `data.importer`                                                                                                                                                                                                       |
| `crates/streets/cityloom_streetsmodel/src/corridor.rs`                  |     4 | `map.network-checks`, `data.importer`                                                                                                                                                                                                  |
| `crates/streets/cityloom_streetsmodel/src/street/speed.rs`              |     1 | `street.pieces`, `street.speed`                                                                                                                                                                                                        |
| `tests/e2e/tests/a11y.spec.ts`                                          |    21 | `street.stretches`, `shell.accessibility`                                                                                                                                                                                              |
| `tests/e2e/tests/editors.spec.ts`                                       |    26 | `street.pieces`, `shell.settings`                                                                                                                                                                                                      |
| `tests/e2e/tests/focus-touch.spec.ts`                                   |    10 | `junction.layout`, `shell.accessibility`                                                                                                                                                                                               |
| `tests/e2e/tests/junction.spec.ts`                                      |    81 | `junction.layout`, `junction.roundabout`, `junction.signal.phases`, `junction.signal.plans`, `junction.signal.calls`, `junction.signal.actuation`, `junction.signal.bicycles`, `junction.signal.transit`, `junction.signal.preemption` |
| `tests/e2e/tests/map.spec.ts`                                           |    38 | `map.city`, `map.goals`                                                                                                                                                                                                                |
| `tests/e2e/tests/read-only.spec.ts`                                     |     5 | `junction.signal.plans`, `junction.signal.calls`, `junction.signal.actuation`, `junction.signal.bicycles`, `junction.signal.transit`, `junction.signal.preemption`, `projects.read-only`                                               |
| `tests/e2e/tests/street.spec.ts`                                        |    71 | `street.pieces`, `street.stretches`, `street.checks`                                                                                                                                                                                   |
| `tests/e2e/tests/world.spec.ts`                                         |     4 | `city.area`, `city.edits`                                                                                                                                                                                                              |

### `street.pieces`

La coupe d’une rue se compose d’éléments qu’on ajoute, retire, redimensionne et réorganise, avec Annuler et Recommencer.

- Tests Rust : 361 (modèle 164, modèle de vue 178, `cityloom_streetmodel_builder` et `cityloom_model` 19)
- Tests Playwright : 97 (niveau de l’interface)

| Fichier de test ou spécification                                  | Palier                                             | Tests |
| ----------------------------------------------------------------- | -------------------------------------------------- | ----: |
| `crates/util/cityloom_util_text_model/src/catalogue.rs`           | Modèle                                             |     6 |
| `crates/streets/cityloom_street_model/src/street/model/mod.rs`    | Modèle                                             |   109 |
| `crates/streets/cityloom_street_model/src/street/model/pick.rs`   | Modèle                                             |    37 |
| `crates/streets/cityloom_street_model/src/street/model/pieces.rs` | Modèle                                             |     2 |
| `crates/streets/cityloom_street/src/street/view/inspector.rs`     | Modèle                                             |     5 |
| `crates/streets/cityloom_street/src/street/view/page.rs`          | Modèle                                             |     5 |
| `crates/streets/cityloom_street/src/street/vm/add_menu.rs`        | Modèle de vue                                      |     5 |
| `crates/streets/cityloom_street/src/street/vm/keys.rs`            | Modèle de vue                                      |    16 |
| `crates/streets/cityloom_street/src/street/vm/mod.rs`             | Modèle de vue                                      |   157 |
| `crates/streets/cityloom_streetsmodel/src/catalogue.rs`           | `cityloom_streetmodel_builder` et `cityloom_model` |     2 |
| `crates/streets/cityloom_streetsmodel/src/street/from_road.rs`    | `cityloom_streetmodel_builder` et `cityloom_model` |    10 |
| `crates/streets/cityloom_streetsmodel/src/street/mod.rs`          | `cityloom_streetmodel_builder` et `cityloom_model` |     6 |
| `crates/streets/cityloom_streetsmodel/src/street/speed.rs`        | `cityloom_streetmodel_builder` et `cityloom_model` |     1 |
| `tests/e2e/tests/street.spec.ts`                                  | Niveau de l’interface                              |    71 |
| `tests/e2e/tests/editors.spec.ts`                                 | Niveau de l’interface                              |    26 |

### `street.drawing`

Une rue est dessinée en 2,5D, et on choisit un élément en appuyant dessus dans le dessin.

- Tests Rust : 240 (modèle)
- Tests Playwright : 14 (niveau de l’interface)

| Fichier de test ou spécification                                             | Palier                | Tests |
| ---------------------------------------------------------------------------- | --------------------- | ----: |
| `crates/util/cityloom_util_draw_model/src/iso/format.rs`                     | Modèle                |     2 |
| `crates/util/cityloom_util_draw_model/src/iso/ground.rs`                     | Modèle                |     6 |
| `crates/util/cityloom_util_draw_model/src/iso/paint.rs`                      | Modèle                |     7 |
| `crates/util/cityloom_util_draw_model/src/iso/shading.rs`                    | Modèle                |     1 |
| `crates/streets/cityloom_street_model/src/street/draw/iso/calming.rs`        | Modèle                |    17 |
| `crates/streets/cityloom_street_model/src/street/draw/iso/curbside.rs`       | Modèle                |    14 |
| `crates/streets/cityloom_street_model/src/street/draw/iso/green.rs`          | Modèle                |    12 |
| `crates/streets/cityloom_street_model/src/street/draw/iso/joints.rs`         | Modèle                |     8 |
| `crates/streets/cityloom_street_model/src/street/draw/iso/markings.rs`       | Modèle                |    18 |
| `crates/streets/cityloom_street_model/src/street/draw/iso/mod.rs`            | Modèle                |    67 |
| `crates/streets/cityloom_street_model/src/street/draw/iso/order.rs`          | Modèle                |     4 |
| `crates/streets/cityloom_street_model/src/street/draw/iso/paint.rs`          | Modèle                |     9 |
| `crates/streets/cityloom_street_model/src/street/draw/iso/projection.rs`     | Modèle                |    15 |
| `crates/streets/cityloom_street_model/src/street/draw/iso/raised.rs`         | Modèle                |     9 |
| `crates/streets/cityloom_street_model/src/street/draw/iso/scene/hits.rs`     | Modèle                |     2 |
| `crates/streets/cityloom_street_model/src/street/draw/iso/scene/markings.rs` | Modèle                |     3 |
| `crates/streets/cityloom_street_model/src/street/draw/iso/scene/objects.rs`  | Modèle                |     2 |
| `crates/streets/cityloom_street_model/src/street/draw/iso/scene/raised.rs`   | Modèle                |     2 |
| `crates/streets/cityloom_street_model/src/street/draw/iso/scene/surface.rs`  | Modèle                |     3 |
| `crates/streets/cityloom_street_model/src/street/draw/iso/sign.rs`           | Modèle                |     2 |
| `crates/streets/cityloom_street_model/src/street/draw/iso/solids.rs`         | Modèle                |    11 |
| `crates/streets/cityloom_street_model/src/street/draw/iso/stops.rs`          | Modèle                |    12 |
| `crates/streets/cityloom_street_model/src/street/draw/iso/surface.rs`        | Modèle                |     4 |
| `crates/streets/cityloom_street_model/src/street/draw/iso/symbols.rs`        | Modèle                |     7 |
| `crates/streets/cityloom_street_model/src/street/draw/iso/taper.rs`          | Modèle                |     3 |
| `tests/e2e/tests/street-iso.spec.ts`                                         | Niveau de l’interface |    14 |

### `street.stretches`

Une rue se divise en tronçons, chacun avec sa propre disposition, dont on glisse les limites sur le plan de la rue.

- Tests Rust : 118 (modèle 95, modèle de vue 23)
- Tests Playwright : 92 (niveau de l’interface)

| Fichier de test ou spécification                                      | Palier                | Tests |
| --------------------------------------------------------------------- | --------------------- | ----: |
| `crates/streets/cityloom_street_model/src/street/model/joint.rs`      | Modèle                |     9 |
| `crates/streets/cityloom_street_model/src/street/model/plan.rs`       | Modèle                |     9 |
| `crates/streets/cityloom_street_model/src/street/model/transition.rs` | Modèle                |    24 |
| `crates/streets/cityloom_street_model/src/street/model/zones.rs`      | Modèle                |    30 |
| `crates/streets/cityloom_street/src/street/view/plan/hit.rs`          | Modèle                |     7 |
| `crates/streets/cityloom_street/src/street/view/plan/mod.rs`          | Modèle                |    14 |
| `crates/streets/cityloom_street/src/street/view/plan/scale.rs`        | Modèle                |     2 |
| `crates/streets/cityloom_street/src/street/vm/plan.rs`                | Modèle de vue         |    23 |
| `tests/e2e/tests/street.spec.ts`                                      | Niveau de l’interface |    71 |
| `tests/e2e/tests/a11y.spec.ts`                                        | Niveau de l’interface |    21 |

### `street.speed`

Une rue et chacun de ses tronçons ont une limite de vitesse, importée d’OpenStreetMap et modifiée par le concepteur.

- Tests Rust : 15 (modèle 14, `cityloom_streetmodel_builder` et `cityloom_model` 1)
- Tests Playwright : 10 (niveau de l’interface)

| Fichier de test ou spécification                                      | Palier                                             | Tests |
| --------------------------------------------------------------------- | -------------------------------------------------- | ----: |
| `crates/streets/cityloom_street_model/src/street/model/zone_speed.rs` | Modèle                                             |    14 |
| `crates/streets/cityloom_streetsmodel/src/street/speed.rs`            | `cityloom_streetmodel_builder` et `cityloom_model` |     1 |
| `tests/e2e/tests/speed.spec.ts`                                       | Niveau de l’interface                              |    10 |

### `street.curbside`

Les usages du bord de rue (stationnement, livraison, arbres, terrasses, stationnement pour vélos, quais) se placent le long de la bordure.

- Tests Rust : 68 (modèle)
- Tests Playwright : 5 (niveau de l’interface)

| Fichier de test ou spécification                                      | Palier                | Tests |
| --------------------------------------------------------------------- | --------------------- | ----: |
| `crates/streets/cityloom_street_model/src/street/model/curb.rs`       | Modèle                |    28 |
| `crates/streets/cityloom_street_model/src/street/model/curb_end.rs`   | Modèle                |     7 |
| `crates/streets/cityloom_street_model/src/street/model/curb_shown.rs` | Modèle                |    12 |
| `crates/streets/cityloom_street_model/src/street/model/map_uses.rs`   | Modèle                |    12 |
| `crates/streets/cityloom_street/src/street/view/curb_strip.rs`        | Modèle                |     9 |
| `tests/e2e/tests/curb.spec.ts`                                        | Niveau de l’interface |     5 |

### `street.stops`

Des arrêts d’autobus s’ajoutent le long d’une rue, en bordure, sur une avancée ou sur un îlot, avec ou sans abri.

- Tests Rust : 52 (modèle)
- Tests Playwright : 6 (niveau de l’interface)

| Fichier de test ou spécification                                    | Palier                | Tests |
| ------------------------------------------------------------------- | --------------------- | ----: |
| `crates/streets/cityloom_street_model/src/street/model/stop.rs`     | Modèle                |    37 |
| `crates/streets/cityloom_street_model/src/street/model/stop_end.rs` | Modèle                |    15 |
| `tests/e2e/tests/stops.spec.ts`                                     | Niveau de l’interface |     6 |

### `street.calming`

Des éléments surélevés apaisent la circulation : plateaux surélevés, passages piétons surélevés, chicanes et filtres modaux.

- Tests Rust : 58 (modèle)
- Tests Playwright : 10 (niveau de l’interface)

| Fichier de test ou spécification                                         | Palier                | Tests |
| ------------------------------------------------------------------------ | --------------------- | ----: |
| `crates/streets/cityloom_street_model/src/street/model/calming.rs`       | Modèle                |    52 |
| `crates/streets/cityloom_street_model/src/street/model/calming_shown.rs` | Modèle                |     6 |
| `tests/e2e/tests/calming.spec.ts`                                        | Niveau de l’interface |    10 |

### `street.green`

Des arbres et des infrastructures vertes (fosses d’arbre, plates-bandes, jardins de pluie, noues végétalisées) se placent dans une rue.

- Tests Rust : 64 (modèle)
- Tests Playwright : 7 (niveau de l’interface)

| Fichier de test ou spécification                                 | Palier                | Tests |
| ---------------------------------------------------------------- | --------------------- | ----: |
| `crates/streets/cityloom_street_model/src/street/model/green.rs` | Modèle                |    59 |
| `crates/streets/cityloom_street/src/street/view/green_strip.rs`  | Modèle                |     3 |
| `crates/streets/cityloom_street/src/street/view/green_tools.rs`  | Modèle                |     2 |
| `tests/e2e/tests/green.spec.ts`                                  | Niveau de l’interface |     7 |

### `street.checks`

Les vérifications d’une rue disent si ses éléments tiennent et respectent les normes, et la carte Impact dit ce qu’a changé la dernière modification.

- Tests Rust : 32 (modèle 17, modèle de vue 15)
- Tests Playwright : 82 (niveau de l’interface)

| Fichier de test ou spécification                                       | Palier                | Tests |
| ---------------------------------------------------------------------- | --------------------- | ----: |
| `crates/util/cityloom_util_view/src/check_fold.rs`                     | Modèle                |     4 |
| `crates/streets/cityloom_street_model/src/street/model/profile.rs`     | Modèle                |     7 |
| `crates/streets/cityloom_street_model/src/street/model/unavailable.rs` | Modèle                |     6 |
| `crates/streets/cityloom_street/src/street/vm/impact.rs`               | Modèle de vue         |    15 |
| `tests/e2e/tests/impact.spec.ts`                                       | Niveau de l’interface |    11 |
| `tests/e2e/tests/street.spec.ts`                                       | Niveau de l’interface |    71 |

### `street.templates`

Une rue se transforme d’un coup selon un modèle, comme une rue de transport en commun ou une rue scolaire, et Annuler le défait.

- Tests Rust : 50 (modèle 27, modèle de vue 23)
- Tests Playwright : 5 (niveau de l’interface)

| Fichier de test ou spécification                                     | Palier                | Tests |
| -------------------------------------------------------------------- | --------------------- | ----: |
| `crates/streets/cityloom_street_model/src/street/model/school.rs`    | Modèle                |    17 |
| `crates/streets/cityloom_street_model/src/street/model/templates.rs` | Modèle                |    10 |
| `crates/streets/cityloom_street/src/street/vm/transform.rs`          | Modèle de vue         |    23 |
| `tests/e2e/tests/templates.spec.ts`                                  | Niveau de l’interface |     5 |

### `street.standards`

Un profil de normes remplace les seuils intégrés que lisent les vérifications d’une rue.

- Tests Rust : 36 (modèle 23, composant 13)
- Tests Playwright : 7 (niveau de l’interface)

| Fichier de test ou spécification                                   | Palier                | Tests |
| ------------------------------------------------------------------ | --------------------- | ----: |
| `crates/standards/cityloom_standards_model/src/standards/model.rs` | Modèle                |    10 |
| `crates/standards/cityloom_standards_model/src/standards/store.rs` | Modèle                |    12 |
| `crates/standards/cityloom_standards/src/standards/tests.rs`       | Composant             |    13 |
| `crates/standards/cityloom_standards/src/standards/view.rs`        | Modèle                |     1 |
| `tests/e2e/tests/standards.spec.ts`                                | Niveau de l’interface |     7 |

### `junction.layout`

Les branches, voies, virages, passages pour piétons et la signalisation d’une jonction sont dessinés et modifiés, et chaque partie s’atteint au clavier ou d’une touche.

- Tests Rust : 797 (modèle 469, modèle de vue 93, composant 235)
- Tests Playwright : 112 (niveau de l’interface)

| Fichier de test ou spécification                                          | Palier                | Tests |
| ------------------------------------------------------------------------- | --------------------- | ----: |
| `crates/streets/cityloom_junction_model/src/junction/model/beyond.rs`     | Modèle                |    10 |
| `crates/streets/cityloom_junction_model/src/junction/model/control.rs`    | Modèle                |     4 |
| `crates/streets/cityloom_junction_model/src/junction/model/curbside.rs`   | Modèle                |     5 |
| `crates/streets/cityloom_junction_model/src/junction/model/geometry.rs`   | Modèle                |     9 |
| `crates/streets/cityloom_junction_model/src/junction/model/mod.rs`        | Modèle                |   163 |
| `crates/streets/cityloom_junction_model/src/junction/model/read_model.rs` | Modèle                |   137 |
| `crates/streets/cityloom_junction_model/src/junction/model/stops.rs`      | Modèle                |    12 |
| `crates/streets/cityloom_junction/src/junction/view/drawing.rs`           | Modèle                |     3 |
| `crates/streets/cityloom_junction_model/src/junction/draw/frame.rs`       | Modèle                |     3 |
| `crates/streets/cityloom_junction/src/junction/view/inspector.rs`         | Modèle                |     8 |
| `crates/streets/cityloom_junction_model/src/junction/draw/iso/mod.rs`     | Modèle                |    59 |
| `crates/streets/cityloom_junction_model/src/junction/draw/iso_marks.rs`   | Modèle                |    31 |
| `crates/streets/cityloom_junction/src/junction/view/notes.rs`             | Modèle                |     5 |
| `crates/streets/cityloom_junction/src/junction/view/page.rs`              | Modèle                |     2 |
| `crates/streets/cityloom_junction_model/src/junction/draw/phase_svg.rs`   | Modèle                |     9 |
| `crates/streets/cityloom_junction/src/junction/view/signal_folds.rs`      | Modèle                |     8 |
| `crates/streets/cityloom_junction/src/junction/view/tests.rs`             | Composant             |   235 |
| `crates/streets/cityloom_junction/src/junction/view/turns.rs`             | Modèle                |     1 |
| `crates/streets/cityloom_junction/src/junction/vm/compare.rs`             | Modèle de vue         |    11 |
| `crates/streets/cityloom_junction/src/junction/vm/keys.rs`                | Modèle de vue         |    11 |
| `crates/streets/cityloom_junction/src/junction/vm/mod.rs`                 | Modèle de vue         |    56 |
| `crates/streets/cityloom_junction_model/src/junction/draw/text.rs`        | Modèle de vue         |    15 |
| `tests/e2e/tests/junction.spec.ts`                                        | Niveau de l’interface |    81 |
| `tests/e2e/tests/junction-a11y.spec.ts`                                   | Niveau de l’interface |    21 |
| `tests/e2e/tests/focus-touch.spec.ts`                                     | Niveau de l’interface |    10 |

### `junction.roundabout`

Une jonction devient un carrefour giratoire ou un giratoire turbo.

- Tests Rust : 40 (modèle)
- Tests Playwright : 81 (niveau de l’interface)

| Fichier de test ou spécification                                            | Palier                | Tests |
| --------------------------------------------------------------------------- | --------------------- | ----: |
| `crates/streets/cityloom_junction_model/src/junction/model/turbo.rs`        | Modèle                |    22 |
| `crates/streets/cityloom_junction_model/src/junction/model/turbo_ring.rs`   | Modèle                |     2 |
| `crates/streets/cityloom_junction_model/src/junction/model/turbo_spiral.rs` | Modèle                |    16 |
| `tests/e2e/tests/junction.spec.ts`                                          | Niveau de l’interface |    81 |

### `junction.signal.phases`

Les phases d’une jonction à feux se choisissent parmi des modèles tout faits ou se règlent à la main, avec leur minutage.

- Tests Rust : 46 (modèle)
- Tests Playwright : 81 (niveau de l’interface)

| Fichier de test ou spécification                                        | Palier                | Tests |
| ----------------------------------------------------------------------- | --------------------- | ----: |
| `crates/streets/cityloom_junction_model/src/junction/model/signal.rs`   | Modèle                |    28 |
| `crates/streets/cityloom_junction_model/src/junction/draw/phase_svg.rs` | Modèle                |     9 |
| `crates/streets/cityloom_junction/src/junction/view/signal_folds.rs`    | Modèle                |     8 |
| `crates/streets/cityloom_junction/src/junction/view/turns.rs`           | Modèle                |     1 |
| `tests/e2e/tests/junction.spec.ts`                                      | Niveau de l’interface |    81 |

### `junction.signal.plans`

Des feux suivent des plans selon l’heure, d’après l’horaire de la semaine.

- Tests Rust : 14 (modèle)
- Tests Playwright : 86 (niveau de l’interface)

| Fichier de test ou spécification                                     | Palier                | Tests |
| -------------------------------------------------------------------- | --------------------- | ----: |
| `crates/streets/cityloom_junction_model/src/junction/model/plans.rs` | Modèle                |    14 |
| `tests/e2e/tests/junction.spec.ts`                                   | Niveau de l’interface |    81 |
| `tests/e2e/tests/read-only.spec.ts`                                  | Niveau de l’interface |     5 |

### `junction.signal.calls`

Des feux servent les piétons sur appel, par bouton-poussoir ou par détection passive.

- Tests Rust : 33 (modèle)
- Tests Playwright : 86 (niveau de l’interface)

| Fichier de test ou spécification                                     | Palier                | Tests |
| -------------------------------------------------------------------- | --------------------- | ----: |
| `crates/streets/cityloom_junction_model/src/junction/model/calls.rs` | Modèle                |    33 |
| `tests/e2e/tests/junction.spec.ts`                                   | Niveau de l’interface |    81 |
| `tests/e2e/tests/read-only.spec.ts`                                  | Niveau de l’interface |     5 |

### `junction.signal.actuation`

Le vert des feux répond à la demande des véhicules (à la demande).

- Tests Rust : 16 (modèle)
- Tests Playwright : 86 (niveau de l’interface)

| Fichier de test ou spécification                                         | Palier                | Tests |
| ------------------------------------------------------------------------ | --------------------- | ----: |
| `crates/streets/cityloom_junction_model/src/junction/model/actuation.rs` | Modèle                |    16 |
| `tests/e2e/tests/junction.spec.ts`                                       | Niveau de l’interface |    81 |
| `tests/e2e/tests/read-only.spec.ts`                                      | Niveau de l’interface |     5 |

### `junction.signal.bicycles`

Des feux détectent les vélos et leur donnent leur vert.

- Tests Rust : 14 (modèle)
- Tests Playwright : 86 (niveau de l’interface)

| Fichier de test ou spécification                                        | Palier                | Tests |
| ----------------------------------------------------------------------- | --------------------- | ----: |
| `crates/streets/cityloom_junction_model/src/junction/model/bicycles.rs` | Modèle                |    14 |
| `tests/e2e/tests/junction.spec.ts`                                      | Niveau de l’interface |    81 |
| `tests/e2e/tests/read-only.spec.ts`                                     | Niveau de l’interface |     5 |

### `junction.signal.transit`

Des feux donnent la priorité au transport en commun par vert hâtif ou prolongation du vert.

- Tests Rust : 16 (modèle)
- Tests Playwright : 86 (niveau de l’interface)

| Fichier de test ou spécification                                       | Palier                | Tests |
| ---------------------------------------------------------------------- | --------------------- | ----: |
| `crates/streets/cityloom_junction_model/src/junction/model/transit.rs` | Modèle                |    16 |
| `tests/e2e/tests/junction.spec.ts`                                     | Niveau de l’interface |    81 |
| `tests/e2e/tests/read-only.spec.ts`                                    | Niveau de l’interface |     5 |

### `junction.signal.preemption`

Les feux d’une jonction accordent la préemption aux appels d’urgence.

- Tests Rust : 19 (modèle)
- Tests Playwright : 86 (niveau de l’interface)

| Fichier de test ou spécification                                          | Palier                | Tests |
| ------------------------------------------------------------------------- | --------------------- | ----: |
| `crates/streets/cityloom_junction_model/src/junction/model/preemption.rs` | Modèle                |    19 |
| `tests/e2e/tests/junction.spec.ts`                                        | Niveau de l’interface |    81 |
| `tests/e2e/tests/read-only.spec.ts`                                       | Niveau de l’interface |     5 |

### `design.scenarios`

Une rue ou une jonction a des scénarios nommés à côté de sa référence, qu’on crée, renomme, duplique, supprime et entre lesquels on passe.

- Tests Rust : 10 (modèle)
- Tests Playwright : 9 (niveau de l’interface)

| Fichier de test ou spécification                  | Palier                | Tests |
| ------------------------------------------------- | --------------------- | ----: |
| `crates/cityloom_city_model/src/city/scenario.rs` | Modèle                |    10 |
| `tests/e2e/tests/scenarios.spec.ts`               | Niveau de l’interface |     9 |

### `design.compare`

Deux aménagements d’une même rue ou jonction se comparent côte à côte, avec ce qui diffère dans le second.

- Tests Rust : 65 (modèle 44, modèle de vue 21)
- Tests Playwright : 8 (niveau de l’interface)

| Fichier de test ou spécification                                       | Palier                | Tests |
| ---------------------------------------------------------------------- | --------------------- | ----: |
| `crates/streets/cityloom_junction_model/src/junction/model/compare.rs` | Modèle                |    13 |
| `crates/streets/cityloom_junction/src/junction/vm/compare.rs`          | Modèle de vue         |    11 |
| `crates/util/cityloom_util_design/src/compare.rs`                      | Modèle                |     7 |
| `crates/util/cityloom_util_design/src/compare_view.rs`                 | Modèle                |    11 |
| `crates/streets/cityloom_street_model/src/street/model/compare.rs`     | Modèle                |    13 |
| `crates/streets/cityloom_street/src/street/vm/compare.rs`              | Modèle de vue         |    10 |
| `tests/e2e/tests/compare.spec.ts`                                      | Niveau de l’interface |     8 |

### `map.city`

La carte de la ville montre la zone du projet avec ses rues et ses jonctions, et ouvre chacune dans son éditeur.

- Tests Rust : 197 (modèle 6, modèle de vue 191)
- Tests Playwright : 39 (niveau de l’interface)

| Fichier de test ou spécification                          | Palier                | Tests |
| --------------------------------------------------------- | --------------------- | ----: |
| `crates/map/cityloom_map_model/src/map/model/editable.rs` | Modèle                |     6 |
| `crates/map/cityloom_map/src/map/vm/camera.rs`            | Modèle de vue         |    11 |
| `crates/map/cityloom_map/src/map/vm/mod.rs`               | Modèle de vue         |   105 |
| `crates/map/cityloom_map/src/map/vm/overlay.rs`           | Modèle de vue         |    50 |
| `crates/map/cityloom_map/src/map/vm/selection.rs`         | Modèle de vue         |     4 |
| `crates/map/cityloom_map/src/map/vm/style.rs`             | Modèle de vue         |    21 |
| `tests/e2e/tests/map.spec.ts`                             | Niveau de l’interface |    38 |
| `tests/e2e/tests/webgl.spec.ts`                           | Niveau de l’interface |     1 |

### `map.search`

Les lieux de la carte se trouvent par leur nom dans la boîte de recherche.

- Tests Rust : 2 (modèle)
- Tests Playwright : 13 (niveau de l’interface)

| Fichier de test ou spécification                     | Palier                | Tests |
| ---------------------------------------------------- | --------------------- | ----: |
| `crates/util/cityloom_util_text_model/src/search.rs` | Modèle                |     2 |
| `tests/e2e/tests/search.spec.ts`                     | Niveau de l’interface |    13 |

### `map.goals`

Un objectif de planification choisi sur la carte se suit sur les pages de rue et de jonction.

- Tests Rust : 13 (modèle)
- Tests Playwright : 38 (niveau de l’interface)

| Fichier de test ou spécification                     | Palier                | Tests |
| ---------------------------------------------------- | --------------------- | ----: |
| `crates/util/cityloom_util_design/src/goals.rs`      | Modèle                |     8 |
| `crates/util/cityloom_util_design/src/goals_view.rs` | Modèle                |     5 |
| `tests/e2e/tests/map.spec.ts`                        | Niveau de l’interface |    38 |

### `map.network-checks`

Les vérifications du réseau repèrent culs-de-sac, passages pour piétons manquants, liens cyclables rompus et axes de transport en commun dans la zone.

- Tests Rust : 34 (modèle 30, `cityloom_streetmodel_builder` et `cityloom_model` 4)
- Tests Playwright : 8 (niveau de l’interface)

| Fichier de test ou spécification                          | Palier                                             | Tests |
| --------------------------------------------------------- | -------------------------------------------------- | ----: |
| `crates/map/cityloom_map_model/src/map/model/corridor.rs` | Modèle                                             |     7 |
| `crates/map/cityloom_map_model/src/map/model/network.rs`  | Modèle                                             |    23 |
| `crates/streets/cityloom_streetsmodel/src/corridor.rs`    | `cityloom_streetmodel_builder` et `cityloom_model` |     4 |
| `tests/e2e/tests/network.spec.ts`                         | Niveau de l’interface                              |     8 |

### `map.area-rules`

Des règles se déclarent sur une zone tracée sur la carte (sans voitures, autobus et vélos seulement, limite de vitesse, stationnement et chargement interdits), et les rues qui les enfreignent sont signalées.

- Tests Rust : 108 (modèle 64, modèle de vue 44)
- Tests Playwright : 18 (niveau de l’interface)

| Fichier de test ou spécification                                          | Palier                | Tests |
| ------------------------------------------------------------------------- | --------------------- | ----: |
| `crates/map/cityloom_map/src/map/vm/areas.rs`                             | Modèle de vue         |    44 |
| `crates/restrictions/cityloom_restriction/src/restriction/draw.rs`        | Modèle                |    14 |
| `crates/restrictions/cityloom_restriction/src/restriction/mod.rs`         | Modèle                |     1 |
| `crates/restrictions/cityloom_restriction_model/src/restriction/model.rs` | Modèle                |    26 |
| `crates/restrictions/cityloom_restriction_model/src/restriction/store.rs` | Modèle                |    23 |
| `tests/e2e/tests/restrictions.spec.ts`                                    | Niveau de l’interface |    18 |

### `map.report`

Le rapport d’examen de l’aménagement se télécharge en PDF, dans la langue de la page.

- Tests Rust : 13 (modèle de vue 12, rapport et PDF 1)
- Tests Playwright : 7 (niveau de l’interface)

| Fichier de test ou spécification                      | Palier                | Tests |
| ----------------------------------------------------- | --------------------- | ----: |
| `crates/map/cityloom_map/src/map/vm/report.rs`        | Modèle de vue         |     5 |
| `crates/map/cityloom_map/src/map/vm/report_review.rs` | Modèle de vue         |     7 |
| `crates/reporting/cityloom_report/src/lib.rs`         | Rapport et PDF        |     1 |
| `tests/e2e/tests/report.spec.ts`                      | Niveau de l’interface |     7 |

### `city.area`

La zone d’un projet est tirée de ses tuiles, découpée et transformée en une ville de rues et de jonctions, puis refaite quand sa tuile change.

- Tests Rust : 185 (modèle)
- Tests Playwright : 4 (niveau de l’interface)

| Fichier de test ou spécification                            | Palier                | Tests |
| ----------------------------------------------------------- | --------------------- | ----: |
| `crates/cityloom_city_model/src/city/import.rs`             | Modèle                |    32 |
| `crates/cityloom_city_model/src/city/model.rs`              | Modèle                |   105 |
| `crates/cityloom_city_model/src/city/model/neighbours.rs`   | Modèle                |     6 |
| `crates/cityloom_city_model/src/city/model/network_read.rs` | Modèle                |     2 |
| `crates/cityloom_city_model/src/city/projection.rs`         | Modèle                |     5 |
| `crates/util/cityloom_util_place_model/src/area.rs`         | Modèle                |     9 |
| `crates/cityloom_place/src/place/loader.rs`                 | Modèle                |    13 |
| `crates/cityloom_place/src/place/mod.rs`                    | Modèle                |     6 |
| `crates/util/cityloom_util_place_model/src/tiles.rs`        | Modèle                |     7 |
| `tests/e2e/tests/world.spec.ts`                             | Niveau de l’interface |     4 |

### `city.edits`

Les modifications d’une rue ou d’une jonction sont conservées dans le navigateur sous ses identifiants OpenStreetMap, et survivent au rechargement.

- Tests Rust : 160 (modèle)
- Tests Playwright : 10 (niveau de l’interface)

| Fichier de test ou spécification                      | Palier                | Tests |
| ----------------------------------------------------- | --------------------- | ----: |
| `crates/cityloom_city/src/city/binding.rs`            | Modèle                |     6 |
| `crates/cityloom_city_model/src/city/edits.rs`        | Modèle                |    76 |
| `crates/cityloom_city_model/src/city/keys.rs`         | Modèle                |     9 |
| `crates/cityloom_city_model/src/city/store.rs`        | Modèle                |    61 |
| `crates/util/cityloom_util_ports_model/src/scoped.rs` | Modèle                |     7 |
| `crates/util/storage/src/store.rs`                    | Modèle                |     1 |
| `tests/e2e/tests/edits.spec.ts`                       | Niveau de l’interface |     6 |
| `tests/e2e/tests/world.spec.ts`                       | Niveau de l’interface |     4 |

### `data.importer`

Les routes d’OpenStreetMap deviennent le réseau de rues que lit l’éditeur.

- Tests Rust : 114 (`cityloom_streetmodel_builder` et `cityloom_model`)
- Tests Playwright : 0

| Fichier de test ou spécification                                     | Palier                                             | Tests |
| -------------------------------------------------------------------- | -------------------------------------------------- | ----: |
| `crates/streets/cityloom_streetsmodel/src/catalogue.rs`              | `cityloom_streetmodel_builder` et `cityloom_model` |     2 |
| `crates/streets/cityloom_streetsmodel/src/corridor.rs`               | `cityloom_streetmodel_builder` et `cityloom_model` |     4 |
| `crates/streets/cityloom_streetsmodel/src/cut.rs`                    | `cityloom_streetmodel_builder` et `cityloom_model` |    21 |
| `crates/streets/cityloom_streetsmodel/src/frame.rs`                  | `cityloom_streetmodel_builder` et `cityloom_model` |     4 |
| `crates/streets/cityloom_streetsmodel/src/graph.rs`                  | `cityloom_streetmodel_builder` et `cityloom_model` |     5 |
| `crates/streets/cityloom_streetsmodel/src/hours.rs`                  | `cityloom_streetmodel_builder` et `cityloom_model` |     3 |
| `crates/streets/cityloom_streetsmodel/src/importer.rs`               | `cityloom_streetmodel_builder` et `cityloom_model` |     2 |
| `crates/streets/cityloom_streetsmodel/src/junction.rs`               | `cityloom_streetmodel_builder` et `cityloom_model` |     2 |
| `crates/streets/cityloom_streetsmodel/src/lane.rs`                   | `cityloom_streetmodel_builder` et `cityloom_model` |     3 |
| `crates/streets/cityloom_streetsmodel/src/osm.rs`                    | `cityloom_streetmodel_builder` et `cityloom_model` |     1 |
| `crates/streets/cityloom_streetsmodel/src/point.rs`                  | `cityloom_streetmodel_builder` et `cityloom_model` |     3 |
| `crates/streets/cityloom_streetsmodel/src/provenance.rs`             | `cityloom_streetmodel_builder` et `cityloom_model` |     4 |
| `crates/streets/cityloom_streetsmodel/src/road.rs`                   | `cityloom_streetmodel_builder` et `cityloom_model` |     7 |
| `crates/streets/cityloom_streetsmodel/src/road_type.rs`              | `cityloom_streetmodel_builder` et `cityloom_model` |     2 |
| `crates/streets/cityloom_streetmodel_builder/src/importer/blocks.rs` | `cityloom_streetmodel_builder` et `cityloom_model` |    14 |
| `crates/streets/cityloom_streetmodel_builder/src/importer/merge.rs`  | `cityloom_streetmodel_builder` et `cityloom_model` |    14 |
| `crates/streets/cityloom_streetmodel_builder/src/importer/mod.rs`    | `cityloom_streetmodel_builder` et `cityloom_model` |    23 |

### `data.archive`

Le réseau est découpé en tuiles et regroupé dans l’archive de la ville, que le serveur sert.

- Tests Rust : 50 (`cityloom_streetmodel_builder` et `cityloom_model`)
- Tests Playwright : 3 (niveau de bout en bout)

| Fichier de test ou spécification                                    | Palier                                             | Tests |
| ------------------------------------------------------------------- | -------------------------------------------------- | ----: |
| `crates/streets/cityloom_streetmodel_builder/src/archive/index.rs`  | `cityloom_streetmodel_builder` et `cityloom_model` |    11 |
| `crates/streets/cityloom_streetmodel_builder/src/download.rs`       | `cityloom_streetmodel_builder` et `cityloom_model` |     1 |
| `crates/streets/cityloom_streetmodel_builder/src/metro_index.rs`    | `cityloom_streetmodel_builder` et `cityloom_model` |     3 |
| `crates/streets/cityloom_streetmodel_builder/src/network_tiles.rs`  | `cityloom_streetmodel_builder` et `cityloom_model` |     5 |
| `crates/streets/cityloom_streetmodel_builder/src/progress/frame.rs` | `cityloom_streetmodel_builder` et `cityloom_model` |    25 |
| `crates/streets/cityloom_streetmodel_builder/src/progress/mod.rs`   | `cityloom_streetmodel_builder` et `cityloom_model` |     3 |
| `crates/streets/cityloom_streetmodel_builder/src/progress/view.rs`  | `cityloom_streetmodel_builder` et `cityloom_model` |     2 |
| `tests/e2e/tests/archive.spec.ts`                                   | Niveau de bout en bout                             |     3 |

### `projects.list`

La page d’accueil liste les projets de la personne; un projet se crée dans une ville ou un village et s’ouvre sur sa carte.

- Tests Rust : 139 (modèle 22, composant 117)
- Tests Playwright : 17 (niveau de l’interface)

| Fichier de test ou spécification                          | Palier                | Tests |
| --------------------------------------------------------- | --------------------- | ----: |
| `crates/projects/cityloom_project/src/project/copies.rs`  | Modèle                |    13 |
| `crates/projects/cityloom_project/src/project/tests.rs`   | Composant             |   117 |
| `crates/util/cityloom_util_ports_model/src/project_id.rs` | Modèle                |     9 |
| `tests/e2e/tests/home.spec.ts`                            | Niveau de l’interface |     5 |
| `tests/e2e/tests/projects.spec.ts`                        | Niveau de l’interface |    12 |

### `projects.timeline`

Les jalons d’un projet conservent son travail à un moment donné, et se comparent au travail actuel.

- Tests Rust : 43 (modèle 23, composant 20)
- Tests Playwright : 7 (niveau de l’interface)

| Fichier de test ou spécification                          | Palier                | Tests |
| --------------------------------------------------------- | --------------------- | ----: |
| `crates/projects/cityloom_timeline/src/timeline/model.rs` | Modèle                |     2 |
| `crates/projects/cityloom_timeline/src/timeline/store.rs` | Modèle                |     9 |
| `crates/projects/cityloom_timeline/src/timeline/tests.rs` | Composant             |    20 |
| `crates/projects/cityloom_timeline/src/timeline/work.rs`  | Modèle                |    12 |
| `tests/e2e/tests/timeline.spec.ts`                        | Niveau de l’interface |     7 |

### `projects.design-archive`

L’aménagement d’un projet s’exporte en un seul fichier et s’importe sur un autre appareil.

- Tests Rust : 29 (composant)
- Tests Playwright : 4 (niveau de l’interface)

| Fichier de test ou spécification                        | Palier                | Tests |
| ------------------------------------------------------- | --------------------- | ----: |
| `crates/projects/cityloom_archive/src/archive/tests.rs` | Composant             |    29 |
| `tests/e2e/tests/design-archive.spec.ts`                | Niveau de l’interface |     4 |

### `projects.share`

Un projet se partage par un lien qui l’ouvre en lecture seule, et un aménagement partagé se copie dans ses propres projets.

- Tests Rust : 60 (modèle 15, composant 37, serveur 8)
- Tests Playwright : 9 (niveau d’intégration)

| Fichier de test ou spécification                         | Palier               | Tests |
| -------------------------------------------------------- | -------------------- | ----: |
| `crates/projects/cityloom_project/src/project/copies.rs` | Modèle               |    13 |
| `crates/projects/cityloom_share/src/share/store.rs`      | Modèle               |     2 |
| `crates/projects/cityloom_share/src/share/tests.rs`      | Composant            |    37 |
| `crates/cityloom_server/src/share.rs`                    | Serveur              |     8 |
| `tests/e2e/tests/share.spec.ts`                          | Niveau d’intégration |     9 |

### `projects.read-only`

Un aménagement ouvert en lecture seule se consulte et on peut y choisir des éléments, mais aucune commande ne le modifie.

- Tests Rust : 1 (modèle)
- Tests Playwright : 5 (niveau de l’interface)

| Fichier de test ou spécification               | Palier                | Tests |
| ---------------------------------------------- | --------------------- | ----: |
| `crates/util/cityloom_util_view/src/locked.rs` | Modèle                |     1 |
| `tests/e2e/tests/read-only.spec.ts`            | Niveau de l’interface |     5 |

### `account.sign-in`

Une personne se connecte par un fournisseur, associe ou dissocie des connexions, choisit où conserver son travail et supprime son compte.

- Tests Rust : 105 (modèle 20, modèle de vue 25, composant 15, serveur 45)
- Tests Playwright : 19 (niveau de l’interface 7, niveau d’intégration 12)

| Fichier de test ou spécification                    | Palier                | Tests |
| --------------------------------------------------- | --------------------- | ----: |
| `crates/cityloom_account/src/account/tests.rs`      | Composant             |    15 |
| `crates/cityloom_account/src/account/vm.rs`         | Modèle de vue         |    25 |
| `crates/editor/cityloom_shell/src/shell/session.rs` | Modèle                |    20 |
| `crates/cityloom_server/src/accounts.rs`            | Serveur               |     9 |
| `crates/cityloom_server/src/crypto.rs`              | Serveur               |    10 |
| `crates/cityloom_server/src/db.rs`                  | Serveur               |     1 |
| `crates/cityloom_server/src/flow.rs`                | Serveur               |     6 |
| `crates/cityloom_server/src/providers.rs`           | Serveur               |     4 |
| `crates/cityloom_server/src/providers/apple.rs`     | Serveur               |     4 |
| `crates/cityloom_server/src/providers/microsoft.rs` | Serveur               |     3 |
| `crates/cityloom_server/src/session.rs`             | Serveur               |     8 |
| `tests/e2e/tests/account.spec.ts`                   | Niveau de l’interface |     7 |
| `tests/e2e/tests/account-server.spec.ts`            | Niveau d’intégration  |    12 |

### `account.sync`

Le travail d’une personne connectée est conservé sur le serveur et fusionné entre ses appareils, même après un travail hors ligne.

- Tests Rust : 113 (modèle 50, composant 54, serveur 9)
- Tests Playwright : 13 (niveau d’intégration)

| Fichier de test ou spécification        | Palier               | Tests |
| --------------------------------------- | -------------------- | ----: |
| `crates/util/storage/src/sync/hub.rs`   | Modèle               |     4 |
| `crates/util/storage/src/sync/local.rs` | Modèle               |    24 |
| `crates/util/storage/src/sync/model.rs` | Modèle               |    22 |
| `crates/util/storage/src/sync/tests.rs` | Composant            |    54 |
| `crates/cityloom_server/src/work.rs`    | Serveur              |     9 |
| `tests/e2e/tests/sync.spec.ts`          | Niveau d’intégration |    13 |

### `shell.settings`

Chaque page a la barre du haut, le menu des réglages (thème, unités, région, raccourcis clavier), le panneau des détails et le tiroir des notes.

- Tests Rust : 118 (modèle 44, modèle de vue 30, composant 44)
- Tests Playwright : 84 (niveau de l’interface)

| Fichier de test ou spécification                     | Palier                | Tests |
| ---------------------------------------------------- | --------------------- | ----: |
| `crates/util/cityloom_util_view/src/shortcut.rs`     | Modèle                |     1 |
| `crates/util/cityloom_util_text_model/src/units.rs`  | Modèle                |    17 |
| `crates/editor/cityloom_shell/src/shell/header.rs`   | Modèle                |     1 |
| `crates/editor/cityloom_editor/src/shell/popover.rs` | Modèle                |     4 |
| `crates/editor/cityloom_shell/src/shell/session.rs`  | Modèle                |    20 |
| `crates/editor/cityloom_editor/src/shell/share.rs`   | Modèle                |     1 |
| `crates/editor/cityloom_shell/src/shell/tests.rs`    | Composant             |    44 |
| `crates/editor/cityloom_shell/src/shell/vm.rs`       | Modèle de vue         |    30 |
| `tests/e2e/tests/shell.spec.ts`                      | Niveau de l’interface |    47 |
| `tests/e2e/tests/editors.spec.ts`                    | Niveau de l’interface |    26 |
| `tests/e2e/tests/footer.spec.ts`                     | Niveau de l’interface |    11 |

### `shell.language`

Chaque page de l’application se lit en anglais ou en français canadien, et le choix est conservé.

- Tests Rust : 23 (modèle)
- Tests Playwright : 21 (niveau de l’interface)

| Fichier de test ou spécification                   | Palier                | Tests |
| -------------------------------------------------- | --------------------- | ----: |
| `crates/util/cityloom_util_text_model/src/i18n.rs` | Modèle                |    18 |
| `crates/util/cityloom_util_text_model/src/said.rs` | Modèle                |     5 |
| `tests/e2e/tests/language.spec.ts`                 | Niveau de l’interface |    21 |

### `shell.accessibility`

Chaque page s’utilise au clavier et avec un lecteur d’écran, à tout zoom et toute largeur, et ses couleurs respectent les WCAG 2.2 AA.

- Tests Rust : 28 (garde)
- Tests Playwright : 31 (niveau de l’interface)

| Fichier de test ou spécification                       | Palier                | Tests |
| ------------------------------------------------------ | --------------------- | ----: |
| `crates/util/cityloom_util_draw_model/src/contrast.rs` | Garde                 |    28 |
| `tests/e2e/tests/a11y.spec.ts`                         | Niveau de l’interface |    21 |
| `tests/e2e/tests/focus-touch.spec.ts`                  | Niveau de l’interface |    10 |

### `pages.about`

La page À propos dit à quoi sert CityLoom, sur la ville du dernier projet ouvert.

- Tests Rust : 14 (modèle)
- Tests Playwright : 16 (niveau de l’interface)

| Fichier de test ou spécification              | Palier                | Tests |
| --------------------------------------------- | --------------------- | ----: |
| `crates/map/cityloom_map/src/map/view/svg.rs` | Modèle                |    14 |
| `tests/e2e/tests/about.spec.ts`               | Niveau de l’interface |    16 |

### `pages.credits`

La page des remerciements nomme les données et les logiciels dont CityLoom est fait.

- Tests Rust : 0
- Tests Playwright : 0

### `server.delivery`

Le serveur livre rapidement le site et les données de la ville : adresses versionnées, compression et plages d’octets.

- Tests Rust : 22 (serveur)
- Tests Playwright : 18 (niveau de bout en bout)

| Fichier de test ou spécification       | Palier                 | Tests |
| -------------------------------------- | ---------------------- | ----: |
| `crates/cityloom_server/src/app.rs`    | Serveur                |     5 |
| `crates/cityloom_server/src/config.rs` | Serveur                |    17 |
| `tests/e2e/tests/delivery.spec.ts`     | Niveau de bout en bout |    14 |
| `tests/e2e/tests/serve.spec.ts`        | Niveau de bout en bout |     4 |

### Ajouts depuis le décompte

Ces spécifications ont été écrites après le commit compté ici. Leurs tests ne figurent dans aucun total ni tableau
ci-dessus.

| Fichier de test ou spécification       | Palier                 | Tests | Fonctionnalité |
| -------------------------------------- | ---------------------- | ----: | -------------- |
| `tests/e2e/tests/offline.spec.ts`      | Niveau de bout en bout |    12 | `presentation` |
| `tests/e2e/tests/present.spec.ts`      | Niveau de l’interface  |     7 | `presentation` |
| `tests/e2e/tests/presentation.spec.ts` | Niveau de l’interface  |     5 | `presentation` |

## Non associés

Ces tests n’appartiennent à aucune fonctionnalité : aucun motif de `scripts/ci/features.json` ne correspond à leur
fichier. Avec eux, chaque test est dans cette page : 3 666 tests Rust associés et 886 non associés font les
4 552, et les 607 tests Playwright sont tous associés.
Cela fait 4 273 tests associés et 886 non associés.

### Tests Rust non associés

57 fichiers, 886 tests (modèle 164, modèle de vue 20, composant 307, garde 25, serveur 180, `cityloom_streetmodel_builder` et `cityloom_model` 167, rapport et PDF 23).

| Fichier de test                                                             | Palier                                             |   Tests |
| --------------------------------------------------------------------------- | -------------------------------------------------- | ------: |
| `crates/editor/cityloom_editor/src/atlas_contract.rs`                       | Garde                                              |       7 |
| `crates/cityloom_city/src/city/mod.rs`                                      | Modèle                                             |       5 |
| `crates/editor/cityloom_editor/src/i18n_guard.rs`                           | Garde                                              |      14 |
| `crates/editor/cityloom_editor/src/layout_guard.rs`                         | Garde                                              |       3 |
| `crates/editor/cityloom_editor/src/lib.rs`                                  | Modèle                                             |       3 |
| `crates/map/cityloom_map/src/map/view/tests.rs`                             | Composant                                          |     122 |
| `crates/util/cityloom_util_text_model/src/atlas.rs`                         | Modèle                                             |       3 |
| `crates/util/cityloom_util_view/src/core.rs`                                | Modèle                                             |       3 |
| `crates/util/cityloom_util_draw_model/src/diagram/mod.rs`                   | Modèle                                             |       2 |
| `crates/util/cityloom_util_draw_model/src/diagram/render.rs`                | Modèle                                             |      13 |
| `crates/util/cityloom_util_draw_model/src/flat.rs`                          | Modèle                                             |      21 |
| `crates/util/cityloom_util_ports_model/src/keeper.rs`                       | Modèle                                             |       3 |
| `crates/util/cityloom_util_browser/src/platform.rs`                         | Modèle                                             |       5 |
| `crates/util/cityloom_util_ports_model/src/ports.rs`                        | Modèle                                             |      31 |
| `crates/util/cityloom_util_place_model/src/provenance.rs`                   | Modèle                                             |       1 |
| `crates/util/cityloom_util_browser/src/random.rs`                           | Modèle                                             |       1 |
| `crates/util/cityloom_util_design_model/src/sources.rs`                     | Modèle                                             |       8 |
| `crates/util/cityloom_util_design/src/sources_view.rs`                      | Modèle                                             |       3 |
| `crates/util/cityloom_util_draw_model/src/symbols.rs`                       | Modèle                                             |      13 |
| `crates/util/cityloom_util_view/src/tick.rs`                                | Modèle                                             |       3 |
| `crates/streets/cityloom_street_model/src/street/model/beyond.rs`           | Modèle                                             |      17 |
| `crates/streets/cityloom_street_model/src/street/model/matching.rs`         | Modèle                                             |       3 |
| `crates/streets/cityloom_street_model/src/street/model/replay.rs`           | Modèle                                             |      15 |
| `crates/streets/cityloom_street/src/street/view/notes.rs`                   | Modèle                                             |       9 |
| `crates/streets/cityloom_street/src/street/view/scroll.rs`                  | Modèle                                             |       1 |
| `crates/streets/cityloom_street/src/street/view/tests.rs`                   | Composant                                          |     185 |
| `crates/streets/cityloom_street/src/street/view/transform.rs`               | Modèle                                             |       1 |
| `crates/streets/cityloom_street/src/street/vm/text.rs`                      | Modèle de vue                                      |      20 |
| `crates/reporting/formats/pdf/tests/pdf.rs`                                 | Rapport et PDF                                     |      23 |
| `crates/cityloom_server/src/commands.rs`                                    | Serveur                                            |       4 |
| `crates/cityloom_server/src/fake_provider.rs`                               | Serveur                                            |       7 |
| `crates/cityloom_server/src/lib.rs`                                         | Serveur                                            |       1 |
| `crates/cityloom_server/tests/api.rs`                                       | Serveur                                            |      10 |
| `crates/cityloom_server/tests/areas.rs`                                     | Serveur                                            |       4 |
| `crates/cityloom_server/tests/auth_flow.rs`                                 | Serveur                                            |      25 |
| `crates/cityloom_server/tests/data_mount.rs`                                | Serveur                                            |       9 |
| `crates/cityloom_server/tests/db.rs`                                        | Serveur                                            |      10 |
| `crates/cityloom_server/tests/no_plaintext.rs`                              | Garde                                              |       1 |
| `crates/cityloom_server/tests/providers.rs`                                 | Serveur                                            |       8 |
| `crates/cityloom_server/tests/rotate.rs`                                    | Serveur                                            |       4 |
| `crates/cityloom_server/tests/share_api.rs`                                 | Serveur                                            |      13 |
| `crates/cityloom_server/tests/share_db.rs`                                  | Serveur                                            |      10 |
| `crates/cityloom_server/tests/static_files.rs`                              | Serveur                                            |      27 |
| `crates/cityloom_server/tests/unavailable.rs`                               | Serveur                                            |       3 |
| `crates/cityloom_server/tests/work_api.rs`                                  | Serveur                                            |      20 |
| `crates/cityloom_server/tests/work_db.rs`                                   | Serveur                                            |      25 |
| `crates/streets/cityloom_streetmodel_builder/tests/archive.rs`              | `cityloom_streetmodel_builder` et `cityloom_model` |      33 |
| `crates/streets/cityloom_streetmodel_builder/tests/commands.rs`             | `cityloom_streetmodel_builder` et `cityloom_model` |      14 |
| `crates/streets/cityloom_streetmodel_builder/tests/ctrl_c.rs`               | `cityloom_streetmodel_builder` et `cityloom_model` |       2 |
| `crates/streets/cityloom_streetmodel_builder/tests/download.rs`             | `cityloom_streetmodel_builder` et `cityloom_model` |      17 |
| `crates/streets/cityloom_streetmodel_builder/tests/importer/clip_agrees.rs` | `cityloom_streetmodel_builder` et `cityloom_model` |       3 |
| `crates/streets/cityloom_streetmodel_builder/tests/importer/import.rs`      | `cityloom_streetmodel_builder` et `cityloom_model` |      56 |
| `crates/streets/cityloom_streetmodel_builder/tests/importer/projection.rs`  | `cityloom_streetmodel_builder` et `cityloom_model` |       1 |
| `crates/streets/cityloom_streetmodel_builder/tests/importer/real_city.rs`   | `cityloom_streetmodel_builder` et `cityloom_model` |      11 |
| `crates/streets/cityloom_streetmodel_builder/tests/prepare.rs`              | `cityloom_streetmodel_builder` et `cityloom_model` |       7 |
| `crates/streets/cityloom_streetmodel_builder/tests/progress.rs`             | `cityloom_streetmodel_builder` et `cityloom_model` |      14 |
| `crates/streets/cityloom_streetmodel_builder/tests/tiles.rs`                | `cityloom_streetmodel_builder` et `cityloom_model` |       9 |
| **Total**                                                                   |                                                    | **886** |

### Tests Playwright non associés

Aucun : chaque spécification d’`tests/e2e/tiers.json` est dans une fonctionnalité.

## Ajoutés depuis ce commit : les renseignements sur le transport en commun

Les tests des renseignements sur le transport en commun (CLM-139), par fichier. Ils ne sont pas dans les comptes
ci-dessus, qui restent ceux du commit `0d9cb8b9`. Pour un fichier qui existait déjà, seuls les tests ajoutés sont
comptés.

| Fichier de test ou spécification                                      | Palier                | Tests ajoutés |
| --------------------------------------------------------------------- | --------------------- | ------------: |
| `crates/server/cityloom_api/src/config.rs`                            | Serveur               |             1 |
| `crates/server/cityloom_api/tests/area_api.rs`                        | Serveur               |             1 |
| `crates/server/cityloom_api/tests/transit_api.rs`                     | Serveur               |            12 |
| `crates/util/storage/tests/transit_facts_db.rs`                       | Serveur               |             3 |
| `crates/util/storage/tests/transit_schedule_db.rs`                    | Serveur               |             5 |
| `crates/server/cityloom_worker/src/lib.rs`                            | Serveur               |             2 |
| `crates/server/cityloom_worker/src/tiles.rs`                          | Serveur               |             7 |
| `crates/server/cityloom_worker/tests/facts.rs`                        | Serveur               |            22 |
| `crates/editor/cityloom_editor/src/lib.rs`                            | Modèle                |             5 |
| `crates/map/cityloom_map/src/map/view/tests.rs`                       | Composant             |             2 |
| `crates/util/cityloom_util_browser/src/platform.rs`                   | Modèle                |             1 |
| `crates/util/cityloom_util_ports_model/src/ports.rs`                  | Modèle                |             2 |
| `crates/transit/cityloom_transit/src/transit/model/tests.rs`          | Composant             |            20 |
| `crates/transit/cityloom_transit/src/transit/tests.rs`                | Composant             |            24 |
| `crates/transit/cityloom_transitmodel/src/facts.rs`                   | Modèle                |             5 |
| `crates/transit/cityloom_transitmodel_builder/src/aggregate/tests.rs` | Modèle                |            31 |
| `tests/e2e/tests/map.spec.ts`                                         | Niveau de l’interface |             1 |

Cela fait 143 tests Rust (serveur 53, modèle 44, composant 46) et 1 test Playwright.

## Ajoutés depuis ce commit : la couche du transport en commun de la carte

Les tests de la couche du transport en commun de la carte (CLM-142), par fichier, comptés comme ceux des renseignements
ci-dessus.

| Fichier de test ou spécification                       | Palier                | Tests ajoutés |
| ------------------------------------------------------ | --------------------- | ------------: |
| `crates/cityloom_city_model/src/city/ids.rs`           | Modèle                |             2 |
| `crates/editor/cityloom_editor/src/lib.rs`             | Modèle                |             4 |
| `crates/transit/cityloom_transitmodel/src/map.rs`      | Modèle                |             6 |
| `crates/map/cityloom_map/src/map/view/tests.rs`        | Composant             |            11 |
| `crates/map/cityloom_map/src/map/vm/overlay.rs`        | Modèle de vue         |             2 |
| `crates/map/cityloom_map/src/map/vm/style.rs`          | Modèle de vue         |             4 |
| `crates/map/cityloom_map/src/map/vm/transit.rs`        | Modèle de vue         |            13 |
| `crates/util/cityloom_util_ports_model/src/ports.rs`   | Modèle                |             1 |
| `crates/util/cityloom_util_text_model/src/time.rs`     | Modèle                |             2 |
| `crates/transit/cityloom_transit/src/transit/tests.rs` | Composant             |             1 |
| `tests/e2e/tests/map.spec.ts`                          | Niveau de l’interface |             8 |

Cela fait 46 tests Rust (modèle 15, modèle de vue 19, composant 12) et 8 tests Playwright.
