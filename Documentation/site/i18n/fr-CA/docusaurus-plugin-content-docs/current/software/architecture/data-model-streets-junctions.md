---
title: "Modèle de données : rues et jonctions"
sidebar_label: "Modèle de données : rues et jonctions"
slug: /architecture/data-model-streets-junctions
---

# Modèle de données : rues et jonctions

Cette page dessine les données sur lesquelles travaille CityLoom : le réseau routier que fait l’importateur, ainsi que la
rue et la jonction telles que les éditeurs les conservent, avec leurs scénarios. Un chemin de l’éditeur qui commence
par le dossier d’une tranche (`street/…`) est dans la caisse de cette tranche, `crates/…/cityloom_<tranche>/src/<tranche>/`,
et les modules utilitaires dans `crates/util/`, comme dans la [vue d’ensemble](./index.md); ceux du réseau sont
sous
`crates/streets/cityloom_streetsmodel/src/`.

## Où se trouvent les types

Les types se trouvent dans `cityloom_streetsmodel` et dans les caisses de l’éditeur :

- `cityloom_streetsmodel` contient le réseau routier brut que produit l’importateur de `cityloom_streetmodel_builder` et que lit
  l’éditeur (`lib.rs`). Il contient aussi la rue telle que la ville la conserve (`street/`) et le catalogue que nomment
  ses éléments (`catalogue.rs`) : ce qu’OpenStreetMap peut dire d’une rue, sans les règles de l’éditeur pour la
  modifier.
- L’éditeur contient le reste. Il réexporte `Street`, `Segment` et les autres types de la rue depuis
  `cityloom_streetsmodel::street` (`street/model/mod.rs`) et ajoute ses règles, ses vérifications et ses clés de messages par
  des traits d’extension : `StreetExt`, `UseExt`, `StopKindExt`, `CalmingKindExt`, `CalmingExt`, `GreenKindExt`,
  `GreenExt` et `TreeSizeExt`. La jonction telle que l’éditeur la conserve (`State`, `Arm` et tout le reste sous
  `junction/model/`) n’appartient qu’à l’éditeur : `cityloom_streetsmodel` n’a que la `Junction` du réseau. Les
  enregistrements du document des modifications et leurs scénarios sont dans `city/` (`city/edits.rs`,
  `city/scenario.rs`).

Le réseau se tient entre l’importateur et l’éditeur pour que l’éditeur ne dépende pas de l’importateur.
La carte des rues (`street/model/map.rs`) lit chaque route du réseau comme une rue avec
`cityloom_streetsmodel::street::{class_of, pieces, refs}` (`street/from_road.rs`).

## Le réseau routier

Le réseau est ce que l’importateur fait d’OpenStreetMap, découpé en tuiles. L’éditeur récupère une `NetworkTile`, un
réseau avec son `Frame` (un cadre sur la Terre, en degrés), et y découpe un lieu (`place/loader.rs`). Les positions dans
le réseau sont en mètres (`f64`) depuis le coin sud-ouest des données : `x` vers l’est, `y` vers le nord.

```mermaid
erDiagram
  NetworkTile ||--|| Frame : "frame"
  NetworkTile ||--|| Network : "network"
  Network ||--o{ Junction : "junctions"
  Network ||--o{ Road : "roads"
  Network ||--o{ Corridor : "corridors (conservés seulement s’il y en a)"
  Network ||--o{ SourceWay : "ways (les chemins OSM lus, par ordre d’id)"
  Road ||--|| Edge : "edge"
  Edge }o--|| Junction : "from"
  Edge }o--|| Junction : "to"
  Road ||--|{ Zone : "zones (au moins une)"
  Zone ||--o{ Lane : "lanes (de gauche à droite)"
  Lane ||--o{ Window : "windows"
  Window ||--|| Hours : "hours"
  Corridor }o--|{ Road : "roads"
  Road ||--|| Provenance : "provenance"
  Junction ||--|| Provenance : "provenance"
  Provenance ||--|{ OsmRef : "refs"
  Frame {
    f64 south "degrés"
    f64 west
    f64 north
    f64 east
  }
  Network {
    bool left_hand "circulation à gauche"
  }
  Junction {
    u32 id "NodeId, pas un nœud OSM"
    Point position "mètres"
    bool junction "trois routes ou plus se rencontrent"
    Control control "None, Signs, Signals ou Priority"
  }
  Road {
    string name "jamais vide"
    RoadType road_type
    u32 against "positions dans sa provenance"
  }
  Edge {
    u32 id "RoadId, pas un chemin OSM"
    u32 from "NodeId"
    u32 to "NodeId"
  }
  Zone {
    f64 from "mètres le long de la route"
    u16 speed_kmh "facultatif, maxspeed d’OSM"
  }
  Lane {
    LaneKind kind
    Direction direction "Forward, Backward ou Both"
    f64 width_m
    BufferType buffer_type "facultatif"
    u32 ways "positions dans la provenance de la route"
    i64 tracks "id OSM d’une piste tracée à part"
  }
  Window {
    LaneKind kind "le type de la voie pendant ces heures"
  }
  Hours {
    string days "facultatif, comme Mo-Fr"
    i32 from_min "minutes après minuit"
    i32 to_min "0 est la fin de la journée"
  }
  Corridor {
    UserClass user
  }
  OsmRef {
    i64 id "un chemin ou un nœud"
    i32 version "facultatif"
  }
  SourceWay {
    i64 id "un chemin OSM"
    i32 version "facultatif"
    map tags "tels qu’OSM les a"
  }
```

