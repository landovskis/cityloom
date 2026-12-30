---
title: Quand les tests s’exécutent
slug: /testing/when-tests-run
---

# Quand les tests s’exécutent

Cette page dit ce qu’exécute chaque flux de travail, et ce qui doit réussir avant une fusion. Les paliers qu’ils
exécutent sont dans la [vue d’ensemble](index.md).

## Flux de prévérification

`.github/workflows/presubmit.yml` s’exécute pour chaque demande de fusion, en refusant les avertissements du compilateur (`--config=ci` de Bazel) : un nouvel
avertissement du compilateur le fait donc échouer. Un changement qui ne touche que la documentation (`Documentation/**`, `**/*.md`, `LICENSE*`) n’exécute que sa tâche Format : `changes` saute les autres, et `CI` réussit.

Sa tâche `changes` exécute `scripts/ci/ci_changes.py`, qui décide de ce qui s’exécute d’après les fichiers que change la
demande de fusion :

- Si les tâches Rust s’exécutent : Unit tests quand une caisse est touchée, Rust integration tests quand une caisse à tester a des tests avec base de données, la vérification wasm quand une caisse
  construite pour le navigateur l’est. Un changement à la documentation ou à une spécification de navigateur n’en
  touche aucune.
  Une simple hausse de version (la ligne `VERSION` de `version.bzl`) ne compte pas comme un
  changement à ce fichier.
- Les spécifications de navigateur que ses fichiers peuvent toucher : la première règle de
  `scripts/ci/spec-map.json` qui correspond à un fichier décide, par groupe. Un fichier qu’aucune règle ne nomme
  exécute toutes les spécifications.
  Les fichiers propres à une page dans `web/` exécutent le groupe de cette page et `@cross`, les spécifications
  communes aux pages. Ce que charge chaque page (`app.css`, `boot.js`, `city.js`), le serveur et
  `crates/streets/cityloom_streetmodel_builder/**`, qui fait les tuiles des données d’essai, exécutent toutes les spécifications.
- Chaque spécification choisie s’exécute dans son niveau, et un niveau sans spécification choisie ne s’exécute pas. Il
  n’y a pas de tâche de bout en bout. Les niveaux de l’interface et d’intégration exécutent leurs tests de
  base, quelles que soient leurs spécifications choisies : les tests marqués `@smoke`, au plus 20 pour le niveau de
  l’interface, et 3 pour le niveau d’intégration, les deux dans une seule tâche, Browser tests. La prévérification doit rester sous
  5 minutes, et le niveau de l’interface prend à lui seul 50 minutes de temps de test. Tout autre test de ces deux
  niveaux, même nouveau, s’exécute dans l’intégration continue pour la première fois après la fusion, dans la
  postvérification, et le déploiement l’attend. Exécutez donc `just verify` avant une
  demande de fusion : selon les mêmes règles, mais avec tous les tests et les trois niveaux, cette commande
  exécute les spécifications que peuvent toucher les changements de la branche, même non validés.
  `just verify --list` ne fait que les nommer. Quand `DATABASE_URL` n’est pas définie, elle crée une base de données pour
  le niveau d’intégration et la supprime ensuite, ce qui demande Docker. Pour une seule spécification :
  `just e2e tests/<nom>.spec.ts`.

Les tâches sont Format, Unit tests, Rust integration tests, Wasm type-check, Browser tests
et Version bump, et `CI`, qui les rassemble. Rust integration tests sont les tests Rust qui utilisent un Postgres (marqués `resources:postgres:1` dans leur
`BUILD.bazel`); Unit tests sont les autres, sans base de données. La tâche ne s’exécute que si une caisse à tester en a.

