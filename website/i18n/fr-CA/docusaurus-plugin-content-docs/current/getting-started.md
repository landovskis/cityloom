---
id: getting-started
title: Démarrage
sidebar_position: 3
---

# Démarrage

Cette page s’adresse aux développeuses et aux développeurs. Le dépôt utilise [`just`](https://just.systems/) pour lancer
ses tâches; lancez `just` sans argument pour les lister.

## Ce qu’il faut

- Une chaîne d’outils Rust avec la cible `wasm32-unknown-unknown`. `rust-toolchain.toml` fixe la version (avec rustfmt,
  clippy et la cible) : avec [rustup](https://rustup.rs/), le premier `cargo` l’installe.
- Node.js et npm.
- `just`.
- Seulement pour exécuter les tâches de fond : un Postgres (`just db` en démarre un jetable dans Docker) et la
  [CLI de Temporal](https://docs.temporal.io/cli) (`brew install temporal`).

`just setup` installe le reste, une seule fois :

```sh
just setup
```

La recette exécute `npm ci` à la racine (la bibliothèque d’exécution de la carte, MapLibre) et dans `tests/e2e`
(Playwright), installe `wasm-bindgen-cli` dans `.tools` à la version fixée dans `crates/cityloom_editor/Cargo.toml` et installe Chromium pour
Playwright.

## Construire et servir

```sh
just build   # wasm de production des deux modules, puis wasm-bindgen dans web/pkg
just serve   # http://127.0.0.1:8137/ (cargo run -p cityloom_api)
```

`just build` exécute `scripts/build.sh`. Elle construit l’éditeur et le générateur de PDF comme deux modules
WebAssembly, les transforme en code d’accès JavaScript avec `wasm-bindgen` dans `web/pkg` (non versionné) et copie les
bibliothèques de la carte dans `web/vendor`.

`just serve` exécute `cargo run -p cityloom_api`, le serveur Rust, et non les
[tâches de fond](#exécuter-les-tâches-de-fond). Il sert `web/` et répond aux requêtes de plage. Définissez `E2E_PORT`
pour utiliser un autre port. Sans `DATABASE_URL`, les routes de compte répondent 503 et les pages n’ont pas de session
ouverte.

### Exécuter les tâches de fond

Le travailleur, `cityloom_worker`, exécute les tâches sous forme de flux de travail (_workflows_) d’un serveur Temporal.
Dans un terminal, `just temporal` démarre un serveur local (`temporal server start-dev` : `127.0.0.1:7233`, son
interface web à `http://127.0.0.1:8233`, rien n’est conservé après l’arrêt). Dans un autre :

```sh
just db    # affiche la DATABASE_URL à exporter
TEMPORAL_ADDRESS=127.0.0.1:7233 cargo run -p cityloom_worker
curl http://127.0.0.1:8080/health
```

Au démarrage, le travailleur crée l’espace de noms `cityloom` et ses trois planifications, puis exécute une fois les
deux purges. Pour exécuter une tâche tout de suite :

```sh
temporal schedule trigger --namespace cityloom -s transit-refresh   # ou share-purge, session-cleanup
```

`/health` relit l’état des tâches toutes les 60 secondes : comptez une minute avant de voir `last_run`. Sans
`TRANSITLAND_API_KEY`, `transit-refresh` ne récupère rien et réussit. Les tests qui ont besoin d’un serveur sont sautés
quand il n’y en a pas :

```sh
TEMPORAL_ADDRESS=127.0.0.1:7233 cargo test -p cityloom_worker --test temporal_dev
```

## Données cartographiques

```sh
just prepare montreal
```

La recette exécute `cityloom_streetmodel_builder`, l’outil Rust du dépôt (`cargo run -p cityloom_streetmodel_builder -- prepare`; ses arguments
sont ceux de la recette), pour la ville de `cities/montreal.toml`. Elle télécharge dans `data/` l’extrait OpenStreetMap
de la ville, l’extrait du Québec de Geofabrik, s’il n’y est pas déjà (environ 1,2 Go; `just prepare montreal --refresh`
en prend un plus récent, et `just prepare montreal --extract <path>` lit un autre fichier à sa place). Elle conserve
ensuite les routes de la région métropolitaine (nécessite `osmium-tool`), les importe en une fois et
découpe le réseau de rues obtenu selon la grille de la ville en tuiles JSON dans `web/data/metro` (environ 1 700 tuiles,
environ 570 Mo). Enfin, elle les réunit dans une seule archive, `data/montreal.citymodel`, un fichier tar muni d’un index
SHA-256 que le serveur extrait au démarrage. Git ignore les tuiles et l’archive. `just pack montreal` empaquette de
nouveau les tuiles sans le reste.

`just prepare toronto` et `just prepare vancouver` font de même pour les deux autres villes, à partir des extraits de
l’Ontario et de la Colombie-Britannique de Geofabrik (environ 1,0 Go et 1,2 Go), dans `web/data/metro-toronto` (environ
2 200 tuiles, 700 Mo) et `web/data/metro-vancouver` (environ 750 tuiles, 350 Mo). L’importation de Toronto prend environ
7 Go de mémoire. Un projet d’une ville dont les tuiles ne sont pas faites s’ouvre sur un lieu qui n’est pas couvert.

`just prepare` sans ville, ou avec une ville qui n’a pas de fichier dans `cities/`, énumère les villes connues et
s’arrête avant de télécharger quoi que ce soit.

### Ajouter une ville

Une ville est un seul fichier de configuration, `cities/<id>.toml`, versionné. `just prepare <id>` le lit, et
`cities/toronto.toml` en est un exemple. L’application propose la ville une fois qu’elle est aussi dans le catalogue de
`crates/cityloom_shared/src/shared/area.rs`, avec son nom dans les deux langues, et qu’elle a son étape de cache dans
`.github/workflows/postsubmit.yml`, qui prépare ses tuiles pour le déploiement. Ses clés :

- `id` : le nom du fichier, qui est aussi le nom de zone de l’archive : de 1 à 64 lettres minuscules, chiffres et
  traits d’union.
- `extract_url` : l’adresse `http://` ou `https://` de l’extrait OpenStreetMap de la ville. Sa dernière partie, un
  simple nom de fichier qui se termine par `.osm.pbf`, est le nom de l’extrait dans `data/`. Deux villes partagent un
  extrait seulement si elles donnent la même adresse.
- `more_extract_urls` : facultatif. D’autres extraits, pour une ville qui s’étend sur plus d’une province, comme
  Ottawa-Gatineau. Chacun est découpé selon le rectangle de la ville et les morceaux sont fusionnés.
- `tiles` : le dossier de ses tuiles dans `web/data`, `metro-<id>`. Le fichier de Montréal n’a pas cette clé : son
  dossier est `metro`.
- `[grid]` : les tuiles, en degrés. `west` et `south` sont le coin sud-ouest de la tuile `0_0`; `tile_width` et
  `tile_height`, la taille du cœur d’une tuile; `columns` et `rows`, le nombre de tuiles, d’ouest en est et du sud au
  nord. La grille doit se trouver sur la Terre et contenir au moins une tuile.
- `[margin]` : la marge, soit la distance jusqu’où une tuile s’étend au-delà de son cœur, en degrés, `lon` et `lat`.
  Chacune doit valoir au moins les 400 m qu’un lieu couvre depuis son centre, mesurés au bord de la grille le plus près
  d’un pôle.
- `prebuilt` : `false` pour une région métropolitaine dont le déploiement ne fait pas les tuiles; sans cette clé,
  `true`. Les rues d’un lieu d’une telle région sont obtenues à la première demande. Le catalogue de l’application ne
  nomme que les villes préparées d’avance.
- `[listed]` : le rectangle, `west`, `south`, `east` et `north` en degrés, dans lequel `just places` répertorie les
  lieux, quand il dépasse la grille; sans cette table, la grille. Celui de Montréal dépasse ses tuiles au nord.

Chaque région métropolitaine du Canada a son fichier, la plupart avec `prebuilt = false`. Pour en préparer une
d’avance, retirez cette ligne et ajoutez le reste de ce qu’une nouvelle ville exige, ci-dessus.

Chaque ville garde son propre extrait, son propre dossier de travail, `data/metro-work/<id>`, ses propres tuiles,
`web/data/metro-<id>`, et sa propre archive de zone, `data/<id>.citymodel`. Un fichier auquel il
manque une clé, qui en a une inconnue ou qui échoue à une vérification est refusé avant tout téléchargement, avec le
fichier et la clé nommés. Le test `every_city_file_loads` de l’outil (`cargo test -p cityloom_streetmodel_builder --test city`)
charge chaque fichier de `cities/`, de sorte qu’une nouvelle ville est vérifiée avec les autres tests.

L’ouverture d’un lieu exige les tuiles de routes : sans elles, aucun lieu ne s’ouvre, y compris celui par défaut, et la page qui l’ouvre indique que le lieu n’est pas couvert.

## Tests et mise en forme

```sh
just db            # un Postgres jetable dans Docker pour les tests du serveur et la spécification du compte
just test          # cargo test --workspace, et une construction wasm32 du code que `cargo test` seul ne compile pas; exige `DATABASE_URL`
just e2e           # construit, puis exécute les trois niveaux de tests Playwright de tests/e2e/ (`just e2e-ui`, `just e2e-integration` et `just e2e-archive` en exécutent un chacun); le niveau d’intégration exige `DATABASE_URL`
just check         # les deux
just format        # rustfmt et Prettier
just format-check  # la même vérification, sans rien modifier
```

Chaque fonctionnalité de l’éditeur a sa propre caisse : `cargo test -p cityloom_street` en teste donc une seule;
[Tester la caisse d’une tranche](testing/index.md#tester-la-caisse-dune-tranche) dit quels tests sont ailleurs.

L’intégration continue se compose de deux flux de travail. `.github/workflows/presubmit.yml` vérifie chaque demande de fusion et `.github/workflows/postsubmit.yml` vérifie `main` au complet une fois la demande fusionnée, puis la déploie. Les deux exécutent `just format-check`, `just test` et les tests de navigateur avec `RUSTFLAGS=-D warnings`; un nouvel
avertissement du compilateur les fait donc échouer. Le flux de prévérification omet le niveau de bout en bout (l’archive empaquetée) et, sauf les tests de base, les niveaux de l’interface et d’intégration, que seul le flux de postvérification exécute. Un flux de travail distinct, `.github/workflows/docs.yml`, vérifie et construit cette documentation (ce qu’exécute `just docs-build`) quand un
changement touche `website/`, et la publie sur GitHub Pages depuis main. Pour un changement qui ne touche que la
documentation, le flux de prévérification n’exécute que sa tâche de formatage et celui de postvérification ne démarre pas. Leurs tâches `test` et d’intégration
exécutent un service Postgres; les tâches de tests de l’interface et de bout en bout n’en ont pas besoin. Une demande de
fusion, sauf la demande de fusion d’intégration, n’augmente pas la version dans `crates/cityloom_editor/Cargo.toml` : sa
description demande une version sur une ligne `Release: patch`, `minor`, `major` ou `none`. Le lot qui la fusionne
augmente la version sur sa demande de fusion d’intégration, où l’intégration continue exige la version supérieure. Cette
demande de fusion est intitulée `Release <version>: CLM-<a>, CLM-<b>`, ou `Release: CLM-<a>` quand il n’y a pas de
nouvelle version. `none` vaut pour un changement qui ne touche que la documentation et la configuration de l’intégration
continue (`CI_CONFIGURATION` dans `scripts/ci/ci_changes.py` : `.github/`, `scripts/ci/`,
`scripts/check-version.sh` et `.claude/`).

[Tests](testing/index.md) indique à quel palier appartient un test et où va un nouveau test;
[Ce qui doit réussir avant une fusion](testing/when-tests-run.md#ce-qui-doit-réussir-avant-une-fusion) indique ce qui
doit réussir avant une fusion.

`just db` démarre le Postgres dans un conteneur nommé `cityloom-db`, sur 127.0.0.1:55432, et affiche la ligne à
exécuter : `export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55432/cityloom`. Les tests du serveur et la
spécification du compte (`tests/e2e/tests/account-server.spec.ts`) l’exigent et le disent quand il manque. `just db-stop`
supprime le conteneur.

## Dans des conteneurs

L’intégration continue construit et teste dans quatre images d’outils, et ces mêmes images permettent de le faire sans
installer les outils sur l’hôte. Chacune ne contient que des outils : le dépôt cloné est monté dans `/src` et les
commandes habituelles s’exécutent dans le conteneur. [`landovskis/build`](https://github.com/landovskis/build) dit ce
que contient chaque image (`cityloom-rust`, `cityloom-js`, `cityloom-docs` et `cityloom-e2e`) et comment elle est
fabriquée. `just images` les construit ici, à partir de la version de `landovskis/build` qu’épingle
`.github/workflows/images.yml` et avec les versions qu’utilise l’intégration continue (`rust-toolchain.toml`, la ligne
`wasm-bindgen` de `crates/cityloom_editor/Cargo.toml` et le verrou de Playwright) :

```sh
just images        # les quatre; cityloom-rust est construite avant cityloom-e2e, qui en part
just images docs   # ou seulement celles qui sont nommées
```

La construction télécharge `landovskis/build` par HTTPS et demande Docker avec `buildx`. Reconstruisez les images après
un `pull` qui change l’une de ces versions. Sinon, `scripts/build.sh` échoue sur une version de wasm-bindgen qui ne
concorde pas, ou Playwright signale que l’exécutable de son navigateur n’existe pas.

Les dossiers `node_modules`, `.tools` et `target` de l’hôte peuvent contenir des fichiers construits pour une autre
plateforme. Sous macOS, par exemple, `wasm-bindgen` dans `.tools/bin` est un binaire macOS, et `build.sh` place
`.tools/bin` au début de son `PATH`. Les exécutions ci-dessous montent donc des volumes nommés par-dessus ces dossiers,
et Cargo construit dans un volume monté à `/target`. Les volumes conservent les copies du conteneur d’une exécution à la
suivante : les fichiers de l’hôte ne sont jamais touchés.

Chaque dépôt cloné est monté au même `/src`. Si deux dépôts partageaient un volume `target`, Cargo pourrait prendre la
construction de l’un pour celle de l’autre. Les volumes de chaque dépôt portent donc le nom de son dossier et une somme
de contrôle de son chemin, par exemple `cityloom-main-4046072687-target`. Le nom dit à quel dépôt un volume appartient,
et la somme de contrôle distingue deux dépôts dont les dossiers portent le même nom. Définissez le préfixe une fois dans
le shell, à la racine du dépôt :

```sh
v=cityloom-$(basename "$PWD" | tr -c 'A-Za-z0-9_.\n-' '-')-$(pwd -P | cksum | cut -d ' ' -f 1)
```

L’exception est `cityloom-cargo`, que tous les dépôts partagent, même quand plusieurs conteneurs s’exécutent en même
temps. Il contient les téléchargements de Cargo (le registre et les dépendances git) et les verrous qui les protègent.
Le volume `target` d’un dépôt est gros : environ 9 Go après `scripts/build.sh` et `just test-host`, et environ 12 Go
après avoir reconstruit et testé l’éditeur à la suite d’une modification; les tests du navigateur s’y ajoutent. Avant de
supprimer un arbre de travail, supprimez ses volumes. Exécutez cette commande à la racine de l’arbre de travail, `v`
étant défini comme ci-dessus :

```sh
docker volume ls -q --filter "name=^$v-" | xargs docker volume rm
```

L’autre volume partagé est `cityloom-sccache`, le cache de compilation. Dans ces images, rustc passe par
[sccache](https://github.com/mozilla/sccache) : une caisse compilée une fois est donc réutilisée par les autres dépôts et
par les nouveaux volumes `target`. Montez ce volume aussi dans toute autre commande qui compile du Rust : sans lui, la
construction fonctionne, mais son cache est perdu avec le conteneur. Exécutez avec `--user` toute commande qui le monte,
parce qu’une exécution en tant que root peut y laisser des dossiers où les exécutions suivantes ne peuvent pas écrire. Le
cache est plafonné à 10 Go, seulement approximativement quand des conteneurs s’exécutent en même temps, et un conteneur
en cours d’exécution peut ne pas voir ce qu’un autre ajoute. sccache ne met pas en cache les binaires, les tests, les
scripts de construction, les macros procédurales ni les caisses `cdylib`, comme l’éditeur. `sccache --show-stats` compte
les compilations d’un seul conteneur : exécutez-le dans le même conteneur, après la construction.

Tout conteneur qui monte `cityloom-sccache` ou `cityloom-cargo` peut y écrire, et les constructions suivantes utilisent
ce qui s’y trouve. Ne construisez du code auquel vous ne faites pas confiance que dans un clone distinct et jetable, et
ne montez ni l’un ni l’autre de ces volumes. Un tel code peut aussi laisser des fichiers dans le clone et dans ses
propres volumes, et `scripts/build.sh` exécute les outils qu’il trouve dans `.tools/bin`. Ensuite, supprimez donc ce
clone et ses volumes, et n’exécutez aucun de ses fichiers. Si l’un des deux volumes partagés a pu être altéré, arrêtez
les conteneurs et supprimez tous les volumes de construction de CityLoom, parce que les volumes de chaque dépôt peuvent
contenir des produits construits à partir des volumes partagés. Repartez ensuite d’un clone neuf :
`docker volume ls -q --filter "name=^cityloom-" | xargs docker volume rm`.

Pour garder les volumes `target` petits et permettre à sccache de travailler, les constructions incrémentales sont
désactivées, et les informations de débogage ne gardent que les fichiers et les numéros de ligne. Les traces d’appels
nomment des lignes, mais un débogueur n’affiche aucune variable. Pour les retrouver, ajoutez
`-e CARGO_PROFILE_DEV_DEBUG=full` à la commande. Pour réactiver les constructions incrémentales, ajoutez
`-e CARGO_INCREMENTAL=1 -e RUSTC_WRAPPER=` : sccache refuse les constructions incrémentales, ce qui le désactive aussi.
Un volume `target` créé avant ces réglages garde ses anciens fichiers jusqu’à sa suppression.

`--user` fait en sorte que les fichiers que le conteneur écrit dans le dépôt vous appartiennent. Il est nécessaire sous
Linux. Sous macOS, il ne nuit pas.

Construisez les pages en trois étapes, qui sont ce que fait `just build` sur l’hôte. L’image Rust n’a pas Node : la
première et la dernière étape s’exécutent donc dans l’image JS. D’abord `npm ci`, puis `scripts/build.sh` (le wasm, et
MapLibre copié dans `web/vendor`) dans l’image Rust, puis les copies compressées que le serveur envoie :

```sh
docker run --rm --user "$(id -u):$(id -g)" -v "$PWD":/src -v "$v-node-modules":/src/node_modules cityloom-js npm ci
```

```sh
docker run --rm --user "$(id -u):$(id -g)" -v "$PWD":/src -v "$v-node-modules":/src/node_modules -v "$v-tools":/src/.tools -v "$v-target":/target -v cityloom-cargo:/cargo -v cityloom-sccache:/sccache cityloom-rust ./scripts/build.sh
```

```sh
docker run --rm --user "$(id -u):$(id -g)" -v "$PWD":/src cityloom-js node scripts/precompress.mjs web/pkg web/vendor
```

Si vous sautez la dernière étape, le serveur fonctionne quand même. Il ignore une copie compressée plus ancienne que son
fichier et compresse ce fichier à la volée.

Construisez le site de documentation en anglais et en fr-CA :

```sh
docker run --rm --user "$(id -u):$(id -g)" -v "$PWD":/src -v "$v-website-node-modules":/src/website/node_modules -w /src/website cityloom-docs sh -c 'npm ci && npm run build'
```

Servez le site de documentation avec rechargement à chaud sur http://localhost:3000/cityloom/. Comme avec `just docs`,
le port n’est ouvert que sur la boucle locale de l’hôte, et le serveur n’affiche qu’une langue à la fois : ajoutez
`--locale fr-CA` après `--host 0.0.0.0` pour le site français.

```sh
docker run --rm -it --user "$(id -u):$(id -g)" -p 127.0.0.1:3000:3000 -v "$PWD":/src -v "$v-website-node-modules":/src/website/node_modules -w /src/website cityloom-docs npm run start -- --host 0.0.0.0
```

Exécutez le niveau UI des tests du navigateur. Exécutez d’abord le `npm ci` de l’image JS ci-dessus, parce que la
construction copie MapLibre depuis le `node_modules` de la racine. `just e2e*` écrit aussi dans le `target/` du dépôt :
le serveur épinglé va dans `target/e2e` et l’archive dans `target/e2e-archive`. Un volume de plus couvre donc le
`target/` du dépôt. Et un `web/data` vide masque les données de ville que `just prepare` laisse dans le dépôt. Ces
données sont de vraies tuiles OpenStreetMap, que les tests atteindraient autrement à la place de leurs données de test.
L’intégration continue n’en a aucune : les tests voient donc ce qu’ils y voient :

```sh
docker run --rm --user "$(id -u):$(id -g)" -v "$PWD":/src -v "$v-node-modules":/src/node_modules -v "$v-e2e-node-modules":/src/tests/e2e/node_modules -v "$v-tools":/src/.tools -v "$v-target":/target -v "$v-checkout-target":/src/target --mount type=tmpfs,dst=/src/web/data -v cityloom-cargo:/cargo -v cityloom-sccache:/sccache cityloom-e2e sh -c 'cd tests/e2e && npm ci && cd ../.. && just e2e-ui'
```

Le niveau d’intégration, et `just test` pour les tests du serveur, ont besoin d’un Postgres. Démarrez-en un sur l’hôte
avec `just db`. Il n’écoute que sur le 127.0.0.1 de l’hôte : la façon dont le conteneur l’atteint dépend donc de la
plateforme :

- macOS et Windows (Docker Desktop) : remplacez la partie hôte de l’URL par `host.docker.internal`, par exemple
  `-e DATABASE_URL=postgres://postgres:postgres@host.docker.internal:55432/cityloom`.
- Linux : ajoutez `--network host` et passez telle quelle l’URL qu’affiche `just db`.

`just test` demande plus de mémoire que les 8 Go par défaut de Docker Desktop quand Cargo construit en parallèle. La
compilation des tests de l’éditeur et l’édition des liens des binaires de test sont tuées faute de mémoire, même avec
trois tâches. Donnez plus de mémoire à la VM de Docker, ou n’exécutez qu’une tâche à la fois avec
`-e CARGO_BUILD_JOBS=1`.

## Comptes et déploiement

Le serveur lit ses réglages dans l’environnement; `.env.example` énumère chaque variable et la façon de fabriquer une
clé. Le volet des comptes exige `BASE_URL`, `DATABASE_URL`, `COOKIE_KEY`, `DATA_KEYS`, `DATA_KEY_CURRENT` et
`LOOKUP_KEY`; un fournisseur n’est offert que si toutes ses variables sont définies. Sans les variables des comptes, le
site est servi et `/auth/*` et `/api/*` répondent 503. `/api/work` a sa propre limite de débit, `WORK_RATE_PERIOD_SECS` (1 par défaut) et `WORK_RATE_BURST` (60 par
défaut), distincte des `AUTH_RATE_*` des routes de connexion. `/api/share` a aussi la sienne
(`SHARE_RATE_PERIOD_SECS`, 1 par défaut; `SHARE_RATE_BURST`, 30 par défaut), de même que `/api/area`
(`AREA_RATE_PERIOD_SECS`, 2 par défaut; `AREA_RATE_BURST`, 20 par défaut). `CITYLOOM_PLACES` est le dossier que fait
`just places metro-areas` (`data/metro-areas`) : le serveur donne son `places.json` à la page d’accueil et importe les nouveaux
lieux de ses découpes. Sans lui, seules les trois villes peuvent être choisies.

Enregistrez l’URL de redirection `https://cityloom.app/auth/{osm|google|microsoft|apple}/callback` auprès de chaque
fournisseur.

Sauvegardez `DATA_KEYS` et `LOOKUP_KEY` dans un gestionnaire de mots de passe : les perdre fait perdre toutes les
données. Pour renouveler une clé maîtresse, dans cet ordre :

1. Ajoutez la nouvelle clé à `DATA_KEYS` (gardez l’ancienne) et donnez son identifiant à `DATA_KEY_CURRENT`. Déployez,
   puis attendez que le serveur tourne avec ces valeurs.
2. Exécutez `cityloom_api rewrap`. La commande affiche `resealed N data keys`. Exécutez-la de nouveau jusqu’à ce
   qu’elle affiche `resealed 0 data keys`.
3. Seulement alors, retirez l’ancienne clé de `DATA_KEYS` et déployez.

L’ordre compte : un serveur qui tourne encore avec l’ancienne clé courante continue d’envelopper les nouveaux comptes
avec l’ancienne clé, et `rewrap` ne voit pas les comptes créés après son démarrage. Si l’on retire alors l’ancienne
clé, ces comptes ne peuvent plus être ouverts et leurs données sont perdues. Sur Railway, ouvrez un terminal dans le
service en cours d’exécution avec `railway ssh`, puis exécutez `/app/cityloom_api rewrap` (le `WORKDIR` de l’image
est `/app`; les variables du service sont déjà dans l’environnement). Pour renouveler la clé de recherche,
donnez l’ancienne à `OLD_LOOKUP_KEY` et la nouvelle à `LOOKUP_KEY`, arrêtez le serveur et exécutez
`cityloom_api rehash` : une connexion pendant l’exécution pourrait créer un compte en double. La commande affiche le
nombre d’identités vérifiées, le nombre de celles qui ont été recalculées et le nombre de celles qui étaient déjà sur la
nouvelle clé.

`just deploy` construit le wasm, le serveur et le travailleur pour Linux (`x86_64-unknown-linux-musl`), refuse un
serveur qui contient le faux fournisseur, publie les tuiles des villes et les lieux des régions métropolitaines du
Canada dans des images de conteneur, et téléverse le reste de `web/` et le serveur vers le service `cityloom` de
Railway, puis le travailleur vers le service `cityloom-worker`. Les deux services doivent exister : `cityloom-worker`
n’a pas d’adresse publique, a une `DATABASE_URL` qui renvoie à celle du service Postgres, une `TEMPORAL_ADDRESS` qui
nomme le [serveur Temporal](#le-serveur-temporal), et `TRANSITLAND_API_KEY` pour les flux de transport en commun.
`just deploy` ne déploie pas le serveur Temporal. L’image lit les lieux dans `CITYLOOM_PLACES=/app/places`; faites-les
d’abord avec `just places metro-areas` (qui exige osmium-tool et télécharge les extraits de Geofabrik de neuf provinces,
environ 4,5 Go, sauf si `data/` les a déjà). Elle exige `just setup-deploy` (cargo-zigbuild et la cible musl), zig
(`brew install zig` ou `python3 -m pip install ziglang`) et Docker. Si les tuiles ou les lieux ont changé,
connectez-vous d’abord avec un compte qui peut écrire les paquets de `landovskis` : `docker login ghcr.io`.
`just check-no-fake` fait la même vérification sur une version de production, comme l’intégration continue.

La suppression d’un compte en retire aussitôt les lignes. Les copies dans les sauvegardes expirent avec la période de
conservation de Railway.

### Vérifications manuelles, une fois par fournisseur

Faites-les après avoir enregistré un fournisseur (ses variables sont dans `.env.example`), avec un navigateur sans
session.

1. Connectez-vous depuis la page Carte. Vous arrivez sur la page Compte, le choix du lieu de conservation est présenté
   sans rien de sélectionné, et l’en-tête affiche votre nom.
2. Choisissez où votre travail est conservé, déconnectez-vous, puis reconnectez-vous : même compte, choix conservé.
3. Associez un deuxième fournisseur, déconnectez-vous, puis connectez-vous avec le deuxième : même compte. Dissociez le
   premier; la dernière connexion n’a pas de bouton Dissocier.
4. Annulez sur la page de consentement du fournisseur : la page dit « Connexion annulée. » et rien n’a été créé.
5. Consultez les journaux du serveur : ils contiennent des chemins, des statuts, des fournisseurs et des résultats, et
   aucun courriel, jeton ni témoin.
6. Supprimez le compte depuis sa page : la confirmation est dans la page, pas dans une boîte de dialogue; ensuite, se
   connecter avec le même fournisseur redemande le choix du lieu de conservation.
7. Sur Railway, confirmez que l’entrée la plus à droite de `X-Forwarded-For` est l’adresse du client : la limite de
   débit compte cette entrée. Depuis un interpréteur de commandes sur votre machine, exécutez
   `for i in $(seq 1 25); do curl -s -o /dev/null -w '%{http_code} ' -H "X-Forwarded-For: 10.0.0.$i" https://cityloom.app/auth/google/start; done`
   (une autre adresse inventée à gauche chaque fois) : les derniers codes doivent être 429 (rafale de 20), parce que le
   mandataire ajoute votre vraie adresse et que c’est elle, la clé. Une requête venant d’un autre réseau (un téléphone
   en données mobiles) au même moment doit toujours recevoir 303. Si le 429 n’arrive jamais, ou si l’autre réseau est
   limité aussi, le mandataire de Railway n’ajoute pas l’adresse comme le serveur le suppose; arrêtez-vous et examinez
   `client_address` dans `cityloom_api/src/app.rs`.
8. Choisissez « Stocker mon travail sur le serveur » sur la page Compte, modifiez une rue, puis ouvrez le site sur un
   deuxième appareil connecté au même compte : la rue montre la modification quand l’onglet est affiché de nouveau.

Apple : connectez-vous, déconnectez-vous, puis reconnectez-vous sans retirer l’app de votre identifiant Apple : le nom
reste (Apple ne l’envoie que la première fois). Masquer mon adresse courriel donne une adresse relais comme libellé.
L’échange du jeton doit réussir avec le secret client dans le corps (`client_secret_post`), et Apple doit accepter
`openid` dans la portée.
Microsoft : connectez-vous une fois avec un compte personnel et une fois avec un compte professionnel ou scolaire : deux
identités distinctes.
Google : tant que l’écran de consentement n’est pas vérifié, Google affiche l’avertissement « application non
vérifiée »; c’est normal.
Renouvellement des clés : `rewrap` seulement quand le serveur tourne avec la nouvelle clé courante, répété jusqu’à
`resealed 0 data keys`, l’ancienne clé étant retirée en dernier; `rehash` exige que le serveur soit arrêté (voir plus
haut). Vérifiez la ligne affichée.

## Le serveur Temporal

Les tâches de fond s’exécutent sur un serveur Temporal hébergé par nos soins, le service Railway `cityloom-temporal`,
construit à partir de `deploy/temporal/`. Il n’a ni adresse publique ni contrôle d’autorisation (_authorizer_) : seul le
réseau privé du projet l’atteint. Il conserve ses données dans deux bases de données du Postgres du site, `temporal` et
`temporal_visibility`, qu’il crée et fait migrer à chaque démarrage (`deploy/temporal/start.sh`).

:::warning

Définissez `TEMPORAL_ADDRESS` et `PORT=8080` (le port que Railway interroge pour la vérification d’état) sur
`cityloom-worker` **avant** de fusionner un changement du travailleur qui en a besoin : la fusion dans `main` le
déploie. Sans `TEMPORAL_ADDRESS`, le travailleur répond quand même à sa vérification d’état, de sorte que le déploiement
réussit, mais il n’exécute aucune tâche : les partages et les sessions expirés ne sont plus purgés et aucun flux de
transport en commun n’est récupéré.

:::

### Première mise en place

1. En tant que `postgres`, sur la base de données du site, listez les rôles et les bases de données avec `\du` et `\l`.
   L’étape suivante retire à `PUBLIC` le droit `connect` sur la base de données du site : tout autre rôle qui n’est pas
   un superutilisateur et n’a pas son propre droit sur cette base en serait exclu. Accordez-lui d’abord `connect`.
2. Exécutez `deploy/temporal/role.sql` une seule fois, en tant que superutilisateur Postgres, sur la base de données du
   site, avec le mot de passe du nouveau rôle dans la variable d’environnement `TEMPORAL_PASSWORD`. Ne le passez jamais
   avec `-v password=`, qui le met sur la ligne de commande. Il faut `psql` 15 ou plus récent (pour `\getenv`).

   Le mot de passe ne doit contenir que des lettres et des chiffres, comme le résultat d’`openssl rand -hex 32` :
   conservez-le pour l’étape 4. Temporal l’écrit sans échappement dans son fichier de configuration : un `"` ou un `\`
   empêche le serveur de démarrer, et rien ne le signale avant. N’appuyez pas sur Entrée sans avoir rien saisi : le
   script créerait un rôle sans mot de passe et ne pourrait pas être exécuté de nouveau, puisque le rôle existe
   (définissez plutôt le mot de passe avec `\password temporal`).

   ```sh
   read -rs TEMPORAL_PASSWORD && export TEMPORAL_PASSWORD
   psql -v ON_ERROR_STOP=1 -h <hôte> -p <port> -U postgres -d <base du site> -f deploy/temporal/role.sql
   unset TEMPORAL_PASSWORD
   ```

   Le script crée le rôle `temporal` (il peut se connecter et créer des bases de données, avec au plus 40 connexions).

3. Vérifiez que le rôle ne peut pas atteindre les données du site : la réponse doit être `f` (faux).

   ```sql
   select has_database_privilege('temporal', '<base du site>', 'connect');
   ```

4. Créez le service `cityloom-temporal` sur Railway avec ces variables :

   | Variable         | Valeur                                  |
   | ---------------- | --------------------------------------- |
   | `POSTGRES_SEEDS` | L’hôte de Postgres, sur le réseau privé |
   | `DB_PORT`        | Son port (5432 si elle est absente)     |
   | `POSTGRES_USER`  | `temporal`                              |
   | `POSTGRES_PWD`   | Le mot de passe de l’étape 2            |

5. Déployez-le avec `just deploy-temporal` (exige la CLI de Railway, avec une session ouverte). Aucun flux de CI ne le
   déploie.
6. Après le premier démarrage, lisez son journal et vérifiez que le rôle tient au plus 28 connexions :

   ```sql
   select count(*) from pg_stat_activity where usename = 'temporal';
   ```

7. Sur `cityloom-worker`, définissez `TEMPORAL_ADDRESS=cityloom-temporal.railway.internal:7233` et `PORT=8080`.
   Fusionnez seulement ensuite le changement du travailleur qui en a besoin : la fusion dans `main` le déploie. Son
   journal affiche alors les trois planifications et leur prochaine exécution.

### Réglages permanents et mises à niveau

- L’image définit `NUM_HISTORY_SHARDS=512`. Ce nombre de partitions d’historique est permanent : une fois que le serveur
  a démarré sur ses bases de données, on ne peut plus le changer.
- Mettez à niveau une version mineure à la fois. Changez les deux étiquettes `FROM` de `deploy/temporal/Dockerfile` (le
  serveur et `admin-tools`, de la même version) ainsi que l’étiquette `temporalio/admin-tools` fixée dans
  `scripts/temporal-image-test.sh`, exécutez `just temporal-image-test` (Docker; aucune tâche de CI ne
  l’exécute), puis `just deploy-temporal`. Le script de démarrage fait migrer le schéma. Dependabot ne surveille pas
  ces étiquettes.
- Pour mettre à niveau le SDK Temporal du travailleur, relisez ses appels de journalisation :
  `crates/cityloom_worker/src/logging.rs` autorise des cibles par leur nom, afin que l’adresse du serveur ne soit pas
  journalisée.
- Le redéploiement du serveur peut exécuter brièvement l’ancien et le nouveau en même temps. Ils peuvent alors se
  disputer les partitions d’historique et, ensemble, approcher la limite de 40 connexions du rôle. Cela n’a pas été
  vérifié.

### Renouveler le mot de passe du rôle

1. En tant que `postgres`, dans `psql`, exécutez `\password temporal` et tapez le nouveau mot de passe, lui aussi formé
   de lettres et de chiffres seulement (par exemple avec `openssl rand -hex 32` : un `"` ou un `\` empêche le serveur de
   démarrer). `psql` n’envoie que son empreinte : le mot de passe n’est ni dans le journal de Postgres ni dans
   l’historique de votre interpréteur de commandes.
2. Donnez le nouveau mot de passe à `POSTGRES_PWD` sur `cityloom-temporal` et redéployez le service. Faites-le tout de
   suite : d’ici là, le serveur ne peut pas ouvrir de nouvelles connexions. Le travailleur réessaie de lui-même.

## Cette documentation

```sh
just setup-docs  # installer les paquets de cette documentation (une fois)
just docs        # servir le site avec rechargement automatique
just docs-build  # construire les deux langues dans website/build
```

Les pages anglaises sont dans `website/docs/` et les pages françaises dans
`website/i18n/fr-CA/docusaurus-plugin-content-docs/current/`. Chaque page existe dans les deux langues.
