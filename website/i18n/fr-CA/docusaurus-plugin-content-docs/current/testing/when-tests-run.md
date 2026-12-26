---
title: Quand les tests s’exécutent
---

# Quand les tests s’exécutent

Cette page dit ce qu’exécute chaque flux de travail, et ce qui doit réussir avant une fusion. Les paliers qu’ils
exécutent sont dans la [vue d’ensemble](index.md).

## Flux de prévérification

`.github/workflows/presubmit.yml` s’exécute pour chaque demande de fusion, avec `RUSTFLAGS=-D warnings` : un nouvel
avertissement du compilateur le fait donc échouer. Un changement qui ne touche que la documentation (`website/**`,
`docs/**`, `**/*.md`, `LICENSE*`) n’exécute que sa tâche Format : `changes` saute les autres, et `CI` réussit.

Sa tâche `changes` exécute `scripts/ci/ci_changes.py`, qui décide de ce qui s’exécute d’après les fichiers que change la
demande de fusion :

- Si les tâches Rust s’exécutent : Unit tests quand une caisse est touchée, la vérification wasm quand une caisse
  construite pour le navigateur l’est, celle du serveur de publication quand le serveur l’est. Un changement à la
  documentation ou à une spécification de navigateur n’en touche aucune.
  Une simple hausse de version (la ligne de version de `crates/cityloom_editor/Cargo.toml` et son entrée dans
  `Cargo.lock`) ne compte pas comme un changement à ces fichiers.
- Les spécifications de navigateur que ses fichiers peuvent toucher : la première règle de
  `scripts/ci/spec-map.json` qui correspond à un fichier décide, par groupe. Un fichier qu’aucune règle ne nomme
  exécute toutes les spécifications.
  Les fichiers propres à une page dans `web/` exécutent le groupe de cette page et `@cross`, les spécifications
  communes aux pages. Ce que charge chaque page (`app.css`, `boot.js`, `city.js`), le serveur et
  `crates/streets/cityloom_streetmodel_builder/**`, qui fait les tuiles des données d’essai, exécutent toutes les spécifications.
- Chaque spécification choisie s’exécute dans son niveau, et un niveau sans spécification choisie ne s’exécute pas. Il
  n’y a pas de tâche de bout en bout. Les niveaux de l’interface et d’intégration exécutent leurs tests de
  base, quelles que soient leurs spécifications choisies : les tests marqués `@smoke`, au plus 20 pour le niveau de
  l’interface, en deux partitions Playwright, et 3 pour le niveau d’intégration. La prévérification doit rester sous
  5 minutes, et le niveau de l’interface prend à lui seul 50 minutes de temps de test. Tout autre test de ces deux
  niveaux, même nouveau, s’exécute dans l’intégration continue pour la première fois après la fusion, dans la
  postvérification, et le déploiement l’attend. Exécutez donc `just verify` avant une
  demande de fusion : selon les mêmes règles, mais avec tous les tests et les trois niveaux, cette commande construit le
  site et exécute les spécifications que peuvent toucher les changements de la branche, même non validés.
  `just verify --list` ne fait que les nommer. Quand `DATABASE_URL` n’est pas définie, elle crée une base de données pour
  le niveau d’intégration et la supprime ensuite, ce qui demande Docker. Pour une seule spécification :
  `just e2e tests/<nom>.spec.ts`.

Les tâches sont Format, Unit tests, Wasm type-check, Release server has no fake provider, Build for the
browser tests, UI tests, Integration tests et Version bump, et `CI`, qui les rassemble.

