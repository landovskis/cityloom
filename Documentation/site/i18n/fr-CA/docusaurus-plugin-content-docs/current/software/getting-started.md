---
title: Démarrage
slug: /getting-started
---

# Démarrage

Cette page s’adresse aux développeuses et aux développeurs. Le dépôt utilise [`just`](https://just.systems/) pour lancer
ses tâches; lancez `just` sans argument pour les lister.

## Ce qu’il faut

- [Bazelisk](https://github.com/bazelbuild/bazelisk), installé sous le nom `bazel` : il lance la version de Bazel que
  nomme `.bazelversion`, et Bazel télécharge lui-même la version de Rust (`RUST` dans `MODULE.bazel`) et ses outils.
  Aucune installation de Rust n’est nécessaire.
- Une chaîne d’outils C et C++ (les outils en ligne de commande de Xcode sous macOS, gcc et g++ sous Linux), git et
  Python 3.
- Node.js et npm, pour ce site de documentation seulement.
- `just`.
- Docker, pour le Postgres des tests du serveur (`just db`).

Bazel télécharge tout le reste : la version de Rust, les caisses tierces, Node, les paquets npm (la bibliothèque de la
carte, MapLibre, et Playwright) et le Chromium sans interface qu’exécutent les tests de navigateur. La première
construction les télécharge et prend beaucoup plus de temps que les suivantes. Seule `just e2e-debug`, qui montre une
fenêtre de navigateur, demande une étape à part, une seule fois :

```sh
just setup   # le Chromium complet de Playwright
```

## Construire et servir

```sh
just build   # wasm de production des deux modules dans web/pkg, MapLibre dans web/vendor
just serve   # http://127.0.0.1:8137/
```

`just build` exécute `scripts/build.sh`. Le script fait assembler le site par Bazel (`//:site`) : l’éditeur et le
générateur de PDF en deux modules WebAssembly avec leur JavaScript de `wasm-bindgen`, les bibliothèques de la carte et
les copies compressées que le serveur envoie. Il en copie `pkg` et `vendor` dans `web/` (non versionné). Les tests de
navigateur s’exécutent sur la même cible.

`just serve` exécute le serveur Rust tel qu’il est déployé (`//crates/server/cityloom_api:cityloom_api_release`), et non les tâches de fond : `bazel run //crates/server/cityloom_worker:cityloom_worker`, avec la même `DATABASE_URL`, les exécute. Il sert `web/` et répond aux requêtes de plage. Définissez `E2E_PORT` pour utiliser un autre port. Sans `DATABASE_URL`, les
routes de compte répondent 503 et les pages n’ont pas de session ouverte.

## Données cartographiques

```sh
just prepare montreal
```

La recette exécute `cityloom_streetmodel_builder`, l’outil Rust du dépôt (`bazel run -c opt //crates/streets/cityloom_streetmodel_builder:cityloom_streetmodel_builder -- prepare`; ses arguments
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
`crates/util/cityloom_util_place_model/src/area.rs`, avec son nom dans les deux langues, et qu’elle a son étape de cache dans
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
fichier et la clé nommés. Le test `every_city_file_loads` de l’outil (`bazel test //crates/streets/cityloom_streetmodel_builder:city`)
charge chaque fichier de `cities/`, de sorte qu’une nouvelle ville est vérifiée avec les autres tests.

L’ouverture d’un lieu exige les tuiles de routes : sans elles, aucun lieu ne s’ouvre, y compris celui par défaut, et la page qui l’ouvre indique que le lieu n’est pas couvert.

## Tests et mise en forme

```sh
just db            # un Postgres jetable dans Docker pour les tests du serveur et la spécification du compte
just test          # les tests de toutes les caisses, et une construction wasm32 du code que les tests sur l’hôte ne compilent pas; exige `DATABASE_URL`
just e2e           # exécute les trois niveaux de tests Playwright de tests/e2e/, sur ce que Bazel construit pour eux (`just e2e-ui`, `just e2e-integration` et `just e2e-archive` en exécutent un chacun); le niveau d’intégration exige `DATABASE_URL`
just check         # check-format, puis Clippy; aucun test
just format        # rustfmt et Prettier
just check-format  # la même vérification, sans rien modifier
```

Chaque fonctionnalité de l’éditeur a sa propre caisse : `just test-host cityloom_street` en teste donc une seule;
[Tester la caisse d’une tranche](testing/index.md#tester-la-caisse-dune-tranche) dit quels tests sont ailleurs.

L’intégration continue se compose de deux flux de travail. `.github/workflows/presubmit.yml` vérifie chaque demande de fusion et `.github/workflows/postsubmit.yml` vérifie `main` au complet une fois la demande fusionnée, puis la déploie. Les deux exécutent `just check-format`, les tests et vérifications Rust (la prévérification seulement pour les caisses que le changement touche, la postvérification pour toutes) et les tests de navigateur en refusant les avertissements du compilateur (`--config=ci` de Bazel); un nouvel
avertissement du compilateur les fait donc échouer. Le flux de prévérification omet le niveau de bout en bout (l’archive empaquetée) et, sauf les tests de base, les niveaux de l’interface et d’intégration, que seul le flux de postvérification exécute. Un flux de travail distinct, `.github/workflows/docs.yml`, vérifie et construit cette documentation (ce qu’exécute `just docs-build`) quand un
changement touche `Documentation/site/`, et la publie sur GitHub Pages depuis main. Pour un changement qui ne touche que la
documentation, le flux de prévérification n’exécute que sa tâche de formatage et celui de postvérification ne démarre pas. Un service Postgres s’exécute pour les tâches « Rust integration tests » et « Browser tests » de la prévérification et
pour les tâches Rust et d’intégration du navigateur de la postvérification; les « Unit tests » de la prévérification n’en ont aucun. Une demande de
fusion, sauf la demande de fusion d’intégration, n’augmente pas la version dans `version.bzl` : sa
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

## Caisses tierces

Les caisses tierces sont déclarées dans `third_party/crates.MODULE.bazel`, chacune à une version exacte, et un fichier de
verrouillage dans `third_party/` fixe tout ce dont elles dépendent. Après une modification de ce fichier, résolvez-les de
nouveau et validez ce qui change :

```sh
just repin                  # tous les dépôts de caisses
just repin serde            # cette caisse seulement
just repin getrandom@0.3.4  # l’une des deux versions d’une caisse
```

Renovate ouvre les demandes de fusion qui mettent à jour les caisses et les modules Bazel (`renovate.json`).
L’intégration continue échoue quand un fichier de verrouillage n’est pas à jour.

## Votre éditeur

`just rust-analyzer`, lancée une fois, écrit dans `.vscode/` les réglages de rust-analyzer pour VS Code, qui demandent
les caisses à Bazel.

## Espace disque

Bazel garde les produits de la construction de chaque arbre de travail à l’extérieur de celui-ci. Avant de supprimer un
arbre de travail, exécutez-y `bazel clean --expunge`. Les résultats que partagent les arbres de travail sont dans
`~/.cache/cityloom-bazel`, que Bazel garde sous les 10 Go.

## Dans des conteneurs

L’intégration continue construit et teste dans quatre images d’outils, `cityloom-rust`, `cityloom-js`, `cityloom-docs`
et `cityloom-e2e`, que fabrique [`landovskis/build`](https://github.com/landovskis/build). `just images` les construit
ici, à partir de la version de `landovskis/build` qu’épingle `.github/workflows/images.yml` et avec les versions
qu’utilise l’intégration continue (`RUST` et `WASM_BINDGEN` de `MODULE.bazel`, et le verrou de Playwright). La recette
télécharge `landovskis/build` par HTTPS et demande Docker avec `buildx` :

```sh
just images        # les quatre; cityloom-rust est construite avant cityloom-e2e, qui en part
just images docs   # ou seulement celles qui sont nommées
```

Les images ne contiennent pas Bazel : chaque tâche d’intégration continue qui construit du Rust installe d’abord
Bazelisk et les outils dont Bazel a besoin (`.github/actions/bazel`). Sur votre machine, lancez directement les recettes
`just`. La documentation n’a besoin que de Node : l’image de documentation peut donc la construire et la servir sans
installer Node sur l’hôte. Chaque dépôt cloné a son propre volume pour les paquets, nommé d’après son dossier et une
somme de contrôle de son chemin. Définissez le préfixe une fois dans le shell, à la racine du dépôt :

```sh
v=cityloom-$(basename "$PWD" | tr -c 'A-Za-z0-9_.\n-' '-')-$(pwd -P | cksum | cut -d ' ' -f 1)
```

Construisez le site de documentation en anglais et en fr-CA :

```sh
docker run --rm --user "$(id -u):$(id -g)" -v "$PWD":/src -v "$v-website-node-modules":/src/Documentation/site/node_modules -w /src/Documentation/site cityloom-docs sh -c 'npm ci && npm run build'
```

Servez le site de documentation avec rechargement à chaud sur http://localhost:3000/cityloom/. Comme avec `just docs`,
le port n’est ouvert que sur la boucle locale de l’hôte, et le serveur n’affiche qu’une langue à la fois : ajoutez
`--locale fr-CA` après `--host 0.0.0.0` pour le site français.

```sh
docker run --rm -it --user "$(id -u):$(id -g)" -p 127.0.0.1:3000:3000 -v "$PWD":/src -v "$v-website-node-modules":/src/Documentation/site/node_modules -w /src/Documentation/site cityloom-docs npm run start -- --host 0.0.0.0
```

`--user` fait en sorte que les fichiers que le conteneur écrit dans le dépôt vous appartiennent. Il est nécessaire sous
Linux. Avant de supprimer un arbre de travail, supprimez ses volumes, `v` étant défini comme ci-dessus :

```sh
docker volume ls -q --filter "name=^$v-" | xargs docker volume rm
```

## Comptes et déploiement

Le serveur lit ses réglages dans l’environnement; `.env.example` énumère chaque variable et la façon de fabriquer une
clé. Le volet des comptes exige `BASE_URL`, `DATABASE_URL`, `COOKIE_KEY`, `DATA_KEYS`, `DATA_KEY_CURRENT` et
`LOOKUP_KEY`; un fournisseur n’est offert que si toutes ses variables sont définies. Sans les variables des comptes, le
site est servi et `/auth/*` et `/api/*` répondent 503. `/api/work` a sa propre limite de débit, `WORK_RATE_PERIOD_SECS` (1 par défaut) et `WORK_RATE_BURST` (60 par
défaut), distincte des `AUTH_RATE_*` des routes de connexion. `/api/share` a aussi la sienne
(`SHARE_RATE_PERIOD_SECS`, 1 par défaut; `SHARE_RATE_BURST`, 30 par défaut), de même que `/api/area`
(`AREA_RATE_PERIOD_SECS`, 2 par défaut; `AREA_RATE_BURST`, 20 par défaut) et `/api/transit`
(`TRANSIT_RATE_PERIOD_SECS`, 2 par défaut; `TRANSIT_RATE_BURST`, 20 par défaut). `CITYLOOM_PLACES` est le dossier que fait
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

`just deploy` construit le wasm, le serveur et le travailleur pour Linux (`x86_64-unknown-linux-musl`), refuse un serveur qui contient le
faux fournisseur, publie les tuiles des villes et les lieux des régions métropolitaines du Canada dans des images de conteneur, et
téléverse le reste de `web/` et le serveur vers le service `cityloom` de Railway, puis le travailleur vers le service
`cityloom-worker`. Les deux services doivent exister : `cityloom-worker` n’a pas d’adresse, a une `DATABASE_URL` qui
renvoie à celle du service Postgres, `TRANSITLAND_API_KEY` pour les flux de transport en commun et `SITE_URL`, l’adresse du site, pour les renseignements sur le transport en commun de ses tuiles. L’image lit les lieux dans `CITYLOOM_PLACES=/app/places`; faites-les d’abord avec
`just places metro-areas` (qui exige osmium-tool et télécharge les extraits de Geofabrik de neuf provinces, environ
4,5 Go, sauf si `data/` les a déjà).
Elle exige Bazel, qui télécharge zig, le compilateur C et l’éditeur de liens du serveur statique, Node et Docker. Si les tuiles ou les lieux ont changé, connectez-vous d’abord avec un compte qui peut
écrire les paquets de `landovskis` : `docker login ghcr.io`. `just check-no-fake` fait la même
vérification sur une version de production, comme l’intégration continue.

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
   `client_address` dans `server/cityloom_api/src/app.rs`.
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

Les tâches de fond doivent passer à un serveur Temporal hébergé par nos soins, le service Railway `cityloom-temporal`,
construit à partir de `deploy/temporal/`; rien ne l’utilise encore. Il n’a ni adresse publique ni contrôle d’autorisation (_authorizer_) : seul le
réseau privé du projet l’atteint. Il conserve ses données dans deux bases de données du Postgres du site, `temporal` et
`temporal_visibility`, qu’il crée et fait migrer à chaque démarrage (`deploy/temporal/start.sh`).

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

### Réglages permanents et mises à niveau

- L’image définit `NUM_HISTORY_SHARDS=512`. Ce nombre de partitions d’historique est permanent : une fois que le serveur
  a démarré sur ses bases de données, on ne peut plus le changer.
- Mettez à niveau une version mineure à la fois. Changez les deux étiquettes `FROM` de `deploy/temporal/Dockerfile` (le
  serveur et `admin-tools`, de la même version) ainsi que l’étiquette `temporalio/admin-tools` fixée dans
  `scripts/temporal-image-test.sh`, exécutez `just temporal-image-test` (Docker; aucune tâche de CI ne
  l’exécute), puis `just deploy-temporal`. Le script de démarrage fait migrer le schéma. Dependabot ne surveille pas
  ces étiquettes.
- Le redéploiement du serveur peut exécuter brièvement l’ancien et le nouveau en même temps. Ils peuvent alors se
  disputer les partitions d’historique et, ensemble, approcher la limite de 40 connexions du rôle. Cela n’a pas été
  vérifié.

### Renouveler le mot de passe du rôle

1. En tant que `postgres`, dans `psql`, exécutez `\password temporal` et tapez le nouveau mot de passe, lui aussi formé
   de lettres et de chiffres seulement (par exemple avec `openssl rand -hex 32` : un `"` ou un `\` empêche le serveur de
   démarrer). `psql` n’envoie que son empreinte : le mot de passe n’est ni dans le journal de Postgres ni dans
   l’historique de votre interpréteur de commandes.
2. Donnez le nouveau mot de passe à `POSTGRES_PWD` sur `cityloom-temporal` et redéployez le service. Faites-le tout de
   suite : d’ici là, le serveur ne peut pas ouvrir de nouvelles connexions.

## Cette documentation

```sh
just setup-docs  # installer les paquets de cette documentation (une fois)
just docs        # servir le site avec rechargement automatique
just docs-build  # construire les deux langues dans Documentation/site/build
```

Les pages anglaises sont dans `Documentation/site/docs/` et les pages françaises dans
`Documentation/site/i18n/fr-CA/docusaurus-plugin-content-docs/current/`, chacun avec le guide d’utilisation dans `user-guide/` et les pages du logiciel dans `software/`. Chaque page
existe dans les deux langues.
