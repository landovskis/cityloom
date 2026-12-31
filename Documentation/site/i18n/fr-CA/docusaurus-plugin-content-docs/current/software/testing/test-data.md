---
title: Données d’essai
slug: /testing/test-data
---

# Données d’essai

Cette page décrit les données d’essai. Les paliers qui s’en servent sont dans [Paliers de tests](levels.md).

## Données d’essai OpenStreetMap et tuiles

Les données routières des tests dans le navigateur sont `tests/e2e/fixtures/plateau.osm.pbf`, `turbo.osm.pbf`,
`open-ends.osm.pbf` et `bus-route.osm.pbf` (une ligne d’autobus sur deux rues, lue par les tests de l’importateur).
`open-ends.osm` et `bus-route.osm` sont les sources OSM XML des deux derniers, avec leur élément `<bounds>`; les tests
ne les lisent pas. La cible de Bazel `//tests/e2e:fixtures` importe chaque `.osm.pbf`
en une tuile du réseau, `fixtures/generated/<nom>.json` (`cityloom_streetmodel_builder fixture`), dans le dossier de
sorties de Bazel. Chaque niveau des tests de navigateur en dépend : les tuiles ne sont donc refaites que si une donnée
d’essai ou l’importateur change.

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

La fonctionnalité `test-provider` du serveur (`crates/server/cityloom_api/BUILD.bazel`, qui la donne à la bibliothèque et au programme de test, pas à ce qui est déployé) ajoute `src/fake_provider.rs`, un
fournisseur OpenID servi par le serveur lui-même. Les tests choisissent qui se connecte avec le témoin `fake-login`.
Les tests dans le navigateur démarrent le serveur avec `FAKE_PROVIDER=1`, et `account-server.spec.ts` utilise un `sub`
unique par test.

## Le Postgres jetable

`just db` démarre un conteneur nommé `cityloom-db` (`postgres:18`) sur 127.0.0.1:55432 et affiche la ligne
`export DATABASE_URL=…` à exécuter; `just db-stop` le supprime. Chaque `#[sqlx::test]` y crée sa propre base de
données. Dans l’intégration continue, un service `postgres:18` s’exécute pour les « Rust integration tests » de la
prévérification, et pour les tâches Rust et d’intégration du navigateur de la postvérification.

## Les lieux d’une région

`crates/server/cityloom_api/tests/data/places/` est un dossier comme en fabrique `just places`. Sa liste contient le
Plateau, dont l’extrait est le jeu d’essai du Plateau en XML d’OSM compressé avec gzip (les tests de `/api/area`
l’importent), et Westmount, qui nomme une ville préparée et n’a donc pas d’extrait, avec un autre nom et le lieu près
duquel elle est : le test de l’index des lieux de l’éditeur lit aussi cette liste. Le
serveur des tests dans le navigateur le sert aussi (`CITYLOOM_PLACES` dans `tests/e2e/playwright.config.ts`), et
`sync.spec.ts` y crée un projet. Son `README.md` dit comment il a été fait.

## L’archive e2e

La cible de Bazel `//tests/e2e:archive` prend la tuile du Plateau comme seule tuile métropolitaine, `0_0`, et
l’empaquette avec `cityloom_streetmodel_builder pack` dans `plateau.citymodel`. Le lanceur du niveau de bout en bout
copie l’archive dans le dossier temporaire du test et exécute le projet `e2e` avec `E2E_ARCHIVE=1`; le serveur
l’extrait par `CITYLOOM_AREAS` et `DATA_ROOT`, tous deux dans ce dossier.
