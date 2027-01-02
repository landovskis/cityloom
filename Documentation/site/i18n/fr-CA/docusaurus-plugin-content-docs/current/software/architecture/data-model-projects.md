---
title: "Modèle de données : les projets et ce que garde le navigateur"
sidebar_label: "Modèle de données : projets"
slug: /architecture/data-model-projects
---

# Modèle de données : les projets et ce que garde le navigateur

Cette page dit de quoi un projet est fait dans le navigateur, et ce que contient chaque clé du stockage du navigateur.
Un chemin qui commence par le dossier d’une tranche (`street/…`) est dans la caisse de cette
tranche, `crates/…/cityloom_<tranche>/src/<tranche>/`; les modules utilitaires sont dans `crates/util/`; `lib.rs`,
les gardes et `across/` sont dans `crates/editor/cityloom_editor/src/`. L’éditeur n’atteint le stockage du
navigateur que par le port `Storage` (`crates/util/cityloom_util_ports_model/src/ports.rs`), dont le côté navigateur est le `localStorage` de la page
(`crates/util/cityloom_util_browser/src/platform.rs`).

## Un projet et ce qui lui appartient

Un projet est un conteneur nommé du travail de la personne, lié à un lieu. Son enregistrement se trouve dans la liste
des projets, `cityloom-projects`. Son travail se trouve dans des documents qui lui sont propres. Les autres clés sont
celles de la personne et sont communes à tous les projets.

```mermaid
flowchart LR
  subgraph list ["cityloom-projects"]
    record["L’enregistrement d’un projet : id, name, area"]
  end
  subgraph own ["Les documents du projet, chacun sous clé@id"]
    edits["cityloom-edits : rues indexées par voies et nœuds OSM, jonctions par nœud OSM"]
    rules["cityloom-restrictions : règles de zone"]
    area["cityloom-area"]
    milestones["cityloom-milestones"]
    presentation["cityloom-presentation"]
    shares["cityloom-shares : liens de partage"]
    profile["cityloom-project-standards : le profil selon lequel il est vérifié"]
  end
  standards["cityloom-standards : les profils de normes du navigateur"]
  subgraph copies ["cityloom-shared-copies"]
    copy["Une copie d’un aménagement partagé"]
  end
  copydocs["Les documents de la copie, chacun sous clé@id de la copie"]
  sync["cityloom-sync"]
  record -- son travail --> own
  profile -. un profil à soi copié de .-> standards
  own -. un projet d’avant CLM-113 lit .-> standards
  copy -- son travail --> copydocs
  sync -. entrées par clé de transmission .-> record
  sync -. entrées par clé de transmission .-> own
```

Les clés propres à un projet sont celles de `SCOPED_KEYS` (`crates/util/cityloom_util_ports_model/src/scoped.rs`) : `cityloom-edits`,
`cityloom-restrictions`, `cityloom-area`, `cityloom-milestones`, `cityloom-presentation`, `cityloom-shares`, `cityloom-project-standards`, et les
copies endommagées des documents des modifications, des règles, des jalons, de la présentation et du profil. `ScopedStorage` garde chacune sous la forme `<key>@<id>`, où
`<id>` est l’identifiant du projet. Toute autre clé est celle de la personne et est commune à tous les projets.
L’identifiant du premier projet est `first`, et il est traité comme tout autre : ses modifications sont
`cityloom-edits@first`. Les autres projets ont pour identifiant `p-` et 12 chiffres hexadécimaux, ou `p<n>` là où le
stockage n’a pas de hasard. `ProjectStore` (`project/store.rs`) prend le stockage racine, jamais celui d’un projet : la
liste n’appartient à aucun projet. `project::store::records` lit les rues, les jonctions, les règles, les jalons, la
présentation et le lieu d’un projet dans ses documents, et la suppression d’un projet vide chacun de ses documents de `SCOPED_KEYS` et
marque ses enregistrements comme supprimés. Quand le lieu du projet porte une date, et qu’aucun autre projet de la liste
ni aucune copie d’un aménagement partagé n’a ce lieu à cette date, les rues conservées pour lui (`cityloom-network:`,
`cityloom-checksum:`, `cityloom-context:` et `cityloom-transit:`) sont aussi vidées : le serveur les redonne. Celles d’un lieu sans date
restent.