- `Network` (`network.rs`) : si la circulation se fait à gauche, les jonctions, les routes, les corridors et les
  chemins OpenStreetMap dont ils ont été lus. Les corridors ne sont conservés que s’il y en a.
- `Junction` (`junction.rs`) : une jonction ou une extrémité de rue. `id` est un `NodeId`, son identifiant dans le
  graphe du réseau et non un nœud OpenStreetMap. `junction` est vrai là où trois routes ou plus se rencontrent, par
  opposition à une rue qui sort des données ou qui se termine. `control` vaut `None`, `Signs` (toutes les rues
  s’arrêtent), `Signals` ou `Priority`, qui énumère les routes (`RoadId`) sans panneau d’arrêt ni de cédez-le-passage.
- `Road` (`road.rs`) : une rue entre deux nœuds, faite d’un ou de plusieurs chemins OpenStreetMap. L’importateur laisse
  de côté une route sans nom. `road_type` vaut `Motorway`, `Highway`, `Arterial`, `Collector` ou `Local`, tiré de la
  valeur `highway` d’OSM par `RoadType::from_osm` (`road_type.rs`). `points` est l’axe de la route. `against` nomme,
  par leurs positions dans sa `provenance`, les chemins tracés à contresens de la route (de son extrémité `to` vers son
  extrémité `from`), dont les étiquettes `:left` et `:right` nomment l’autre côté de la route : l’importateur fait une
  seule route de chemins qui se rencontrent bout à bout, et la seconde chaussée d’une rue divisée va à contresens de la
  route qu’elles deviennent. Il est vide, et n’est pas écrit, pour la plupart des routes.
- `Edge` (`graph.rs`) : l’identifiant de la route, un `RoadId` qui n’est pas un chemin OpenStreetMap, et les nœuds
  qu’elle relie, du premier au dernier. `Network::nodes` et `Network::edges` donnent le graphe nu de `Node` et d’`Edge`.
- `Zone` (`zone.rs`) : un tronçon d’une route qui a une seule coupe transversale. `from` est en mètres le long de la
  route depuis son extrémité `from`, et `speed_kmh` est le `maxspeed` d’OSM, en km/h. Une route a au moins une zone, la
  première à 0 et chacune des suivantes plus loin que la précédente (`Road::is_zoned`).
- `Lane` (`lane.rs`) : les voies sont énumérées de gauche à droite, face à la direction qui va de l’extrémité `from` de
  la route à son extrémité `to`. `width_m` est en mètres. `windows` dit ce que la voie est d’autre à certaines heures.
  `ways` nomme les chemins de la route dont la voie a été lue, par leur position dans sa `provenance`; il est vide pour
  le terre-plein entre deux chaussées. `tracks` nomme, par id OSM, les chemins de la piste cyclable tracée à part de la
  route (`cycleway:<side>=separate`) que la voie est.
- `Window` et `Hours` (`hours.rs`) : pendant `hours`, la voie est du type `kind` de la fenêtre. Les heures sont en
  minutes après minuit, au quart d’heure; un `to_min` de 0 va jusqu’à la fin de la journée. `Hours::parse` refuse des
  heures qui se chevauchent ou qui passent minuit.
- `Corridor` (`corridor.rs`) : les routes qui servent une catégorie d’usagers (piétons, cyclistes, transport en commun
  ou conducteurs), reliées bout à bout. `Network::derive_corridors` les crée.
- `Provenance` (`provenance.rs`) : les objets OpenStreetMap dont une route ou une jonction a été faite. Chaque `OsmRef`
  est un chemin (`WayRef`) ou un nœud (`NodeRef`), avec son `id` OSM et la `version` qu’il avait quand les données ont
  été lues, lorsqu’elle est connue (`osm.rs`). Ceux d’une route sont des chemins, ceux d’une jonction des nœuds; la clé
  sous laquelle une modification est conservée en vient.
- `SourceWay` (`osm.rs`) : un chemin OpenStreetMap dont une route ou une piste cyclable a été lue, avec sa `version` et
  tous ses attributs tels qu’OpenStreetMap les a, avant que l’importateur en lise aucun autrement. Le réseau conserve
  une fois, par ordre d’id, chaque chemin que nomment ses routes et ses voies (`Network::keep_used_ways`), et une tuile
  ou un lieu découpé dans le réseau conserve ceux de ses propres routes (`Network::ways_for`). Un réseau conservé avant
  eux n’en a aucun.

## Trajets d’autobus

Les trajets d’autobus que cartographie OpenStreetMap sont des données de transport en commun; ils ne sont donc pas dans
le réseau : ils sont dans `cityloom_transitmodel` (`bus.rs`), à côté, selon les identifiants de ses routes et de ses
jonctions. Une tuile de l’archive d’une ville est un `TransitTile` : le `NetworkTile` avec ses trajets.

