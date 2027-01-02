---
title: "Modèle de données : la base de données du serveur"
sidebar_label: "Modèle de données : serveur"
slug: /architecture/data-model-server
---

# Modèle de données : la base de données du serveur

Cette page décrit le schéma Postgres que partagent le serveur (`cityloom_api`) et le travailleur (`cityloom_worker`),
tel que le laissent les migrations `0001` à `0012` (`crates/util/storage/migrations/`). Les deux les exécutent au
démarrage, un à la fois grâce à un verrou de la base de données. Les chemins ci-dessous sont relatifs à
`crates/util/storage/`, sauf s’ils nomment une autre caisse. L’endroit où ils fonctionnent avec la base de données est
décrit dans [Fonctionnement de CityLoom](./runtime.md); ce que garde le navigateur, dans
[Modèle de données : projets](./data-model-projects.md).

## Les tables

La base de données compte vingt et une tables. Ni `users`, ni `areas`, ni `transit_feed_versions`, ni `transit_facts`
ne renvoient à une autre
table. `identities`, `sessions`, `work` et `shares` renvoient à `users`, par la clé étrangère
`user_id references users (id) on delete cascade` : une suppression en cascade. Les treize autres, l’horaire de transport
en commun, renvoient à `transit_feed_versions` par `version_id`, aussi avec `on delete cascade`; elles sont dessinées
sous [Les flux de transport en commun](#les-flux-de-transport-en-commun).

```mermaid
erDiagram
  users ||--|{ identities : "se connecte avec"
  users ||--o{ sessions : "est connecté sur"
  users ||--o{ work : "stocke"
  users ||--o{ shares : "a créé"
  users {
    uuid id PK
    bytea wrapped_key "scellé sous une clé maîtresse"
    smallint master_key_id
    bytea display_name "scellé"
    bytea store_on_server "scellé"
    timestamptz created_at
    bigint work_rev
    bigint work_floor
    uuid work_epoch
  }
  identities {
    bytea lookup PK "HMAC"
    uuid user_id FK
    bytea provider "scellé"
    bytea subject "scellé"
    bytea label "scellé, facultatif"
    timestamptz created_at
  }
  sessions {
    bytea token_hash PK "SHA-256"
    uuid user_id FK
    timestamptz created_at
    timestamptz last_seen_at
    timestamptz expires_at
  }
  work {
    uuid user_id PK, FK
    text kind PK
    text key PK
    bigint rev
    timestamptz edited_at
    timestamptz changed_at
    boolean deleted
    bytea body "scellé, null si supprimé"
  }
  shares {
    uuid id PK
    bytea lookup UK "SHA-256"
    uuid user_id FK
    timestamptz created_at
    timestamptz expires_at
    boolean deleted
    bytea body "scellé sous la clé du jeton"
  }
  areas {
    integer lat_e4 PK
    integer lon_e4 PK
    date data_date PK
    bytea osm "XML OSM compressé (gzip)"
    bytea tile "JSON compressé (gzip)"
    integer importer
    timestamptz created_at
  }
  transit_facts {
    text area PK
    text tile PK
    text stamp
    integer version
    bytea facts "JSON compressé (gzip)"
    timestamptz made_at
  }
  transit_feed_versions {
    uuid id PK
    text feed_id "identifiant de flux Transitland"
    text transitland_sha1 "unique avec feed_id"
    text sha256 "notre propre empreinte"
    timestamptz fetched_at
    text source_url
    bigint byte_size
    bytea body "le zip GTFS"
  }
```

Chaque personne a au moins une identité. `PgRepo::create_user` (`src/store/db.rs`) insère l’utilisateur et sa première
identité dans une seule transaction, et `remove_identity` refuse de retirer la dernière (`Removal::Last`).

Les contraintes de vérification :

- `work.kind` est l’un de `street`, `junction`, `rule`, `area`, `project`, `milestone`,
  `presentation`, `photo` et `standards`.
- `work.key` compte de 1 à 200 caractères.
- Une ligne de `work` est soit supprimée sans contenu, soit non supprimée avec un contenu.
- `shares.lookup` compte 32 octets.
- Un partage supprimé n’a pas de contenu (`not deleted or body is null`).
- `areas.lat_e4` est entre -900 000 et 900 000 et `areas.lon_e4` entre -1 800 000 et 1 800 000 : une position en
  dix-millièmes de degré.
- `transit_feed_versions` compte une ligne par flux et par version de Transitland (`unique (feed_id, transitland_sha1)`).
- Une ligne de `transit_loads` dit que la version a été chargée, refusée ou les deux (`loaded_at` ou `failed_at`, avec la
  `loader_version` qui l’a fait), que des essais de chargement ne se sont pas terminés (`attempt_loader_version` et
  `attempts`), ou les deux.

Les index, outre ceux des clés primaires et l’index unique de `shares.lookup` :

- `identities_user_id` sur `identities (user_id)`.
- `sessions_expires_at` sur `sessions (expires_at)` et `sessions_user_id` sur `sessions (user_id)`.
- `work_user_rev` sur `work (user_id, rev)`.
- `shares_expires` sur `shares (expires_at)`.
- `shares_user_created` sur `shares (user_id, created_at)`.
- `transit_feed_versions_feed_fetched` sur `transit_feed_versions (feed_id, fetched_at desc)`.
- `shares_live` sur `shares (user_id, expires_at)`, un index partiel : seulement les lignes `where body is not null`.

Les tables de l’horaire de transport en commun n’ont pas d’index hormis leurs clés primaires, qui commencent toutes par
`version_id` : `transit_loads (version_id)`, `transit_agencies (version_id, agency_id)`,
`transit_routes (version_id, route_id)`, `transit_stops (version_id, stop_id)`,
`transit_patterns (version_id, pattern_id)`, `transit_pattern_stops (version_id, pattern_id, seq)`,
`transit_pattern_timings (version_id, pattern_id, timing)`, `transit_services (version_id, service_id)`,
`transit_service_dates (version_id, service_id, date)`, `transit_trips (version_id, trip_id)`,
`transit_trip_headways (version_id, trip_id, start_s)`, `transit_seasons (version_id, season)` et
`transit_pattern_service (version_id, pattern_id, season, period)`.
Aucune ne renvoie à une autre de ces tables.

Des migrations ultérieures ont modifié les tables de migrations antérieures :

- `0002_work.sql` ajoute `work_rev`, `work_floor` et `work_epoch` à `users`, et crée `work`.
- `0003_work_project_kind.sql` et `0004_work_milestone_kind.sql` suppriment et ajoutent de nouveau chacune la contrainte
  `work_kind_check` : la première ajoute le genre `project`, la seconde le genre `milestone`.
- `0006_share_bounds.sql` supprime l’index `shares_user` que créait `0005_shares.sql`, et ajoute `shares_user_created`
  et `shares_live`.
- `0007_work_presentation_photo_kinds.sql` supprime et ajoute de nouveau `work_kind_check`, avec les genres
  `presentation` et `photo`.
- `0008_work_standards_kind.sql` supprime et ajoute de nouveau `work_kind_check`, en y ajoutant le genre `standards`.

`0009_areas.sql` crée `areas`, `0010_transit_feeds.sql` crée `transit_feed_versions` et `0011_transit_schedule.sql` crée
les treize tables de l’horaire de transport en commun, et `0012_transit_facts.sql` crée `transit_facts`; aucune des
quatre ne modifie une table antérieure. `0013_transit_facts_version.sql` ajoute `version` à `transit_facts`, à 1 dans les
lignes déjà présentes.

## Clés et secrets

Les clés du serveur viennent de son environnement (`.env.example`). Cette page ne les nomme que par leurs variables.

- Chaque personne a une clé de données de 256 bits aléatoires. Elle est conservée dans `users.wrapped_key`, scellée sous
  une clé maîtresse.
- `DATA_KEYS` contient les clés maîtresses, chacune de 256 bits, avec un identifiant. `DATA_KEY_CURRENT` nomme celle
  qui scelle les nouvelles clés de données. `users.master_key_id` indique quelle clé maîtresse a scellé la clé de données
  de la ligne.
- `LOOKUP_KEY` est la clé du HMAC qui retrouve une identité (`identities.lookup`).
- `OLD_LOOKUP_KEY` n’est lue que par `cityloom_api rehash`, quand la clé de recherche change.

Une valeur scellée est chiffrée en AES-256-GCM et conservée comme un octet de version (`1`), un nonce de 12 octets, le
texte chiffré et une étiquette de 16 octets (`src/store/crypto.rs`). Ses données associées sont `<table>.<column>.<row id>`,
de sorte qu’une valeur ne s’ouvre qu’à l’endroit pour lequel elle a été scellée : une autre ligne, une autre colonne ou
une autre table la refuse. Les données associées de la clé de données elle-même sont `users.wrapped_key.<user id>`.

`cityloom_api rewrap` scelle de nouveau les clés de données sous la clé maîtresse en vigueur, et
`cityloom_api rehash` recalcule les empreintes de recherche des identités sous une nouvelle `LOOKUP_KEY`
(`src/store/db/rotate.rs`). L’ordre des étapes est dans [Démarrage](../getting-started.md).

## Comment chaque colonne est conservée

« Scellé » veut dire chiffré en AES-256-GCM sous la clé de données de la personne, sauf si la ligne dit autre chose.
L’identifiant de ligne des données associées est donné pour chacune. Rien dans `areas`, dans `transit_feed_versions`, dans `transit_facts` ni dans les tables de l’horaire n’est scellé : ce sont des données
publiques, qui ne contiennent rien qui appartienne à une personne.

| Table                     | Colonne                  | Conservée comme                                                                                    | Pourquoi                                                                                                                                                                                                                                                            |
| ------------------------- | ------------------------ | -------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `users`                   | `id`                     | En clair                                                                                           | `identities`, `sessions`, `work` et `shares` y renvoient (`user_id`).                                                                                                                                                                                               |
| `users`                   | `wrapped_key`            | Scellée sous la clé maîtresse de `master_key_id`, identifiant de ligne celui de l’utilisateur      | C’est la clé de données.                                                                                                                                                                                                                                            |
| `users`                   | `master_key_id`          | En clair                                                                                           | Le serveur choisit par elle la clé maîtresse qui ouvre `wrapped_key`, et `rewrap` trouve les lignes sous une clé plus ancienne.                                                                                                                                     |
| `users`                   | `display_name`           | Scellée, identifiant de ligne celui de l’utilisateur                                               |                                                                                                                                                                                                                                                                     |
| `users`                   | `store_on_server`        | Scellée, identifiant de ligne celui de l’utilisateur : `1`, `0`, ou `-` tant que rien n’est choisi |                                                                                                                                                                                                                                                                     |
| `users`                   | `created_at`             | En clair                                                                                           | Une valeur par défaut de la base de données : le serveur ne la lit jamais.                                                                                                                                                                                          |
| `users`                   | `work_rev`               | En clair                                                                                           | Le compteur de révisions du compte, que chaque envoi augmente et que chaque récupération compare.                                                                                                                                                                   |
| `users`                   | `work_floor`             | En clair                                                                                           | La plus haute révision d’une marque de suppression purgée, que la récupération compare.                                                                                                                                                                             |
| `users`                   | `work_epoch`             | En clair                                                                                           | L’identifiant de la copie actuelle du travail sur le serveur, nouveau chaque fois que le stockage est activé, que la récupération compare à l’époque que l’appareil a lue en dernier (`410 reset` quand elles diffèrent).                                           |
| `identities`              | `lookup`                 | HMAC-SHA256 sous `LOOKUP_KEY` du fournisseur, d’un octet `0x00` et du sujet                        | Le serveur retrouve l’identité par elle à la connexion, sans garder le sujet en clair.                                                                                                                                                                              |
| `identities`              | `user_id`                | En clair                                                                                           | La ligne appartient au compte.                                                                                                                                                                                                                                      |
| `identities`              | `provider`               | Scellée, identifiant de ligne l’empreinte de recherche en hexadécimal                              |                                                                                                                                                                                                                                                                     |
| `identities`              | `subject`                | Scellée, identifiant de ligne l’empreinte de recherche en hexadécimal                              |                                                                                                                                                                                                                                                                     |
| `identities`              | `label`                  | Scellée, identifiant de ligne l’empreinte de recherche en hexadécimal; peut être null              |                                                                                                                                                                                                                                                                     |
| `identities`              | `created_at`             | En clair                                                                                           | Les connexions du compte sont listées dans son ordre, et `/api/me` la donne avec chacune.                                                                                                                                                                           |
| `sessions`                | `token_hash`             | SHA-256 du jeton du témoin; le jeton n’est jamais conservé                                         | Le serveur retrouve la session par elle.                                                                                                                                                                                                                            |
| `sessions`                | `user_id`                | En clair                                                                                           | La ligne appartient au compte.                                                                                                                                                                                                                                      |
| `sessions`                | `created_at`             | En clair                                                                                           | Écrite au début de la session; le serveur ne la lit pas.                                                                                                                                                                                                            |
| `sessions`                | `last_seen_at`           | En clair                                                                                           | Une session utilisée plus d’un jour après reçoit 30 jours de plus.                                                                                                                                                                                                  |
| `sessions`                | `expires_at`             | En clair                                                                                           | Une session qui l’a dépassée est refusée et supprimée, et un passage quotidien du travailleur supprime les autres.                                                                                                                                                  |
| `work`                    | `user_id`                | En clair                                                                                           | La ligne appartient au compte.                                                                                                                                                                                                                                      |
| `work`                    | `kind`                   | En clair                                                                                           | Le serveur fait la correspondance sur elle.                                                                                                                                                                                                                         |
| `work`                    | `key`                    | En clair                                                                                           | Le serveur fait la correspondance sur elle.                                                                                                                                                                                                                         |
| `work`                    | `rev`                    | En clair                                                                                           | Une récupération trie et pagine par elle.                                                                                                                                                                                                                           |
| `work`                    | `edited_at`              | En clair                                                                                           | La modification la plus récente l’emporte : le serveur la compare à celle d’un enregistrement envoyé. Une rue, une jonction ou une présentation envoyée sur une autre révision que celle de la ligne est rendue pour être fusionnée, même si elle est plus récente. |
| `work`                    | `changed_at`             | En clair                                                                                           | Les marques de suppression sont purgées 90 jours après elle.                                                                                                                                                                                                        |
| `work`                    | `deleted`                | En clair                                                                                           | Une récupération depuis la révision 0 laisse de côté les marques de suppression.                                                                                                                                                                                    |
| `work`                    | `body`                   | Scellée, données associées `work.<kind>.<key>.<user id>`; null si supprimée                        |                                                                                                                                                                                                                                                                     |
| `shares`                  | `id`                     | En clair                                                                                           | Les données associées du contenu la nomment.                                                                                                                                                                                                                        |
| `shares`                  | `lookup`                 | SHA-256 de `cityloom.share.lookup`, d’un octet `0x00` et du jeton; le jeton n’est jamais conservé  | Le serveur retrouve le partage par elle.                                                                                                                                                                                                                            |
| `shares`                  | `user_id`                | En clair                                                                                           | Seule la personne qui a créé le partage peut le supprimer, et les partages du compte sont comptés.                                                                                                                                                                  |
| `shares`                  | `created_at`             | En clair                                                                                           | Les partages créés le dernier jour sont comptés.                                                                                                                                                                                                                    |
| `shares`                  | `expires_at`             | En clair                                                                                           | Le partage prend fin à ce moment, et son marqueur est supprimé 365 jours plus tard.                                                                                                                                                                                 |
| `shares`                  | `deleted`                | En clair                                                                                           | Le lien d’un partage supprimé le dit.                                                                                                                                                                                                                               |
| `shares`                  | `body`                   | Scellée sous une clé tirée du jeton, données associées `share.body.<id>`; null une fois retirée    | Ni une clé maîtresse ni une clé de données ne l’ouvre.                                                                                                                                                                                                              |
| `areas`                   | `lat_e4`                 | En clair                                                                                           | Elle sert, avec `lon_e4` et `data_date`, à retrouver le lieu.                                                                                                                                                                                                       |
| `areas`                   | `lon_e4`                 | En clair                                                                                           | Comme `lat_e4`.                                                                                                                                                                                                                                                     |
| `areas`                   | `data_date`              | En clair                                                                                           | La date des données : chaque date garde son propre lieu, de sorte que des données plus récentes n’en remplacent aucun.                                                                                                                                              |
| `areas`                   | `osm`                    | En clair, XML OSM compressé (gzip)                                                                 | Une version plus récente de l’importateur y relit les mêmes données.                                                                                                                                                                                                |
| `areas`                   | `tile`                   | En clair, JSON `NetworkTile` compressé (gzip)                                                      | Les rues du lieu.                                                                                                                                                                                                                                                   |
| `areas`                   | `importer`               | En clair                                                                                           | La version de l’importateur qui a fait `tile` : seule la tuile d’une version plus récente la remplace.                                                                                                                                                              |
| `areas`                   | `created_at`             | En clair                                                                                           | Le moment où le lieu a été conservé la première fois; le serveur ne le lit pas.                                                                                                                                                                                     |
| `transit_feed_versions`   | `id`                     | En clair                                                                                           | L’identifiant propre de la ligne.                                                                                                                                                                                                                                   |
| `transit_feed_versions`   | `feed_id`                | En clair                                                                                           | L’identifiant de flux de Transitland, par lequel le passage hebdomadaire retrouve une version.                                                                                                                                                                      |
| `transit_feed_versions`   | `transitland_sha1`       | En clair                                                                                           | Le `sha1` que Transitland donne à la version : une version déjà conservée pour le flux n’est pas téléchargée de nouveau.                                                                                                                                            |
| `transit_feed_versions`   | `sha256`                 | En clair                                                                                           | Notre propre empreinte du fichier tel que téléchargé.                                                                                                                                                                                                               |
| `transit_feed_versions`   | `fetched_at`             | En clair                                                                                           | Le moment où le travailleur a récupéré la version; une version est supprimée 24 mois plus tard, sauf la plus récente d’un flux.                                                                                                                                     |
| `transit_feed_versions`   | `source_url`             | En clair                                                                                           | L’adresse de l’agence d’où vient le fichier, jamais un téléchargement de Transitland.                                                                                                                                                                               |
| `transit_feed_versions`   | `byte_size`              | En clair                                                                                           | La taille de `body`, pour que la liste n’ait pas à lire les octets.                                                                                                                                                                                                 |
| `transit_feed_versions`   | `body`                   | En clair, le zip GTFS                                                                              | Le fichier, conservé tel que téléchargé.                                                                                                                                                                                                                            |
| `transit_loads`           | `version_id`             | En clair                                                                                           | La version conservée d’où vient la ligne.                                                                                                                                                                                                                           |
| `transit_loads`           | `loader_version`         | En clair                                                                                           | La version du lecteur qui l’a chargée ou refusée : une version plus récente la lit de nouveau. Null tant qu’aucun chargement n’est terminé.                                                                                                                         |
| `transit_loads`           | `attempt_loader_version` | En clair                                                                                           | La version du lecteur qui a fait les essais inachevés; null dès qu’un chargement se termine.                                                                                                                                                                        |
| `transit_loads`           | `attempts`               | En clair                                                                                           | Le nombre d’essais de chargement de ce lecteur qui ne sont pas terminés.                                                                                                                                                                                            |
| `transit_loads`           | `loaded_at`              | En clair                                                                                           | Le moment du chargement de l’horaire; null s’il n’a jamais été chargé.                                                                                                                                                                                              |
| `transit_loads`           | `failed_at`              | En clair                                                                                           | Le moment où le lecteur a refusé la version; null s’il ne l’a pas fait.                                                                                                                                                                                             |
| `transit_loads`           | `error`                  | En clair                                                                                           | La raison du refus, d’au plus 512 octets. Elle peut citer une valeur du flux.                                                                                                                                                                                       |
| `transit_agencies`        | `version_id`             | En clair                                                                                           | La version conservée d’où vient la ligne.                                                                                                                                                                                                                           |
| `transit_agencies`        | `agency_id`              | En clair                                                                                           | L’identifiant propre au flux.                                                                                                                                                                                                                                       |
| `transit_agencies`        | `name`                   | En clair                                                                                           | Le nom de l’agence.                                                                                                                                                                                                                                                 |
| `transit_routes`          | `version_id`             | En clair                                                                                           | La version conservée d’où vient la ligne.                                                                                                                                                                                                                           |
| `transit_routes`          | `route_id`               | En clair                                                                                           | L’identifiant propre au flux.                                                                                                                                                                                                                                       |
| `transit_routes`          | `agency_id`              | En clair                                                                                           | L’agence de la ligne, que `agency.txt` ne contient pas nécessairement.                                                                                                                                                                                              |
| `transit_routes`          | `short_name`             | En clair                                                                                           | Le numéro ou le nom court de la ligne.                                                                                                                                                                                                                              |
| `transit_routes`          | `long_name`              | En clair                                                                                           | Le nom long de la ligne.                                                                                                                                                                                                                                            |
| `transit_routes`          | `route_type`             | En clair                                                                                           | Le type GTFS : 3, ou 700 à 799 (autobus).                                                                                                                                                                                                                           |
| `transit_stops`           | `version_id`             | En clair                                                                                           | La version conservée d’où vient la ligne.                                                                                                                                                                                                                           |
| `transit_stops`           | `stop_id`                | En clair                                                                                           | L’identifiant propre au flux.                                                                                                                                                                                                                                       |
| `transit_stops`           | `name`                   | En clair                                                                                           | Le nom de l’arrêt.                                                                                                                                                                                                                                                  |
| `transit_stops`           | `lat`                    | En clair                                                                                           | Sa latitude.                                                                                                                                                                                                                                                        |
| `transit_stops`           | `lon`                    | En clair                                                                                           | Sa longitude.                                                                                                                                                                                                                                                       |
| `transit_patterns`        | `version_id`             | En clair                                                                                           | La version conservée d’où vient la ligne.                                                                                                                                                                                                                           |
| `transit_patterns`        | `pattern_id`             | En clair                                                                                           | Créé par le lecteur : ligne, direction et numéro.                                                                                                                                                                                                                   |
| `transit_patterns`        | `route_id`               | En clair                                                                                           | La ligne de la variante.                                                                                                                                                                                                                                            |
| `transit_patterns`        | `direction`              | En clair                                                                                           | Le `direction_id` de GTFS.                                                                                                                                                                                                                                          |
| `transit_patterns`        | `shape_lats`             | En clair                                                                                           | Les latitudes des points du tracé; vide quand le flux n’a pas de tracé.                                                                                                                                                                                             |
| `transit_patterns`        | `shape_lons`             | En clair                                                                                           | Leurs longitudes.                                                                                                                                                                                                                                                   |
| `transit_pattern_stops`   | `version_id`             | En clair                                                                                           | La version conservée d’où vient la ligne.                                                                                                                                                                                                                           |
| `transit_pattern_stops`   | `pattern_id`             | En clair                                                                                           | La variante.                                                                                                                                                                                                                                                        |
| `transit_pattern_stops`   | `seq`                    | En clair                                                                                           | La position de l’arrêt dans la variante, à partir de 0.                                                                                                                                                                                                             |
| `transit_pattern_stops`   | `stop_id`                | En clair                                                                                           | L’arrêt desservi.                                                                                                                                                                                                                                                   |
| `transit_pattern_timings` | `version_id`             | En clair                                                                                           | La version conservée d’où vient la ligne.                                                                                                                                                                                                                           |
| `transit_pattern_timings` | `pattern_id`             | En clair                                                                                           | La variante.                                                                                                                                                                                                                                                        |
| `transit_pattern_timings` | `timing`                 | En clair                                                                                           | Le numéro de la suite de temps dans la variante.                                                                                                                                                                                                                    |
| `transit_pattern_timings` | `arrival_s`              | En clair                                                                                           | Les secondes depuis le début du voyage, une par arrêt; null quand le flux n’en donne pas.                                                                                                                                                                           |
| `transit_pattern_timings` | `departure_s`            | En clair                                                                                           | Comme `arrival_s`, pour les départs.                                                                                                                                                                                                                                |
| `transit_services`        | `version_id`             | En clair                                                                                           | La version conservée d’où vient la ligne.                                                                                                                                                                                                                           |
| `transit_services`        | `service_id`             | En clair                                                                                           | L’identifiant propre au flux.                                                                                                                                                                                                                                       |
| `transit_services`        | `weekdays`               | En clair                                                                                           | À partir du lundi; null sans ligne dans `calendar.txt`.                                                                                                                                                                                                             |
| `transit_services`        | `start_date`             | En clair                                                                                           | La première date de cette ligne, ou null.                                                                                                                                                                                                                           |
| `transit_services`        | `end_date`               | En clair                                                                                           | Sa dernière date, ou null.                                                                                                                                                                                                                                          |
| `transit_service_dates`   | `version_id`             | En clair                                                                                           | La version conservée d’où vient la ligne.                                                                                                                                                                                                                           |
| `transit_service_dates`   | `service_id`             | En clair                                                                                           | Le service.                                                                                                                                                                                                                                                         |
| `transit_service_dates`   | `date`                   | En clair                                                                                           | Une date de `calendar_dates.txt`.                                                                                                                                                                                                                                   |
| `transit_service_dates`   | `added`                  | En clair                                                                                           | Indique si la date est ajoutée au service ou en est retirée.                                                                                                                                                                                                        |
| `transit_trips`           | `version_id`             | En clair                                                                                           | La version conservée d’où vient la ligne.                                                                                                                                                                                                                           |
| `transit_trips`           | `trip_id`                | En clair                                                                                           | L’identifiant propre au flux.                                                                                                                                                                                                                                       |
| `transit_trips`           | `pattern_id`             | En clair                                                                                           | La variante que suit le voyage.                                                                                                                                                                                                                                     |
| `transit_trips`           | `timing`                 | En clair                                                                                           | La suite de temps de la variante qu’il respecte.                                                                                                                                                                                                                    |
| `transit_trips`           | `service_id`             | En clair                                                                                           | Le service auquel il appartient.                                                                                                                                                                                                                                    |
| `transit_trips`           | `start_s`                | En clair                                                                                           | Son début, en secondes après minuit.                                                                                                                                                                                                                                |
| `transit_trip_headways`   | `version_id`             | En clair                                                                                           | La version conservée d’où vient la ligne.                                                                                                                                                                                                                           |
| `transit_trip_headways`   | `trip_id`                | En clair                                                                                           | Le voyage répété.                                                                                                                                                                                                                                                   |
| `transit_trip_headways`   | `start_s`                | En clair                                                                                           | Le début de la fenêtre, en secondes après minuit.                                                                                                                                                                                                                   |
| `transit_trip_headways`   | `end_s`                  | En clair                                                                                           | Sa fin, non comprise.                                                                                                                                                                                                                                               |
| `transit_trip_headways`   | `headway_s`              | En clair                                                                                           | Les secondes entre les départs.                                                                                                                                                                                                                                     |
| `transit_seasons`         | `version_id`             | En clair                                                                                           | La version conservée d’où vient la ligne.                                                                                                                                                                                                                           |
| `transit_seasons`         | `season`                 | En clair                                                                                           | Le numéro de la saison, à partir de 0 dans l’ordre de leur début.                                                                                                                                                                                                   |
| `transit_seasons`         | `start_date`             | En clair                                                                                           | Le lundi de sa première semaine (pour la première saison, de la première semaine avec des voyages), ou la première date de service du flux quand aucune saison n’a été trouvée.                                                                                     |
| `transit_seasons`         | `end_date`               | En clair                                                                                           | La veille du début de la saison suivante, le dimanche de la dernière semaine parcourue pour la dernière, ou la dernière date de service du flux quand aucune saison n’a été trouvée.                                                                                |
| `transit_seasons`         | `weekday_date`           | En clair                                                                                           | La date sur laquelle son service de semaine est compté; null quand elle n’en a pas.                                                                                                                                                                                 |
| `transit_seasons`         | `saturday_date`          | En clair                                                                                           | Comme `weekday_date`, pour le samedi.                                                                                                                                                                                                                               |
| `transit_seasons`         | `sunday_date`            | En clair                                                                                           | Comme `weekday_date`, pour le dimanche.                                                                                                                                                                                                                             |
| `transit_pattern_service` | `version_id`             | En clair                                                                                           | La version conservée d’où vient la ligne.                                                                                                                                                                                                                           |
| `transit_pattern_service` | `pattern_id`             | En clair                                                                                           | La variante.                                                                                                                                                                                                                                                        |
| `transit_pattern_service` | `season`                 | En clair                                                                                           | La saison des départs, selon sa numérotation dans `transit_seasons`.                                                                                                                                                                                                |
| `transit_pattern_service` | `period`                 | En clair                                                                                           | Le nom de la plage horaire, comme `weekday_midday`.                                                                                                                                                                                                                 |
| `transit_pattern_service` | `trips`                  | En clair                                                                                           | Les départs du premier arrêt pendant la plage horaire, à la date retenue pour la saison.                                                                                                                                                                            |
| `transit_pattern_service` | `buses_per_hour`         | En clair                                                                                           | `trips` divisé par le nombre d’heures de la plage.                                                                                                                                                                                                                  |
| `transit_facts`           | `area`                   | En clair                                                                                           | L’identifiant d’une métropole, ou `at:<lat_e4>,<lon_e4>` pour un lieu conservé : avec `tile`, l’unité.                                                                                                                                                              |
| `transit_facts`           | `tile`                   | En clair                                                                                           | `<x>_<y>`, la tuile d’une métropole, ou la date des données d’un lieu conservé.                                                                                                                                                                                     |
| `transit_facts`           | `stamp`                  | En clair                                                                                           | Elle change quand les renseignements changent.                                                                                                                                                                                                                      |
| `transit_facts`           | `version`                | En clair                                                                                           | La `FACTS_VERSION` qui a servi à calculer les renseignements.                                                                                                                                                                                                       |
| `transit_facts`           | `facts`                  | En clair, JSON `UnitFacts` compressé (gzip)                                                        | Ce que les horaires disent des rues et des jonctions de l’unité.                                                                                                                                                                                                    |
| `transit_facts`           | `made_at`                | En clair                                                                                           | Le moment où les renseignements ont été conservés la dernière fois.                                                                                                                                                                                                 |

Le commentaire de la table `work` donne la raison de ses colonnes en clair : le serveur fait la correspondance et trie
sur elles, et elles ne disent rien de la personne à elles seules.

## Enregistrements de travail et documents du navigateur

Une personne qui stocke son travail sur le serveur a une ligne de `work` pour chaque enregistrement qu’envoie le
navigateur (`crates/server/cityloom_api/src/api/work.rs`). Le serveur vérifie le genre, la clé et l’heure, et transmet le contenu tel que le
navigateur l’a envoyé, scellé. Chaque genre autre que `project` est une partie des documents d’un projet dans le
navigateur; un enregistrement `project` est l’entrée du projet dans `cityloom-projects`, qu’aucun projet ne contient
(`crates/projects/cityloom_project/src/project/records.rs`). Les deux sont décrits dans
[Modèle de données : projets](./data-model-projects.md#toutes-les-clés-que-garde-le-navigateur) :

| `kind`         | Le document du navigateur                                                         | `key`                     |
| -------------- | --------------------------------------------------------------------------------- | ------------------------- |
| `street`       | Une rue de la section `streets` de `cityloom-edits`                               | La clé de la rue          |
| `junction`     | Une jonction de la section `junctions` de `cityloom-edits`                        | La clé de la jonction     |
| `rule`         | Une règle de zone de `cityloom-restrictions`                                      | L’identifiant de la règle |
| `area`         | `cityloom-area`, envoyé comme `{"query": …}`                                      | `current`                 |
| `milestone`    | Un jalon de `cityloom-milestones`                                                 | L’identifiant du jalon    |
| `presentation` | `cityloom-presentation`, le document entier                                       | `current`                 |
| `photo`        | Une photo de la présentation, `{id, alt, mime, data}` (base64), tirée d’IndexedDB | L’identifiant de la photo |
| `standards`    | `cityloom-project-standards`, le profil du projet                                 | `current`                 |
| `project`      | L’entrée du projet dans `cityloom-projects`                                       | L’identifiant du projet   |

- `key` est la clé de transmission. Pour `street`, `junction`, `rule`, `area`, `milestone`, `presentation`, `photo` et `standards`, un enregistrement du
  premier projet, dont l’identifiant est `first`, garde sa clé nue, et un enregistrement de tout autre projet a
  `<project>:<key>` (`crates/util/cityloom_util_ports_model/src/project_id.rs`). La clé d’un enregistrement `project` est
  l’identifiant même du projet, pour tout projet. Une clé compte de 1 à 200 caractères parmi les lettres, les chiffres
  et `~_.:-` (`src/store/work.rs`, `valid_key`).
- `rev` est la révision du compte quand la ligne a changé pour la dernière fois. `users.work_rev` est le compteur :
  chaque enregistrement qu’un envoi accepte prend la révision suivante.
- `edited_at` est le moment où l’appareil a fait la modification. Une heure plus tardive que l’horloge du serveur est
  conservée comme l’heure du serveur.
- `changed_at` est le moment où la ligne a changé pour la dernière fois sur le serveur.
- Un enregistrement retiré dans le navigateur reste comme marque de suppression : `deleted` est vrai et `body` est null,
  de sorte que les autres appareils apprennent le retrait. Une récupération depuis la révision 0 ne reçoit aucune marque
  de suppression.
- Les marques de suppression dont `changed_at` date de plus de 90 jours (`TOMBSTONE_DAYS`) sont supprimées au prochain
  envoi ou à la prochaine récupération, et `users.work_floor` monte à la plus haute révision supprimée. Une récupération
  commencée au-dessus de la révision 0 et sous ce plancher reçoit la réponse `410 resync`.
- `users.work_epoch` (l’époque) change chaque fois que le stockage est activé. Une récupération qui nomme une autre
  époque reçoit la réponse `410 reset`.

Un compte contient au plus 5 000 enregistrements (`MAX_RECORDS`) et 16 Mio de contenus scellés (`MAX_SEALED_BYTES`).
Le contenu d’un enregistrement fait au plus 1 Mio (`MAX_RECORD_BYTES`), et un envoi porte au plus 100 enregistrements
(`MAX_BATCH`).

## Les lieux

Une ligne de `areas` garde pour de bon les rues d’un lieu (`src/store/area.rs`, `src/store/db/area.rs`), de sorte qu’un projet
garde les rues à partir desquelles il a été fait quand les données sont actualisées. Une ligne correspond à une
position dans les données d’une date, et la première conservée pour elles reste : ensuite, seuls `tile` et `importer`
changent, et seulement pour une version plus récente de l’importateur. Aucune ligne ne dit qui a demandé le lieu.

## Les flux de transport en commun

Avec une `TRANSITLAND_API_KEY`, le travailleur récupère les flux GTFS du Québec chaque lundi à 04 h (America/Toronto), dans
une tâche qui lui est propre (`crates/server/cityloom_worker/src/transit.rs`, `transit::spawn_refresh`, lancée une fois les migrations faites; un
déploiement ne lance aucun passage). La récupération est dans `cityloom_transitmodel_builder`, et ce qui est conservé est
décrit par `cityloom_transitmodel`, toutes deux dans `crates/transit/`. Pour chacun des flux du `transit_feeds.json` de
`cityloom_transitmodel`, il fait un appel à l’API REST de
Transitland pour obtenir la dernière version, et ne télécharge le fichier à l’adresse même de l’agence que si le `sha1`
de cette version n’est pas déjà conservé. Un flux qui échoue garde la version précédente et l’échec est journalisé; les
autres continuent. Après chaque passage, les versions récupérées il y a plus de 24 mois sont supprimées
(`src/store/db/transit.rs`, `purge`), sauf la plus récente de chaque flux. Sans la clé, le travailleur journalise que
les données de transport en commun sont désactivées.

### Le chargement de l’horaire

Une fois tous les flux récupérés et les anciennes versions supprimées, le même passage charge la plus récente version
conservée de chaque flux, quel que soit le résultat de sa récupération
(`crates/transit/cityloom_transitmodel_builder/src/load.rs`), sauf si ce lecteur ou un plus récent l’a déjà chargée ou
refusée (`LOADER_VERSION`; l’augmenter fait relire la plus récente version conservée de chaque flux sans attendre un
nouveau fichier, et aucune plus ancienne). Les chargements viennent en dernier pour que celui qui ferait tuer le
travailleur n’empêche aucune récupération. Un déploiement ne charge rien : le premier chargement a lieu le lundi suivant,
et comprend les versions conservées avant l’existence du chargement.

Avant de lire une version, le chargeur consigne et valide un essai dans `transit_loads` (`attempts`, pour sa
`LOADER_VERSION`), qu’un chargement ou un refus efface. Une version qui compte deux essais inachevés, comme en laisse un
chargement qui manque de mémoire, n’est plus essayée par ce lecteur : chaque passage la journalise et la compte parmi les
chargements échoués. Un lecteur plus récent recommence à zéro. Un essai garde ce qu’un lecteur plus ancien a chargé.

Le fichier est relu de la base de données 1 Mio à la fois dans un répertoire temporaire, transformé sur un fil bloquant
(`gtfs::transform`) et enregistré avec `COPY` en une seule transaction, qui supprime aussi l’horaire des versions plus
anciennes du flux. Seules les lignes d’autobus sont lues. Le répertoire est ensuite supprimé.

- **Les saisons.** Un flux peut contenir plusieurs horaires, comme celui d’automne et celui d’hiver, et le service est
  compté pour chacun. Les semaines commencent le lundi et sont parcourues à partir de la plus tardive de la première date
  de service du flux et du 365e jour avant le jour du chargement, jusqu’à sa dernière date de service, au plus
  156 semaines. Une semaine est reconnue par les paires de parcours type et de début de voyage qui roulent son mercredi;
  un voyage sans départ n’en ajoute aucune. Une semaine se joint à la suite de semaines qui la précède quand elle partage
  au moins 0,8 des paires de la première semaine de la suite (l’indice de Jaccard). Une suite se joint au plus récent
  groupe de suites qui la précède dont la première semaine est semblable à la sienne, et absorbe les groupes entre les
  deux, si chacun d’eux compte moins de 4 semaines, de sorte que les semaines de congé et les courtes suites comptent
  dans leur saison; une suite sans voyage ne se joint à aucun. Un groupe d’au moins 4 semaines avec des voyages est une
  saison. La première saison prend aussi les groupes plus courts qui la précèdent : elle commence donc avec la première
  semaine qui a des voyages. Une saison dure jusqu’à la veille du début de la suivante, et la dernière jusqu’au dimanche
  de la dernière semaine parcourue. Une saison terminée avant la semaine du chargement est écartée. Un flux auquel il ne reste aucune
  saison en a une seule, de tout ce qu’il contient.
- **Les dates.** Pour la semaine, le samedi et le dimanche, jusqu’à 8 dates de ce genre (les mercredis pour la semaine)
  de la saison qui ont un départ sont comparées : celles à partir du jour du chargement, puis les plus récentes avant ce
  jour. Celle qui a le nombre médian de départs est retenue (la médiane supérieure d’un nombre pair, puis la plus tôt),
  de sorte qu’un jour férié est écarté. Un genre sans service dans la saison n’a ni date ni voyage. La saison unique d’un
  flux sans saison trouvée prend les dates des 8 prochaines semaines qui ont un départ ou, pour un genre qui n’en a pas
  là, les 8 premières dates semblables à partir de la première date de service du flux.
- **Le refus.** Un flux que le lecteur ne peut pas prendre (pas un zip, un fichier ou une colonne manquants, une valeur
  mal formée, ou une limite dépassée, comme 8 Gio décompressés pour l’ensemble des fichiers lus, 10 000 000 de points de
  tracé sur l’ensemble des parcours types, 1 000 000 d’arrêts sur l’ensemble des parcours types ou 1 000 000 de parcours types multipliés par les saisons, qui empêchent un seul
  flux de remplir la base de données) est consigné dans `transit_loads` avec `failed_at` et `error`, et le même lecteur
  ne le réessaie pas. La raison est journalisée sans caractères de contrôle avant d’être enregistrée. L’horaire qu’avait le flux reste, et
  une version chargée auparavant par un lecteur plus ancien garde `loaded_at`. Cet horaire disparaît avec sa version
  quand la purge la supprime, 24 mois après sa récupération.
- **Nos propres pannes.** Une panne de la base de données ou du disque du travailleur, ou une tâche de chargement qui
  panique, ne consigne aucun refus et retire son essai, et le chargement est réessayé la semaine suivante.

Le travailleur journalise le nombre de flux chargés et le nombre de chargements échoués, avec l’identifiant du flux pour
chaque échec.

```mermaid
erDiagram
  transit_feed_versions ||--o| transit_loads : "a pour résultat"
  transit_feed_versions ||--o{ transit_agencies : "lue en"
  transit_feed_versions ||--o{ transit_routes : "lue en"
  transit_feed_versions ||--o{ transit_stops : "lue en"
  transit_feed_versions ||--o{ transit_patterns : "lue en"
  transit_feed_versions ||--o{ transit_pattern_stops : "lue en"
  transit_feed_versions ||--o{ transit_pattern_timings : "lue en"
  transit_feed_versions ||--o{ transit_services : "lue en"
  transit_feed_versions ||--o{ transit_service_dates : "lue en"
  transit_feed_versions ||--o{ transit_trips : "lue en"
  transit_feed_versions ||--o{ transit_trip_headways : "lue en"
  transit_feed_versions ||--o{ transit_seasons : "lue en"
  transit_feed_versions ||--o{ transit_pattern_service : "lue en"
```

## Les renseignements sur le transport en commun

Une ligne de `transit_facts` conserve ce que les horaires de transport en commun disent des rues et des jonctions d’une
unité (`src/store/facts.rs`, `src/store/db/facts.rs`) : la tuile d’une métropole, ou un lieu de `areas`, dont `area` est
`at:<lat_e4>,<lon_e4>` et dont `tile` est la date des données. Leur calcul, leur transmission et leur rattachement sont décrits sous
[Les renseignements sur le transport en commun](./transit-facts.md). Conserver de nouveau les renseignements d’une unité les
remplace. Ils ne sont tirés que de données publiques et ne renvoient à aucune autre table : la purge d’un flux les
laisse.

Le travailleur les écrit (`crates/server/cityloom_worker/src/facts.rs`) : après chaque passage hebdomadaire sur les flux, les
tuiles des régions métropolitaines du Québec, lues sur le site, et chaque lieu conservé; puis, toutes les heures, les
lieux qui n’ont pas encore de ligne. Une unité dont la `stamp` ne changerait pas n’est pas recalculée. Une tuile dont les
horaires et les trajets d’autobus d’OpenStreetMap ne disent rien n’a pas de ligne; un lieu en a toujours une.

## Liens de partage

Un lien de partage porte un jeton : 32 octets aléatoires en base64url. Le serveur ne conserve jamais le jeton et ne le
journalise jamais. Une ligne de `shares` garde :

- `lookup`, l’empreinte du jeton par laquelle la ligne est retrouvée (`src/store/share.rs`, `Token::lookup`);
- `body`, l’instantané tel que le navigateur l’a envoyé, scellé sous une clé tirée du jeton (`Token::body_key`, un
  HMAC-SHA256 dont la clé est le jeton). Sans le lien, la base de données et les clés du serveur ensemble n’ouvrent
  rien;
- le compte qui l’a créé, le moment de sa création, celui de son expiration, et s’il a été supprimé.

Un partage prend fin 90 jours après sa création (`RETENTION_DAYS`), ou plus tôt quand la personne qui l’a créé le
supprime. Supprimer un partage encore actif retire son contenu et met `deleted` à vrai. Supprimer un partage expiré
retire son contenu et le laisse expiré. Dans les deux cas, la ligne reste comme marqueur, de sorte que le lien dit que
le partage a expiré ou a été supprimé, et non qu’il n’a jamais existé.

Une purge s’exécute une fois les migrations faites, puis une fois par jour (`jobs::spawn_share_purge` du travailleur; `src/store/db/share.rs`,
`purge`). Elle retire le contenu de chaque partage expiré et supprime chaque marqueur 365 jours après son expiration
(`MARKER_DAYS`). La lecture d’un partage expiré retire son contenu aussitôt.

Un compte a au plus 50 partages actifs (`MAX_LIVE_SHARES`), comptés sur `shares_live`, et crée au plus 100 partages en
24 heures (`MAX_SHARES_PER_DAY`), les partages supprimés compris, comptés sur `shares_user_created`. Les deux sont
comptés pendant que la ligne du compte est verrouillée, sur des index que les marqueurs ne font pas grossir.

## Supprimer un compte et désactiver le stockage

**Supprimer un compte** supprime sa ligne de `users` (`src/store/db.rs`, `delete_user`). Les clés étrangères retirent le
reste aussitôt : chaque ligne de `identities`, `sessions`, `work` et `shares` du compte, les marqueurs de ses partages
compris. Un lien vers l’un de ses partages répond alors `404 not-found`, comme un lien qui n’a jamais existé. Les
lignes de `areas`, de `transit_feed_versions`, de `transit_facts` et des tables de l’horaire restent : elles ne sont à aucun compte.

**Désactiver le stockage sur le serveur** (`set_storage`, dans une seule transaction) enregistre le choix, supprime
chaque ligne de `work` du compte et remet `work_rev` et `work_floor` à 0. Le compte, ses identités, ses sessions et ses
partages restent. Activer de nouveau le stockage donne au compte une nouvelle `work_epoch`; le choisir quand il est déjà
activé ne change rien. `DELETE /api/work` (`src/store/db/work.rs`, `clear`) supprime aussi chaque ligne de `work` et remet les
compteurs à 0, avec une nouvelle `work_epoch`; l’application ne l’appelle jamais.

**Sauvegardes.** Les lignes supprimées restent dans les sauvegardes du serveur jusqu’à ce que ces sauvegardes expirent,
selon la période de conservation de Railway.
