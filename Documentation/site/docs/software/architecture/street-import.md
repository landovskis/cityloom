---
title: Importing the streets
sidebar_label: Importing the streets
slug: /architecture/street-import
---

# Importing the streets

This page shows how OpenStreetMap data becomes the streets a person edits: first who asks whom, then what the importer
does with the data. [How CityLoom runs](./runtime.md) has the files, the settings and the deployment around it. The
importer is `importer/` in `crates/streets/cityloom_streetmodel_builder/src/`.

## Who asks whom

The same importer (`import_with_routes`) runs in two places, and never in the browser. A city's streets are imported ahead of
time and cut into tiles; a town's are imported by the server the first time someone opens a place in it, then kept.

```mermaid
sequenceDiagram
  actor dev as Developer or deploy job
  participant builder as cityloom_streetmodel_builder
  participant osmium as osmium-tool
  participant importer as Importer (import_with_routes)
  participant server as cityloom_api
  participant db as Postgres (areas)
  participant loader as Page (Loader)
  participant city as Page (CityStore)
  participant streets as Streets map

  rect rgba(128, 128, 128, 0.12)
    Note over dev,server: Ahead of time, a city
    dev->>builder: just prepare <city>
    builder->>builder: download the extract, unless it is kept
    builder->>osmium: keep the area, its highways and tracks
    osmium-->>builder: the area's roads
    builder->>importer: the roads of the whole area
    importer-->>builder: one network and its frame
    builder->>builder: cut into tiles, write index.json, pack
    builder-->>server: area archive, unpacked at start-up
  end

  rect rgba(128, 128, 128, 0.12)
    Note over dev,server: Ahead of time, the towns of a region
    dev->>builder: just places <region>
    builder->>osmium: keep the roads round each place
    osmium-->>builder: one file of roads per place
    builder-->>server: places.json and the files, not imported yet
  end

  rect rgba(128, 128, 128, 0.12)
    Note over server,city: When a page opens
    alt the area has a data date (a town)
      loader->>server: POST /api/area {lat, lon, data}
      server->>db: find the area
      alt kept, made by this importer
        db-->>server: the kept tile
      else kept, made by an older importer
        db-->>server: the kept roads
        server->>importer: the kept roads
        importer-->>server: network and frame
        server->>db: remake the tile
      else not kept
        db-->>server: nothing
        server->>importer: the place's file of roads
        importer-->>server: network and frame
        server->>db: keep the roads and the tile
      end
      server-->>loader: one tile, Area-Checksum
    else no date (a prepared city)
      loader->>server: GET index.json, then each tile the place reaches
      server-->>loader: the tiles
      loader->>loader: absorb the tiles into one network
    end
    loader->>loader: clip_to the place's box
    loader->>city: keep_network_from
    city->>streets: Layout::from_network asks for the street layout
    streets-->>city: streets and connections
    city->>city: check junction priorities
    city->>city: City::load_on applies the person's edits
  end
```

- When the browser already holds the area's streets, made by this importer from the same data, the page asks for nothing
  more than the index, and goes straight to laying out the streets and applying the edits.
- Two people who ask for the same new area at once wait for one import. The server runs two imports at a time.
- If a kept area cannot be remade, the server answers with the older tile. The page's other failures are on
  [How CityLoom runs](./runtime.md#a-page-opening).

## What the importer does

`import_with_routes` in `importer/mod.rs` runs these steps in this order. Each group is a part of the code, named with it.

```mermaid
flowchart TD
  start((Start)) --> read[Read the OpenStreetMap file]
  read --> bounds{Whole, and of a place?}
  bounds -- no --> failed(((Error)))
  bounds -- yes --> country["Find the country, for the side people drive on"]

  subgraph ways ["Prepare the ways: prepare_ways"]
    keep["Keep every way's tags as they were read"] --> tracks[Give each separate bike track its road and side]
    tracks --> explicit[Write out the sidewalks and bike lanes the tags imply]
  end

  subgraph graph_ ["Build the street graph: graph/"]
    cut["Cut the ways into roads where they meet,<br/>and read each road's lanes"] --> signals[Place the traffic signals]
    signals --> layout["Cut the roads back at their junctions<br/>and place each junction"]
    layout --> carry[Carry signals to the junctions they serve]
    carry --> fold1[Fold roads their junctions leave nothing of]
    fold1 --> join[Join two roads that are one street]
    join --> fold2["Fold again, as joining can leave nothing of a road"]
  end

  subgraph network ["Make the network: convert, merge.rs, blocks.rs"]
    named{Has the road a name?}
    named -- no --> dropped[Leave it out]
    named -- yes --> convert["Turn it into a road of the network:<br/>lanes, speed, bus hours, tracks"]
    dropped --> pairs
    convert --> pairs{Two sides of one divided street?}
    pairs -- yes --> merge[Merge them into one road with a median]
    pairs -- no --> blocks
    merge --> blocks["Join the pieces of a block into one road,<br/>each piece a zone"]
  end

  subgraph finish ["Finish, on the roads that are left"]
    signs[Read the stop and yield signs] --> routes[Keep the bus routes on their streets and junctions]
    routes --> lanes[Lay out each road's lanes]
    lanes --> corridors[Find the corridors]
    corridors --> used[Keep only the ways the roads were made from]
  end

  country --> keep
  explicit --> cut
  fold2 --> named
  blocks --> signs
  used --> stop(((Network and frame)))
```

- `osm.rs`, beside `importer/`, reads the file, XML or PBF. A damaged file, or one with neither a box nor nodes to say where
  it is, stops the import with an error. Only a PBF file cut exactly between two of its blocks passes for a whole one.
- The bus routes (`importer/routes.rs`) are read from the relations of the file once the roads are as they stay.
- The country is the one that holds the south-west corner of the data (`importer/country.rs`).
- The two questions in the network group are asked of every road; each step runs over the whole network before the next.
- The last group comes after merging because merging changes which roads there are and which lanes they have.
- Raise `IMPORTER_VERSION` when a change to any of these steps changes the network made from the same data: kept areas are
  then imported again ([the versions](./data-model-streets-junctions.md)).