```mermaid
erDiagram
  TransitTile ||--|| NetworkTile : "frame et network"
  TransitTile ||--o| BusRoutes : "bus_routes (absent s’il n’y en a pas)"
  BusRoutes ||--o{ BusRoute : "routes"
  BusRoutes ||--o{ BusUse : "roads, par RoadId"
  BusRoutes }o--o{ BusRoute : "junctions, par NodeId"
  BusUse }o--|| BusRoute : "route"
  BusRoute {
    i64 id "une relation OSM"
    string ref "facultatif"
    string name "facultatif"
    string operator "facultatif"
    string to "facultatif, la destination"
    u32 missing "chemins sur aucune rue"
    u32 gaps "chemins non reliés au précédent"
  }
  BusUse {
    i64 route "id du BusRoute"
    Direction travel "facultatif"
  }
```

- Un trajet d’autobus est une relation OpenStreetMap (`type=route`, `route=bus`); chaque sens d’une ligne est donc
  habituellement un trajet à part. `ref`, `name` et `operator` viennent de sa relation maîtresse (« route master ») quand
  il n’en a pas.
- `roads` dit quels trajets passent sur chaque route et, seulement quand une relation du schéma actuel
  (`public_transport:version=2`) le dit et qu’aucune rue à sens unique ne montre que son ordre est faux, dans quel sens;
  `junctions` dit quels trajets traversent chaque jonction.
- `missing` compte les chemins du trajet qui ne sont sur aucune rue de la zone importée, et `gaps` le nombre de fois
  qu’un chemin n’est pas relié à celui qui le précède dans la liste; rien n’est comblé. Aucun n’a d’horaire.
- `BusRoutes::within` conserve les trajets d’une partie du réseau, en suivant les morceaux d’une route découpée par les
  identifiants que donne `Network::clip_to_pieces`, et `BusRoutes::absorb` réunit ceux des tuiles. Une tuile faite avant
  eux n’en a aucun. Un lieu importé seul à partir de son fichier de routes, qui ne contient aucune relation, n’en a aucun
  non plus.

## La rue

Une rue est conservée en millimètres entiers (`i32`). Elle est vue de sa première extrémité vers sa seconde.

```mermaid
erDiagram
  Street ||--|{ Segment : "segments (la coupe de base)"
  Street ||--o{ Zone : "zones"
  Zone ||--o{ Segment : "segments (facultatif)"
  Segment ||--o{ Variant : "variants"
  Segment }o--|| Kind : "kind (indice dans KINDS)"
  Variant }o--|| Kind : "kind"
  Segment }o--|| Material : "material, curb, direction (indices)"
  Kind }o--|{ Material : "materials, curbs (indices)"
  Street ||--o{ Instance : "curb"
  Street ||--o{ Stop : "stops"
  Street ||--o{ Calming : "calming"
  Street ||--o{ Green : "green"
  Street ||--o{ SourceRef : "source (chemins OSM)"
  Segment ||--o| PieceSource : "source (facultatif)"
  PieceSource ||--|{ ReadLane : "lanes"
  PieceSource ||--o{ ReadWay : "ways"
  PieceSource ||--o{ WayRef : "tracks"
  PieceSource ||--o{ Variant : "variants (telles qu’importées)"
  Street {
    StreetClass class
    StreetClass class_before "facultatif"
    string name "facultatif"
    i32 row_mm
    Side side
    u32 next_uid "au-dessus de tout uid d’élément"
    ZoneEnd from_end "First ou Last"
    i32 length_mm "facultatif"
    Speed speed "conservé comme speed_kmh"
    bool pieces_sourced "éléments lus avec leur source"
    bool curb_chosen "seules ses bandes cyclables ont reçu une bordure"
  }
  Segment {
    u32 uid
    usize kind "indice dans KINDS"
    i32 width_mm
    usize material "indice dans MATERIALS"
    usize curb "facultatif, indice dans CURBS"
    usize direction "facultatif, indice dans DIRECTIONS"
    bool tram
    PieceSource source "facultatif"
  }
  PieceSource {
    usize kind "indice dans KINDS, tel que lu"
    i32 read_width_mm "avant l’ajustement au type"
    i32 width_mm "tel qu’importé"
    usize direction "facultatif, indice dans DIRECTIONS"
    RoadSide side "Left, Middle ou Right"
  }
  ReadLane {
    LaneKind kind
    Direction direction
    i32 width_mm
    BufferType buffer_type "facultatif"
  }
  ReadWay {
    i64 id "chemin OSM"
    i32 version "facultatif"
    bool against "dessiné à l’inverse de la route"
  }
  WayRef {
    i64 id "chemin OSM"
    i32 version "facultatif"
  }
  Variant {
    usize kind "indice dans KINDS"
    usize material "indice dans MATERIALS"
    usize direction "facultatif"
    i32 from_min "multiple de 15"
    i32 to_min "sous from_min, passe minuit"
    string days "facultatif, comme Mo-Fr"
  }
  Kind {
    string id
    Mode mode
    i32 default_mm
    i32 min_mm
    i32 max_mm
    bool has_curb
    DirectionRule direction
    bool shares_road
  }
  Material {
    string id
    string name
  }
  Zone {
    i32 from_mm "depuis Street.from_end"
    string name "facultatif"
    Speed speed "conservé comme speed_kmh"
  }
  Instance {
    Side side
    i32 from_mm "depuis Street.from_end"
    i32 length_mm
    Use use_
  }
  Stop {
    Side side
    i32 from_mm "depuis Street.from_end"
    i32 length_mm
    StopKind kind "Curb, Bulb ou Island"
    bool shelter
    string name "facultatif"
  }
  Calming {
    i32 from_mm "depuis Street.from_end"
    i32 length_mm
    CalmingKind kind
    Side first "facultatif, une chicane seulement"
  }
  Green {
    GreenKind kind
    i32 from_mm "depuis Street.from_end"
    i32 length_mm
    i32 offset_mm "en travers, depuis le bord gauche"
    i32 width_mm
    TreeSize size "un arbre seulement"
  }
  SourceRef {
    i64 id "chemin OSM"
    i32 version "facultatif"
  }
```

