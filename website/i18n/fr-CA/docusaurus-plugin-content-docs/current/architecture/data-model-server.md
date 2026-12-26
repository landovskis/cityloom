---
title: "Modèle de données : la base de données du serveur"
sidebar_label: "Modèle de données : serveur"
---

# Modèle de données : la base de données du serveur

Cette page décrit le schéma Postgres que partagent le serveur (`cityloom_api`) et le travailleur (`cityloom_worker`),
tel que le laissent les migrations `0001` à `0010` (`crates/cityloom_store/migrations/`). Les deux les exécutent au
démarrage, un à la fois grâce à un verrou de la base de données (le travailleur, une fois qu’il a une `DATABASE_URL` et
une `TEMPORAL_ADDRESS`). Le [serveur Temporal](./runtime.md#tâches-de-fond) garde ses deux propres bases de données dans
le même Postgres; elles ne font pas partie de ce schéma, et son rôle ne peut pas se connecter à cette base. Les chemins
ci-dessous sont relatifs à `crates/cityloom_store/`, sauf s’ils nomment une autre caisse. L’endroit où ils fonctionnent
avec la base de données est décrit dans [Fonctionnement de CityLoom](./runtime.md); ce que garde le navigateur, dans
[Modèle de données : projets](./data-model-projects.md).

## Les tables

La base de données compte sept tables. Ni `users`, ni `areas`, ni `transit_feed_versions` ne renvoient à une autre
table; chacune des quatre autres renvoie à `users`, par la clé étrangère `user_id references users (id) on delete cascade` : une suppression en
cascade.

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

Chaque personne a au moins une identité. `PgRepo::create_user` (`src/db.rs`) insère l’utilisateur et sa première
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

Les index, outre ceux des clés primaires et l’index unique de `shares.lookup` :

- `identities_user_id` sur `identities (user_id)`.
- `sessions_expires_at` sur `sessions (expires_at)` et `sessions_user_id` sur `sessions (user_id)`.
- `work_user_rev` sur `work (user_id, rev)`.
- `shares_expires` sur `shares (expires_at)`.
- `shares_user_created` sur `shares (user_id, created_at)`.
- `transit_feed_versions_feed_fetched` sur `transit_feed_versions (feed_id, fetched_at desc)`.
- `shares_live` sur `shares (user_id, expires_at)`, un index partiel : seulement les lignes `where body is not null`.

Des migrations ultérieures ont modifié les tables de migrations antérieures :

- `0002_work.sql` ajoute `work_rev`, `work_floor` et `work_epoch` à `users`, et crée `work`.
- `0003_work_project_kind.sql` et `0004_work_milestone_kind.sql` suppriment et ajoutent de nouveau chacune la contrainte
  `work_kind_check` : la première ajoute le genre `project`, la seconde le genre `milestone`.
- `0006_share_bounds.sql` supprime l’index `shares_user` que créait `0005_shares.sql`, et ajoute `shares_user_created`
  et `shares_live`.
- `0007_work_presentation_photo_kinds.sql` supprime et ajoute de nouveau `work_kind_check`, avec les genres
  `presentation` et `photo`.
- `0008_work_standards_kind.sql` supprime et ajoute de nouveau `work_kind_check`, en y ajoutant le genre `standards`.

`0009_areas.sql` crée `areas` et `0010_transit_feeds.sql` crée `transit_feed_versions`; aucune ne modifie une table
antérieure.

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
texte chiffré et une étiquette de 16 octets (`src/crypto.rs`). Ses données associées sont `<table>.<column>.<row id>`,
de sorte qu’une valeur ne s’ouvre qu’à l’endroit pour lequel elle a été scellée : une autre ligne, une autre colonne ou
une autre table la refuse. Les données associées de la clé de données elle-même sont `users.wrapped_key.<user id>`.

`cityloom_api rewrap` scelle de nouveau les clés de données sous la clé maîtresse en vigueur, et
`cityloom_api rehash` recalcule les empreintes de recherche des identités sous une nouvelle `LOOKUP_KEY`
(`src/db/rotate.rs`). L’ordre des étapes est dans [Démarrage](../getting-started.md).

## Comment chaque colonne est conservée

« Scellé » veut dire chiffré en AES-256-GCM sous la clé de données de la personne, sauf si la ligne dit autre chose.
L’identifiant de ligne des données associées est donné pour chacune. Rien dans `areas` ni dans `transit_feed_versions` n’est scellé : ce sont des données
publiques d’OpenStreetMap, et elle ne contient rien qui appartienne à une personne.

| Table                   | Colonne            | Conservée comme                                                                                    | Pourquoi                                                                                                                                                                                                                  |
| ----------------------- | ------------------ | -------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `users`                 | `id`               | En clair                                                                                           | Toutes les autres tables y renvoient.                                                                                                                                                                                     |
| `users`                 | `wrapped_key`      | Scellée sous la clé maîtresse de `master_key_id`, identifiant de ligne celui de l’utilisateur      | C’est la clé de données.                                                                                                                                                                                                  |
| `users`                 | `master_key_id`    | En clair                                                                                           | Le serveur choisit par elle la clé maîtresse qui ouvre `wrapped_key`, et `rewrap` trouve les lignes sous une clé plus ancienne.                                                                                           |
| `users`                 | `display_name`     | Scellée, identifiant de ligne celui de l’utilisateur                                               |                                                                                                                                                                                                                           |
| `users`                 | `store_on_server`  | Scellée, identifiant de ligne celui de l’utilisateur : `1`, `0`, ou `-` tant que rien n’est choisi |                                                                                                                                                                                                                           |
| `users`                 | `created_at`       | En clair                                                                                           | Une valeur par défaut de la base de données : le serveur ne la lit jamais.                                                                                                                                                |
| `users`                 | `work_rev`         | En clair                                                                                           | Le compteur de révisions du compte, que chaque envoi augmente et que chaque récupération compare.                                                                                                                         |
| `users`                 | `work_floor`       | En clair                                                                                           | La plus haute révision d’une marque de suppression purgée, que la récupération compare.                                                                                                                                   |
| `users`                 | `work_epoch`       | En clair                                                                                           | L’identifiant de la copie actuelle du travail sur le serveur, nouveau chaque fois que le stockage est activé, que la récupération compare à l’époque que l’appareil a lue en dernier (`410 reset` quand elles diffèrent). |
| `identities`            | `lookup`           | HMAC-SHA256 sous `LOOKUP_KEY` du fournisseur, d’un octet `0x00` et du sujet                        | Le serveur retrouve l’identité par elle à la connexion, sans garder le sujet en clair.                                                                                                                                    |
| `identities`            | `user_id`          | En clair                                                                                           | La ligne appartient au compte.                                                                                                                                                                                            |
| `identities`            | `provider`         | Scellée, identifiant de ligne l’empreinte de recherche en hexadécimal                              |                                                                                                                                                                                                                           |
| `identities`            | `subject`          | Scellée, identifiant de ligne l’empreinte de recherche en hexadécimal                              |                                                                                                                                                                                                                           |
| `identities`            | `label`            | Scellée, identifiant de ligne l’empreinte de recherche en hexadécimal; peut être null              |                                                                                                                                                                                                                           |
| `identities`            | `created_at`       | En clair                                                                                           | Les connexions du compte sont listées dans son ordre, et `/api/me` la donne avec chacune.                                                                                                                                 |
| `sessions`              | `token_hash`       | SHA-256 du jeton du témoin; le jeton n’est jamais conservé                                         | Le serveur retrouve la session par elle.                                                                                                                                                                                  |
| `sessions`              | `user_id`          | En clair                                                                                           | La ligne appartient au compte.                                                                                                                                                                                            |
| `sessions`              | `created_at`       | En clair                                                                                           | Écrite au début de la session; le serveur ne la lit pas.                                                                                                                                                                  |
| `sessions`              | `last_seen_at`     | En clair                                                                                           | Une session utilisée plus d’un jour après reçoit 30 jours de plus.                                                                                                                                                        |
| `sessions`              | `expires_at`       | En clair                                                                                           | Une session qui l’a dépassée est refusée et supprimée, et un passage quotidien du travailleur supprime les autres.                                                                                                        |
| `work`                  | `user_id`          | En clair                                                                                           | La ligne appartient au compte.                                                                                                                                                                                            |
| `work`                  | `kind`             | En clair                                                                                           | Le serveur fait la correspondance sur elle.                                                                                                                                                                               |
| `work`                  | `key`              | En clair                                                                                           | Le serveur fait la correspondance sur elle.                                                                                                                                                                               |
| `work`                  | `rev`              | En clair                                                                                           | Une récupération trie et pagine par elle.                                                                                                                                                                                 |
| `work`                  | `edited_at`        | En clair                                                                                           | La modification la plus récente l’emporte : le serveur la compare à celle d’un enregistrement envoyé.                                                                                                                     |
| `work`                  | `changed_at`       | En clair                                                                                           | Les marques de suppression sont purgées 90 jours après elle.                                                                                                                                                              |
| `work`                  | `deleted`          | En clair                                                                                           | Une récupération depuis la révision 0 laisse de côté les marques de suppression.                                                                                                                                          |
| `work`                  | `body`             | Scellée, données associées `work.<kind>.<key>.<user id>`; null si supprimée                        |                                                                                                                                                                                                                           |
| `shares`                | `id`               | En clair                                                                                           | Les données associées du contenu la nomment.                                                                                                                                                                              |
| `shares`                | `lookup`           | SHA-256 de `cityloom.share.lookup`, d’un octet `0x00` et du jeton; le jeton n’est jamais conservé  | Le serveur retrouve le partage par elle.                                                                                                                                                                                  |
| `shares`                | `user_id`          | En clair                                                                                           | Seule la personne qui a créé le partage peut le supprimer, et les partages du compte sont comptés.                                                                                                                        |
| `shares`                | `created_at`       | En clair                                                                                           | Les partages créés le dernier jour sont comptés.                                                                                                                                                                          |
| `shares`                | `expires_at`       | En clair                                                                                           | Le partage prend fin à ce moment, et son marqueur est supprimé 365 jours plus tard.                                                                                                                                       |
| `shares`                | `deleted`          | En clair                                                                                           | Le lien d’un partage supprimé le dit.                                                                                                                                                                                     |
| `shares`                | `body`             | Scellée sous une clé tirée du jeton, données associées `share.body.<id>`; null une fois retirée    | Ni une clé maîtresse ni une clé de données ne l’ouvre.                                                                                                                                                                    |
| `areas`                 | `lat_e4`           | En clair                                                                                           | Elle sert, avec `lon_e4` et `data_date`, à retrouver le lieu.                                                                                                                                                             |
| `areas`                 | `lon_e4`           | En clair                                                                                           | Comme `lat_e4`.                                                                                                                                                                                                           |
| `areas`                 | `data_date`        | En clair                                                                                           | La date des données : chaque date garde son propre lieu, de sorte que des données plus récentes n’en remplacent aucun.                                                                                                    |
| `areas`                 | `osm`              | En clair, XML OSM compressé (gzip)                                                                 | Une version plus récente de l’importateur y relit les mêmes données.                                                                                                                                                      |
| `areas`                 | `tile`             | En clair, JSON `NetworkTile` compressé (gzip)                                                      | Les rues du lieu.                                                                                                                                                                                                         |
| `areas`                 | `importer`         | En clair                                                                                           | La version de l’importateur qui a fait `tile` : seule la tuile d’une version plus récente la remplace.                                                                                                                    |
| `areas`                 | `created_at`       | En clair                                                                                           | Le moment où le lieu a été conservé la première fois; le serveur ne le lit pas.                                                                                                                                           |
| `transit_feed_versions` | `id`               | En clair                                                                                           | L’identifiant propre de la ligne.                                                                                                                                                                                         |
| `transit_feed_versions` | `feed_id`          | En clair                                                                                           | L’identifiant de flux de Transitland, par lequel le passage hebdomadaire retrouve une version.                                                                                                                            |
| `transit_feed_versions` | `transitland_sha1` | En clair                                                                                           | Le `sha1` que Transitland donne à la version : une version déjà conservée pour le flux n’est pas téléchargée de nouveau.                                                                                                  |
| `transit_feed_versions` | `sha256`           | En clair                                                                                           | Notre propre empreinte du fichier tel que téléchargé.                                                                                                                                                                     |
| `transit_feed_versions` | `fetched_at`       | En clair                                                                                           | Le moment où le travailleur a récupéré la version; une version est supprimée 24 mois plus tard, sauf la plus récente d’un flux.                                                                                           |
| `transit_feed_versions` | `source_url`       | En clair                                                                                           | L’adresse de l’agence d’où vient le fichier, jamais un téléchargement de Transitland.                                                                                                                                     |
| `transit_feed_versions` | `byte_size`        | En clair                                                                                           | La taille de `body`, pour que la liste n’ait pas à lire les octets.                                                                                                                                                       |
| `transit_feed_versions` | `body`             | En clair, le zip GTFS                                                                              | Le fichier, conservé tel que téléchargé.                                                                                                                                                                                  |

Le commentaire de la table `work` donne la raison de ses colonnes en clair : le serveur fait la correspondance et trie
sur elles, et elles ne disent rien de la personne à elles seules.

## Enregistrements de travail et documents du navigateur

Une personne qui stocke son travail sur le serveur a une ligne de `work` pour chaque enregistrement qu’envoie le
navigateur (`crates/cityloom_api/src/api/work.rs`). Le serveur vérifie le genre, la clé et l’heure, et transmet le contenu tel que le
navigateur l’a envoyé, scellé. Chaque genre autre que `project` est une partie des documents d’un projet dans le
navigateur; un enregistrement `project` est l’entrée du projet dans `cityloom-projects`, qu’aucun projet ne contient
(`crates/cityloom_project/src/project/records.rs`). Les deux sont décrits dans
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
  `<project>:<key>` (`crates/cityloom_shared/src/shared/project_id.rs`). La clé d’un enregistrement `project` est
  l’identifiant même du projet, pour tout projet. Une clé compte de 1 à 200 caractères parmi les lettres, les chiffres
  et `~_.:-` (`src/work.rs`, `valid_key`).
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

Une ligne de `areas` garde pour de bon les rues d’un lieu (`src/area.rs`, `src/db/area.rs`), de sorte qu’un projet
garde les rues à partir desquelles il a été fait quand les données sont actualisées. Une ligne correspond à une
position dans les données d’une date, et la première conservée pour elles reste : ensuite, seuls `tile` et `importer`
changent, et seulement pour une version plus récente de l’importateur. Aucune ligne ne dit qui a demandé le lieu.

## Les flux de transport en commun

Avec une `TRANSITLAND_API_KEY`, le travailleur récupère les flux GTFS du Québec chaque lundi à 4 h (America/Toronto),
dans le flux de travail `TransitRefreshWorkflow` (`crates/cityloom_worker/src/transit.rs`; sa planification est
`transit-refresh`, voir [Tâches de fond](./runtime.md#tâches-de-fond); un déploiement ne lance aucun passage). La
récupération est dans `cityloom_transitmodel_builder`, et ce qui est conservé est décrit par `cityloom_transitmodel`,
toutes deux dans `crates/transit/`. Pour chacun des flux du `transit_feeds.json` du premier, il fait un appel à l’API
REST de Transitland pour obtenir la dernière version, et ne télécharge le fichier à l’adresse même de l’agence que si le
`sha1` de cette version n’est pas déjà conservé. Un flux qui échoue après trois essais garde la version précédente et
l’échec est journalisé; les autres continuent. Après chaque passage, les versions récupérées il y a plus de 24 mois sont
supprimées (`src/db/transit.rs`, `purge`), sauf la plus récente de chaque flux. Sans la clé, le travailleur journalise
que les données de transport en commun sont désactivées.

## Liens de partage

Un lien de partage porte un jeton : 32 octets aléatoires en base64url. Le serveur ne conserve jamais le jeton et ne le
journalise jamais. Une ligne de `shares` garde :

- `lookup`, l’empreinte du jeton par laquelle la ligne est retrouvée (`src/share.rs`, `Token::lookup`);
- `body`, l’instantané tel que le navigateur l’a envoyé, scellé sous une clé tirée du jeton (`Token::body_key`, un
  HMAC-SHA256 dont la clé est le jeton). Sans le lien, la base de données et les clés du serveur ensemble n’ouvrent
  rien;
- le compte qui l’a créé, le moment de sa création, celui de son expiration, et s’il a été supprimé.

Un partage prend fin 90 jours après sa création (`RETENTION_DAYS`), ou plus tôt quand la personne qui l’a créé le
supprime. Supprimer un partage encore actif retire son contenu et met `deleted` à vrai. Supprimer un partage expiré
retire son contenu et le laisse expiré. Dans les deux cas, la ligne reste comme marqueur, de sorte que le lien dit que
le partage a expiré ou a été supprimé, et non qu’il n’a jamais existé.

Une purge s’exécute à chaque démarrage du travailleur, puis une fois par jour (la planification `share-purge`, voir
[Tâches de fond](./runtime.md#tâches-de-fond); `src/db/share.rs`, `purge`). Elle retire le contenu de chaque partage
expiré et supprime chaque marqueur 365 jours après son expiration (`MARKER_DAYS`). La lecture d’un partage expiré retire
son contenu aussitôt.

Un compte a au plus 50 partages actifs (`MAX_LIVE_SHARES`), comptés sur `shares_live`, et crée au plus 100 partages en
24 heures (`MAX_SHARES_PER_DAY`), les partages supprimés compris, comptés sur `shares_user_created`. Les deux sont
comptés pendant que la ligne du compte est verrouillée, sur des index que les marqueurs ne font pas grossir.

## Supprimer un compte et désactiver le stockage

**Supprimer un compte** supprime sa ligne de `users` (`src/db.rs`, `delete_user`). Les clés étrangères retirent le
reste aussitôt : chaque ligne de `identities`, `sessions`, `work` et `shares` du compte, les marqueurs de ses partages
compris. Un lien vers l’un de ses partages répond alors `404 not-found`, comme un lien qui n’a jamais existé. Les
lignes de `areas` et de `transit_feed_versions` restent : elles ne sont à aucun compte.

**Désactiver le stockage sur le serveur** (`set_storage`, dans une seule transaction) enregistre le choix, supprime
chaque ligne de `work` du compte et remet `work_rev` et `work_floor` à 0. Le compte, ses identités, ses sessions et ses
partages restent. Activer de nouveau le stockage donne au compte une nouvelle `work_epoch`; le choisir quand il est déjà
activé ne change rien. `DELETE /api/work` (`src/db/work.rs`, `clear`) supprime aussi chaque ligne de `work` et remet les
compteurs à 0, avec une nouvelle `work_epoch`; l’application ne l’appelle jamais.

**Sauvegardes.** Les lignes supprimées restent dans les sauvegardes du serveur jusqu’à ce que ces sauvegardes expirent,
selon la période de conservation de Railway.