Unit tests et la vérification wasm se construisent avec
[Bazel](https://bazel.build), par les commandes de `scripts/ci/bazel.sh`. Bazel ne construit que ce dont sa cache n’a aucun résultat. La prévérification
ne construit et ne teste que les caisses dont le changement touche des fichiers, et non celles qui en dépendent (sauf qu’un changement dans une caisse de modèle construit et teste aussi la caisse de la
tranche dont elle est séparée, qui en contient des tests, qu’un changement dans `cityloom_editor` entraîne les gardes, `editor/guards`, et
que `bazel/slices.bzl` ou `bazel/registry.bzl` entraînent les deux), que la
postvérification vérifie; tout autre changement qui ne touche aucune caisse (`MODULE.bazel`, `bazel/`, `web/`) n’exécute ni
l’un ni l’autre, et la postvérification est la première à le faire; les tests de navigateur construisent quand même le site. Un tel fichier changé avec ceux d’une caisse les prend toutes. Un test s’exécute de
nouveau quand change ce qu’il déclare dans son `BUILD.bazel`. Une nouvelle caisse a donc besoin d’un `BUILD.bazel`, et un
nouveau `src/main.rs` avec des tests ou un nouveau dossier `tests/`, de sa cible dans ce fichier : sans elle, ses tests
ne s’exécutent pas. Les tests sont construits avec l’option `--cfg erase_components` de
Leptos, qui compile les tests de l’éditeur en trois fois moins de temps. `just test` et l’analyse SonarCloud l’utilisent aussi; le
site est construit sans elle. Leptos met alors plus de commentaires vides (`<!>`) dans le
HTML : la fonction `html` des tests les retire.

La prévérification construit le site des tests de navigateur sans l’optimisation à l’édition des liens et le compresse
au niveau le plus rapide (`--//bazel:site_quick`). La postvérification le construit tel qu’il est déployé et exécute
tous les tests de navigateur sur cette construction. Un défaut propre à la construction optimisée est donc trouvé
après la fusion, avant le déploiement. La tâche `Rust tests and checks` de la postvérification construit aussi ce que
prennent les tests de navigateur de la prévérification (`scripts/ci/bazel.sh browser`), pour que la cache le
contienne.

En postvérification, les tests de navigateur sont construits une seule fois, par la tâche « Build for the browser
tests », qui enregistre la cache de Bazel pour cette exécution seulement. Les six partitions de l’interface, la tâche
d’intégration et celle de bout en bout la restaurent et exécutent `bazel test`, avec `--nocache_test_results`. La cache
est supprimée une fois les niveaux réussis.

En postvérification, une seule tâche, « Rust tests and checks », exécute `scripts/ci/bazel.sh tests`, `wasm` et
`browser`. Elle exécute les tests deux fois : une première fois comme à l’habitude, ce qui enregistre leurs résultats,
puis avec `--nocache_test_results`, pour que tous les tests s’exécutent quoi que contienne la cache. Elle enregistre la
cache de Bazel que la prévérification restaure. Une exécution sans cache, après une nouvelle image d’outils par exemple,
construit tout et prend beaucoup plus de temps.

Un fichier de verrouillage de `third_party/` qui n’est pas à jour fait échouer toute tâche qui construit : `just repin` le
met à jour.

Seules les exécutions sur main enregistrent la cache de Bazel; une demande de tirage ne fait que la réutiliser. Celle qui change une dépendance la recompile donc à chaque poussée, ce qui est plus rapide que
de l’enregistrer, et ses copies chasseraient celles de main de l’espace que GitHub accorde au dépôt.

## Flux de postvérification

`.github/workflows/postsubmit.yml` s’exécute à chaque poussée sur `main` (mais pas pour un changement
qui ne touche que la documentation) et à la main. Il
exécute toutes les vérifications et toutes les spécifications, le niveau de l’interface en six partitions Playwright. Il refuse aussi les avertissements du compilateur, et ses exécutions ne
sont jamais annulées. Sa tâche `All checks` échoue quand une tâche a échoué ou a été annulée, et le déploiement
l’attend. Le déploiement ne se fait que pour une poussée sur `main`; une exécution à la main ne déploie jamais. Il
compte deux tâches : `Build for deploy`, puis `Deploy to Railway`, qui téléverse ce que la première a construit et qui
est la seule à recevoir le jeton de Railway.

Sa tâche `Changes` décide seulement si la poussée déploie; aucune vérification ne l’attend. Elle trouve le commit que
`main` a déployé en dernier (`scripts/ci/last_deploy.py` : l’exécution antérieure la plus récente dont
`Deploy to Railway` a réussi) et compare la poussée à ce commit avec `scripts/ci/ci_changes.py --event push`. Le
déploiement ne se fait que si un fichier dont le site est construit a changé, selon la liste `DEPLOY_INPUTS` de
`ci_changes.py` : les crates (sauf leurs tests et leurs gardes), `web/`, `deploy/`, `cities/`, `regions/`, `third_party/`,
`version.bzl`, les fichiers de Bazel, le justfile et les scripts que le déploiement exécute. Une fusion qui ne touche que la configuration de
l’intégration continue, ou des tests dans leurs propres fichiers (les spécifications, `tests.rs`, `crates/*/tests/`),
passe toutes les vérifications et saute le déploiement. Il en va de même d’un test ajouté dans un fichier source : un
fichier Rust modifié ne compte que s’il diffère hors de ses éléments `#[cfg(test)]` (`outside_tests`, qui compare les
jetons des deux côtés sans les espaces, les commentaires ni ces éléments). Un fichier que cette analyse ne peut pas
lire avec certitude (un champ, un argument ou une branche de `match` marqué, une chaîne qui ne se termine pas), un
fichier ajouté ou supprimé, et toute autre condition (`cfg(all(test, …))`, la fonctionnalité `test-provider`) comptent
comme modifiés. Un changement du site dont l’exécution a
échoué reste dans la comparaison de la poussée suivante, et part avec elle. Quand le dernier déploiement est
introuvable, la poussée déploie. Chaque fichier que git suit est dans `DEPLOY_INPUTS` ou dans `NOT_SERVED`.
Une demande de fusion qui ajoute un nouveau genre de fichier devrait le placer d’un côté.

## Documentation

`.github/workflows/docs.yml` s’exécute quand un changement touche `Documentation/site/**`, le flux de travail, l’image de la
documentation (construite par `landovskis/build`) ou `images.yml`. Il construit le site dans les deux langues
(la tâche Format vérifie sa mise en forme); un lien ou une ancre brisé fait échouer la construction. Il
publie le site sur GitHub Pages depuis `main`. Un changement à `Documentation/**` ou à un `*.md` hors de `Documentation/site/` ne le
démarre pas.

## Où les tâches s’exécutent

Les tâches de construction et de test des trois flux de travail ci-dessus s’exécutent dans les images d’outils de
[`landovskis/build`](https://github.com/landovskis/build). Le formatage et les tests de navigateur utilisent
l’image e2e. Les tests Rust et la vérification wasm utilisent l’image Rust. La construction de la documentation utilise l’image de la documentation. La première
tâche de chaque flux de travail, `images` (`.github/workflows/images.yml`), appelle le flux de travail réutilisable de
`landovskis/build`, au commit épinglé dans `images.yml`, et en tire l’étiquette des images. L’étiquette est une
empreinte des Dockerfile et du fichier bake de `landovskis/build` et des versions que CityLoom lui passe : Rust (`RUST`
de `MODULE.bazel`), wasm-bindgen (`WASM_BINDGEN` de `MODULE.bazel`) et Playwright
(`pnpm-lock.yaml`). Si GHCR a déjà les quatre images à cette étiquette, la tâche ne fait rien. Sinon, elle
les construit et les pousse : une demande de fusion qui change une image est donc testée sur ses propres images. Une
demande de fusion venant d’une bifurcation ne peut pas pousser. Son exécution échoue quand ses images manquent, jusqu’à
ce qu’une exécution d’un responsable les ait poussées. Le sélecteur, la vérification de la version et les déploiements
s’exécutent directement sur l’exécuteur (runner).

## SonarCloud

`.github/workflows/sonar.yml` s’exécute sur `main`, après la fusion, mais pas pour un changement qui ne
touche que la documentation. Il ne s’exécute pas pour les demandes de fusion. Il
exécute `just sonar-reports` : la couverture des tests sur l’hôte (sans `cityloom_api`, `cityloom_store` et `cityloom_worker`) et les constats de Clippy
limités à des avertissements. Il ne refuse pas les avertissements.

## CodeQL

`.github/workflows/codeql.yml` s’exécute sur `main`, après la fusion, et une fois par semaine. Il ne s’exécute pas pour les
demandes de fusion.

## Ce qui doit réussir avant une fusion

- **`CI`**, la dernière tâche du flux de prévérification. Elle échoue quand une tâche a échoué ou a été annulée, et
  laisse passer celles que `changes` a sautées. C’est la seule vérification que `main` exige : l’ensemble de règles
  `Main` du dépôt refuse une fusion sans elle, ou depuis une branche qui n’est pas à jour avec `main`, et personne ne le
  contourne. C’est pourquoi le flux de prévérification démarre pour chaque demande de fusion : une demande qui ne le
  démarrerait pas ne pourrait jamais être fusionnée.
- **La version.** Le lot qui fusionne une demande de fusion augmente la version de `version.bzl`.
  Un changement qui ne touche que la documentation et la configuration de l’intégration continue (`CI_CONFIGURATION`
  dans `ci_changes.py` : `.github/**`, `scripts/ci/**`, `scripts/check-version.sh`,
  `.claude/**`) n’exige aucune nouvelle version, et la tâche est sautée. Une modification de la seule description ne
  démarre aucune exécution. `scripts/check-version.sh --pull-request` exige :
  - pour une branche `integration/*`, une version supérieure à celle de la base;
  - pour une branche `dependabot/*` ou `renovate/*`, la version de la base, quoi que dise sa description (ni l’un ni
    l’autre n’écrit de ligne `Release:`; pour fusionner dans un lot une demande qui touche le code du produit, une personne ajoute d’abord
    la ligne);
  - sinon, pour une demande de fusion dont la description a une ligne `Release:`, la version de la base (des lignes à
    deux niveaux différents échouent);
  - sinon, une version supérieure à celle de la base.
- **La vérification Documentation**, pour un changement à `Documentation/site/`. `CI` ne la couvre pas.
- **La fusion elle-même.** L’agent d’intégration (`.claude/agents/integrate.md`) fusionne les demandes de fusion en un
  seul lot. Il fusionne leurs têtes approuvées sur une branche `integration/*`, augmente la version une seule fois,
  selon le niveau le plus élevé qu’elles demandent (il écarte celle qui demande `major` ou qui est en conflit avec une
  autre du lot), exécute `just test` et `just check-format`, et ouvre une seule demande de fusion d’intégration vers
  `main`. Il fusionne celle-ci avec un commit de fusion, seulement quand chaque vérification a réussi ou a été sautée
  (`CI` en fait toujours partie), que GitHub indique `CLEAN` et que la dernière
  exécution de Postsubmit sur `main` a réussi. Juste avant, il relit chaque demande de fusion, et reconstruit le lot
  sans celle où des modifications sont demandées ou dont la tête a changé. Un test, une vérification du formatage ou une
  vérification de l’intégration continue en échec ne fusionne rien. L’agent de déploiement (`.claude/agents/deploy.md`)
  suit ensuite l’unique déploiement du lot et vérifie le site en ligne.