- `Street` (`street/mod.rs`) : `class` vaut `Motorway`, `Arterial`, `Collector`, `Local` ou `Pedestrian`, et
  `class_before` est la classe qu’elle avait avant de devenir piétonne. `row_mm` est sa largeur. `segments` est la
  coupe de base, ses éléments dans l’ordre. `next_uid` est au-dessus de l’uid de chaque élément de chaque coupe
  (`Street::is_sound`). `source` contient les chemins OpenStreetMap dont elle a été faite. `from_end` et `length_mm`
  disent de quelle extrémité se mesurent les positions le long de la rue et la longueur sur laquelle elles ont été
  dessinées; ils ne sont écrits qu’avec des zones ou avec quelque chose de placé le long de la rue. `pieces_sourced` dit que
  ses éléments ont été lus avec leur origine dans OpenStreetMap : un élément sans `source` a donc été ajouté depuis.
- `Segment` (`street/segment.rs`) : un élément d’une coupe. `kind`, `material`, `curb` et `direction` sont des indices
  dans les listes `KINDS`, `MATERIALS`, `CURBS` et `DIRECTIONS` du catalogue. `tram` dit qu’une voie de transport en
  commun accueille des tramways plutôt que des autobus. `source` est ce d’où l’élément a été lu; une modification la
  conserve, et un élément ajouté dans l’éditeur n’en a pas.
- `PieceSource` (`street/source.rs`) : la lecture d’un élément. `kind`, `read_width_mm` et `lanes` sont ce que les voies
  de la route en ont fait, `width_mm`, `direction` et `variants` ceux de l’élément tel qu’importé, après l’ajustement de
  la largeur à son type, et `side` la partie de la route d’où il a été lu. `ways` sont les chemins OpenStreetMap de ces
  voies et `tracks` les chemins des pistes cyclables ou des allées piétonnes cartographiées à part. Leurs étiquettes ne
  sont pas copiées : ce sont celles du réseau (`Network.ways`). L’éditeur de rue montre le tout dans la section « Source
  OpenStreetMap » d’un élément.
- `Variant` (`street/segment.rs`) : un autre type que prend l’élément entre deux heures de la journée. Les heures sont
  en minutes après minuit, des multiples de 15 (`SLOT_MIN`); un `to_min` sous `from_min` passe minuit. Les fenêtres
  d’un élément ne se chevauchent jamais : l’éditeur refuse une heure qui le ferait (`street/model/mod.rs`,
  `set_variant_time`).
- Le catalogue (`catalogue.rs`) : chaque `Kind` dit son mode, ses largeurs (par défaut, minimale et maximale, en mm),
  les revêtements et les bordures qu’il permet, s’il va dans un seul sens (`DirectionRule`) et s’il peut changer de type
  au cours de la journée (`shares_road`). `KINDS` contient 18 types; `MATERIALS`, `CURBS` et `DIRECTIONS` sont des
  listes de `Material`. Tout le catalogue est synthétique. `class_of` (`street/from_road.rs`) donne la classe de rue
  d’une route : `Highway` et `Arterial` deviennent tous deux `Arterial`.
- `Zone` (`street/zone.rs`) : un tronçon de la rue. `from_mm` se mesure depuis `Street::from_end`, et le tronçon se
  termine où commence le suivant. Sans `segments`, le tronçon a la coupe de base. Une rue sans zones n’a qu’une coupe;
  `settle_zones` trie les zones et met la première à 0.
- `Speed` (`street/speed.rs`) : `Undecided`, `NotSet` ou `Kmh`, en km/h. Elle est conservée comme `speed_kmh` : absente
  quand elle n’est pas encore décidée et `null` quand la route n’en a pas. Une zone sans limite de vitesse propre a celle
  de la rue (`speed_in`).
