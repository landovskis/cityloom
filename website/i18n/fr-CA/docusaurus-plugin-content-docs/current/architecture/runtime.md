---
title: Fonctionnement de CityLoom
sidebar_label: Fonctionnement
---

# Fonctionnement de CityLoom

Cette page suit CityLoom pendant qu’il fonctionne : comment le réseau de rues est préparé à partir d’OpenStreetMap, ce
qui est déployé, et ce qui se passe quand une page s’ouvre, quand une personne modifie une rue et quand un aménagement
est partagé. L’organisation du code est décrite dans la [vue d’ensemble](./index.md). Un chemin qui commence par le
dossier d’une tranche (`street/…`) est dans la caisse de cette tranche, `crates/cityloom_<tranche>/src/<tranche>/`;
`shared/…` est dans `crates/cityloom_shared/src/shared/`; `lib.rs`, les gardes et `across/` sont dans
`crates/cityloom_editor/src/`.

## D’OpenStreetMap aux tuiles

Le réseau de rues est préparé à l’avance par `cityloom_streetmodel_builder`, jamais dans le navigateur, une ville à la fois. Une
ville est un fichier de configuration, `cities/<id>.toml`, qui donne l’adresse de son extrait OpenStreetMap, sa grille
de tuiles et leur marge. `just prepare montreal` exécute toutes les étapes pour Montréal : il télécharge dans `data/`
l’extrait de la ville, l’extrait du Québec de Geofabrik, s’il n’y est pas déjà, garde les routes avec osmium-tool, les
importe en une fois, découpe le réseau en tuiles selon la grille de la ville et empaquette les tuiles
dans l’archive de zone de la ville.

```mermaid
flowchart LR
  geofabrik[Geofabrik]
  config["La configuration de la ville<br/>cities/&lt;id&gt;.toml"]
  subgraph prepare [just prepare &lt;id&gt;]
    extract["L’extrait de la ville<br/>data/quebec-latest.osm.pbf pour Montréal"]
    subgraph tiles [cityloom_streetmodel_builder tiles]
      roads["Les routes de la région<br/>data/metro-work/&lt;id&gt;"]
      network["Le réseau de toute la région<br/>en mémoire"]
      metro["Tuiles du réseau et index.json<br/>web/data/metro"]
    end
    subgraph pack [cityloom_streetmodel_builder pack, just pack &lt;id&gt;]
      archive["Archive de zone<br/>data/&lt;id&gt;.citymodel"]
    end
  end
  config -- extract_url, grid, margin --> prepare
  geofabrik -- téléchargement --> extract
  extract -- osmium-tool --> roads
  roads -- importateur --> network
  network -- découpage en tuiles --> metro
  metro -- empaquetage --> archive
```

- osmium-tool est un programme à part, qui ne fait pas partie du dépôt. Il garde les routes de la région métropolitaine
  (les étapes `area`, `highways`, `tracks` et `merge`), dans `data/metro-work/<id>`, de sorte que les villes
  n’écrasent pas les fichiers les unes des autres.
- L’importateur, `cityloom_streetmodel_builder::importer` (fonctionnalité `import`), lit les routes filtrées de toute la région en
  une seule importation.
- Le réseau est découpé selon la grille de la ville, chaque tuile étant son cœur élargi de la marge de la ville (pour
  Montréal : 51 sur 34 tuiles, une marge de 0,5 km), écrites sous la forme `<x>_<y>.json`.
  `index.json` les énumère avec leurs sommes de contrôle. Celles de Montréal sont dans `web/data/metro`,
  celles d’une autre ville dans `web/data/metro-<id>`, le dossier que nomme sa configuration (`tiles`).
- L’archive est un seul fichier tar déterministe : `cityloom.idx` (nombre magique `CLOOMIDX`, version 2, un bloc final
  SHA-256), puis `networks/<x>_<y>.json`.

`just pack <id>` n’exécute que la dernière étape, et refuse les tuiles d’une autre grille que celle de la ville.
`cargo run -p cityloom_streetmodel_builder --release -- tiles <id>` ou `-- pack <id>` exécute une seule étape. Les étapes écrivent leurs journaux dans `data/logs`.

[Importation des rues](./street-import.md) montre ce que fait l’importateur, étape par étape.

Qui se sert de ce que produisent les étapes :

