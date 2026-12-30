---
title: Importation des rues
sidebar_label: Importation des rues
slug: /architecture/street-import
---

# Importation des rues

Cette page montre comment les données d’OpenStreetMap deviennent les rues qu’une personne modifie : d’abord qui demande
quoi à qui, puis ce que l’importateur fait des données. [Fonctionnement de CityLoom](./runtime.md) décrit les fichiers,
les réglages et le déploiement qui l’entourent. L’importateur est `importer/` dans
`crates/streets/cityloom_streetmodel_builder/src/`.

## Qui demande quoi à qui

Le même importateur (`import_with_routes`) s’exécute à deux endroits, et jamais dans le navigateur. Les rues d’une ville
préparée sont importées à l’avance et découpées en tuiles; celles d’une autre ville sont importées par le serveur la
première fois que quelqu’un y ouvre un lieu, puis conservées.

```mermaid
sequenceDiagram
  actor dev as Développeur ou tâche de déploiement
  participant builder as cityloom_streetmodel_builder
  participant osmium as osmium-tool
  participant importer as Importateur (import_with_routes)
  participant server as cityloom_api
  participant db as Postgres (areas)
  participant loader as Page (Loader)
  participant city as Page (CityStore)
  participant streets as Carte des rues

  rect rgba(128, 128, 128, 0.12)
    Note over dev,server: À l’avance, une ville
    dev->>builder: just prepare <ville>
    builder->>builder: télécharger l’extrait, sauf s’il est déjà là
    builder->>osmium: garder la région, ses routes et ses pistes
    osmium-->>builder: les routes de la région
    builder->>importer: les routes de toute la région
    importer-->>builder: un réseau et son cadre
    builder->>builder: découper en tuiles, écrire index.json, empaqueter
    builder-->>server: archive de zone, déballée au démarrage
  end

  rect rgba(128, 128, 128, 0.12)
    Note over dev,server: À l’avance, les autres villes d’une région
    dev->>builder: just places <région>
    builder->>osmium: garder les routes autour de chaque lieu
    osmium-->>builder: un fichier de routes par lieu
    builder-->>server: places.json et les fichiers, pas encore importés
  end

  rect rgba(128, 128, 128, 0.12)
    Note over server,city: À l’ouverture d’une page
    alt le lieu porte la date de ses données (autre ville)
      loader->>server: POST /api/area {lat, lon, data}
      server->>db: chercher le lieu
      alt conservé, fait par cet importateur
        db-->>server: la tuile conservée
      else conservé, fait par un importateur plus ancien
        db-->>server: les routes conservées
        server->>importer: les routes conservées
        importer-->>server: réseau et cadre
        server->>db: refaire la tuile
      else pas conservé
        db-->>server: rien
        server->>importer: le fichier de routes du lieu
        importer-->>server: réseau et cadre
        server->>db: conserver les routes et la tuile
      end
      server-->>loader: une tuile, Area-Checksum
    else sans date (ville préparée)
      loader->>server: GET index.json, puis chaque tuile que touche le lieu
      server-->>loader: les tuiles
      loader->>loader: absorb réunit les tuiles en un réseau
    end
    loader->>loader: clip_to découpe le cadre du lieu
    loader->>city: keep_network_from
    city->>streets: Layout::from_network demande la disposition des rues
    streets-->>city: rues et connexions
    city->>city: vérifier les priorités aux jonctions
    city->>city: City::load_on applique les modifications de la personne
  end
```

- Quand le navigateur a déjà les rues du lieu, faites par cet importateur à partir des mêmes données, la page ne demande
  rien de plus que l’index et passe directement à la disposition des rues et à l’application des modifications.
- Deux personnes qui demandent en même temps le même nouveau lieu attendent une seule importation. Le serveur exécute
  deux importations à la fois.
- Si un lieu conservé ne peut pas être refait, le serveur répond avec l’ancienne tuile. Les autres échecs de la page sont
  dans [Fonctionnement de CityLoom](./runtime.md#ouverture-dune-page).

## Ce que fait l’importateur

`import_with_routes`, dans `importer/mod.rs`, exécute ces étapes dans cet ordre. Chaque groupe est une partie du code, nommée
avec lui.

```mermaid
flowchart TD
  start((Début)) --> read[Lire le fichier OpenStreetMap]
  read --> bounds{Entier, et situé quelque part?}
  bounds -- non --> failed(((Erreur)))
  bounds -- oui --> country["Trouver le pays, pour le côté où l’on conduit"]

  subgraph ways ["Préparer les chemins : prepare_ways"]
    keep["Garder les attributs de chaque chemin tels qu’ils ont été lus"] --> tracks[Donner à chaque piste cyclable séparée sa route et son côté]
    tracks --> explicit[Écrire les trottoirs et bandes cyclables que les attributs sous-entendent]
  end

  subgraph graph_ ["Construire le graphe des rues : graph/"]
    cut["Couper les chemins en routes là où ils se rencontrent,<br/>et lire les voies de chaque route"] --> signals[Placer les feux de circulation]
    signals --> layout["Raccourcir les routes à leurs jonctions<br/>et placer chaque jonction"]
    layout --> carry[Reporter les feux aux jonctions qu’ils servent]
    carry --> fold1[Replier les routes dont les jonctions ne laissent rien]
    fold1 --> join[Joindre deux routes qui sont une seule rue]
    join --> fold2["Replier de nouveau, car joindre peut ne rien laisser d’une route"]
  end

  subgraph network ["Faire le réseau : convert, merge.rs, blocks.rs"]
    named{La route a-t-elle un nom?}
    named -- non --> dropped[La laisser de côté]
    named -- oui --> convert["En faire une route du réseau :<br/>voies, vitesse, heures des autobus, pistes"]
    dropped --> pairs
    convert --> pairs{Deux côtés d’une même rue à chaussées séparées?}
    pairs -- oui --> merge[Les fusionner en une route avec un terre-plein]
    pairs -- non --> blocks
    merge --> blocks["Joindre les morceaux d’un îlot en une route,<br/>chaque morceau une zone"]
  end

  subgraph finish ["Terminer, sur les routes qui restent"]
    signs[Lire les panneaux d’arrêt et de cédez le passage] --> routes[Garder les trajets d’autobus sur leurs rues et jonctions]
    routes --> lanes[Disposer les voies de chaque route]
    lanes --> corridors[Trouver les corridors]
    corridors --> used[Ne garder que les chemins dont les routes sont faites]
  end

  country --> keep
  explicit --> cut
  fold2 --> named
  blocks --> signs
  used --> stop(((Réseau et cadre)))
```

- `osm.rs`, à côté de `importer/`, lit le fichier, XML ou PBF. Un fichier endommagé, ou sans limites ni nœuds qui disent où
  il se trouve, arrête l’importation avec une erreur. Seul un fichier PBF coupé exactement entre deux de ses blocs passe pour entier.
- Les trajets d’autobus (`importer/routes.rs`) sont lus des relations du fichier quand les routes sont définitives.
- Le pays est celui qui contient le coin sud-ouest des données (`importer/country.rs`).
- Les deux questions du groupe du réseau sont posées pour chaque route; chaque étape parcourt tout le réseau avant la
  suivante.
- Le dernier groupe vient après la fusion parce qu’elle change les routes qui existent et les voies qu’elles ont.
- Augmentez `IMPORTER_VERSION` quand un changement à l’une de ces étapes change le réseau fait à partir des mêmes
  données : les lieux conservés sont alors importés de nouveau ([les versions](./data-model-streets-junctions.md)).