- `Instance` (`street/curb.rs`) : un usage du bord de rue : `Parking`, `Loading`, `Tree`, `Planting`, `RainGarden`,
  `Patio`, `BikeParking` ou `Platform`. Il appartient à la rue, pas à une coupe : sa position se mesure le long de toute
  la rue, sur le pas de 100 mm de l’éditeur, si bien que changer les zones le laisse où il est.
- `Stop` (`street/stop.rs`) : un arrêt de transport en commun, `Curb`, `Bulb` ou `Island`, avec ou sans abri.
- `Calming` (`street/calming.rs`) : un élément surélevé : `Table`, `Crossing`, `Chicane` ou `ModalFilter`. Il n’a pas de
  côté; `first` est le côté de la première avancée d’une chicane.
- `Green` (`street/green.rs`) : un `Tree`, un `Bed`, un `RainGarden` ou un `Bioswale`. `offset_mm` est son centre en
  travers, depuis le bord gauche de la coupe. `size` est présent exactement quand il s’agit d’un arbre.

Les usages du bord de rue, les arrêts, les éléments surélevés et les éléments de verdure ont besoin du `length_mm` de la
rue pour être placés : une rue qui en a sans longueur n’est pas valide (`Street::is_sound`).

## La jonction

Une jonction est conservée comme un `State` (`junction/model/mod.rs`), en millimètres entiers, en secondes entières et en
degrés.

```mermaid
erDiagram
  State ||--|{ Arm : "arms (3 à 5)"
  State ||--o| Turbo : "turbo"
  State ||--o| SignalPlan : "signal_plan"
  State ||--o{ TimingPlan : "plans"
  State ||--o| Schedule : "schedule"
  State ||--o{ SourceRef : "source (nœuds OSM)"
  Arm ||--o{ Lane : "lanes (entrantes)"
  Lane }o--o{ Arm : "to (uid de branches)"
  Arm ||--o| Crossing : "crossing"
  Arm ||--o| Timing : "timing"
  Arm ||--o| Actuation : "actuation"
  Arm ||--o| Priority : "transit_priority"
  Turbo }o--|{ Arm : "main (uid de branches)"
  SignalPlan ||--|{ StoredPhase : "phases"
  StoredPhase ||--o{ Move : "moves"
  StoredPhase }o--o{ Arm : "walks, rides (uid de branches)"
  TimingPlan ||--o{ Settings : "streets"
  Settings }o--|| Arm : "uid"
  Schedule ||--o{ Period : "weekday, saturday, sunday"
  Period }o--o| TimingPlan : "plan (0 est le plan par défaut)"
  State {
    usize control "indice dans CONTROLS"
    i32 ring_extra_mm
    i32 cycle "facultatif, largeur de la piste"
    bool raised
    Said label "jamais conservé"
  }
  Arm {
    u32 uid
    u32 edge "rue de la ville, 0 sans rue"
    i32 bearing "degrés depuis le nord, pas de 5"
    i32 offset_mm
    i32 corner_mm
    bool bike_box
    bool protected
    bool bus_lane
    usize approach "indice dans APPROACHES"
    usize stop "indice dans STOPS"
    usize rule "indice dans RULES"
    bool filter
    u32 calls "facultatif, appels à l’heure"
    Detection detection "PushButton ou Passive"
    u32 cyclists "facultatif, cyclistes à l’heure"
    u32 preemption "facultatif, appels à l’heure"
    Street section "dérivé, jamais conservé"
    Beyond beyond "dérivé, jamais conservé"
    EndStop stops "dérivé, jamais conservé"
    EndUse curb_near "dérivé, jamais conservé"
  }
  Crossing {
    i32 setback_mm
    i32 width_mm
    bool island
    bool continuous
  }
  Timing {
    u32 green_s "25 par défaut"
    u32 yellow_s "3 par défaut"
    u32 all_red_s "2 par défaut"
    u32 transit_lead_s "0 par défaut"
  }
  Actuation {
    u32 min_green_s
    u32 gap_s
    u32 max_green_s
    u32 vehicles "à l’heure"
  }
  Priority {
    Mode mode "EarlyGreen, Extension ou Both"
    u32 buses "à l’heure"
  }
  Turbo {
    usize layout "indice dans LAYOUTS"
    usize size "indice dans BLOCKS"
  }
  StoredPhase {
    u32 arm "facultatif, la rue d’une phase piétonne"
  }
  Move {
    u32 from "uid de branche"
    u32 to "uid de branche"
  }
  TimingPlan {
    u32 id "jamais 0"
    string name "40 caractères au plus"
  }
  Settings {
    u32 uid "uid de branche"
  }
  Period {
    u32 start_min "minutes après minuit"
    u32 plan "id d’un TimingPlan"
  }
  SourceRef {
    i64 id "nœud OSM"
    i32 version "facultatif"
  }
```

- `State` : les branches, et la façon dont la jonction est gérée. `control` est un indice dans `CONTROLS` : sans
  signalisation, priorité, arrêt, feux de circulation ou carrefour giratoire. `ring_extra_mm`, `bus` (une voie réservée
  aux autobus qui traverse un carrefour giratoire, entre deux uid de branches) et `cycle` (une piste cyclable qui en
  fait le tour) appartiennent au carrefour giratoire; `raised` élève toute la chaussée de la jonction à la hauteur du
  trottoir. `source` contient les nœuds OpenStreetMap dont elle a été faite. `label` n’est pas conservé, si bien qu’un
  état enregistré revient comme « Modifications antérieures ».
