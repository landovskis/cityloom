---
title: Organisation du dépôt
slug: /project-layout
---

# Organisation du dépôt

Cette page indique où se trouve chaque chose dans le dépôt. [Architecture](architecture/index.md) explique comment le code
qu’ils contiennent s’assemble.

## Le premier niveau

| Dossier               | Contenu                                                                                                                                                                                                                                                                                                                |
| --------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `crates/`             | Toutes les caisses Rust (voir [Les caisses](#les-caisses)), chacune avec un `BUILD.bazel`.                                                                                                                                                                                                                             |
| `bazel/`              | La façon de construire une caisse (`crate.bzl`), quelle caisse peut dépendre de laquelle (`slices.bzl`) et les plateformes pour lesquelles Bazel construit.                                                                                                                                                            |
| `third_party/`        | Les caisses tierces, `crates.MODULE.bazel`, et les fichiers de verrouillage qui les fixent.                                                                                                                                                                                                                            |
| `cities/`             | Un fichier de configuration par ville que `just prepare <city>` peut préparer, `cities/<id>.toml`, un pour chaque région métropolitaine du Canada : l’adresse de son extrait OpenStreetMap, sa grille de tuiles, leur marge et si le déploiement la prépare.                                                           |
| `regions/`            | Un fichier de configuration par région dont `just places <region>` peut faire les lieux, `regions/<id>.toml` : les provinces lues et l’adresse de l’extrait OpenStreetMap de chacune.                                                                                                                                  |
| `web/`                | Ce que le serveur envoie au navigateur : les pages, leurs scripts de démarrage, les feuilles de style, les polices et les icônes (voir [`web/`](#web)).                                                                                                                                                                |
| `tests/e2e/`          | Les tests Playwright dans le navigateur : les spécifications dans `tests/`, de petits extraits OpenStreetMap dans `fixtures/`, et `tiers.json`, qui place chaque spécification dans un seul niveau (interface, intégration ou bout en bout).                                                                           |
| `scripts/`            | Les scripts shell et Node que lancent le `justfile` et l’intégration continue : construction, déploiement, vérification de la version. `scripts/ci/` contient le sélecteur de changements de l’intégration continue et ses règles (`spec-map.json`).                                                                   |
| `Documentation/site/` | Cette documentation (Docusaurus). Les pages anglaises sont dans `Documentation/site/docs/`, les françaises dans `Documentation/site/i18n/fr-CA/docusaurus-plugin-content-docs/current/`, chaque dossier séparé en `user-guide/` et `software/`.                                                                        |
| `Documentation/`      | Des documents de travail absents de ce site : le glossaire français (`glossary-fr-ca.md`) et les spécifications de conception et les plans de mise en œuvre dans `superpowers/`. Le modèle de données est dessiné sur ce site : [Modèle de données : rues et jonctions](architecture/data-model-streets-junctions.md). |
| `deploy/`             | Les `Dockerfile` des images que `just deploy` téléverse vers Railway, celle du serveur et celle du travailleur, et les réglages Railway du travailleur. Rien n’y est compilé.                                                                                                                                          |
| `.github/`            | Les flux de travail de l’intégration continue, les formulaires de billets, les étiquettes (`labels.yml`), les règles qui changent les réponses d’un billet en étiquettes, les réglages de Dependabot (actions et paquets npm).                                                                                         |
| `.claude/`            | Les agents qu’utilise Claude Code, comme ceux qui fusionnent les demandes de fusion et suivent leur déploiement.                                                                                                                                                                                                       |

Les fichiers du premier niveau :

- `MODULE.bazel` et `MODULE.bazel.lock` : la version de Rust, les règles et les outils que Bazel télécharge.
  `BUILD.bazel`, `.bazelrc` et `.bazelversion` : les fichiers de la racine que lisent les tests, les options de
  construction et la version de Bazel.
- `version.bzl` : la version du produit.
- `renovate.json` : les réglages de Renovate (les modules Bazel et les caisses Rust).
- `justfile` : toutes les tâches; lancez `just` pour les lister.
- `package.json` : ce que les pages chargent de npm à l’exécution (MapLibre), copié dans `web/vendor/` par la
  construction.
- `.env.example` : toutes les variables que lit le serveur, avec la façon de créer chaque clé.
- `README.md`, et `CLAUDE.md`, avec un autre dans la plupart des dossiers : des notes pour les personnes et les agents de
  programmation qui travaillent dans cette partie du code.
- `DESIGN.md`, `PRODUCT.md` et `.impeccable/` : le système de conception et la description du produit que lisent les
  outils de conception.
- `rustfmt.toml`, `.prettierrc.json` et `.prettierignore` : les règles de mise en forme (`just format`).
- `sonar-project.properties` : les réglages de SonarCloud.

### Produits par les outils, absents de git

| Chemin                                    | Produit par               | Contenu                                                                                                                                                                                                             |
| ----------------------------------------- | ------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `bazel-*`                                 | `bazel`                   | Des liens vers les produits de Bazel, gardés à l’extérieur du dépôt cloné.                                                                                                                                          |
| `target/`                                 | `just sonar-reports`      | Les rapports pour SonarCloud.                                                                                                                                                                                       |
| `web/pkg/`                                | `just build`              | Les modules WebAssembly et leur code de liaison JavaScript.                                                                                                                                                         |
| `web/vendor/`                             | `just build`              | Le script, le travailleur et la feuille de style de MapLibre, tirés du paquet npm que Bazel télécharge.                                                                                                             |
| `web/data/metro/`, `web/data/metro-<id>/` | `just prepare <city>`     | Les tuiles du réseau (`<x>_<y>.json`) de Montréal et de chaque autre ville, avec leur `index.json`.                                                                                                                 |
| `data/`                                   | `just prepare <city>`     | L’extrait de chaque ville, ses fichiers de travail d’osmium dans `metro-work/<id>/` et son archive de zone empaquetée, `<id>.citymodel` (pour Montréal : l’extrait du Québec de Geofabrik et `montreal.citymodel`). |
| `data/metro-areas/`                       | `just places metro-areas` | La liste des lieux des régions métropolitaines du Canada, `places.json`, et les chemins de chaque lieu dans `cuts/`, d’où le serveur les importe et que le déploiement livre.                                       |
| `Documentation/site/build/`               | `just docs-build`         | Ce site, construit.                                                                                                                                                                                                 |

## Les caisses

Les caisses sont dans `crates/`. Certaines sont regroupées dans des dossiers : celles de la ville dans `crates/city/`, celles du module d’extension du vélo et des données cyclables dans
`crates/cycling/`, celles de l’éditeur, de son interface et de ses contrôles dans `crates/editor/`, celles de la carte dans `crates/map/`, celles de la présentation et de son affichage à l’écran dans `crates/presentation/`, celles des projets, de la recherche de lieux, du calendrier, des archives et du partage dans `crates/projects/`, celles du rapport dans `crates/reporting/`
(le générateur de PDF, `cityloom_report_pdf`, dans `crates/reporting/formats/pdf/`), celles des restrictions dans `crates/restrictions/`, celles du serveur et du travailleur dans `crates/server/`, celles des normes de conception dans
`crates/standards/`, celles des rues et des intersections et leurs extensions de présentation dans `crates/streets/`, celles de la synchronisation dans `crates/util/storage/` et celles du
module d’extension du transport en commun et de ses données dans `crates/transit/`. Celles qui s’exécutent dans le navigateur sont
construites en WebAssembly.

| Caisse                          | S’exécute dans                             | Contenu                                                                                                                                                                                                                                                                                                   |
| ------------------------------- | ------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `cityloom_editor`               | Le navigateur                              | La racine de composition de l’éditeur : elle assemble les fonctionnalités dans le module WebAssembly que charge chaque page, et contient les gardes. `version.bzl` contient la version du produit, qu’augmente le lot qui fusionne un changement à l’application.                                         |
| `cityloom_<tranche>`            | Le navigateur                              | Une caisse par fonctionnalité de l’éditeur : sa logique et ses vues (voir [Les caisses et les dossiers de l’éditeur](#les-caisses-et-les-dossiers-de-léditeur)).                                                                                                                                          |
| `cityloom_util_ports_model`     | Le navigateur et le serveur                | Contrats de services, stockage, identifiants de projet et doublures de test.                                                                                                                                                                                                                              |
| `cityloom_util_text_model`      | Le navigateur et le serveur                | Catalogue, traductions, unités et dates.                                                                                                                                                                                                                                                                  |
| `cityloom_util_place_model`     | Le navigateur et le serveur                | Zones, index des tuiles et provenance des rues.                                                                                                                                                                                                                                                           |
| `cityloom_util_draw_model`      | Le navigateur et le serveur                | Diagrammes, SVG, figures des rapports et vérifications du contraste.                                                                                                                                                                                                                                      |
| `cityloom_util_design_model`    | Le navigateur et le serveur                | Scénarios, objectifs, affirmations, données de transport en commun et sources des règles.                                                                                                                                                                                                                 |
| `cityloom_util_browser`         | Le navigateur                              | Adaptateurs du navigateur, stockage hors ligne et annonces en direct.                                                                                                                                                                                                                                     |
| `cityloom_util_view`            | Le navigateur                              | État réactif, liaison des entrées, focus et commandes.                                                                                                                                                                                                                                                    |
| `cityloom_util_design`          | Le navigateur                              | Panneaux communs pour les scénarios, les comparaisons, les objectifs et les affirmations.                                                                                                                                                                                                                 |
| `cityloom_i18n`                 | Le navigateur                              | Le moteur de traduction dans `crates/util/` : la langue, la recherche des messages en anglais et en français canadien, et leur composition typographique. Aucun texte.                                                                                                                                    |
| `cityloom_plugin`               | Le navigateur                              | Ce qu’est un module d’extension de l’éditeur : son identifiant, sa catégorie, ses textes. Elle ne dépend d’aucune autre caisse.                                                                                                                                                                           |
| `cityloom_page_plugin`          | Le navigateur                              | Le contrat d’un module d’extension de page : le fichier de sa page.                                                                                                                                                                                                                                       |
| `cityloom_map_plugin`           | Le navigateur et le serveur                | Le contrat des modules de carte, y compris l’index du réseau et les constatations.                                                                                                                                                                                                                        |
| `cityloom_street_map`           | Le navigateur et le serveur                | La page des rues et les vérifications de l’accès d’urgence, des passages, du nombre de voies et des parcours à pied (`crates/streets/`).                                                                                                                                                                  |
| `cityloom_transit_map`          | Le navigateur et le serveur                | La page du transport collectif et les vérifications des voies réservées, des lignes et des arrêts (`crates/transit/`).                                                                                                                                                                                    |
| `cityloom_cycling_map`          | Le navigateur et le serveur                | La page du vélo et les vérifications des liens cyclables isolés et des voies cyclables qui se terminent à un nœud (`crates/cycling/`).                                                                                                                                                                    |
| `cityloom_registry`             | Le navigateur                              | La liste des modules d’extension et de ce que chacun fournit, écrite par la compilation d’après `bazel/slices.bzl` ; aucune source propre (`crates/editor/registry/`).                                                                                                                                    |
| `cityloom_ui`                   | Le navigateur                              | Les commandes que partagent les pages de l’éditeur : le groupe de boutons radio, les boutons plus et moins et leur champ numérique, et la section des détails. Elle ne contient aucun texte et n’utilise aucune autre caisse du dépôt.                                                                    |
| `cityloom_streetsmodel`         | Le navigateur, le constructeur, le serveur | Le réseau de rues simple que produit `cityloom_streetmodel_builder` et que lit l’éditeur (serde seulement).                                                                                                                                                                                               |
| `cityloom_report`               | Le navigateur                              | Le rapport d’examen de la conception sous forme de données simples (serde seulement). L’éditeur le remplit et le remet au générateur de PDF.                                                                                                                                                              |
| `cityloom_report_pdf`           | Le navigateur                              | Le générateur de PDF. C’est un module distinct, `web/pkg/cityloom_report_pdf*`, que `web/report.js` charge la première fois qu’un rapport est demandé, pour que sa lourde dépendance (krilla) reste hors du module de l’éditeur. La construction échoue si l’éditeur le lie.                              |
| `cityloom_api`                  | Le serveur                                 | Le serveur : il envoie `web/`, connecte les gens et conserve les comptes et le travail stocké dans Postgres. `tests/` contient ses tests d’intégration.                                                                                                                                                   |
| `cityloom_storage`              | Le navigateur et le serveur                | Dans `crates/util/storage/`, le modèle de synchronisation et son modèle de vue sont dans `src/sync/`. Le serveur et le travailleur utilisent `src/store/` pour la base de données, le chiffrement et les règles de conservation. Le schéma est dans `migrations/`.                                        |
| `cityloom_worker`               | Le serveur                                 | Les tâches de fond, un programme à part : la récupération hebdomadaire des flux de transport en commun et les purges quotidiennes.                                                                                                                                                                        |
| `cityloom_streetmodel_builder`  | Le poste d’un développeur, l’IC            | La préparation des données derrière `just prepare` et `just pack` : il télécharge l’extrait, l’importe une seule fois (`src/importer/`), découpe le réseau en tuiles et les empaquette dans une archive `.citymodel` (`src/archive/`), que le serveur décompresse. Elle se trouve dans `crates/streets/`. |
| `cityloom_cyclemodel`           | Le serveur                                 | Les données cyclables telles qu’elles sont conservées (`crates/cycling/`). Vide pour l’instant.                                                                                                                                                                                                           |
| `cityloom_cyclemodel_builder`   | Le serveur                                 | Produit les données cyclables (`crates/cycling/`). Vide pour l’instant.                                                                                                                                                                                                                                   |
| `cityloom_transitmodel`         | Le navigateur et le serveur                | Données de transport en commun (`crates/transit/`) : flux, versions, durée de conservation et réseaux. La caisse reconstitue les trajets pour les vérifications du réseau et calcule les fréquences des autobus pour la carte.                                                                            |
| `cityloom_transitmodel_builder` | Le serveur                                 | Produit les données de transport en commun (`crates/transit/`) : la dernière version de chaque flux selon Transitland, le fichier chez l’agence, la liste dans le `transit_feeds.json` de `cityloom_transitmodel`. Transforme aussi un flux GTFS en réseau de transport en commun.                        |

## Les caisses et les dossiers de l’éditeur

L’éditeur compte une caisse par fonctionnalité (une tranche), `cityloom_<tranche>`, dont le code est dans le dossier de la
tranche, `crates/…/cityloom_<tranche>/src/<tranche>/`; `sync/` est dans `crates/util/storage/src/sync/`, les modules utilitaires sont dans `crates/util/`, et `across/` dans
`cityloom_editor`. [Architecture](architecture/index.md#caisses) indique laquelle peut dépendre de laquelle.

| Dossier         | Contenu                                                                                                                                                                   |
| --------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `street/`       | L’éditeur de rue.                                                                                                                                                         |
| `junction/`     | L’éditeur de jonction, avec sa géométrie, son dessin en 2,5D (`iso/`), ses arrêts et ses feux.                                                                            |
| `transit/`      | Le module d’extension du transport collectif : les données de la zone et les textes de sa carte.                                                                          |
| `cycling/`      | Le module d’extension du vélo et les textes de sa carte.                                                                                                                  |
| `map/`          | La carte de la ville dessinée par MapLibre, le panneau Règles de zone et la section Vérifications du réseau.                                                              |
| `shell/`        | Ce que partagent toutes les pages : le menu, le changement de langue, les raccourcis et le menu Se connecter.                                                             |
| `account/`      | La page Compte.                                                                                                                                                           |
| `city/`         | La ville : sa disposition, son stockage, sa projection sur la Terre, le document des modifications et l’importation d’un réseau.                                          |
| `place/`        | L’origine d’une ville : la recherche de lieu et la récupération des rues d’une zone.                                                                                      |
| `presentation/` | Le mode présentation : la présentation d’un projet et son panneau sur la carte.                                                                                           |
| `restriction/`  | Les règles déclarées sur une zone de la carte.                                                                                                                            |
| `project/`      | Les projets : la liste de la page d’accueil et le projet dans lequel une page est ouverte.                                                                                |
| `standards/`    | Les normes de conception propres à un projet : des seuils locaux que les vérifications des pages de rue, de jonction et de carte utilisent à la place des seuils de base. |
| `timeline/`     | La chronologie de conception : les jalons nommés du travail d’un projet.                                                                                                  |
| `sync/`         | Conserve le travail d’une personne connectée sur le serveur, quand elle l’a choisi, et le fusionne entre ses appareils.                                                   |
| `archive/`      | L’archive de conception : exportation et importation du travail d’une personne dans un seul fichier.                                                                      |
| `share/`        | Le partage d’un projet par un lien.                                                                                                                                       |
| `across/`       | Des tests seulement : ceux d’une tranche basse qui ont besoin d’une tranche plus haute ou de ce qu’assemble le `lib.rs` de `cityloom_editor`.                             |
| `crates/util/`  | Les utilitaires pour le catalogue, les unités, les ports, traductions, outils de test. Ils ne dépendent d’aucune tranche.                                                 |

Dans une tranche d’édition, `model.rs` contient les règles, `vm.rs` le modèle de vue, `text.rs` les mots destinés à un
lecteur d’écran, `tests.rs` les tests, et `i18n/en.ftl` et `i18n/fr.ftl` les messages; les vues sont à côté. Dans les
trois plus grandes tranches, `street/`, `junction/` et `map/`, chaque couche a son propre dossier, `model/`, `vm/` et
`view/` (avec `model/mod.rs`, `vm/mod.rs` et `view/mod.rs` à la place de `model.rs`, `vm.rs` et `view.rs`, et les tests
dans `view/tests.rs`); seuls `mod.rs`, `i18n/` et `CLAUDE.md` restent à la racine de la tranche. Outre `across/`,
`crates/editor/cityloom_editor/src/` contient :

- `lib.rs` : les points d’entrée qu’appellent les pages (`mount_*`) et le registre des messages de toutes les tranches.
- `guard_sources.rs` : ce que lisent les gardes, les fichiers de toutes les caisses de l’éditeur.
- `layer_guard.rs` vérifie les couches de chaque tranche, l’accès au navigateur, les racines des caisses et la lecture de la version.
- `figures_guard.rs` : un test qui échoue quand un chiffre vérifié auprès de son document a une autre valeur dans CityLoom.
- `i18n_guard.rs` : un test qui échoue quand un fichier traduit contient ses propres mots au lieu d’un message.
- `layout_guard.rs` : un test qui échoue quand un fichier est laissé à la racine de `street/`, `junction/` ou `map/` au
  lieu d’être dans l’une de ses couches, ou quand `editor/cityloom_editor/src/` contient un dossier autre que `across/`.
- `ui_guard.rs` : un test qui échoue quand une tranche dessine elle-même un groupe de boutons radio, des boutons plus et
  moins ou une section des détails avec son titre au lieu d’utiliser ceux de `cityloom_ui`, ou une question, des
  onglets ou un tableau à défilement au lieu d’utiliser ceux du système de design.
- `atlas_contract.rs` : un test qui garde accordés ce qui est construit et la liste des mesures du tableau Atlas.

## `web/`

Le serveur envoie ces fichiers. Une page charge son script et ses feuilles de style depuis `v/<build>/`, une adresse
liée à la construction, pour qu’un navigateur ne mélange jamais les fichiers de deux déploiements.

| Page                | Script        | Contenu                                                                              |
| ------------------- | ------------- | ------------------------------------------------------------------------------------ |
| `index.html`        | `home.js`     | L’accueil : les projets de la personne.                                              |
| `about.html`        | `about.js`    | À quoi sert CityLoom.                                                                |
| `map.html`          | `map.js`      | La carte de la ville. `mapcanvas.js` est l’adaptateur qui possède la carte MapLibre. |
| `street.html`       | `app.js`      | L’éditeur de rue.                                                                    |
| `intersection.html` | `junction.js` | L’éditeur de jonction.                                                               |
| `account.html`      | `account.js`  | La page Compte.                                                                      |
| `timeline.html`     | `timeline.js` | La chronologie de conception.                                                        |
| `compare.html`      | `compare.js`  | Deux conceptions d’une rue ou d’une jonction côte à côte.                            |
| `credits.html`      |               | Les mentions, en anglais seulement.                                                  |

Les scripts de page ne servent qu’au démarrage : ils chargent le module WebAssembly et appellent sa fonction `mount_*`.
Les autres fichiers :

- `boot.js` : le message affiché quand le code d’une page ne peut pas être chargé ou démarré. Avec `sw.js`, ce sont les
  seuls scripts hors de `v/<build>/`.
- `sw.js` : le service worker hors ligne, qui répond à partir de la copie hors ligne d’une présentation lorsque le
  réseau échoue.
- `city.js` : lit, dans l’adresse d’une page, le lieu pour lequel elle a été ouverte (`?street=7`, `?junction=3`).
- `report.js` : charge le générateur de PDF et ses polices la première fois qu’un rapport est demandé.
- `design-system/` : ce que les pages chargent du [système de design](https://github.com/landovskis/design-system), copié à la version que `design_system_cityloom` fixe dans `third_party/crates.MODULE.bazel` : `forge.css` (l’en-tête de site, l’indicateur de chargement, les boutons, les champs de formulaire, les avis, les états vides, les questions, les onglets, les sélecteurs, les sections repliables, les listes, les étiquettes d’état, les tableaux à défilement, les menus et le bouton de copie communs), `cityloom.css` et `cityloom-editor.css` (la marque CityLoom : les jetons de couleur, clairs et sombres, les ombres, les rayons et les dimensions de mise en page) et `fonts/` (Overpass et Overpass Mono, avec leurs licences). Chaque page pose `data-brand="cityloom"` sur `<html>` et charge `fonts/cityloom.css`, `forge.css` et `cityloom.css`, dans cet ordre, avant `app.css` ; les pages de rue, de jonction et de comparaison chargent `cityloom-editor.css` (les jetons propres aux éditeurs) entre `app.css` et `editor.css`. Pour passer à une autre version, changez-y l’étiquette, lancez `just repin` et copiez-les depuis son dossier `styles/`.
- `app.css` (toutes les pages), `editor.css` (les éditeurs de rue et de jonction), `home.css` (l’accueil et À propos), et
  `about.css`, `account.css`, `compare.css` et `timeline.css` pour leurs pages. La page de la carte utilise la feuille de style de
  MapLibre, dans `vendor/`.
- `fonts/` : les polices Noto Sans qu’intègre le rapport PDF. `glyphs/` : les glyphes des étiquettes de la carte.
  `licenses/` : les licences de ce qui est livré d’autres auteurs.
- Le logo, les icônes et `favicon.svg`.
