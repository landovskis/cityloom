---
title: Données d’essai
---

# Données d’essai

Cette page décrit les données d’essai. Les paliers qui s’en servent sont dans [Paliers de tests](levels.md).

## Données d’essai OpenStreetMap et tuiles

Les données routières des tests dans le navigateur sont `tests/e2e/fixtures/plateau.osm.pbf`, `turbo.osm.pbf`,
`open-ends.osm.pbf` et `bus-route.osm.pbf` (une ligne d’autobus sur deux rues, lue par les tests de l’importateur).
`open-ends.osm` et `bus-route.osm` sont les sources OSM XML des deux derniers, avec leur élément `<bounds>`; les tests
ne les lisent pas. `just e2e-fixtures` importe chaque `.osm.pbf` en une tuile du réseau,
`tests/e2e/fixtures/generated/<nom>.json` (`cityloom_streetmodel_builder fixture`; ignorée par Git). C’est une recette privée, que
`just` n’énumère donc pas; chaque recette de navigateur l’exécute d’abord. Dans l’intégration continue, la tâche
`build` l’exécute une fois et transmet les tuiles dans l’artefact `browser-build`, avec le wasm, `web/vendor` et le
serveur figé.

## La photo

`tests/e2e/fixtures/photo.jpg` est l’image que `presentation.spec.ts` choisit : notre propre dessin d’une rue, donc
aucun contenu de tiers, enregistré comme un téléphone enregistre un portrait (1200 × 900 pixels couchés, avec
l’orientation EXIF 6). `node fixtures/make-photo.mjs`, exécutée depuis `tests/e2e`, la refait.

## `fixtures.ts`

`tests/e2e/tests/fixtures.ts` est ce qu’importe chaque spécification.

- `PLATEAU_TILE`, `TURBO_TILE` et `OPEN_ENDS_TILE` sont les tuiles produites, et `tileFrom(file)` répond par l’une
  d’elles à une demande de tuile.
- Chaque test échoue sur une erreur de la page ou une erreur de la console. Les erreurs de `/api/me`,
  `/api/providers` et `/api/work` sont admises, et celles de `/api/me/*` quand le test porte l’annotation
  `failing-account-api`.
- Chaque test reçoit un contexte de navigateur neuf : le stockage commence vide.
- Une donnée d’essai automatique sert la tuile du Plateau comme tuile métropolitaine par défaut, sauf avec
  `E2E_ARCHIVE`, où le serveur répond à partir de l’archive.
- Le stockage commence avec `cityloom-lang=en` et le premier projet.

## Le faux fournisseur de connexion

La fonctionnalité `test-provider` du serveur (`crates/cityloom_api/BUILD.bazel`, qui la donne à la bibliothèque et au programme de test, pas à ce qui est déployé) ajoute `src/fake_provider.rs`, un
fournisseur OpenID servi par le serveur lui-même. Les tests choisissent qui se connecte avec le témoin `fake-login`.
Les tests dans le navigateur démarrent le serveur avec `FAKE_PROVIDER=1`, et `account-server.spec.ts` utilise un `sub`
unique par test.

## Le Postgres jetable

`just db` démarre un conteneur nommé `cityloom-db` (`postgres:18`) sur 127.0.0.1:55432 et affiche la ligne
`export DATABASE_URL=…` à exécuter; `just db-stop` le supprime. Chaque `#[sqlx::test]` y crée sa propre base de
données. Dans l’intégration continue, les tâches des tests unitaires et d’intégration exécutent un service
`postgres:18`.

## Les lieux d’une région

`crates/cityloom_api/tests/data/places/` est un dossier comme en fabrique `just places`. Sa liste contient le
Plateau, dont l’extrait est le jeu d’essai du Plateau en XML d’OSM compressé avec gzip (les tests de `/api/area`
l’importent), et Westmount, qui nomme une ville préparée et n’a donc pas d’extrait, avec un autre nom et le lieu près
duquel elle est : le test de l’index des lieux de l’éditeur lit aussi cette liste. Le
serveur des tests dans le navigateur le sert aussi (`CITYLOOM_PLACES` dans `tests/e2e/playwright.config.ts`), et
`sync.spec.ts` y crée un projet. Son `README.md` dit comment il a été fait.

## L’archive e2e

`scripts/e2e-archive.sh` copie `tests/e2e/fixtures/generated/plateau.json` comme seule tuile métropolitaine, `0_0`,
l’empaquette avec `cityloom_streetmodel_builder pack` dans `target/e2e-archive/areas/plateau.citymodel`, et exécute
`E2E_ARCHIVE=1 npx playwright test --project=e2e`. Le serveur extrait l’archive par `CITYLOOM_AREAS` et `DATA_ROOT`,
tous deux dans `target/e2e-archive`.