- `Arm` : une rue de la jonction, de 3 à 5 (`MIN_ARMS`, `MAX_ARMS`). `uid` l’identifie dans la jonction. `edge` est la
  rue de la ville qu’elle est, ou 0 quand elle ne fait pas partie d’une ville. `bearing` est en degrés dans le sens
  horaire depuis le nord, un multiple de `BEARING_STEP` (5). `banned` énumère les uid des branches vers lesquelles elle
  ne peut pas tourner, et `bulb` ses avancées de trottoir, à gauche et à droite. `approach`, `stop` et `rule` sont des
  indices dans `APPROACHES`, `STOPS` et `RULES`.
- `Lane` : une voie entrante, énumérée de la gauche à la droite du conducteur, avec les uid des branches vers lesquelles
  elle peut aller.
- `Crossing` : le passage pour piétons de la branche : son recul et sa largeur en mm, s’il a un îlot, et si le trottoir
  continue à son propre niveau à travers la rue.
- `Timing` : la durée des feux de la branche, en secondes entières. Tant qu’elle n’est pas réglée, elle vaut celle par
  défaut : 25 s de vert, 3 s de jaune, 2 s de rouge intégral, aucune avance pour le transport en commun.
- `Turbo` (`junction/model/turbo.rs`) : la disposition d’un giratoire turbo, avec les deux branches de sa route
  principale. Elle n’est conservée que tant que `control` est le carrefour giratoire.

Quatre champs d’`Arm` sont dérivés de la rue et jamais conservés (`#[serde(skip)]`) : `section` (la rue vue depuis la
jonction), `beyond` (le tronçon au-delà de la première limite de la zone d’extrémité), `stops` (les arrêts de transport
en commun de la rue dans sa zone d’extrémité) et `curb_near` (ses usages du bord de rue à cet endroit). La ville les met
sur la branche quand elle ouvre la jonction. Le modèle de lecture (`junction/model/read_model.rs`) et le dessin des
arrêts (`junction/model/stops.rs`) sont calculés à partir du `State` et ne sont pas conservés non plus.

Les feux (`junction/model/signal.rs`, `junction/model/plans.rs`) ne sont conservés que tant que la jonction a des feux de
circulation :

- `SignalPlan` est un plan de feux que la personne a modifié : ses `StoredPhase` dans l’ordre où elles s’exécutent.
  Chaque phase énumère les mouvements qu’elle sert (`Move`, d’une branche à une branche), les passages traversés
  (`walks`) et les mouvements de vélos qui s’exécutent (`rides`) avec elle, tous par uid de branche. La durée d’une
  phase n’est pas conservée avec elle : c’est le `Arm.timing` de la branche de son premier mouvement, ou de `arm` pour
  une phase sans mouvement (une phase piétonne exclusive). Sans plan conservé, la jonction montre la suggestion, une
  phase par rue qui a des voies entrantes. Un plan a au plus `MAX_PHASES` phases (deux fois `MAX_ARMS`). Un `Pattern`
  (`ThroughOnly`, `All`, `ProtectedLeftThenThrough`, `Scramble`) est un choix tout fait de ce que permet une phase; il
  n’est pas conservé.
- Les politiques adaptatives sont des champs d’`Arm`, chacun enregistré seulement une fois réglé. `calls` est un
  passage sur appel, à autant d’appels à l’heure, avec `detection` un bouton-poussoir ou la détection passive.
  `actuation` rend la phase de la rue à la demande : son vert minimal et maximal et son intervalle en secondes, et les
  véhicules à l’heure. `cyclists` met le mouvement des vélos sur détection, à autant de cyclistes à l’heure.
  `transit_priority` donne aux autobus de la rue un vert hâtif, une prolongation du vert ou les deux. `preemption` est
  le nombre d’appels d’urgence à l’heure qui préemptent les feux.
- Plans selon l’heure : un `TimingPlan` est une copie nommée des réglages de feux des rues, un `Settings` par branche
  selon son `uid`, sous les mêmes noms que sur `Arm`. Les phases sont celles de la jonction, communes à tous les plans.
  Le plan par défaut, `DEFAULT_PLAN` (0), est fait des réglages des branches et n’est jamais enregistré. Une jonction a
  au plus `MAX_PLANS` (8) plans, celui par défaut compris, et un nom a au plus `MAX_NAME_CHARS` (40) caractères.
- `Schedule` : quel plan s’exécute quand, pour les jours de semaine, le samedi et le dimanche. Chaque `Period` (plage
  horaire) commence à une minute après minuit et dure jusqu’au début de la suivante; un type de jour en a au plus
  `MAX_PERIODS` (12). Les débuts sont gardés distincts et dans l’ordre (`Schedule::settle`), si bien que chaque minute
  de la semaine est couverte par exactement une plage horaire, sans trou ni chevauchement.

## Scénarios