Le champ `area` d’un enregistrement est une requête de lieu : `area=<lat>,<lon>&name=<name>`, puis
`&data=<YYYY-MM-DD>` quand le lieu du projet a ses propres rues, ce qui est le cas d’une ville de la liste du serveur
hors des tuiles d’une ville préparée. La date, et rien d’autre, fait que les pages demandent les rues au serveur
([comment il fonctionne](runtime.md#ouverture-dune-page)); un lieu sans date est lu des tuiles préparées de sa ville. Il
est fixé avec le lieu, sauf la date quand la personne prend les rues actuelles.

Une copie d’un aménagement partagé est inscrite dans `cityloom-shared-copies` et garde ses documents sous
`<key>@<copy id>`, comme un projet. Son identifiant est `s-` et 12 chiffres hexadécimaux, ou `s<n>`, jamais celui d’un
projet. Elle n’est pas un des projets de la personne : la page d’accueil, la synchronisation et le déplacement du
travail d’avant les projets ne la voient jamais, et rien d’elle n’est marqué ni envoyé.

En route vers le serveur, un enregistrement voyage sous une clé de transmission (`crates/util/cityloom_util_ports_model/src/project_id.rs`). Les
enregistrements du premier projet gardent leurs clés nues, et ceux de tout autre projet partent sous la forme
`<project>:<key>`. `split_key` lit une clé sans préfixe de projet comme une clé du premier projet.
`sync::model::mark_all` compose la clé de transmission à partir du projet du stockage qui marque (`Storage::project`).

Une page qui montre un projet en lecture seule (`view=1` dans son adresse, ou une copie d’un aménagement partagé) a un
stockage fait par `ScopedStorage::only_to_read`. Elle n’écrit aucun des documents de `SCOPED_KEYS`, ni aucune clé de
`DESIGN_KEYS` : `cityloom-sync`, `cityloom-projects`, leurs copies endommagées, et `cityloom-shared-copies`. Elle garde
quand même les caches et les préférences de la personne, comme les routes d’un lieu, l’objectif, la langue et le thème.

## Toutes les clés que garde le navigateur

Toutes les clés `cityloom-*` que l’éditeur lit ou écrit. « Propre au projet » veut dire que la clé est gardée sous la
forme `<key>@<id>`. « Synchronisée » nomme le genre d’enregistrement que la synchronisation envoie pour une personne qui
stocke son travail sur le serveur. Une version est le champ `version` du document.

| Clé                            | Contenu                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       | Propre au projet | Synchronisée                                                                                    | Dans l’archive de conception                                                  | Version du format                                              | Copie endommagée                                                            |
| ------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------- | ----------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------- | -------------------------------------------------------------- | --------------------------------------------------------------------------- |
| `cityloom-projects`            | Les projets de la personne, dans l’ordre de création : `{"version":1,"projects":[…]}`. L’enregistrement d’un projet est `{id, name, area, created_at, placeholder}`, sans `placeholder` quand il est faux (`project/store.rs`, `project/model.rs`).                                                                                                                                                                                                                                                                                                                                                                                                                                                           | Non              | Oui, genre `project`, indexé par l’identifiant du projet; un projet provisoire n’est pas envoyé | Non                                                                           | 1                                                              | `cityloom-projects-damaged`, copiée par la prochaine modification acceptée  |
| `cityloom-project`             | L’identifiant du projet ouvert en dernier.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    | Non              | Non                                                                                             | Non                                                                           | Aucune                                                         | Aucune                                                                      |
| `cityloom-getting`             | Les identifiants des projets dont cet appareil attend encore les rues, un tableau JSON (`project/getting.rs`) : un projet créé ici dans une ville, jusqu’à ce que ses rues soient conservées, et un projet dont la page de carte a constaté que les données ne sont plus là. Un cache de cet appareil; illisible, il est lu comme vide. Un onglet en demande un à la fois; chaque onglet de l’accueil ouvert demande les siens.                                                                                                                                                                                                                                                                               | Non              | Non                                                                                             | Non                                                                           | Aucune                                                         | Aucune                                                                      |
| `cityloom-edits`               | Les modifications de rues et de jonctions : `{version, streets, junctions}`. L’enregistrement d’une rue est indexé `w<way>~<end>~<end>` (sa plus petite voie OSM, puis ses deux extrémités : `n<node>`, ou `x` et un mot de boussole pour une extrémité qui n’est pas un nœud); celui d’une jonction est indexé `n<node>` (son plus petit nœud OSM) (`city/edits.rs`).                                                                                                                                                                                                                                                                                                                                        | Oui              | Oui, genres `street` et `junction`                                                              | Oui, sous `edits`                                                             | Écrite de 5 à 28, selon ce que le contenu exige; lue de 4 à 28 | `cityloom-edits-damaged`, copiée avant la première écriture                 |
| `cityloom-restrictions`        | Les règles de zone : `{version, next_id, restrictions}`, chaque règle sous son identifiant, `r<n>` ou `r-<hex>` (`restriction/store.rs`).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     | Oui              | Oui, genre `rule`                                                                               | Oui, sous `restrictions`                                                      | 1                                                              | `cityloom-restrictions-damaged`, copiée avant la première écriture          |
| `cityloom-area`                | Le lieu choisi, sous forme de requête de lieu. Une page ouvre le lieu que nomme l’enregistrement du projet, et celui-ci seulement là où l’enregistrement n’en nomme aucun (`city/store.rs`).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  | Oui              | Oui, genre `area`, clé `current`                                                                | Non; les champs `area` et `source` de l’archive disent de quel lieu il s’agit | Aucune                                                         | Aucune                                                                      |
| `cityloom-milestones`          | Les jalons du projet : `{"version":1,"milestones":{…}}`, chaque enregistrement un en-tête et son instantané, sous son identifiant, `m-<hex>` ou `m<n>` (`timeline/store.rs`).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 | Oui              | Oui, genre `milestone`                                                                          | Non : un jalon est de l’histoire, pas du travail                              | 1                                                              | `cityloom-milestones-damaged`, copiée avant la première écriture            |
| `cityloom-presentation`        | La présentation du projet : `{"version":1, language, title, presenter, closing, after, steps}`, chaque étape `{place, title, line, photos}`, où `place` est la clé de la rue ou de la jonction (`presentation/store.rs`, `presentation/model.rs`).                                                                                                                                                                                                                                                                                                                                                                                                                                                            | Oui              | Oui, genre `presentation`, clé `current`                                                        | Oui, sous `presentation`                                                      | 1                                                              | `cityloom-presentation-damaged`, copiée avant la première écriture          |
| `cityloom-project-standards`   | Le profil de normes selon lequel le projet est vérifié (CLM-113) : `{"version":1,"profile":…}`, `"builtin"`, `{"shipped": id}` ou une copie d’un profil à soi `{"own": {uid, name, standards, source}}`, `source` nommant le navigateur et le profil d’où elle vient (`standards/per_project.rs`). Aucun pour un projet créé avant CLM-113, qui suit le choix de `cityloom-standards` jusqu’à ce qu’un profil soit choisi; un nouveau projet au Québec commence sur `qc-mtq`.                                                                                                                                                                                                                                 | Oui              | Oui, genre `standards`, clé `current`                                                           | Oui, comme `standards`, sans `source` (et dans un lien de partage)            | 1 (2 si une copie fixe une valeur de jonction, 3 du réseau)    | `cityloom-project-standards-damaged`, copiée par le prochain choix accepté  |
| `cityloom-shares`              | Les liens de partage faits sur cet appareil pour le projet : `{"version":1,"shares":[…]}`, chacun `{token, created_at, expires_at}`, et `presentation: true` quand le partage en contient une (`share/store.rs`).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             | Oui              | Non : le serveur ne garde aucun jeton                                                           | Non                                                                           | 1                                                              | Aucune                                                                      |
| `cityloom-shared-copies`       | Les copies d’aménagements partagés que ce navigateur a ouvertes, la plus ancienne d’abord : `{"version":1,"copies":[…]}`, chacune `{id, token, name, area, opened_at}`. Au plus 10 copies, et 2 Mio de leurs documents en tout (`project/copies.rs`).                                                                                                                                                                                                                                                                                                                                                                                                                                                         | Non              | Non                                                                                             | Non                                                                           | 1                                                              | Aucune                                                                      |
| `cityloom-sync`                | Les enregistrements qui attendent d’être envoyés, et la révision jusqu’à laquelle on a tiré : `{version, user, epoch, rev, kinds, records, bases, sent}`, chaque entrée nommée `<kind>/<wire key>`, celle d’une photo `picture/<wire key>` (`sync/model.rs`); `kinds` (CLM-113) dit de quelles sortes d’enregistrements la révision tient compte, et un document en deçà de celles de cette version tire tout une fois; `bases` contient une marque de chaque aménagement des rues et des jonctions, et de chaque champ des présentations, synchronisés en dernier, par laquelle une fusion sait quel appareil a modifié quoi, et `sent`, celles des versions envoyées auxquelles le serveur n’a pas répondu. | Non              | Non : c’est l’état propre de la synchronisation                                                 | Non                                                                           | 1                                                              | `cityloom-sync-damaged`, copiée avant la première écriture                  |
| `cityloom-standards`           | Les profils de normes et celui qui est actif : `{version, active, next_id, profiles}`, chaque profil `{id, name, standards, uid?}` (`uid` seulement pour un profil ajouté depuis la copie d’un projet, dont ses copies gardent l’uid) (`standards/store.rs`). La bibliothèque de la personne, la même dans tous les projets; son `active` est le choix d’un projet d’avant CLM-113 qui ne garde aucun `cityloom-project-standards`.                                                                                                                                                                                                                                                                           | Non              | Non                                                                                             | Non                                                                           | 4 (lit 1 à 3)                                                  | `cityloom-standards-damaged`, copiée par la prochaine modification acceptée |
| `cityloom-network:<area key>`  | Le réseau de rues d’un lieu tel que l’importeur l’a fait, en JSON : un cache, un par lieu (`city/store.rs`). `<area key>` est la position du lieu (`45.5261,-73.5978`), suivie de `/<date>` quand le lieu porte la date de ses données (`48.4489,-68.5240/2026-04-23`), pour que deux dates d’un même lieu soient conservées à part; les clés de la somme de contrôle et du contexte sont formées de la même façon.                                                                                                                                                                                                                                                                                           | Non              | Non                                                                                             | Non                                                                           | Aucune                                                         | Aucune                                                                      |
| `cityloom-checksum:<area key>` | La somme de contrôle de la tuile dont le réseau du lieu a été découpé, avec la version de l’importeur (`+i<N>`); pour un lieu avec une date, l’`Area-Checksum` du serveur, `<date>+i<N>`. Une tuile ou un importeur qui a changé fait relire le lieu (`city/store.rs`).                                                                                                                                                                                                                                                                                                                                                                                                                                       | Non              | Non                                                                                             | Non; une exportation la lit dans `source.tile_checksum`                       | Aucune                                                         | Aucune                                                                      |
| `cityloom-context:<area key>`  | Les rues autour d’un lieu, hors de son cadre, que la carte dessine en contexte : `{checksum, lines}`, chaque ligne des points `[lon, lat]` à six décimales, avec la somme de contrôle des rues dont elles ont été faites; un cache, un par lieu, lu seulement tant que cette somme est celle du réseau conservé (`city/store.rs`).                                                                                                                                                                                                                                                                                                                                                                            | Non              | Non                                                                                             | Non                                                                           | Aucune                                                         | Aucune                                                                      |
| `cityloom-transit:<area key>`  | Les données de transport en commun d’un lieu, tirées de la dernière réponse du serveur pour les seules rues et jonctions du lieu et de ses abords : `{stamp, facts}`, `stamp` étant ce que la demande suivante nomme `have`; un cache, un par lieu, retiré quand le serveur dit n’en avoir aucune (`transit/store.rs`; la clé est dans `crates/util/cityloom_util_ports_model/src/keys.rs`).                                                                                                                                                                                                                                                                                                                  | Non              | Non                                                                                             | Non                                                                           | Aucune                                                         | Aucune                                                                      |
| `cityloom-region`              | La région choisie dans le menu des réglages, dont les rues partagent les règles : pour l’instant, le côté où la circulation se tient (`city/store.rs`, `shell/vm.rs`).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        | Non              | Non                                                                                             | Non                                                                           | Aucune                                                         | Aucune                                                                      |
| `cityloom-lang`                | La langue, `en` ou `fr-CA` (`crates/util/cityloom_util_text_model/src/i18n.rs`, `shell/vm.rs`).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               | Non              | Non                                                                                             | Non                                                                           | Aucune                                                         | Aucune                                                                      |
| `cityloom-theme`               | Le thème, `light` ou `dark` (`shell/vm.rs`).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  | Non              | Non                                                                                             | Non                                                                           | Aucune                                                         | Aucune                                                                      |
| `cityloom-inspector`           | Si le panneau des détails est `open` ou `closed` (`shell/vm.rs`).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             | Non              | Non                                                                                             | Non                                                                           | Aucune                                                         | Aucune                                                                      |
| `cityloom-notes`               | Si le panneau des notes est `open` ou `closed` (`shell/vm.rs`).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               | Non              | Non                                                                                             | Non                                                                           | Aucune                                                         | Aucune                                                                      |
| `cityloom-notes-tab`           | L’onglet des notes affiché en dernier (`shell/vm.rs`).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        | Non              | Non                                                                                             | Non                                                                           | Aucune                                                         | Aucune                                                                      |
| `cityloom-goal`                | L’objectif de planification choisi sur la carte et les pages de la rue et de la jonction, vide s’il n’y en a aucun (`crates/util/cityloom_util_design/src/goals.rs`).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         | Non              | Non                                                                                             | Non                                                                           | Aucune                                                         | Aucune                                                                      |
| `cityloom-map-transit`         | La couche du transport en commun de la carte, affichée ou non, et sa plage horaire : `{on, period}`, `period` allant de 0, la pointe du matin en semaine, à 5, le dimanche. Toute autre valeur est lue comme masquée, dans la première plage (`map/vm/transit.rs`; la clé est dans `crates/util/cityloom_util_ports_model/src/keys.rs`).                                                                                                                                                                                                                                                                                                                                                                      | Non              | Non                                                                                             | Non                                                                           | Aucune                                                         | Aucune                                                                      |
| `cityloom-welcome`             | `seen` ou `show` : si la page de la rue affiche son accueil (`street/view/page.rs`).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          | Non              | Non                                                                                             | Non                                                                           | Aucune                                                         | Aucune                                                                      |

La langue est écrite par `ShellVm::set_locale` et lue par `i18n::detect`, par `web/boot.js` et par le script dans
l’en-tête de chaque page de l’application. Ce script lit aussi le thème et, sur les pages qui en ont, les panneaux et
l’accueil de la page de la rue, avant que le module se charge. Les préférences restent sur chaque appareil : la
synchronisation n’a aucun genre pour elles.

Une clé vit dans le stockage de session de l’onglet, et non dans celui du navigateur : `cityloom-handover`, ce qu’un
appui sur la barre des catégories apporte à la page de carte qu’il ouvre (le projet, les rues sélectionnées, le
changement choisi ou à l’examen, et l’annulation du dernier changement). La page ouverte la retire en la lisant
(`map/vm/handover.rs`).

Quelques noms ressemblent à des clés et n’en sont pas :

- `cityloom-design` est le `kind` d’une archive de conception (`archive/model.rs`).
- `cityloom-share` est le `kind` du format de partage (`share/model.rs`).
- `cityloom-standards` est aussi le `schema` d’un profil de normes exporté (`standards/store.rs`).
- L’`active` de `cityloom-standards` peut nommer un profil fourni avec CityLoom, comme `qc-mtq` (Québec, d’après le Tome I du MTQ; `standards/shipped.rs`) : seul son identifiant est gardé, et ses valeurs sont celles du code, si bien qu’une nouvelle version les change pour tout le monde. Une version qui ne connaît pas l’identifiant utilise les normes de base.
- `cityloom-junction-view` était écrite par des versions antérieures; cette version l’ignore.
- Les clés `cityloom-test-*` ne servent qu’aux tests.

## Les photos dans IndexedDB

Les photos d’une présentation sont trop volumineuses pour `localStorage`. Elles sont gardées dans la base IndexedDB du
navigateur, par le port `PhotoStore` (`crates/util/cityloom_util_ports_model/src/ports.rs`; son côté navigateur est `crates/util/cityloom_util_browser/src/platform.rs`) : base
`cityloom`, version 1, magasin d’objets `photos`. Chaque valeur est `{id, alt, mime, bytes}`, une image JPEG d’au plus
300 Ko avec sa description. Sa clé est `<projet>:<id de la photo>`, sous `first:` pour le premier projet et sous
`<id de la copie>:` pour une copie d’un aménagement partagé. La présentation ne nomme ses photos que par leur id. Le navigateur réencode l’image choisie, ce qui supprime ses données
EXIF, dont le lieu.

Une photo est retirée de ce magasin :

- quand la personne la retire, ou retire son lieu, et qu’aucun autre lieu ne la nomme. Quand le travail du navigateur
  est synchronisé, le panneau la masque aussitôt et le retrait est marqué pour la synchronisation, mais la photo reste
  dans ce magasin jusqu’à ce que le serveur ait le retrait : une présentation plus récente d’un autre appareil qui la
  nomme encore annule le retrait;
- quand le panneau Présentation est affiché et qu’aucun lieu ne la nomme, sauf si le serveur la détient : elle n’est
  alors retirée que de cet appareil;
- quand son projet est supprimé, sur cet appareil ou par la synchronisation;
- quand la synchronisation apporte son retrait, ou qu’une récupération complète ne l’énumère plus;
- quand l’importation d’une archive de conception remplace la présentation qui la nommait, ou est refusée après l’avoir
  enregistrée;
- pour une copie d’un aménagement partagé : à l’ouverture suivante d’un lien de partage, si aucune copie listée ne la
  garde;
- quand « Modifier une copie » ne peut pas donner sa présentation au nouveau projet.

Effacer les données du site les retire toutes. Un navigateur sans IndexedDB, comme certaines fenêtres privées, ne garde
aucune photo.

## Documents endommagés

Huit documents ont une copie endommagée : `cityloom-edits`, `cityloom-restrictions`, `cityloom-milestones`,
`cityloom-presentation`, `cityloom-project-standards`, `cityloom-projects`, `cityloom-sync` et `cityloom-standards`, chacune sous sa clé suivie de `-damaged`. Un document est
endommagé quand il ne peut pas être lu comme un document de sa version. Un document d’une version plus récente n’est
pas endommagé : il n’est ni lu ni écrasé.

Quand un document endommagé est sur le point d’être remplacé, son texte est d’abord copié sous sa clé `-damaged`. Les
documents des modifications, des règles, des jalons, de la présentation et de la synchronisation le copient avant leur première écriture.
La liste des projets, les profils de normes et le profil d’un projet ne le copient qu’une fois une modification acceptée : une modification
refusée ne copie rien. La copie n’est faite que là où aucune n’est déjà gardée : le premier dommage est celui qui vaut
d’être gardé, et un dommage ultérieur ne l’écrase pas. Là où la copie ne peut pas être gardée, l’écriture est refusée.
L’éditeur ne relit jamais une copie `-damaged` : elle est gardée pour une récupération à la main. Un nouveau document de
synchronisation qui en remplace un endommagé compte les enregistrements pour lesquels il n’a aucune entrée comme
modifiés à `stamp(0)`, de sorte que la copie sur le serveur l’emporte sur eux.

## Persistance

Une page ouverte depuis la carte modifie un lieu de la ville. Ses modifications sont réécrites par `CityStore`, avec un
délai antirebond de 250 ms, et enregistrées quand on quitte la page. Chaque projet garde ses modifications dans un
document à lui, `cityloom-edits@<project>` (`crates/util/cityloom_util_ports_model/src/scoped.rs`), dont les enregistrements sont indexés d’après ce dont
le lieu a été fait (identifiants de nœuds et de voies OpenStreetMap); une modification suit donc son lieu dans un
autre lieu de la ville qui le contient. En route vers le serveur, les enregistrements du premier projet gardent leurs
clés nues, et ceux de tout autre projet partent sous la forme `<project>:<key>`.

## L’archive de conception

La page Compte peut exporter le travail de conception d’un projet (celui ouvert en dernier) dans un seul fichier JSON,
et y importer un tel fichier. Le format est décrit dans `archive/model.rs`; il porte un `format_version` entier (1) et
un `kind` valant `cityloom-design`, la version de l’application, l’heure, ce sur quoi la conception a été faite (lieu,
somme de contrôle de la tuile, version de l’importeur), le document `cityloom-edits` (lu à partir de la version 4 et
écrit à la version que son contenu exige), le document `cityloom-restrictions` et, si le projet en a une, le document
`cityloom-presentation`, ainsi que le profil de normes du projet (`cityloom-project-standards`, un profil à soi sans
le `source` qui nomme son navigateur; absent pour un projet qui n’en garde aucun) et, dans un objet facultatif `photos` `{<id> : {alt, mime, data}}` (`data` en base64), les photos que la présentation nomme et que l’appareil a. Il ne contient ni les jalons du
projet, ni le document de synchronisation, ni rien du compte, ni la langue et le thème, ni les réseaux de rues
téléchargés. Le fichier se nomme `*.cityloom-design.json`, jamais un simple `.citymodel`, qui est l’archive de zone que
construit `cityloom_streetmodel_builder`.

Les champs `area` et `source` de l’archive disent sur quel lieu la conception a été faite (`CityStore::current_area`).
Ils sont là à titre d’information : une importation ne change jamais le lieu.

Une importation vérifie tout le fichier avant d’écrire quoi que ce soit. Un fichier qui n’est pas du JSON, qui n’est pas
une archive de conception CityLoom, qui est endommagé, qui dépasse 10 Mo, qui vient d’un format plus récent ou qui
contient des modifications ou des règles d’une version plus récente est refusé avec un message qui le dit et qui précise
que rien n’a été modifié. Les lieux absents de l’appareil sont ajoutés; un lieu présent qui diffère n’est remplacé que si
la personne choisit « Utiliser ceux de l’archive » pour cette importation; la présentation compte comme un de ces lieux.
Une présentation de l’archive que cette version ne peut pas conserver est ignorée, tout comme une photo à laquelle on
ne peut se fier (pas en base64, pas un JPEG, de plus de 300 Ko, ou dont la description dépasse 150 caractères). Une
importation écrit les photos avant la présentation, les retire si elle est refusée, et enlève de la présentation chaque
photo que le projet n’a pas alors, en disant combien, pour que la synchronisation n’attende jamais une photo qui ne peut
pas venir. Des modifications, des règles ou une
présentation de l’appareil qui sont endommagées ou d’une version plus récente n’arrêtent l’importation que si l’archive
contient des enregistrements de ce genre. Un profil différent de celui du projet, ou un profil pour un projet qui n’en
garde aucun et suit le choix du navigateur, fait l’objet de la même question, qui nomme les deux; le même choix le
règle. Les champs inconnus sont ignorés à la
lecture, et `notes` et `scenarios` sont des noms réservés que la version 1 n’écrit ni ne lit. Les enregistrements
importés sont marqués pour la synchronisation comme toute modification.

## Le travail d’avant les projets

Avant les projets, un navigateur gardait un seul ensemble de documents sous des clés nues : `cityloom-edits`,
`cityloom-restrictions`, `cityloom-area` et leurs copies endommagées. `project::migrate` les déplace dans le projet
`first`.

Le déplacement s’exécute là où `legacy_waiting` le dit : la liste des projets peut être lue et modifiée, elle ne
contient aucun projet sauf `first`, et un `cityloom-edits` ou un `cityloom-restrictions` nu n’est pas vide. Un lieu seul
ne déclenche rien. `move_legacy_work` l’exécute avant toute lecture sur les pages qui ne s’ouvrent dans aucun projet :
la page d’accueil, la page À propos, la page Compte, et la page de partage quand elle ouvre un lien. Il nomme le projet
avec le message `project-first-name` (Premier projet) dans la langue de la page, et l’ouvre là où aucun projet n’a été
ouvert avant.

Il procède dans cet ordre :

1. Chaque clé nue de `SCOPED_KEYS` qu’il trouve est écrite sous `<key>@first` et relue. Une écriture qui échoue ou qui
   se relit autrement est annulée, et le déplacement s’arrête là : le projet n’est pas inscrit et rien d’ancien n’est
   vidé, de sorte que la prochaine page qui l’exécute réessaie.
2. Le projet `first` est inscrit, créé à `stamp(0)`, dans le lieu qui était gardé s’il se lit et se trouve à Montréal
   (`area_moved`), sinon dans le lieu par défaut. Un lieu qui n’est pas déplacé reste où il était. Un vrai `first` déjà
   inscrit, qu’une synchronisation a apporté d’un appareil qui a déplacé son travail en premier, garde son
   enregistrement tel quel.
3. Les anciennes clés sont vidées. `Storage` n’a pas de suppression : une valeur vide se lit comme absente.

Un `first` que la synchronisation a déjà rempli, comme projet provisoire fait pour des enregistrements arrivés avant
celui du projet, est fusionné enregistrement par enregistrement. Un enregistrement d’avant les projets est ajouté là
où `first` ne l’a pas. Là où les deux l’ont et diffèrent, l’ancien ne l’emporte que là où le document de
synchronisation contient une entrée en attente pour lui; sinon celui de `first` reste. Un lieu déjà gardé sous `first`
est laissé tel quel. Un document de l’un ou l’autre côté qui est endommagé ou d’une version plus récente n’est jamais
écrasé : il arrête le déplacement, comme une écriture qui échoue. Une copie `-damaged` déjà gardée sous `first` reste,
et l’ancienne reste où elle était. Un enregistrement dont la clé ne reviendrait pas identique dans `first` (comme
`p-abc:w1`, qui voyagerait comme le `w1` du projet `p-abc`) est abandonné : il appartient à ce projet, sur le serveur.

Le déplacement ne touche pas au document de synchronisation pour les enregistrements qu’il déplace. Les
enregistrements du premier projet gardent leurs clés de transmission nues : le travail déjà sur le serveur est retrouvé
tel quel, et deux appareils qui déplacent leur travail chacun de leur côté font le même projet. Seul l’enregistrement
du projet lui-même reçoit une entrée, là où il n’en a aucune, comme modifié à `stamp(0)`, de sorte que tout
renommage fait ailleurs l’emporte sur lui.

Pendant que le déplacement attend, la synchronisation laisse de côté tous les enregistrements sauf ceux des projets
eux-mêmes (`sync::local::usable`) : leurs entrées nomment des clés nues, qui sont maintenant celles du premier projet,
et un enregistrement lu dans ses documents encore vides partirait comme une suppression. Après un déplacement qui n’a
pas abouti, `sync::local::legacy_hold` empêche un enregistrement en attente que les anciens documents contiennent
encore, et que ceux de `first` n’ont pas, de partir comme une suppression.