- L’éditeur lit les tuiles à `/data/metro/`, ou à `/data/metro-<id>/` pour une autre ville que Montréal (voir [Ouverture d’une page](#ouverture-dune-page)).
- La tâche `deploy-build` de `.github/workflows/postsubmit.yml` s’exécute lors d’un envoi sur main, une fois toutes les
  vérifications réussies. Elle conserve les tuiles de chaque ville, ainsi que les lieux des régions métropolitaines du Canada et leurs découpes (`data/metro-areas`),
  comme artéfacts du flux de travail, et non dans le cache d’Actions, que les caches de Rust remplissent. Le nom d’un
  artéfact contient un hachage de ce qui sert à produire les données : pour les tuiles, la configuration de la ville
  (`cities/montreal.toml`) et les sources qui font les tuiles. `scripts/ci/city_data.py` restaure le plus récent
  artéfact de ce nom téléversé par une exécution sur main. Pour les villes qui n’en ont pas, la tâche installe
  osmium-tool et exécute `just prepare <id>`, une ville après l’autre; sans les lieux, elle exécute
  `just places metro-areas` avant les villes.
  Cette commande lit un à un les extraits des neuf provinces qui ont une région métropolitaine et garde ceux dont une
  ville est faite, pour que chacun soit téléchargé une seule fois. Elle relance
  chacune de ces deux commandes quand elle échoue. Elle téléverse ensuite de nouveau toutes les données, qui
  n’expirent donc pas tant que les déploiements se poursuivent : il faut 90 jours sans déploiement pour les perdre.
  Elle exécute enfin `scripts/deploy-build.sh` et transmet ce que ce script
  prépare, `web/` avec les tuiles mais pas l’archive, et les lieux, à la tâche `deploy`. Celle-ci publie les tuiles de
  chaque ville, et les lieux, dans des images de conteneur publiques avec
  `scripts/deploy-tiles.sh`, puis téléverse le reste avec `scripts/deploy-upload.sh`. Seule son étape de téléversement
  reçoit le jeton de Railway.
- Un serveur ne lit les archives que si `CITYLOOM_AREAS` désigne un dossier de fichiers `.citymodel`, un par ville, dont
  celui de Montréal quand il y en a plusieurs. Au démarrage, il vérifie chaque archive, l’extrait dans `DATA_ROOT/<area>/` (`lib.rs::unpack_areas` dans `cityloom_api`)
  et sert `/data/metro/` et `/data/metro-<area>/` à partir de là. Sans cette variable, ils viennent de `web/data/`.
- Le niveau E2E des tests dans le navigateur (`just e2e-archive`) empaquette `tests/e2e/fixtures/generated/plateau.json` avec
  `cityloom_streetmodel_builder pack`, sans ville mais avec `--area`, `--out`, `--metro` et `--source`, dans `target/e2e-archive`, et s’exécute contre un serveur qui l’extrait.

## Le système déployé

Le site fonctionne sur Railway en trois services à côté d’une base de données Postgres : le serveur, `cityloom_api`,
le travailleur, `cityloom_worker`, et un serveur Temporal, `cityloom-temporal`. Le navigateur exécute les pages et les
deux modules WebAssembly; le serveur les envoie et conserve les comptes, le travail stocké et les aménagements partagés.
Le travailleur exécute les [tâches de fond](#tâches-de-fond) et ne sert que `GET /health`. Il n’a aucune clé de
chiffrement. Les deux programmes mettent la base de données au schéma courant à leur démarrage.

```mermaid
flowchart LR
  subgraph browser [Navigateur]
    pages["Pages et scripts<br/>web/*.html, web/*.js"]
    editor["cityloom_editor<br/>WebAssembly"]
    pdf["cityloom_report_pdf<br/>WebAssembly, à la demande"]
    maplibre["MapLibre<br/>web/mapcanvas.js"]
    storage[("Stockage du navigateur")]
  end
  subgraph railway [Railway]
    subgraph image [Image Alpine]
      server[cityloom_api]
      web["web/, tuiles comprises"]
      places["places/, les découpes des régions métropolitaines"]
    end
    subgraph jobs [Image Alpine]
      worker[cityloom_worker]
    end
    temporal["cityloom-temporal<br/>Serveur Temporal"]
    postgres[("Postgres")]
  end
  subgraph providers [Fournisseurs d’identité, OpenID Connect]
    osm[OpenStreetMap]
    google[Google]
    microsoft[Microsoft]
    apple[Apple]
  end
  pages --> editor
  pages -.->|web/report.js| pdf
  editor --> maplibre
  editor --> storage
  pages -- "pages, code" --> server
  editor -- "/data/metro/, /data/places.json, /auth, /api/work, /api/share" --> server
  editor -- "/api/area" --> server
  server --> web
  server --> places
  server -- DATABASE_URL --> postgres
  worker -- DATABASE_URL --> postgres
  worker -- TEMPORAL_ADDRESS --> temporal
  temporal -- "ses propres bases" --> postgres
  server -- connexion --> providers
```

- `scripts/build.sh` construit les deux modules dans `web/pkg` avec `wasm-bindgen --target web`, et échoue si l’éditeur
  lie le générateur de PDF. `web/report.js` charge `cityloom_report_pdf` la première fois qu’un rapport est demandé, et
  l’éditeur l’atteint par `globalThis.cityloomReportPdf`. `createMapCanvas`, dans `web/mapcanvas.js`, crée la carte
  MapLibre, à partir de la copie que `scripts/build.sh` place dans `web/vendor`.
- `just deploy` (`scripts/deploy.sh`) exécute `scripts/deploy-build.sh`, `scripts/deploy-tiles.sh`, puis
  `scripts/deploy-upload.sh`. La construction refuse de s’exécuter si une ville préparée d’avance de `cities/` n’a pas ses tuiles
  (`web/data/metro/index.json` pour Montréal) ou si les lieux des régions métropolitaines ne sont pas faits
  (`data/metro-areas/places.json` et `data/metro-areas/cuts/`, par `just places metro-areas`). Elle exécute `scripts/build.sh`, construit `cityloom_api` et
  `cityloom_worker` pour `x86_64-unknown-linux-musl` et vérifie que le serveur ne contient aucun faux fournisseur (`scripts/check-no-fake.sh`). Elle
  copie ensuite `web/`, `places.json` et `cuts/` sous `places/` (à côté de `web/`, qui est public), le serveur et
  `deploy/Dockerfile` dans un dossier, et le travailleur, `deploy/worker.Dockerfile` et `deploy/worker.railway.json` dans
  un autre. `scripts/deploy-upload.sh` envoie le premier avec `railway up` au service `cityloom`, puis le second au
  service `cityloom-worker`. La construction ne reçoit pas le jeton de Railway. Le serveur Temporal se déploie à
  part, à la main (`just deploy-temporal`; voir [Le serveur Temporal](../getting-started.md#le-serveur-temporal)).
- Railway refuse un téléversement qui contient les tuiles de trois villes, et les lieux sont aussi trop volumineux pour
  lui. `scripts/deploy-tiles.sh` retire d’abord les deux du dossier. Le script publie les tuiles de chaque ville, et les
  lieux, dans des images, `ghcr.io/landovskis/cityloom-tiles:<dossier>-<hachage>`, où `<hachage>` est calculé à partir
  des fichiers : ce qui n’a pas changé n’est donc pas publié de nouveau. Il ajoute au `Dockerfile` téléversé une ligne
  `COPY --from` par image. Le paquet doit être public, car Railway le lit sans compte : sinon, le script arrête le
  déploiement.
- L’image, `deploy/Dockerfile`, est `alpine:3` avec `ca-certificates`. Rien n’y est compilé. Elle contient
  `places/` et exécute `./cityloom_api` avec `WEB_ROOT=/app/web`, `CITYLOOM_PLACES=/app/places` et
  `CACHE_CONTROL=no-cache`, sur le port que Railway donne dans `PORT`.
- L’image du travailleur, `deploy/worker.Dockerfile`, a la même base avec `cityloom_worker` seul. Il lui faut
  `DATABASE_URL` et `TEMPORAL_ADDRESS`, et `TRANSITLAND_API_KEY` pour les flux de transport en commun. Il n’a pas
  d’adresse publique; il sert `/health` sur `PORT` (8080 si la variable est absente). `deploy/worker.railway.json` fait
  vérifier `/health` par Railway au déploiement et redémarrer le service chaque fois qu’il s’arrête.
- L’image du serveur Temporal, `deploy/temporal/Dockerfile`, est l’image de serveur de Temporal avec `psql`, les outils
  de schéma et `start.sh`, qui crée et fait migrer les bases de données `temporal` et `temporal_visibility`.
- Les routes du serveur sont `/auth/{provider}/start`, `/auth/{provider}/callback` et `/auth/signout`; `/api/me`,
  `/api/providers` et `/api/me/storage`; `/api/work` (`GET`, `PUT`, `DELETE`); `/api/share` (`POST`, `GET`,
  `DELETE`); et `/api/area` (`POST`). Toute autre adresse est le site statique. Les scripts, les styles et le WebAssembly sont envoyés sous
  `/v/<build>/`, où `<build>` est un hachage de leur contenu que calcule le serveur.
- `/api/area` fournit les rues d’un lieu, et n’importe qui peut les demander sans se connecter. Ses protections sont la
  vérification de l’origine et une limite de débit par adresse (`AREA_RATE_PERIOD_SECS`, 2 par défaut, et
  `AREA_RATE_BURST`, 20 par défaut). Un nouveau lieu est importé du dossier que nomme `CITYLOOM_PLACES`
  (`places.json` et `cuts/`, comme les fabrique `just places`) et conservé dans Postgres; sans la variable, seuls les
  lieux conservés sont fournis. Un dossier défini et illisible arrête le serveur.
- Les quatre fournisseurs sont OpenStreetMap, Google, Microsoft et Apple (`osm`, `google`, `microsoft`, `apple`), tous
  par un seul client OpenID Connect.
- Postgres contient les tables `users`, `identities`, `sessions`, `work`, `shares` et `areas`
  (`cityloom_store/migrations/`). Sur Railway, `DATABASE_URL` renvoie à celle du service Postgres. Sans `DATABASE_URL`, `/auth/*` et `/api/*` répondent
  503 et le site est encore servi.

La façon dont les comptes, le travail stocké et les aménagements partagés sont conservés, et chiffrés, est décrite dans
la [vue d’ensemble](./index.md#comptes-et-serveur).

## Tâches de fond

Chaque tâche est un flux de travail (_workflow_) Temporal de l’espace de noms `cityloom`, exécuté par le travailleur sur
la file de tâches `cityloom-jobs`. Une planification du serveur la lance :

| Planification     | Moment                            | Ce qu’elle fait                                                                                                  | Durée maximale |
| ----------------- | --------------------------------- | ---------------------------------------------------------------------------------------------------------------- | -------------- |
| `share-purge`     | Toutes les 24 heures, à 0 h UTC   | Retire le contenu des partages expirés, puis les vieux marqueurs                                                 | 2 heures       |
| `session-cleanup` | Toutes les 24 heures, à 0 h UTC   | Supprime les sessions expirées                                                                                   | 2 heures       |
| `transit-refresh` | Le lundi à 4 h, `America/Toronto` | Actualise les flux de transport en commun du Québec l’un après l’autre, puis supprime les versions trop vieilles | 48 heures      |

- Un flux de travail fait son travail dans des activités. L’activité d’une purge a 10 minutes par essai et cinq essais;
  celle d’un flux de transport en commun a 30 minutes et trois essais. Un flux qui échoue encore est compté et les
  autres continuent.
- Une exécution qui dépasse sa durée se termine en échec. Tant qu’une exécution est en cours, la suivante est sautée.
  Une exécution manquée pendant que le serveur était arrêté démarre s’il revient dans les 24 heures. Le serveur conserve
  les exécutions terminées 30 jours.
- À chaque démarrage, le travailleur met l’espace de noms et les planifications dans l’état prévu par la version
  déployée et exécute une fois les deux purges, mais pas `transit-refresh` : un déploiement ne récupère rien. Une
  planification mise en pause par la personne qui exploite le site reste en pause et n’est pas exécutée au démarrage.
- Les tâches, les purges comprises, ne s’exécutent que si le travailleur a à la fois une base de données et Temporal.
  Sans `TEMPORAL_ADDRESS` ou sans `DATABASE_URL` utilisable, il n’en exécute aucune et attend. Quand Temporal ne répond
  pas, il réessaie, d’abord après 1 seconde et au plus toutes les 30 secondes. Il ne se termine, pour que Railway le
  redémarre, que s’il ne peut pas servir `/health` ou si son travailleur Temporal refuse de s’arrêter.
- `GET /health` répond 200 tant que le programme s’exécute, quel que soit l’état de la base de données ou de Temporal :
  une vérification d’état réussie ne signifie donc pas que les tâches s’exécutent. La réponse contient `database`
  (`waiting` ou `ready`), `temporal` (`off` : aucune adresse; `disconnected`; `connected`) et `jobs`, chacune avec sa
  dernière exécution `last_run` (`at`, et `succeeded`, nul pendant l’exécution) et la prochaine, `next_run` (nulle si la
  planification est en pause). `jobs` est vide tant que la connexion n’est pas établie, et est relu toutes les
  60 secondes.
- Le journal du travailleur ne contient jamais l’adresse du serveur : il ne prend que certaines cibles du SDK de
  Temporal et remplace toute adresse IP et le nom d’hôte du serveur par `[address]`
  (`crates/cityloom_worker/src/logging.rs`). `RUST_LOG` change le niveau et ne peut pas ajouter de cibles.

## Ouverture d’une page

La page Carte montre comment s’ouvre une page d’un projet. Son script, `web/map.js`, charge le module, obtient les
routes, puis remet la carte au module.

```mermaid
sequenceDiagram
  participant js as map.js
  participant prep as prepare_city / Loader
  participant tiles as Serveur /data/metro/
  participant area as Serveur /api/area
  participant mount as mount_map
  participant ctx as project::context
  participant vm as MapVm / CityStore
  participant maplibre as MapLibre
  js->>js: importe le module et mapcanvas.js, wasm.default()
  js->>prep: prepare_city()
  alt le lieu porte la date de ses données
    alt routes conservées, faites par cet importeur
      prep-->>js: prêt
    else
      prep->>area: POST api/area {lat, lon, data}
      area-->>prep: une tuile de réseau, Area-Checksum
      prep->>prep: clip_to le cadre du lieu, keep_network_from
      prep-->>js: prêt, ou le problème en mots
    end
  else sans date
    prep->>tiles: GET data/metro/index.json
    alt routes conservées, somme de contrôle de la tuile inchangée
      prep-->>js: prêt
    else
      prep->>tiles: GET chaque tuile qu’atteint le cadre du lieu
      prep->>prep: absorb les tuiles, clip_to le cadre du lieu, keep_network_from
      prep-->>js: prêt, ou le problème en mots
    end
  end
  js->>maplibre: createMapCanvas("map-canvas")
  js->>mount: mount_map(canvas)
  mount->>ctx: open_page(browser_ports())
  alt aucun projet
    ctx-->>js: la page va à index.html?missing=1
  else le projet de ?project=, sinon le dernier ouvert
    ctx-->>mount: les ports, avec le stockage du projet
    mount->>vm: MapVm::new
    vm->>vm: CityStore::open dispose le réseau conservé
    vm->>maplibre: les lieux, par le port Mapper
    mount-->>js: la page
    js->>js: mount_shell(), bind_report()
  end
```

- `prepare_city` (`lib.rs`, qui passe à `project::loading` les ports et les mots de la page) lit le projet de la page sans envoyer la page ailleurs (`project::context::peek`). Il
  construit `CityStore::current` et exécute `place::loader::Loader::load` (par `load_for_page`), puis se résout avec une
  chaîne vide, ou avec le problème en mots. Quand les données de la date du projet ne sont plus là, `load_for_page` note
  aussi le projet pour que la page d’accueil propose les rues actuelles. Il garde aussi ce qui a été dit pour la page
  (`place::why_no_roads`) : `mount_map` le passe à `MapVm`, et une carte sans routes l’affiche à l’écran à la place de son
  message général `map-no-roads`, sans l’annoncer une deuxième fois. Les autres pages ne le lisent pas.
- `Loader::load` a deux sources de routes, et seule la date du lieu décide laquelle (`Area.data`, `&data=` dans la
  requête de lieu), et non l’endroit où il se trouve.
- Avec une date, il demande au serveur (`AreaApi`, `POST api/area`) une tuile de réseau de ce lieu et de cette date,
  jamais les tuiles de la ville. Il la découpe et la conserve comme ci-dessous, sous une clé qui finit par `/<date>`, avec
  l’`Area-Checksum` de la réponse (`<date>+i<importeur>`). Les routes déjà conservées ne sont redemandées que si un autre
  importeur les a faites, et restent si cela échoue.
- Sans date, il télécharge l’index des tuiles de la ville qui contient le lieu (`tiles_of`), celui de Montréal,
  `data/metro/index.json`, quand aucune ne le contient. Les routes déjà conservées restent, à moins que l’index ne donne
  une autre somme de contrôle pour la tuile qui contient le lieu. Sinon, il télécharge chaque tuile qu’atteint le cadre
  du lieu (`tiles_touching`), les fusionne avec `Network::absorb`, découpe le cadre du lieu avec `Network::clip_to` et
  conserve le résultat avec `CityStore::keep_network_from`. Un lieu qu’aucune tuile ne contient n’est pas couvert
  (`place-not-covered`).
- `mount_map` exécute `any_spawner::Executor::init_wasm_bindgen()`, puis `project::context::open_page`. Le projet est
  celui que nomme `?project=<id>`, sinon le dernier ouvert. Quand l’adresse nomme un projet qui n’est pas ici, ou n’en
  nomme aucun et qu’aucun n’a été ouvert avant, la page va à `index.html?missing=1` et `mount_map` ne donne rien.
  `open_page` limite le stockage au projet (`ScopedStorage::guarded`) et retient le projet comme le dernier ouvert.
- Avec `view=1` dans l’adresse (`shared::project_id::VIEW`), ou quand le projet est une copie d’un aménagement partagé,
  le stockage est seulement lu (`ScopedStorage::only_to_read`) et `project::context::read_only` est vrai.
- `MapVm::new` ouvre `CityStore::current`. `CityStore::open` dispose le réseau conservé sous `cityloom-network` avec
  `Layout::from_network`. MapLibre dessine la ville par le port `Mapper` (`BrowserMapper`, sur le canevas).

Le script de la page Rue, `web/app.js`, appelle `prepare_city`, puis `open_street`, `mount_street_page`,
`mount_standards` et `mount_shell`. `open_street` (et `open_junction` pour la page Jonction) appelle aussi `open_page`.
Quand la ville n’a pas cette rue, la page va à la `map.html` du projet. La rue est dessinée en SVG par les fonctions de
rendu pures de `street/view/iso/`, et non par MapLibre.

## Sans connexion

Une présentation peut être préparée pour fonctionner sans réseau (mode présentation, dans le panneau de la carte et à
l’étape du titre de la page de présentation). Le code Rust de `presentation/offline.rs` dresse la liste de ce qu’il faut
conserver : `present.html`, `boot.js`, les fichiers versionnés de la page et les tuiles de routes de la zone. La page les
conserve elle-même, dans Cache Storage (`shared/offline.rs`), une conservation à la fois entre les onglets, sous un
verrou Web (Web Lock). Le service worker hors ligne, `web/sw.js`, ne fait que répondre à partir de ces caches. Il est
servi sans version à la racine du site, pour que sa portée soit tout le site.

```mermaid
sequenceDiagram
  participant vm as OfflineVm
  participant offline as BrowserOffline
  participant server as Serveur
  participant cache as CacheStorage cityloom-#lt;build#gt;
  vm->>server: GET l’index des tuiles de la zone
  vm->>offline: keep (build, files)
  offline->>server: GET present.html, toujours de cette version ?
  offline->>server: GET les fichiers
  offline->>cache: les fichiers, puis la trace du moment
  offline->>server: GET les autres tuiles de routes des anciens caches
  offline->>cache: supprime les anciens caches
  offline-->>vm: conservé, ou la raison de l’échec
  vm->>offline: status
  offline->>cache: lit les caches complets
  offline-->>vm: version, fichiers et moment de chaque copie
```

- Le service worker ne répond que pour `present.html`, `boot.js` et ce qui se trouve sous `v/`, `data/` et `glyphs/`.
  Toute autre adresse, dont l’API du serveur, passe sans lui.
- Ces requêtes passent d’abord par le réseau. Un cache ne répond que lorsque le réseau échoue ou que le serveur répond
  par une erreur (5xx) : le site en ligne reste donc tel qu’il était. Les requêtes n’écrivent jamais dans un cache; seule
  une conservation le fait.
- Une conservation qui échoue laisse en place un cache complet plus ancien. Un ancien cache reste aussi lorsque des
  tuiles de routes qu’il contenait pour un autre projet ne peuvent pas être téléchargées de nouveau.
- Après une nouvelle publication, la version conservée fonctionne toujours sans réseau. En ligne, lorsque l’ancien cache
  contenait les tuiles de cette présentation, la page dit qu’elle est périmée et conserve d’elle-même les fichiers de la
  nouvelle version, une fois par chargement de page. Sans réseau, elle n’essaie pas. L’échec de cette conservation n’est pas affiché.

## Un projet créé dans une ville

Le formulaire de création de la page d’accueil cherche parmi les villes préparées et la liste des lieux du serveur
(`place/gazetteer.rs`). Il demande la liste (`GET data/places.json`) à la première ouverture des options du champ du
lieu. Un lieu de la liste qui nomme une ville préparée (les tuiles de Montréal le contiennent) donne un lieu sans date;
tout autre donne un lieu avec la date de la liste.
Un lieu est trouvé par son `name` et par ses autres noms (`names`, que la liste contient quand OpenStreetMap les
donne); un `name` sans lettre latine est montré, et gardé comme nom du lieu, après le premier des autres qui en a une.

```mermaid
sequenceDiagram
  participant vm as ProjectsVm
  participant getter as project::getting::Getter
  participant storage as Stockage du navigateur
  participant server as /api/area
  vm->>storage: create_in : l’enregistrement du projet, son lieu avec data=date
  vm->>getter: want(id)
  getter->>storage: l’identifiant, dans cityloom-getting
  getter->>server: POST api/area {lat, lon, data}
  alt les rues
    server-->>getter: une tuile de réseau, Area-Checksum
    getter->>storage: les routes, sous position/date
    getter->>storage: l’identifiant quitte cityloom-getting
  else refus
    server-->>getter: un code d’erreur
    getter-->>vm: la ligne dit pourquoi, et ce qui peut être fait
  end
```

- `Getter` (`project/getting.rs`) demande les rues d’un projet à la fois, celui qui attend depuis le plus longtemps
  d’abord, par le même `Loader::load`. « Un à la fois » vaut pour un onglet : chaque onglet de l’accueil ouvert demande
  ses propres rues.
- Les identifiants qui attendent sont dans `cityloom-getting`, qui n’est jamais synchronisé; une visite ultérieure
  reprend donc ce qui a été laissé.
- La date ne change que par `ProjectStore::use_data`, quand la personne prend les rues actuelles après que le serveur a
  répondu que les données de la date ne sont plus là.

## Une modification

Une modification change le modèle aussitôt. Elle est écrite dans le stockage du navigateur un moment plus tard, et
envoyée au serveur seulement si la personne a choisi « Stocker mon travail sur le serveur » dans la page Compte.

```mermaid
sequenceDiagram
  actor person as Personne
  participant vm as StreetVm
  participant editor as Editor
  participant keeper as Keeper
  participant binding as CityBinding
  participant store as CityStore
  participant storage as Stockage du navigateur
  participant hub as sync::hub
  participant sync as SyncVm
  participant work as /api/work
  person->>vm: une modification
  vm->>editor: core_edit, refusée en lecture seule
  vm->>keeper: touch()
  Note over keeper: 250 ms après le dernier touch, ou aussitôt au pagehide
  keeper->>vm: keep_now()
  vm->>binding: keep_street_in(street, scenario)
  binding->>store: write_street ou write_street_scenario
  store->>storage: l’enregistrement de la rue, dans le cityloom-edits du projet
  store->>storage: sync::model::mark, quand l’enregistrement conservé a changé
  store->>hub: marked
  hub->>sync: touch()
  opt Stockage sur le serveur
    Note over sync: 250 ms après la dernière marque, au moins 2 s après la dernière exécution
    sync->>work: GET /api/work, ce qui a changé ailleurs
    sync->>work: PUT /api/work, les enregistrements marqués
  end
```

- `StreetVm::edit` change la rue (`Editor`) par `core_edit`, puis appelle `touch`. Rien n’est conservé tant que la page
  est en lecture seule. `JunctionVm` fait de même pour une jonction, avec `write_junction`.
- `Keeper` (`shared/keeper.rs`) écrit 250 ms après le dernier `touch`, par le port `Scheduler`. `flush` écrit aussitôt
  quand une écriture attend. Une écriture qui échoue est dite une seule fois (`not-kept`).
- Au `pagehide`, `web/app.js` appelle le `flush` de la page. Le shell appelle aussi `sync::hub::flush()`, pour que
  chaque éditeur écrive ce qu’il tient, puis `SyncVm::leave`, qui envoie ce qui attend dans une requête `keepalive`
  réduite à 60 000 octets.
- `CityStore::write_street` ouvre la ville telle qu’elle est conservée maintenant, et conserve le seul enregistrement
  dans le document des modifications du projet, `cityloom-edits@<project>` (`shared/scoped.rs`). Quand l’enregistrement
  conservé a changé, il appelle `sync::model::mark`, qui marque l’enregistrement dans le document de synchronisation et
  appelle `sync::hub::marked`.
- Le shell construit le `SyncVm` de la page, qui entend les marques par `sync::hub::on_marked`. Son `touch` ne fait rien
  à moins que la personne soit connectée et ait choisi le stockage sur le serveur. Une exécution demande à `/api/work`
  ce qui a changé depuis la dernière, puis envoie les enregistrements marqués avec `WorkSync::push`, un
  `PUT /api/work`.

La façon dont le serveur conserve le travail stocké, et ce qui se passe quand deux appareils ont modifié le même lieu,
est décrite dans la [vue d’ensemble](./index.md#modifications-dans-le-nuage).

## Partager un aménagement

Un lien de partage porte un instantané d’un projet. En créer un exige un compte; en ouvrir un, non. Ce qui est
conservé, pour qui et pour combien de temps est décrit dans [Partager un aménagement](../sharing.md).

```mermaid
sequenceDiagram
  participant page as share.html
  participant vm as ShareVm / OpenVm
  participant api as ShareApi
  participant server as /api/share
  participant db as Postgres
  participant copies as project::copies
  participant map as map.html
  Note over page,map: Créer un lien, share.html?project=id
  page->>vm: mount_share, open_page
  vm->>vm: compose l’instantané, 1 Mio au plus
  vm->>api: create
  api->>server: POST /api/share, connecté
  server->>db: l’instantané, scellé sous une clé tirée du jeton
  server-->>api: 201, le jeton et son expiration
  vm->>vm: ShareStore garde le jeton, le lien est share.html#35;jeton
  Note over page,map: Ouvrir un lien, share.html#35;jeton
  page->>vm: mount_share, mount_open, OpenVm::start
  vm->>api: open(jeton)
  api->>server: GET /api/share, le jeton dans Share-Token
  server->>db: le partage que trouve le jeton
  server-->>api: 200, l’instantané tel qu’il a été envoyé
  vm->>vm: parse_and_validate
  vm->>copies: keep, une copie à part
  vm->>map: map.html?project=copie&view=1, ou present.html quand le lien demande la présentation
```

- `web/share.js` appelle `mount_share` (`lib.rs`). Quand l’adresse ouvre un lien (`share::model::opens_a_link`), il
  déplace le travail d’avant les projets (`project::migrate::move_legacy_work`) et appelle `share::mount_open`. Sinon, il
  ouvre le projet de la page avec `project::context::open_page` et dessine ses liens de partage.
- `ShareVm::create` lit les photos de la présentation dans le `PhotoStore`, réunit les documents `cityloom-edits`,
  `cityloom-restrictions` et `cityloom-presentation` du projet, avec ces photos tant que le texte tient dans 1 Mio, en
  un seul document `cityloom-share` (`share::model::compose`), appelle `ShareApi::create` et garde le jeton dans `cityloom-shares` sur cet
  appareil (`ShareStore::add`), en notant si l’instantané contient une présentation. Le lien est
  `<origin>/share.html#<token>` : le jeton voyage dans le fragment. Quand l’instantané contient une présentation, la
  page offre aussi `<origin>/share.html?present=1#<token>` (`share::model::presentation_link`).
- `ShareApi` est le port vers `/api/share` : `create`, `open` et `delete` sont `POST`, `GET` et `DELETE`, avec le jeton
  dans l’en-tête `Share-Token`. Le serveur conserve un partage 90 jours (`RETENTION_DAYS`). Il scelle le contenu sous
  une clé tirée du jeton (`Token::body_key`) et ne conserve jamais le jeton. `GET` n’exige aucune session.
- `OpenVm::start` télécharge le partage, le vérifie en entier (`share::model::parse_and_validate`), met ses photos dans
  le `PhotoStore` sous l’identifiant de la copie, puis le conserve avec `project::copies::keep_as`, en retirant les
  photos des copies qui sont parties. La copie est inscrite dans `cityloom-shared-copies`, n’est jamais synchronisée et n’est pas
  l’un des projets de la personne. La page va ensuite à `map.html?project=<copy>&view=1` ou, pour un lien
  vers la présentation d’un partage qui en contient une, à `present.html?project=<copy>&view=1`. Une copie s’ouvre en lecture
  seule, quoi que dise son adresse.