L’enregistrement d’un lieu dans le document des modifications (`city/edits.rs`) conserve son propre aménagement, la
référence, et ses scénarios (`city/scenario.rs`) : des solutions de rechange nommées, chacune un aménagement entier.

```mermaid
erDiagram
  Edits ||--o{ StreetRecord : "streets (par clé de lieu)"
  Edits ||--o{ JunctionRecord : "junctions (par clé de lieu)"
  StreetRecord ||--|| Street : "street (la référence)"
  StreetRecord ||--o{ Scenario : "scenarios"
  JunctionRecord ||--|| State : "state (la référence)"
  JunctionRecord ||--o{ Scenario : "scenarios"
  JunctionRecord ||--o{ ArmStreet : "arm_streets (par uid de branche)"
  Scenario }o--o| Street : "design (d’une rue)"
  Scenario }o--o| State : "design (d’une jonction)"
  StreetRecord ||--o| Choice : "claims (ceux de la référence)"
  JunctionRecord ||--o| Choice : "claims (ceux de la référence)"
  Scenario ||--o| Choice : "claims"
  Edits {
    u32 version "au plus NEWEST, 28"
  }
  StreetRecord {
    i64 ways "ensemble d’id de chemins OSM"
    i64 nodes "ensemble d’id de nœuds OSM"
    i32 leaving "degrés, par nœud d’extrémité"
    u32 import "facultatif, IMPORTER_VERSION"
  }
  JunctionRecord {
    i64 nodes "ensemble d’id de nœuds OSM"
    u32 import "facultatif, IMPORTER_VERSION"
  }
  ArmStreet {
    string key "facultatif, clé de lieu"
    i64 ways "ensemble d’id de chemins OSM"
    i32 leaving "degrés depuis le nord"
  }
  Scenario {
    u32 id "unique dans son lieu"
    string name "60 caractères au plus"
  }
  Choice {
    json chosen "64 chiffres au plus, en ordre"
    json transit "copie facultative des chiffres de transport"
  }
```

- `Edits` : le document, ses enregistrements indexés par clé de lieu (voir plus bas).
- `StreetRecord` : les chemins OpenStreetMap dont la rue a été faite, les nœuds de ses deux jonctions d’extrémité et,
  pour chaque extrémité qui est un nœud OpenStreetMap, la direction dans laquelle la rue la quitte, en degrés entiers
  dans le sens horaire depuis le nord. `street` est la référence.
- `JunctionRecord` : les nœuds OpenStreetMap dont la jonction a été faite, et son `state`, la référence, où l’`edge` de
  chaque branche est enregistré à 0. `arm_streets` donne, pour chaque uid de branche, la rue à cette branche sous forme
  d’`ArmStreet` : sa clé quand elle en a une, ses chemins et la direction dans laquelle elle quitte la jonction, pour
  que la branche retrouve sa rue quand la clé de la rue change.
- `Scenario` : un `id` unique parmi les scénarios de son lieu (un de plus que le plus grand), un nom et le `design` :
  une `Street` dans l’enregistrement d’une rue, un `State` dans celui d’une jonction. Une personne crée au
  plus `MAX_SCENARIOS` (8) scénarios pour un lieu; une version qu’une autre modification a remplacée est conservée en plus
  (`Scenarios::keep_replaced`). Les noms sont épurés de leurs espaces de début et de fin, ont au plus
  `MAX_NAME_CHARS` (60) caractères et sont uniques sans égard à la casse. `scenarios` est absent quand il n’y en a pas.
- `Choice` (`crates/util/cityloom_util_design_model/src/claims.rs`) : les chiffres clés que la personne qui défend le projet a choisis pour un
  aménagement, dans leur ordre, chacun la clé d’un chiffre (son genre et, pour une jonction, la branche dont il parle) et
  une note de 140 caractères au plus. Celui de la référence est le `claims` de l’enregistrement, celui d’un scénario son
  propre `claims`; dupliquer un scénario le copie, un nouveau scénario n’en a pas. `claims` est absent quand aucun choix
  n’a été fait. Un chiffre qui ne tient plus reste dans le choix, caché jusqu’à ce qu’il tienne de nouveau. Un choix
  peut aussi conserver `transit`, la copie des chiffres de transport en commun propre à l’aménagement (`TransitCopy` :
  ce que les flux disent du lieu, avec leurs versions et leurs dates), absente quand aucune n’a été faite.

L’aménagement qu’affiche une page est choisi à chaque chargement de la page et n’est pas conservé; la carte et le
rapport lisent la référence.

## Sources OpenStreetMap et identité

`Street.source` et `State.source` sont des listes de `SourceRef { id, version }` (`osm.rs`) : les chemins
OpenStreetMap d’une rue, ou les nœuds d’une jonction, avec la version que chacun avait quand les données ont été lues,
lorsqu’elle est connue. Contrairement à l’`OsmRef` du réseau, un `SourceRef` ne dit pas s’il est un chemin ou un nœud :
le lieu le dit. `refs` (`street/from_road.rs`) les fait à partir de la `Provenance` d’une route ou d’une jonction.
L’éditeur appelle `SourceRef` `OsmRef` (`crates/util/cityloom_util_place_model/src/provenance.rs`).