Unit tests, la vérification wasm et celle du serveur de publication se construisent avec
[Bazel](https://bazel.build), par les commandes de `scripts/ci/bazel.sh`. Bazel ne construit, et en prévérification ne
teste, que ce dont sa cache n’a aucun résultat : ce que le changement touche et ce qui en dépend. Un test s’exécute de
nouveau quand change ce qu’il déclare dans son `BUILD.bazel`. Une nouvelle caisse a donc besoin d’un `BUILD.bazel`, et un
nouveau `src/main.rs` avec des tests ou un nouveau dossier `tests/`, de sa cible dans ce fichier : sans elle, la tâche
`changes` échoue (`scripts/ci/bazel_complete.py`). Les tests sont construits avec l’option `--cfg erase_components` de
Leptos, qui compile les tests de l’éditeur en trois fois moins de temps. Le site est construit sans elle, tout comme les
tests qu’exécutent `just test` et l’analyse SonarCloud. Leptos met alors plus de commentaires vides (`<!>`) dans le
HTML : la fonction `html` des tests les retire.

La prévérification construit le site des tests de navigateur sans l’optimisation à l’édition des liens et le compresse
au niveau le plus rapide, ce qui épargne environ le tiers de cette tâche. La postvérification le construit tel qu’il est déployé et
exécute tous les tests de navigateur sur cette construction. Un défaut propre à la construction optimisée est donc trouvé
après la fusion, avant le déploiement. La tâche « Cache for presubmit's browser build » de la postvérification enregistre
les dépendances compilées que réutilise la construction des tests de navigateur, faite par Cargo. Elle ne fait rien quand
elles sont déjà enregistrées, et le déploiement ne l’attend pas.

En postvérification, une seule tâche, « Rust tests and checks », exécute les trois mêmes commandes. Elle exécute tous
les tests, quoi que contienne la cache (`--nocache_test_results`), et enregistre la cache de Bazel que la prévérification
restaure. Une exécution sans cache, après une nouvelle image d’outils par exemple, construit tout et prend beaucoup plus
de temps. `.github/workflows/bazel.yml`, exécuté aussi à chaque poussée sur `main`, vérifie que les deux construisent et exécutent les mêmes tests et
fonctionnalités, puisque Cargo construit toujours ce qui est livré; le déploiement ne l’attend pas.

Seules les exécutions sur main enregistrent les dépendances compilées, celles de Bazel comme celles de Cargo; une
demande de tirage, y compris son analyse SonarCloud, ne fait que les réutiliser. Celle qui change une dépendance la
recompile donc à chaque poussée, ce qui est plus rapide que de l’enregistrer, et ses copies chasseraient celles de main
de l’espace que GitHub accorde au dépôt.

## Flux de postvérification

`.github/workflows/postsubmit.yml` s’exécute à chaque poussée sur `main` (mais pas pour un changement
qui ne touche que la documentation) et à la main. Il
exécute toutes les vérifications et toutes les spécifications, le niveau de l’interface en six partitions Playwright,
et le niveau de bout en bout par `scripts/e2e-archive.sh`. Il fixe aussi `RUSTFLAGS=-D warnings`, et ses exécutions ne
sont jamais annulées. Sa tâche `All checks` échoue quand une tâche a échoué ou a été annulée, et le déploiement
l’attend. Le déploiement ne se fait que pour une poussée sur `main`; une exécution à la main ne déploie jamais. Il
compte deux tâches : `Build for deploy`, puis `Deploy to Railway`, qui téléverse ce que la première a construit et qui
est la seule à recevoir le jeton de Railway.

Sa tâche `Changes` décide seulement si la poussée déploie; aucune vérification ne l’attend. Elle trouve le commit que
`main` a déployé en dernier (`scripts/ci/last_deploy.py` : l’exécution antérieure la plus récente dont
`Deploy to Railway` a réussi) et compare la poussée à ce commit avec `scripts/ci/ci_changes.py --event push`. Le
déploiement ne se fait que si un fichier dont le site est construit a changé, selon la liste `DEPLOY_INPUTS` de
`ci_changes.py` : les crates (sauf leurs tests et leurs gardes), `web/`, `deploy/`, `cities/`, `regions/`, les
manifestes, le justfile et les scripts que le déploiement exécute. Une fusion qui ne touche que la configuration de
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

`.github/workflows/docs.yml` s’exécute quand un changement touche `website/**`, le flux de travail, l’image de la
documentation (construite par `landovskis/build`) ou `images.yml`. Il vérifie `website/` avec Prettier (depuis
`tests/e2e/`), puis construit le site dans les deux langues; un lien ou une ancre brisé fait échouer la construction. Il
publie le site sur GitHub Pages depuis `main`. Un changement à `docs/**` ou à un `*.md` hors de `website/` ne le
démarre pas.

## Où les tâches s’exécutent

Les tâches de construction et de test des trois flux de travail ci-dessus s’exécutent dans les images d’outils de
[`landovskis/build`](https://github.com/landovskis/build). Le formatage, la construction pour le navigateur et les
niveaux du navigateur utilisent l’image e2e. Les tests unitaires, la vérification wasm et la vérification du serveur de
production utilisent l’image Rust. La construction de la documentation utilise l’image de la documentation. La première
tâche de chaque flux de travail, `images` (`.github/workflows/images.yml`), appelle le flux de travail réutilisable de
`landovskis/build`, au commit épinglé dans `images.yml`, et en tire l’étiquette des images. L’étiquette est une
empreinte des Dockerfile et du fichier bake de `landovskis/build` et des versions que CityLoom lui passe : Rust (tirée
de `rust-toolchain.toml`), wasm-bindgen (la ligne `wasm-bindgen` de `crates/cityloom_editor/Cargo.toml`) et Playwright
(`tests/e2e/package-lock.json`). Si GHCR a déjà les quatre images à cette étiquette, la tâche ne fait rien. Sinon, elle
les construit et les pousse : une demande de fusion qui change une image est donc testée sur ses propres images. Une
demande de fusion venant d’une bifurcation ne peut pas pousser. Son exécution échoue quand ses images manquent, jusqu’à
ce qu’une exécution d’un responsable les ait poussées. Le sélecteur, la vérification de la version et les déploiements
s’exécutent directement sur l’exécuteur (runner).

## SonarCloud

`.github/workflows/sonar.yml` s’exécute pour les demandes de fusion et sur `main`, mais pas pour un
changement qui ne touche que la documentation. Il
exécute `just sonar-reports` : la couverture des tests sur l’hôte (sans `cityloom_server`) et les constats de Clippy
avec `--cap-lints warn`. Il n’a pas de `-D warnings`.

## Ce qui doit réussir avant une fusion

- **`CI`**, la dernière tâche du flux de prévérification. Elle échoue quand une tâche a échoué ou a été annulée, et
  laisse passer celles que `changes` a sautées. C’est la seule vérification que `main` exige : l’ensemble de règles
  `Main` du dépôt refuse une fusion sans elle, ou depuis une branche qui n’est pas à jour avec `main`, et personne ne le
  contourne. C’est pourquoi le flux de prévérification démarre pour chaque demande de fusion : une demande qui ne le
  démarrerait pas ne pourrait jamais être fusionnée.
- **SonarCloud.** Son analyse ne fait pas partie de `CI`, et GitHub ne l’exige pour aucune fusion. L’agent
  d’intégration (`.claude/agents/integrate.md`) attend la vérification `SonarCloud analysis` sur la demande de fusion
  d’intégration d’un lot chaque fois que le flux de travail s’exécute pour elle (un changement qui dépasse la
  documentation), et ne fusionne aucun lot sur lequel elle échoue. La vérification `SonarCloud Code Analysis` de
  SonarCloud lui-même, sa barrière de qualité, n’apparaît pas sur toutes les demandes de fusion : l’agent
  d’intégration ne l’attend pas et, quand elle est présente, son échec arrête aussi le lot. L’agent de fusion
  (`.claude/agents/merge.md`) exige tout de même aucun problème ouvert et aucun point chaud sur la demande de fusion,
  et la barrière de qualité à `OK`. Les autres conditions de la barrière sont une couverture du nouveau code d’au
  moins 80 % et une duplication d’au plus 3 %.
- **La version.** Le lot qui fusionne une demande de fusion augmente la version de `crates/cityloom_editor/Cargo.toml`.
  Un changement qui ne touche que la documentation et la configuration de l’intégration continue (`CI_CONFIGURATION`
  dans `ci_changes.py` : `.github/**`, `scripts/ci/**`, `scripts/check-version.sh`,
  `.claude/**`) n’exige aucune nouvelle version, et la tâche est sautée. Une modification de la seule description ne
  démarre aucune exécution. `scripts/check-version.sh --pull-request` exige :
  - pour une branche `integration/*`, une version supérieure à celle de la base;
  - pour une branche `dependabot/*`, la version de la base, quoi que dise sa description (Dependabot n’écrit aucune
    ligne `Release:`; pour fusionner dans un lot une demande qui touche le code du produit, une personne ajoute d’abord
    la ligne);
  - sinon, pour une demande de fusion dont la description a une ligne `Release:`, la version de la base (des lignes à
    deux niveaux différents échouent);
  - sinon, une version supérieure à celle de la base.
- **La vérification Documentation**, pour un changement à `website/`. `CI` ne la couvre pas.
- **La fusion elle-même.** L’agent d’intégration (`.claude/agents/integrate.md`) fusionne les demandes de fusion en un
  seul lot. Il fusionne leurs têtes approuvées sur une branche `integration/*`, augmente la version une seule fois,
  selon le niveau le plus élevé qu’elles demandent (il écarte celle qui demande `major` ou qui est en conflit avec une
  autre du lot), exécute `just test` et `just format-check`, et ouvre une seule demande de fusion d’intégration vers
  `main`. Il fusionne celle-ci avec un commit de fusion, seulement quand chaque vérification a réussi ou a été sautée
  (`CI` en fait toujours partie), que GitHub indique `CLEAN` et que la dernière
  exécution de Postsubmit sur `main` a réussi. Juste avant, il relit chaque demande de fusion, et reconstruit le lot
  sans celle où des modifications sont demandées ou dont la tête a changé. Un test, une vérification du formatage ou une
  vérification de l’intégration continue en échec ne fusionne rien. L’agent de déploiement (`.claude/agents/deploy.md`)
  suit ensuite l’unique déploiement du lot et vérifie le site en ligne. Dans l’usine logicielle, la tête de chaque
  demande de fusion est d’abord approuvée, par une personne ou, pour une fonctionnalité que l’agent responsable de
  produit de l’usine peut accepter (les conditions sont dans `.claude/skills/factory-accept/SKILL.md`), par
  l’acceptation de cet agent.
- **Les barrières de l’usine** (`.claude/factory/gate.py`, décrites dans `.claude/factory/README.md`), pour un billet
  que l’usine construit :
  - `red` : les nouveaux tests compilent, chaque nouveau test échoue, et chaque ancien test réussit;
  - `green` : chaque test réussit avec `-D warnings`, la mise en forme tient, la ligne de version est celle de la base,
    et aucun fichier de test, bloc `#[cfg(test)]`, vérification ou fichier de l’usine n’a changé depuis le commit rouge;
  - `docs` : seule la documentation a changé, chaque page a sa page dans l’autre langue, et le site passe Prettier et
    se construit;
  - `tests`, pour un billet qui ne demande que des tests d’un code qui fonctionne déjà : seuls des tests ont changé,
    la ligne de version est celle de la base, chaque test existant est tel qu’il était, chaque test réussit comme pour
    `green`, et chaque nouveau test échoue sous au moins un défaut du code que le plan nomme (par mutation : la barrière
    introduit chaque défaut, tiré de `.claude/factory/faults.py` et de `cargo-mutants`, exécute les nouveaux tests et le
    retire);
  - `faults` : avant qu’un plan de ce flux soit publié, chaque fonction, message et déclaration que ses défauts nomment
    existe et donne un défaut. Elle ne construit rien;
  - `resolved`, après qu’un agent a rebasé une demande de fusion en conflit avec `main` : l’historique a gardé les
    tests et les vérifications des deux côtés, sans marqueur de conflit et avec la ligne de version de la base. Elle
    n’exécute aucun test : les barrières du flux s’exécutent ensuite.