La clé d’un lieu, sous laquelle son enregistrement est conservé, est construite à partir de ces identifiants
(`city/keys.rs`) :

- celle d’une jonction est `n` suivi du plus petit nœud OpenStreetMap dont elle a été faite : `n2`;
- celle d’une rue est `w` suivi de son plus petit chemin, puis des clés de ses deux extrémités, triées : `w7~n2~n5`.
  Une extrémité sans nœud OpenStreetMap, là où une route sort du cadre du lieu, est `x`, et se trie après une
  extrémité réelle. Quand exactement une extrémité est `x`, la clé se termine alors par un mot de la boussole, `n`,
  `e`, `s` ou `w`, pour la direction dans laquelle la rue quitte son extrémité réelle : `w7~n2~x~e`. Quand les deux
  extrémités sont `x`, aucun mot n’est ajouté : `w7~x~x`. Les deux moitiés d’un chemin fermé relient les deux mêmes
  extrémités réelles; la clé de chacune se termine alors par le mot de la direction dans laquelle cette moitié quitte
  sa première extrémité, dans l’ordre trié : `w7~n1~n2~n`. Toute autre rue à deux extrémités réelles n’a pas de mot.

La clé est la même quelle que soit la tuile dont le lieu est lu. Les autres identifiants restent internes : `NodeId` et
`RoadId` numérotent le graphe du réseau, et l’uid d’une rue ou d’une jonction dans la ville est sa place dans la
disposition de la ville, à partir de 1 (`city/model.rs`). Dans une rue, chaque élément a un `uid` inférieur à
`next_uid`; dans une jonction, chaque branche a un `uid`, et les phases, les plans et les plages horaires nomment les
branches par lui. Un plan selon l’heure a un `id` que ne change jamais un changement de nom ni le retrait d’un autre
plan, et un scénario un `id` unique dans son lieu.

## Versions du format

Le réseau et le document des modifications ont chacun une version :

- `IMPORTER_VERSION` (20, dans `importer.rs` de `cityloom_streetsmodel`) est la version de ce que l’importateur fait d’une
  tuile. Elle est augmentée quand la sortie de l’importateur change pour les mêmes données, pour que les lieux
  conservés à partir d’une tuile soient lus de nouveau. Un lieu est conservé avec la somme de contrôle de sa tuile
  sous la forme `<checksum>+i<N>` (`with_importer`, `importer_of`). Les types du réseau sont conservés tels qu’ils sont
  écrits, si bien qu’en changer un est une décision sur `IMPORTER_VERSION`.
- La `version` du document des modifications (`city/edits.rs`) est `VERSION` (5) pour un document qui n’a aucune des
  fonctionnalités venues après. Chaque fonctionnalité a sa propre version, jusqu’à `TRANSIT_CLAIMS_VERSION` (28), qui est
  `NEWEST` : `ZONES_VERSION` 6, `SPEED_VERSION` 7, `CURB_VERSION` 8, `STOP_VERSION` 9, `SIGNAL_VERSION` 10,
  `GREEN_VERSION` 11, `CALMING_VERSION` 12, `ZONE_SPEED_VERSION` 13, `CHICANE_VERSION` 14, `FILTER_VERSION` 15,
  `SCENARIO_VERSION` 16, `IMPORT_STAMP_VERSION` 17, `CALLS_VERSION` 18, `DETECTION_VERSION` 19, `ACTUATION_VERSION` 20,
  `BICYCLE_VERSION` 21, `TRANSIT_VERSION` 22, `PREEMPTION_VERSION` 23, `PLANS_VERSION` 24, `SOURCE_VERSION` 25 (une rue marquée `pieces_sourced`, ou un élément avec sa
  `source` OpenStreetMap), `CLAIMS_VERSION` 26, `CHOSEN_CURB_VERSION` 27 (une rue dont le seul changement est la bordure qu’une
  personne a donnée à ses bandes cyclables peintes, marquée `curb_chosen`) et `TRANSIT_CLAIMS_VERSION` 28 (un choix de chiffres qui conserve une copie `transit` ou retient un
  chiffre `bus-lane`, `bus-stops`, `signal-priority` ou `queue-jump`). Le document est écrit à
  la version qu’exige son contenu (`Edits::written_version`), si bien qu’une version du logiciel qui ne connaît pas une
  fonctionnalité laisse tel quel un document qui la contient. Les versions 4 à `NEWEST` sont lues; un document plus
  récent n’est ni lu ni écrasé.
- L’`import` d’un enregistrement est l’`IMPORTER_VERSION` du réseau dont vient son lieu. Un enregistrement qui n’en a
  pas, ou dont l’`import` est inférieur à `STALE_BEFORE_IMPORT` (11), est périmé. L’enregistrement d’une jonction dont
  l’`import` est inférieur à 17 (`SIGNS_READ_SINCE`), et qui est l’arrêt toutes directions que recevait d’abord toute
  jonction sans feux, est lu comme la jonction que donnent maintenant ses panneaux d’arrêt. L’enregistrement d’une
  jonction ne prend jamais un `import` inférieur à celui qu’il avait.
