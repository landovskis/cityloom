# Glossaire anglais / français (Canada)

The French the app speaks (fr-CA), for translators and reviewers. The messages are in `crates/editor/cityloom_shell/src/shell/i18n/fr.ftl`, `crates/streets/cityloom_street/src/street/i18n/fr.ftl`, `crates/city/cityloom_city_model/src/city/i18n/fr.ftl`, `crates/map/cityloom_map_model/src/map/i18n/fr.ftl`, `crates/projects/cityloom_place/src/place/i18n/fr.ftl`, `crates/streets/cityloom_junction_model/src/junction/i18n/fr.ftl`, `crates/restrictions/cityloom_restriction_model/src/restriction/i18n/fr.ftl`, `crates/cityloom_account/src/account/i18n/fr.ftl`, `crates/util/storage/src/sync/i18n/fr.ftl`, `crates/projects/cityloom_archive/src/archive/i18n/fr.ftl`, `crates/projects/cityloom_project/src/project/i18n/fr.ftl` and `crates/projects/cityloom_timeline/src/timeline/i18n/fr.ftl`. One term per English word, used everywhere: add a row when a screen needs a new word, and do not translate the same word two ways. The terms in the last section are not settled. MapLibre’s own control strings, the basemap’s labels, OSM data and `web/credits.html` stay English.

## Style rules

- Typography follows the OQLF: a non-breaking space before `:` and inside `« »`, nothing before `;`, `!` or `?`. Write ordinary spaces in the `.ftl` files; the engine makes the non-breaking ones. Numbers use a comma for the decimal (`2,50 m`) and a non-breaking space before the unit and between thousands.
- Quotation marks and apostrophes: `’` (typographic), `« »` for quotations.
- Days are lowercase with a period: `lun. mar. mer. jeu. ven. sam. dim.`
- Plurals use the CLDR rule for French: `0` and `1` are singular. Write them with selectors (`[one]` / `*[other]`).
- Gender: avoid it where a sentence can. Labels such as `Ajout : …` and `réussite` / `échec` are nouns, so they agree with any name that follows.
- `élément` is the word for a piece of a street (not `pièce`, not `segment`). `Réorganiser` is the word for Arrange.
- `Vélo` is deliberately both the mode (`mode-bike`) and its group of pieces (`group-cycling`): one idea, one word.
- Road vocabulary: `Accotement`, `Autoroute`, `Chaussée` and `cédez le passage` are the forms chosen as Québec usage; a Québec reviewer should confirm them (see below).

## Terms

| Where | English | Français (fr-CA) | Note |
| --- | --- | --- | --- |
| Street page | piece (of a street) | élément |  |
| Street page | Arrange | Réorganiser |  |
| Street page | Sidewalk | Trottoir |  |
| Street page | Planting strip | Bande plantée |  |
| Street page | Planted median | Terre-plein central planté |  |
| Header | Sign in | Se connecter | To confirm, see below. |
| Header | Sign out | Se déconnecter |  |
| Header | Account | Compte |  |
| Header | link (an account) | associer | To confirm, see below. |
| Street page | Bike lane | Piste cyclable | The catalogue's lane may have a curb, so a track, not a painted `bande cyclable`. |
| Street page | Driving lane | Voie de circulation |  |
| Street page | Transit lane | Voie réservée au transport en commun | Shorter form for buses only: `voie réservée aux autobus`. |
| Street page | Parking | Stationnement |  |
| Street page | Loading zone | Zone de chargement |  |
| Street page | Shoulder | Accotement |  |
| Street page | Bike rack | Support à vélos |  |
| Street page | Bikeshare station | Station de vélos en libre-service |  |
| Street page | Utility pole | Poteau de services publics |  |
| Street page | Bus shelter | Abribus |  |
| Street page | Bus station | Station d’autobus |  |
| Street page | Bench | Banc |  |
| Street page | Café terrace | Terrasse de café |  |
| Street page | Pedestrian street | Rue piétonne | The class alone is the adjective `piétonne` (`class-pedestrian`), as in `Rue piétonne sans nom`. |
| Street page | Make pedestrian / Made pedestrian | Rendre piétonne / Rendue piétonne | The Transform dialog's first group; its choices are the kinds' own names (`Trottoir`, `Bande plantée`, `Terrasse de café`). |
| Street page | Transform | Transformer | The button that opens the Transform dialog (`Transformer cette rue`): Make pedestrian, the transit measures that fit and the street templates, each previewed before Apply (`Appliquer`). |
| Street and junction pages | Eye level | À hauteur d’yeux | The button that opens the view from the sidewalk (`La rue vue du trottoir`, `La jonction vue d’un coin`), Before and After (`Avant`, `Après`). |
| Street page | Street templates | Modèles de rue | The Transform dialog's third group; `rev-template` words a change as `Modèle : Rue scolaire`. |
| Street page | Commercial main street | Rue commerciale | Template. To confirm with the OQLF's `artère commerciale`. |
| Street page | School street | Rue scolaire | Template. |
| Street page | Neighbourhood greenway | Voie verte de quartier | Template. To confirm: `voie partagée de quartier` is the form some boroughs use. |
| Street page | Bus corridor | Corridor d’autobus | Template; the Atlas's measures say `transport en commun`, this one is the street's use. To confirm. |
| Street page | Previous street / Next street (arrows to the street that carries on from each end) | Rue précédente / Rue suivante | `vers la limite de la carte`; not `segment` (a piece) or `tronçon` (a stretch along the street). |
| Street page | Industrial access street | Rue d’accès industriel | Template. |
| Street page | carries traffic | accueille la circulation | Said of a street: `Rue Rachel accueille de nouveau la circulation.` |
| Street page | Street lamp | Lampadaire |  |
| Street page | Buffer | Zone tampon | The strip of curb, paint, posts or a barrier between pieces; the mark is `ZT` (`BF` in English). |
| Street page | Stretch (a part of a street along its length: a start and an end, named by where it lies from the plan’s left end) | tronçon | `Un tronçon doit mesurer au moins 5 m`, `choisir un autre tronçon`, `le tronçon de 49 m à 82 m` (`stretch-mid`: `de 49 m à 82 m`), `Varie le long du tronçon`. The street page says no `zone` of a street any more (only `zone scolaire`, `zone de chargement`, `zone tampon`); the 2.5D’s `tronçon de 40 m` is the same word for the same thing. |
| Street page | Boundary (where the street changes along its length) | limite; changement le long de la rue | The plan’s boundary is a `limite` (`Aucune limite entre tronçons…`); moved, it is a change along the street: `Changement le long de la rue déplacé à 52 m`. A check names it `là où la rue change, à 49 m`. To confirm, see below. |
| Street page | 2.5D boundary label (the two stretches that meet in the drawing) | au premier plan … au-delà | `sur un tronçon de 40 m centré sur 50 m, là où la coupe change brusquement : le tronçon de 0 m à 50 m est au premier plan et celui de 50 m à 100 m, au-delà` (`svg-iso-label-joint`). To confirm, see below. |
| Street page | Curbside (the lane at the edge of the street and what stands along it) | bord de rue | `Usages du bord de rue`, `Bord de rue, à droite`. |
| Street page | Standards profile (a set of local thresholds the checks use) | profil de normes | `Norme en vigueur`, `Normes de base` (the built-in ones), `Norme X : 3,5 m (de base : 3,0 m)`. `norme` for the set of thresholds, `seuil` for one figure. |
| Street page | Verified / not checked (a rule's figures, against its source) | chiffres vérifiés / chiffres non vérifiés | `citée, chiffres vérifiés`; `vérifié le 1er décembre 2026`. |
| Street page | Set by the profile (a rule's figure) | fixé par le profil | `chiffres fixés par le profil de normes`. |
| Street page | Export / Import a profile | Exporter / Importer le profil | As for the design archive. |
| Street page | Use (of the curbside) | usage | `Ajouter un usage`; `Usage`. Not `utilisation` or `affectation`. |
| Street page | Free (a stretch of the curbside with no use) | Libre | `curb-gap`. |
| Street page | Tree pit | Fosse d’arbre | Shown as `Street tree` in English: `curb-use-tree`. |
| Street page | Rain garden | Jardin de pluie |  |
| Street page | Bike parking (a use) | Supports à vélos | Plural, as the use is a row of racks; the catalogue's single `Bike rack` is `Support à vélos`. |
| Street page | Transit platform | Quai de transport en commun | `Transit` is `transport en commun` everywhere; not `transport collectif`. |
| Street page | Patio (a use) | Terrasse | The catalogue's `Café terrace` is `Terrasse de café`. |
| Street page | Planting (a use) | Plantation | As the piece panel's `Planting`. |
| Street page | Tree (street) | `Arbre` |  |
| Street page | Tree pit | `Fosse d’arbre` | To confirm |
| Street page | Planting bed | `Plate-bande` | To confirm |
| Street page | Rain garden | `Jardin de pluie` | To confirm |
| Street page | Bioswale | `Noue végétalisée` | To confirm |
| Street page | Clearance (a path’s, a sightline’s) | `Dégagement` | To confirm |
| Modes and groups | Walking | Marche |  |
| Modes and groups | Biking / Cycling | Vélo |  |
| Modes and groups | Transit | Transport en commun |  |
| Modes and groups | Cars and trucks | Autos et camions |  |
| Modes and groups | Greenery | Verdure |  |
| Modes and groups | Roadway | Chaussée |  |
| Modes and groups | Furniture | Mobilier urbain |  |
| Modes and groups | Utilities | Services publics |  |
| Street page notes | Use (a column of the width table) | Usage |  |
| Street page notes | Today | Aujourd’hui |  |
| Street page notes | Your design | Votre aménagement |  |
| Street page notes | Change (a column) | Variation | To confirm: see "Variation N" below. |
| Street page notes | Step | Étape |  |
| Street page notes | check (of the street) | vérification | `0` and `1` are singular, as in CLDR. |
| Street and junction pages | Impact (the street notes’ first tab, once Width) | Incidence | `Impact` is accepted in Québec French; `incidence` is the OQLF’s word. The junction’s first tab is Streets. |
| Street page notes | Last change (the Impact tab’s card) | Dernière modification | Its lines: `Annulé : …` / `Rétabli : …` (undone / redone), `Retour à la rue d’aujourd’hui` (started over). |
| Street page notes | Newly passing / Newly failing | Nouvelles réussites / Nouveaux échecs | Lists of checks; `réussite` and `échec` are the nouns of the checks’ own rows. |
| Street page notes | Improved / Regressed / Mixed | Amélioration / Dégradation / Résultat mitigé | The verdict on the checks; `Aucun changement dans les vérifications.` when none changed. |
| Street page notes | No effect on space or checks | Aucun effet sur l’espace ni sur les vérifications |  |
| Street page notes | passes / fails | réussite / échec | Nouns, so they agree with any check's name. |
| Street page frame | City map | Carte de la ville |  |
| Street page frame | Street cross-section | Coupe transversale de la rue |  |
| Street page frame | 12 m wide | 12 m de large |  |
| Street page frame | between A and B | entre A et B |  |
| Street page frame | Start over | Recommencer |  |
| Street page frame | Undo / Redo | Annuler / Rétablir |  |
| Street page | Details (the panel of what is chosen) | Détails | As the junction page's panel. |
| Street page | path (Street › Driving lane, above the Details panel) | chemin | `Ce que montrent les détails` names it for a screen reader; its first step is `Rue`. |
| Street page | free stretch (a strip's cell with nothing in it, on the path) | tronçon libre | As in `Choisissez d’abord un tronçon libre`. |
| Street page | tray (the Notes under the drawing) and its handle | tiroir, poignée | The Notes keep their name (`Notes`); only the guide names the tray. |
| Street page | Same as the street (a stretch that follows the street's speed limit) | Comme la rue | `Comme la rue : 50 km/h`. |
| Street page frame | Add a piece | Ajouter un élément |  |
| Street page frame | Time of day | Heure de la journée |  |
| Street page frame | except (clock note) | sauf |  |
| Street page frame | Mo Tu We Th Fr Sa Su | lun. mar. mer. jeu. ven. sam. dim. | Lowercase, with a period (fr-CA). |
| Street page frame | Got it | Compris |  |
| Street page frame | Changes made | Modifications apportées |  |
| Street page frame | As imported | Tel qu’importé |  |
| Street page frame | Street cross-section editor | Éditeur de coupe transversale de la rue |  |
| Transit priority measures | Transit Streets / Transit Ways | Rues / Voies de transport en commun | The 30 Atlas names are the `atlas-<code>-name` messages. |
| Transit priority measures | Center-Running Transit Lanes | Voies centrales réservées au transport en commun |  |
| Transit priority measures | Edge-Running / Curb-Adjacent | latérales / en bordure de trottoir |  |
| Transit priority measures | Contraflow | à contresens |  |
| Transit priority measures | Queue-Jump Lane | Voie de dépassement de file |  |
| Transit priority measures | Bus Bulbs | Avancées de trottoir pour autobus |  |
| Transit priority measures | Transit Modal Filter | Filtre modal pour le transport en commun |  |
| Transit priority measures | Yield-Controlled Bus Gates | Portes d’autobus à cédez le passage | Chosen form, to confirm (see below). |
| Transit priority measures | Transit streets (family A, heading in the Transform dialog) | Rues de transport en commun | `transform-family-a`; the families group the measures by their code's letter. |
| Transit priority measures | Centre-running lanes (family B) | Voies centrales | `transform-family-b` |
| Transit priority measures | Edge-running lanes (family C) | Voies latérales | `transform-family-c` |
| Transit priority measures | Offset lanes (family D) | Voies décalées | `transform-family-d` |
| Transit priority measures | Curb-adjacent lanes (family E) | Voies en bordure de trottoir | `transform-family-e` |
| Transit priority measures | Contraflow lanes (family F) | Voies à contresens | `transform-family-f` |
| Piece panel | Surface / Planting (heading) | Revêtement / Plantation |  |
| Piece panel | Other times | Autres périodes |  |
| Piece panel | Two-way | Double sens |  |
| Piece panel | Curb | Bordure |  |
| Piece panel | Wider by / Narrower by | Élargir de / Rétrécir de | Button labels, so verbs. |
| Piece panel | Allowed 2.50 to 4.00 m | Valeurs permises : de 2,50 à 4,00 m |  |
| Piece panel | Vehicle: Bus / Tram | Véhicule : autobus / tramway |  |
| Piece panel | Away from you / Toward you | S’éloigne de vous / Vient vers vous |  |
| Piece panel | Asphalt, Concrete, Brick pavers, Gravel | Asphalte, Béton, Pavés de brique, Gravier | The materials are `material-<id>`, the curbs `curb-<id>`. |
| Piece panel | OpenStreetMap source | Source OpenStreetMap | The section of the piece's panel that says where it was read from. |
| Piece panel | Way (OpenStreetMap) | Chemin | OpenStreetMap's own French term; `voie` is a lane. |
| Piece panel | Tag (OpenStreetMap), Other tags | Étiquette, Autres étiquettes | To confirm: OpenStreetMap's French wiki also keeps `tag`. Keys and values stay English. |
| The drawing of the section | Street edge | Limite de la rue |  |
| The drawing of the section | Unused | Inutilisé |  |
| The drawing of the section | 1.0 m too wide | 1,0 m de trop |  |
| The drawing of the section | Street width | Largeur de la rue |  |
| The drawing of the section | Scale | Échelle |  |
| The drawing of the section | Change 2 | Variation 2 | As the column in the changes table; to confirm, see below. |
| The drawing of the section | segment (a piece, in the label) | élément |  |
| The drawing of the section | Piece marks (SW, TL…) | TO, VC, VR, ST, TP, ZC, AC, PC, PL, SV, VP, PO, AB, SA, BC, TE, LA | Two letters, one per kind (`kind-mark-<id>`), unique among themselves. |
| The drawing of the section | Section / 2.5D (the view toggle) | Coupe / 2,5D | To confirm, see below. |
| The drawing of the section | Show the street as (the toggle's legend) | Afficher la rue en |  |
| The drawing of the section | Showing the street in 2.5D / Showing the section | Rue affichée en 2,5D / Coupe affichée | Announcements. |
| Changes list and announcements | Add / Remove / Move / Resize | Ajout / Retrait / Déplacement / Redimensionnement | Nouns followed by ` : ` and the lowercase name of the kind, so no article (and no gender) is needed. |
| Changes list and announcements | Parking surface: permeable paving | Stationnement, surface : revêtement perméable | The kind, then what changed. |
| Changes list and announcements | Curb: none | Bordure : aucune |  |
| Changes list and announcements | Direction: two-way | Sens : double sens | As `Two-way` above. |
| Changes list and announcements | Parking is transit lane 07:00-10:00 | Stationnement devient voie réservée au transport en commun de 07:00 à 10:00 |  |
| Changes list and announcements | Remove other times from … | Retrait des autres périodes : … | `Other times` is `Autres périodes`. |
| Changes list and announcements | Reset to existing | Retour à l’état existant |  |
| Changes list and announcements | Earlier changes | Modifications antérieures |  |
| Changes list and announcements | Traffic keeps right / left | La circulation se fait à droite / à gauche |  |
| Changes list and announcements | Fits the street width | Respecte la largeur de la rue | A check's label. |
| Changes list and announcements | Sidewalk on both sides | Trottoir des deux côtés |  |
| Changes list and announcements | Room for emergency vehicles | Place pour les véhicules d’urgence |  |
| Changes list and announcements | Freeway | Autoroute | Chosen as the Québec road term, to confirm; the measures that are `Freeways only` are `Autoroutes seulement`. |
| City names | A, B and N more | `A, B et N autres` | `1 autre` for one. |
| City names | Edge of the map | `Limite de la carte` | In a sentence: `la limite de la carte`. |
| City names | Kind · between here and there | `Genre · entre A et B` | `entre … et …` needs no contraction with `le bout de`, `un raccordement sur`, `la limite de`. `à travers la ville` for an edge between two non-junctions. |
| City names | Junction today / Earlier changes | `Jonction aujourd’hui` / `Modifications antérieures` | The junction's default history labels. |
| Map page | place (a street or a junction to open) | lieu | `0` and `1` are singular: `1 lieu`, `2 lieux`. |
| Map page | Junctions / Streets (headings) | Jonctions / Rues |  |
| Map page | 3 streets (at a junction) | 3 rues |  |
| Map page | 2 curbside uses, 1 stop (a street's small print and label) | 2 usages du bord de rue, 1 arrêt d’autobus | Terms as on the street page (`usage`, `bord de rue`) and `Arrêt d’autobus` of the junction inspector; the stop is a bus stop in the data (`StopKind`), to confirm that `arrêt d’autobus` is wanted over `arrêt` alone on the map. |
| Map page | Works / Still works | Fonctionne / Fonctionne toujours |  |
| Map page | Changed (a place's tag) | Modifié | The title block's count is `Modifiés`. |
| Map page | Needs attention | À corriger | To confirm, see below. |
| Map page | Every check passes | Toutes les vérifications réussissent | As `vérification` / `échouent` on the street page. |
| Map page | Key to the map | Légende de la carte |  |
| Map page | Whole city | Toute la ville |  |
| Map page | Zoom in / Zoom out | Zoom avant / Zoom arrière |  |
| Map page | Search places | Rechercher des lieux |  |
| Map page | 12 places match · showing the first 8 | 12 lieux correspondent · 8 premiers affichés |  |
| Map page | as first laid out | telle que tracée au départ | To confirm, see below. |
| Map page | Press again to start over | Appuyez de nouveau pour recommencer | `Recommencer` as on the street page. |
| Map page | Editors (the navigation) | Éditeurs |  |
| Map page | Sheet tools | Outils de la feuille | To confirm, see below. |
| Map page | Area rules (the panel) | Règles de zone | To confirm, see below. |
| Map page | Network checks (the panel's section) | Vérifications du réseau |  |
| Map page | finding (of a network check) | constat | `1 constat`, `aucun constat`. |
| Map page | dead end (a street that ends at a node of its own) | cul-de-sac | `Culs-de-sac`. To confirm. |
| Map page | Problem / Notice (a finding's severity) | Problème / À noter |  |
| Map page | Cycling links | Liens cyclables |  |
| Map page | Pedestrian street access | Accès aux rues piétonnes |  |
| Map page | Crossings (the network check) | Passages pour piétons | `passage pour piétons`, as in the junction. |
| Map page | Lane counts | Nombre de voies |  |
| Map page | Transit corridors | Axes de transport en commun |  |
| Map page | Walking routes (the network check) | Parcours piétons |  |
| Map page | block (the stretch of street between two junctions) | îlot | `îlot` for the block, as in `longueur d’îlot`; to confirm. |
| Map page | area (of a restriction) | zone |  |
| Map page | outline (of an area) | contour |  |
| Map page | Rules over an area (the tab's heading) | Règles sur une zone | To confirm, see below. |
| Map page | corner (of an outline) | coin | Not `sommet`. |
| Map page | Declare an area | Déclarer une zone |  |
| Map page | Redraw | Retracer |  |
| Map page | Car-free | Zone sans voitures | To confirm, see below. |
| Map page | Bus and bike only | Autobus et vélos seulement | To confirm, see below. |
| Map page | Speed limit | Limite de vitesse |  |
| Map page | No parking or loading | Stationnement et chargement interdits | To confirm, see below. |
| Map page | Conflicts with an area rule | En conflit avec une règle de zone |  |
| Map page | Bus route | Ligne d’autobus | A numbered service (`ligne 24`); `itinéraire` is the path it takes. |
| Map page | All routes (a street's total buses per hour) | Toutes les lignes | `ligne`, as `Bus route`. |
| Map page | Time period (of the transit layer) | Plage horaire | As a period of a day's schedule. |
| Place search (home page) | Find a place | Chercher un lieu | `lieu`, as on the map page. |
| Place search (home page) | Find / Open (the button) | Chercher / Ouvrir |  |
| Place search (home page) | 2 places found | 2 lieux trouvés | `0` and `1` are singular: `1 lieu trouvé`. |
| Place search (home page) | Use the arrow keys, then Enter | Utilisez les flèches, puis Entrée | `Entrée` as the key's name (`ui-key-enter`). |
| Place search (home page) | Getting the streets of X… | Chargement des rues de X… | X is the place's own name, so no contraction (`de Le Plateau` is possible and left as it is). |
| Place search (home page) | the roads … could not be fetched | les rues … n’ont pas pu être obtenues | The roads are `rues`, as everywhere in the app. The error in brackets is the browser's own, not translated. |
| Place search (home page) | storage (the browser's) | stockage |  |
| Place search (home page) | tile index | index des tuiles | Never shown to a person today: the loader goes on without it. |
| About page | Redesign the streets of your city | Réaménagez les rues de votre ville | `réaménager` for redesigning a street, `réorganiser` for Arrange. |
| About page | rearrange (a street) | réorganiser | As Arrange on the street page. |
| About page | About CityLoom | À propos de CityLoom | The page's heading and window title; the top bar's link is `À propos`. |
| About page | Skip to the introduction | Aller à la présentation | `Aller à`, as the home page's skip link `Aller à vos projets`. |
| About page | Open your projects | Ouvrir vos projets | The About page's button; it opens the list, never a map. |
| Top bar | Pages (the bar's links, as a landmark) / Projects / About | Pages / Projets / À propos |  |
| Home page | home (the brand link) | accueil |  |
| Home page | CityLoom projects (window title) | Projets CityLoom | As `Carte de la ville CityLoom`. |
| About page | Streets © OpenStreetMap contributors | Rues © les contributeurs d’OpenStreetMap | OpenStreetMap's own French credit is `© les contributeurs d’OpenStreetMap`. |
| About page | placeholders (the rules the checks use) | provisoires | As the map page's `exemples`; to confirm, see below. |
| Junction | junction | jonction | As in the city's names (`Jonction 4`); `intersection` only in the Atlas name `L2`. |
| Junction | arm (one street at a junction) | branche | Not shown alone: an arm is said `Rue (nord)`. |
| Junction | north, north-east … (in a sentence) | nord, nord-est, est, sud-est, sud, sud-ouest, ouest, nord-ouest | Lowercase in brackets after the street: `Rue Principale (nord)`. |
| Junction | N, NE, E, SE, S, SW, W, NW (tags) | N, NE, E, SE, S, SO, O, NO |  |
| Junction | control (how a junction is run) | signalisation | `Signalisation : feux de circulation` in the history. |
| Junction | No control | Aucune signalisation | To confirm, see below. |
| Junction | Side streets stop | Arrêt sur les rues secondaires | To confirm, see below. |
| Junction | All-way stop | Arrêt toutes directions |  |
| Junction | Traffic signal | Feux de circulation | Plural, as in Québec; lowercase in a sentence. |
| Junction | Roundabout | Carrefour giratoire |  |
| Junction | turbo roundabout | giratoire turbo | To confirm. `carrefour giratoire` is the app's word for a roundabout; the literature says `giratoire turbo`. |
| Junction | basic, egg, knee, spiral, rotor (the turbo layouts) | de base, en œuf, en genou, en spirale, rotor | To confirm. The Dutch names (basis, ei, knie, spiraal, rotor) as French-language sources translate them. |
| Junction | mini, regular, medium, large (the turbo blocks) | mini, normale, moyenne, grande | To confirm. Said after `taille`: `taille normale`. |
| Junction | main road (of a turbo roundabout) | axe principal | To confirm. |
| Junction | single lane (a roundabout) | une seule voie |  |
| Junction inspector | Move the two entry lanes to the other street (a knee turbo) | Mettre les deux voies d’entrée sur l’autre rue | To confirm. |
| Junction | crossing (for people on foot) | passage pour piétons |  |
| Junction | Only one street here carries traffic | Une seule rue ici accueille la circulation | A pedestrian arm is not a street of traffic. |
| Junction | refuge island | îlot refuge |  |
| Junction | bulb-out (curb extension) | avancée de trottoir | As the Atlas's bus bulb (`Avancée de trottoir pour autobus`). |
| Junction | corner radius / Corner after X | rayon / Coin après X |  |
| Junction | bearing | orientation |  |
| Junction | offset (of an arm) | décalage |  |
| Junction | lane (driving) | voie |  |
| Junction | bus lane | voie réservée aux autobus | Across a roundabout's middle: `voie d’autobus par le centre`. |
| Junction | cycle track | piste cyclable |  |
| Junction | turn / left turn / straight on / right turn | virage / virage à gauche / tout droit / virage à droite |  |
| Junction | allowed / not allowed (a turn) | permis / interdit |  |
| Junction | add / remove (at the end of a history label) | ajout / retrait | Nouns, as on the street page. |
| Junction | approach measure | mesure d’approche |  |
| Junction | end zone (the street's zone at the junction, drawn to its boundary) | zone d’extrémité | `Chaque zone d’extrémité dépasse sa ligne d’arrêt`. |
| Junction | Approaches (the check on the end zones and their transitions) | Approches | `jn-check-approach`. Not the inspector’s `À l’approche` (the transit measures’ list, `mesure d’approche`): that one is about where on the street a measure stands, this check is about whether the end zone holds the stop line, the arrows and the transition. |
| Junction | next zone (the zone across the end zone's boundary, in the arm's sentence) | zone suivante | `Zone suivante : Zone 2`. |
| Junction | turn management | gestion des virages |  |
| Junction | dead end | cul-de-sac |  |
| Junction | Right-in/right-out | Entrée et sortie à droite seulement | As the Atlas name `L3`; shortened to `Entrée et sortie à droite` where it says why a turn is blocked. |
| Junction | queue jump (G1 to G3) | voie de dépassement de file | Singular forms of the Atlas names: `Voie décalée de dépassement de file`, `… en bordure de trottoir`, `Voie virtuelle …`. |
| Junction | bus gate (H1, H2) | porte d’autobus | `à feux de signalisation`, `à cédez le passage`, as the Atlas names. |
| Junction | Signal-protected on-street platform | Quai sur rue protégé par des feux |  |
| Junction | Crossing distance | Distance de traversée | A check's label; the other check labels are whole sentences (`Les voies couvrent chaque virage`). |
| Junction | Sidewalk survives the corner / eats the sidewalk | Le trottoir survit au coin / gruge le trottoir | `gruger` is Québec usage; to confirm, see below. |
| Junction | One check needs attention: … | Une vérification est à corriger : … | As the map's `À corriger`. |
| Junction | Started over from the junction as it is today | Retour à la jonction telle qu’elle est aujourd’hui |  |
| Junction | Points at banned turns: … | Voies menant à des virages interdits : … | A check's failing detail; the lanes are its subject. |
| Junction page | Junction in 2.5D (the drawing's heading and the title block) | Jonction en 2,5D |  |
| Junction page | Junction editor (the drawing’s group) | Éditeur de la jonction |  |
| Junction page | Edited / As imported (title block) | Modifiée / Telle qu’importée | Feminine, agreeing with `jonction`; the street page's are `Modifié` / `Tel qu’importé`. |
| Junction page | Data (title block) | Données |  |
| Junction page | To cross / Lanes in | À traverser / Voies entrantes | Columns of the Getting across table; a street with no crossing says `aucun` (a `passage`). |
| Junction page | Crossing / Merging / Splitting / All (conflict points) | Croisement / Convergence / Divergence / Total |  |
| Junction page | path (of a turn) | trajectoire |  |
| Junction page | Junction today | Jonction aujourd’hui | As the city's history label. |
| Junction page | 2.5D view of the junction / Roundabout / Raised table (the drawing’s label) | Vue en 2,5D de la jonction / Carrefour giratoire / Carrefour surélevé |  |
| Junction page | Bus only (road marking) | Autobus seulement |  |
| Junction page | Details (the left panel's button) | Détails |  |
| Junction page | Streets (a notes tab) | Rues | Checks and Changes are the shell's `Vérifications` / `Modifications`. |
| Junction page | Where paths meet | Où les trajectoires se rencontrent |  |
| Junction page | Key to the strips (the legend) | Légende des bandes |  |
| Junction page | turn a street (keyboard list) | faire pivoter une rue | As the street’s turn. |
| Junction inspector | Junction control (a heading) | Signalisation de la jonction |  |
| Junction inspector | Smaller / Larger / Narrower / Wider / Tighter / Closer / Farther / Shorter / Longer by 0.5 m (steppers) | Réduire / Agrandir / Rétrécir / Élargir / Resserrer / Rapprocher / Éloigner / Raccourcir / Allonger de 0,5 m | Verbs, as the street page's `Élargir de` / `Rétrécir de`, so nothing agrees with a gender. |
| Junction inspector | Shift left / right by 0.1 m | Décaler de 0,1 m vers la gauche / la droite |  |
| Junction inspector | Turn anticlockwise / clockwise by 5° | Faire pivoter de 5° dans le sens antihoraire / horaire | As the street’s turn, `Faire pivoter`. No space before `°` (an angle). |
| Junction inspector | 1.0 m to 15.0 m (a field's range) | De 1,0 m à 15,0 m |  |
| Junction inspector | Size of the roundabout / m across | Taille du carrefour giratoire / m de diamètre |  |
| Junction inspector | Track width / Track around the outside | Largeur de la piste / Piste tout autour, à l’extérieur |  |
| Junction inspector | Bus lane through the middle / No bus lane | Voie d’autobus par le centre / Aucune voie d’autobus | As the selection's `Voie d’autobus par le centre`. |
| Junction inspector | the ring (of a roundabout) | l’anneau |  |
| Junction inspector | Curb radius | Rayon de la bordure |  |
| Junction inspector | Lane 2 of 2 / the only lane / nearest the middle / nearest the curb | Voie 2 sur 2 / la seule voie / la plus près du centre / la plus près de la bordure |  |
| Junction inspector | Left / Straight on / Right to X (where a lane goes) | À gauche / Tout droit / À droite vers X |  |
| Junction inspector | Where this lane goes / Select the whole street | Où mène cette voie / Sélectionner toute la rue |  |
| Junction inspector | Set back from the junction | Retrait par rapport à la jonction | As the history's `en retrait de`. |
| Junction inspector | 2 stages of 9.0 m / 11.4 m to cross | 2 traversées de 9,0 m / 11,4 m à traverser |  |
| Junction inspector | Halfway island / Refuge island in the middle | Îlot à mi-traversée / Îlot refuge au centre |  |
| Junction inspector | Left / Right curb bulge | Avancée de trottoir à gauche / à droite | As the history's bulb-out. |
| Junction inspector | Shorten the crossing | Raccourcir la traversée |  |
| Junction inspector | Transit priority / At the approach / Bus stop / Turns | Priorité au transport en commun / À l’approche / Arrêt d’autobus / Virages |  |
| Junction inspector | Transit modal filter | Filtre modal pour le transport en commun | As the Atlas name `N1`. |
| Junction inspector | Direction (of an arm) | Orientation | The glossary's bearing. |
| Junction inspector | Shift sideways | Décalage latéral |  |
| Junction inspector | Open the cross-section | Ouvrir la coupe transversale | As the map page's `Ouvre la coupe transversale de la rue`. |
| Junction inspector | Lanes coming in | Voies entrantes | As the Getting across table's column. |
| Junction inspector | Raised table | Carrefour surélevé | To confirm, see below. |
| Junction inspector | Continuous sidewalk | Trottoir continu | To confirm, see below. |
| Junction inspector | Bike box | Sas cyclable | To confirm, see below. |
| Junction inspector | Protected corner | Coin protégé | To confirm, see below. |
| Junction inspector | On call / On recall (a crossing of a signal, #60) | Sur appel / En rappel |  |
| Junction inspector | Push button (a crossing's detection) | Bouton-poussoir |  |
| Junction inspector | Passive detection (kerbside radar, infrared or video, CLM-17) | Détection passive |  |
| Junction inspector | Cancelled (a call whose pedestrian left before the walk) | Annulé (appel) | `Annulés` in the totals; `Annulé : parti après 30 s d’attente` in each call's row. |
| Junction inspector | Walk (the pedestrian signal) / Walks skipped | Marche / Marches omises | As the plan's bounds, `marche de 7 s`. |
| Junction inspector | Actuated / On recall (a street's signal phase, CLM-12) | À la demande / En rappel | `Rue à la demande`; `En rappel` as for a crossing (#60). To confirm, see below. |
| Junction inspector | Vehicle actuation (the section) | Actionnement par les véhicules | To confirm, see below. |
| Junction inspector | Minimum green / Maximum green | Vert minimal / Vert maximal |  |
| Junction inspector | Gap (passage time) | Intervalle de passage | To confirm, see below. |
| Junction inspector | Vehicles an hour | Véhicules par heure | `véh./h` beside a field. |
| Junction inspector | Skipped / Extended / Ended early (an actuated phase's greens) | Omises / Prolongées / Terminées tôt | Feminine plural, as the greens of `Phases à la demande` in the table; `omis`, `prolongé`, `terminé tôt` said of `son vert`. |
| Junction inspector | Approach (the street's traffic entering the junction) | Approche |  |
| Junction inspector | Bicycle detection (the section, CLM-13) | Détection des vélos | To confirm, see below. |
| Junction inspector | Bike movement (a street's cyclists through the junction) | Mouvement vélo | `Vélos de Rue X vers Rue Y` names one. To confirm, see below. |
| Junction inspector | On detection / On recall (a bike movement) | Sur détection / En rappel | `En rappel` as for a crossing (#60) and a street's phase (CLM-12). To confirm, see below. |
| Junction inspector | Cyclists an hour | Cyclistes par heure |  |
| Junction inspector | Minimum green and clearance (a bicycle call's) | Vert minimal et dégagement | As the pedestrian calls' `dégagement` and actuation's `vert minimal`. |
| Junction inspector | Extended (a movement's calls whose green was lengthened) | Prolongés | Masculine plural, as the calls (`appels`) in the table. |
| Junction inspector | Transit signal priority (the section, CLM-14) | Priorité aux feux pour le transport en commun | Not `Priorité au transport en commun`, the street's fold of transit measures. To confirm, see below. |
| Junction inspector | Early green (a bus's priority) | Vert hâtif | To confirm, see below. Not `Avance pour le transport en commun`, the fixed transit lead of a street's timing. |
| Junction inspector | Green extension (a bus's priority) | Prolongation du vert | To confirm, see below. |
| Junction inspector | Buses an hour | Autobus par heure | `autobus` is invariable: `1 autobus`, `12 autobus`. |
| Junction inspector | On arrival / Delayed (a bus) | À l’arrivée / Retardés | Masculine plural, as the buses (`autobus`) in the table. |
| Junction inspector | Delay moved to other approaches | Retard reporté sur les autres approches | `Retard reporté sur les autres` as the table's column. |
| Junction inspector | Emergency vehicle pre-emption (the section, CLM-15) | Préemption pour les véhicules d’urgence | To confirm, see below. `préempter les feux` for the verb. |
| Junction inspector | Pre-emption on / off | Préemption activée / désactivée | Feminine, as `la préemption`: the radios are `Activée` / `Désactivée`. |
| Junction inspector | Emergency call / Emergency calls an hour | Appel d’urgence / Appels d’urgence par heure |  |
| Junction inspector | Time to green (an emergency call's) | Délai avant le vert | `Délai avant le vert le plus long` as the totals' column. |
| Junction inspector | Safe entry (the longest a call takes to reach its green) | Entrée sécuritaire | `sécuritaire` is the Québec usage. To confirm, see below. |
| Junction inspector | Pre-empted / Delayed (road users an emergency call held up) | Préemptés / Retardés | Masculine plural, as the road users (`piétons`, `véhicules`) they count. |
| Junction inspector | Time-of-day plans (the section, CLM-16) | Plans selon l’heure | To confirm, see below. |
| Junction inspector | Default plan | Plan par défaut | A plan's name is quoted: `le plan « Nuit »`. |
| Junction inspector | Plan shown and edited | Plan affiché et modifié |  |
| Junction inspector | Weekly schedule | Horaire de la semaine |  |
| Junction inspector | Period (of a day's schedule) | Plage horaire | `ses 2 plages horaires`. To confirm, see below. |
| Junction inspector | Weekdays (Monday to Friday) / Saturday / Sunday | En semaine (du lundi au vendredi) / Samedi / Dimanche | In a sentence `en semaine`, `le samedi`, `le dimanche`. |
| Junction inspector | Which plan runs / runs (a plan) | Quel plan s’applique / s’applique |  |
| Junction inspector | Response settings (a plan's calls, actuation, detection, priority, pre-emption) | Réglages de réponse | To confirm, see below. |
| Account page | Account | Compte | As the header's menu. |
| Account page | Sign in / Sign out | Se connecter / Se déconnecter | `se connecter` to confirm, see below. |
| Account page | Link (a sign-in) | Associer | To confirm, see below. |
| Account page | Unlink | Dissocier | To confirm, see below. |
| Account page | Delete (an account) | Supprimer |  |
| Account page | Store on the server | Stocker sur le serveur |  |
| Account page | Keep on this device | Conserver sur cet appareil |  |
| Account page | This choice is recorded | Ce choix est enregistré |  |
| Account page | for now | pour le moment |  |
| Account page | the server copy | la copie sur le serveur |  |
| Account page | Encrypted / Not encrypted | Chiffré / Non chiffré | As the accounts' `chiffré`. |
| Account page | area rules | règles de zone | As the map page. |
| Sync | Synced / Not synced yet / Syncing is paused / Some work on the server cannot be read by this version of CityLoom | Synchronisé / Pas encore synchronisé / La synchronisation est suspendue / Une partie du travail sur le serveur est illisible pour cette version de CityLoom | `synchroniser`, `synchronisation` (not `sync`). |
| Sync | Updated from another device | Mis à jour depuis un autre appareil | Announcement. |
| Sync | Your change to this place was replaced by a later one | Votre modification de ce lieu a été remplacée par une plus récente | `lieu`, as on the map page. |
| Archive | Design archive / Export design / Import design | Archive de conception / Exporter la conception / Importer une conception | `conception` for design work; `lieu` for a place. |
| Archive | Presentation (of a project) | Présentation | The talk a project holds; `The presentation differs.` is `La présentation diffère.` |
| Presentation panel | Design shown as After | Aménagement montré comme « Après » | The choice of the scenario a presentation shows; `aménagement` as the sentences about a design, `Après` as the map's Before / After switch. |
| Presentation | Present / Start full screen / Leave / Previous / Next | Présenter / Démarrer en plein écran / Quitter / Précédent / Suivant | The map panel's link to the presenting page and that page's buttons. |
| Share page | Presentation link / Copy presentation link | Lien vers la présentation / Copier le lien vers la présentation | The share link that opens straight into the presentation. |
| Presentation | seen from above / Drawn the same as Before. | en vue de dessus / Dessin identique à celui d’avant. | What a screen reader is told a street's map draws; `en vue de dessus` agrees with a street's name of either gender. |
| Presentation | Make ready to run offline / Ready to run offline / Out of date | Préparer pour l’utilisation hors ligne / Prête à fonctionner hors ligne / Périmée | The button and the line beside it; `hors ligne` as elsewhere, the feminine for the presentation. |
| Archive | Keep mine / Use the archive's | Garder les miens / Utiliser ceux de l’archive | Conflict choice. |
| Every page of a project | Read-only (a design opened to look at, not change) | Lecture seule | The tag in the top bar; the sentences say `aménagement` for the design (`Cet aménagement est ouvert en lecture seule`), as the street notes do. |
| Street and junction pages | Scenario / Baseline | Scénario / Référence | A named alternative design of a place, beside its baseline (the design the map shows). |
| Street and junction pages | Design shown | Conception affichée | As the archive's `conception`. |
| Street and junction pages | Duplicate / Rename | Dupliquer / Renommer |  |
| Comparison page | Compare designs (the page's title, `cmp-title`; the scenario row's link) | Comparer les conceptions | As the archive's `conception`: `Comparer les conceptions · Rue Principale`. |
| Comparison page | Design A / Design B (the two menus) | Conception A / Conception B | The columns say `A : Référence`, `B : Voie cyclable plus large`. |
| Comparison page | What differs in B / Also differs in: … | Ce qui diffère dans B / Diffère aussi par : … | The other things are named with their article: `les limites de vitesse`, `le carrefour surélevé`. |
| Comparison page | Passes only in B / Fails only in B | Réussite seulement dans B / Échec seulement dans B | Nouns, as the street notes’ `réussite` / `échec`, so they agree with any check’s name. |
| Comparison page | Added / Removed (a piece) | Ajout / Retrait | `Ajout : voie de circulation, 3,00 m`; nouns, so they agree with any piece. |
| Comparison page | Streets (the junction’s group of lines) | Rues | As the junction’s first tab: an arm is not shown alone (`branche`). |
| Comparison page | the raised table (another thing that differs at a junction) | le carrefour surélevé | The junction inspector’s `Carrefour surélevé`. |
| Sync | merged (your work with your account) | fusionné avec votre compte | `0` and `1` are singular: `1 lieu envoyé`, `0 lieu reçu`. |
| Home page | project | projet | A named container of the person's work, tied to one area. |
| Home page | Your projects / New project / First project | Vos projets / Nouveau projet / Premier projet |  |
| Home page | area (of a project) | lieu | As the place search: not `zone`, which is an area rule's. |
| Home page | Town or city (the create form’s field and the label before a project’s, `project-place`) | Ville ou village | The field takes any named place; in a sentence it stays a `lieu`; `zone` is kept for area rules (`règles de zone`) and the map’s drawn areas. |
| Home page | It cannot be changed once the project is created. (`project-place-hint`) | Le lieu ne peut plus être changé une fois le projet créé. |  |
| Home page | covered (a place CityLoom has streets for) | couvert | `CityLoom couvre les lieux qui ont des rues nommées dans les régions métropolitaines …` |
| Home page | map data | données cartographiques |  |
| Home page | Getting the streets… / Try again / Use the current streets | Chargement des rues… / Réessayer / Utiliser les rues actuelles | As the place search’s `Chargement des rues de X…`. |
| Home page | Montréal (a metropolitan area of the catalogue, `place-metro-montreal`) | Montréal | The same in both languages. |
| Home page | Toronto, Vancouver (metropolitan areas, `place-metro-toronto`, `place-metro-vancouver`) | Toronto, Vancouver | The same in both languages. |
| Home page | city, town, village, hamlet (what a place of the list is, `place-kind-*`) | `ville`, `petite ville`, `village`, `hameau` | `town` is `petite ville` to tell it from `city`; to confirm. |
| Home page | neighbourhood (a place of the list) | `quartier` |  |
| Home page | district (OpenStreetMap's `suburb` and `quarter`, parts of a city larger than a neighbourhood) | `secteur` | Not `banlieue` (a suburb outside a city) nor `arrondissement` (not each is one). To confirm. |
| Home page | municipality (a place of the list) | `municipalité` |  |
| Home page | near X (the place a place of the list is near, `place-near`) | `à proximité : X` | X is a place's own name; the colon avoids `près de` and its elision before a vowel. |
| Home page | Changed (a date) | Modifié le | Dates read `12 novembre 2026`, `1er mars 2026`. |
| Timeline page | Timeline (the page of a project's milestones) | Chronologie | `Chronologie de Plateau`. |
| Timeline page | Milestone (a named snapshot of a project's work) | Jalon | `Enregistrer un jalon`; `jalon` is also the project-management word, which is the sense kept. To confirm, see below. |
| Timeline page | Restore (put the work back as a milestone had it) | Restaurer | `Restaurer ce jalon`; the work now is first saved as a milestone, `Avant la restauration de …`. |
| Timeline page | Compare with now | Comparer avec maintenant | A place that differs is `Ajouté depuis`, `Retiré depuis` or `Modifié`. |
| Timeline page | rule (of an area, in a milestone's count) | règle | `2 rues, 0 jonction, 1 règle`; the area rule itself is `Règle de zone`. |

## Terms to confirm

`service worker` stays in English in the French documentation: no OQLF fiche was found for it (`travailleur de service`
is seen elsewhere).

Chosen as the most standard Québec term, but a native speaker (the owner) should confirm them; the meaning in the catalogue leaves room for another. Alternatives marked (suggestion) were proposed by a reviewer or implementer and are not from the owner's list.

| English | Chosen | Alternative |
| --- | --- | --- |
| Transit lane | `Voie réservée au transport en commun` | `Voie réservée aux autobus`, if it is only ever a bus lane |
| Bike lane | `Piste cyclable` | `Bande cyclable`, if it is only a painted lane |
| Utility pole | `Poteau de services publics` | `Poteau d’électricité`, `Poteau de service` |
| Bus station | `Station d’autobus` | `Gare d’autobus`, for a terminal |
| Bikeshare station | `Station de vélos en libre-service` | `Station BIXI` (brand-like) |
| Bike rack | `Support à vélos` | `Support à vélo` |
| Furniture (group) | `Mobilier urbain` | |
| Utilities (group) | `Services publics` | |
| Shoulder | `Accotement` | `Bas-côté` (used elsewhere in the francophonie) |
| Queue-Jump Lane | `Voie de dépassement de file` | `Voie de contournement de file` (suggestion) |
| Virtual Queue-Jump Lane | `Voie virtuelle de dépassement de file` | |
| Bus Bulbs | `Avancées de trottoir pour autobus` | `Saillies de trottoir` (suggestion) |
| Bus Gates | `Portes d’autobus` (`à feux de signalisation`, `à cédez le passage`) | |
| On-Street Platforms | `Quais sur rue` | |
| Transit Signal Priority | `Priorité aux feux pour le transport en commun` | |
| Planted (material, curb) | `Plate-bande` (material), `Planté` (curb) | |
| Change N (changes table) | `Variation N` | |
| Yield (as in Yield-Controlled Bus Gates) | `cédez le passage` | the earlier spelling `cédez-le-passage` was replaced; check with a Québec reviewer |
| Walking (mode) | `Marche` | `Déplacement à pied` (suggestion) |
| Unnamed {class} street (city names) | `Rue { $class } sans nom` | The class is an adjective: `autoroutière`, `artérielle`, `collectrice`, `locale`. A motorway has its own message, `Autoroute sans nom`, because `rue autoroutière` is not said. |
| Junction N (city names) | `Jonction N` | `Intersection` is also used in Québec; `jonction` follows the app's junction editor. |
| Main Street junction (one street) (city names) | `Jonction Rue Principale` |  |
| End of X (city names) | `Bout de X` | In a sentence: `le bout de X`. Alternatives: `extrémité de X`, `fin de X`. |
| Stretch (of a street) | `tronçon` | `zone` (no longer said of a street; kept for `zone scolaire` and the map’s areas), `section` (taken by the cross-section, `coupe`), `segment` (the model’s word for a piece), `secteur` |
| Boundary between stretches | `limite` | `frontière`, `séparation` |
| Connection on X (city names) | `Raccordement sur X` | In a sentence: `un raccordement sur X`; in a street's own heading, where X is that street, just `un raccordement`. |
| An unnamed {class} street, in a sentence (city names) | `une rue { $class } sans nom` | For a place on an unnamed road: `Raccordement sur une rue locale sans nom`. A motorway: `une autoroute sans nom`. |
| End of an unnamed street (city names) | `Bout d’une rue locale sans nom` | Its own message because `de` elides before `une`; in a sentence: `le bout d’une rue locale sans nom`. |
| Cannot be drawn with the streets as they are (city names) | `Ne peut pas être dessinée avec les rues telles qu’elles sont` |  |
| Needs attention (map page) | `À corriger` | `Attention requise`, `À vérifier` (suggestion) |
| as first laid out (map page) | `telle que tracée au départ` | `telle qu’aménagée à l’origine` (suggestion) |
| Sheet tools (map page, a toolbar's name) | `Outils de la feuille` | `Outils` (suggestion) |
| place (map page) | `lieu` | `endroit` (suggestion) |
| Car-free (an area rule) | `Zone sans voitures` | `Sans voitures` (shorter, as the English) |
| Bus and bike only (an area rule) | `Autobus et vélos seulement` | `Réservée aux autobus et aux vélos` (suggestion) |
| No parking or loading (an area rule) | `Stationnement et chargement interdits` | `Interdiction de stationner et de livrer` (suggestion) |
| Area rules (the map's panel) | `Règles de zone` | `Restrictions de zone` (suggestion) |
| Rules over an area (the tab's heading) | `Règles sur une zone` | `Règles d’une zone` (suggestion) |
| Changed (map page: a place's tag `map-changed`, `map-state-changed`; the hero drawing's `map-svg-changed`) | `Modifié` (agrees with `lieu`) | `Modifiée`, agreeing with the `rue` or `jonction` it marks (both feminine) |
| Find a place, like Kreuzberg, Berlin (home page) | `Chercher un lieu, comme Kreuzberg, Berlin` | `Chercher un lieu, par exemple Kreuzberg, Berlin` (suggestion) |
| Searching… (home page) | `Recherche en cours…` | `Recherche…` (suggestion) |
| Redesign (home page) | `Réaménagez` | `Repensez` (suggestion) |
| placeholders (home page: the widths and rules are placeholders) | `provisoires` | `des exemples`, as the map page's fine print (suggestion) |
| No control (junction) | `Aucune signalisation` | `Sans contrôle`, `Aucun contrôle` (suggestion) |
| Side streets stop (junction) | `Arrêt sur les rues secondaires` | `Arrêt sur la rue secondaire`, `Priorité à la rue principale` (suggestion) |
| control (junction: how it is run) | `signalisation` | `contrôle`, `régulation` (suggestion) |
| Junction (the editor's word) | `jonction` | `intersection`, `carrefour` (both usual in Québec) |
| eats the sidewalk (junction check) | `gruge le trottoir` | `empiète sur le trottoir` (suggestion, more neutral) |
| bulb-out (junction) | `avancée de trottoir` | `saillie de trottoir` (suggestion) |
| Signal has room (junction check) | `Les feux ont de la place` | `Assez peu de rues pour des feux` is its passing detail; `Feux possibles` (suggestion) |
| Merging / Splitting (junction conflict points) | `Convergence` / `Divergence` | `Insertion` / `Séparation` (suggestion) |
| A signal takes turns (junction note) | `Les feux alternent les mouvements` | `Les feux attribuent le passage à tour de rôle` (suggestion) |
| Turn X (junction grip) | `Faire pivoter X` | `Tourner X` (suggestion) |
| Bus only (junction road marking) | `Autobus seulement` | `Réservé aux autobus` (suggestion) |
| (one way in) (junction inspector: a street a lane cannot go to) | `(sens unique vers la jonction)` | `(sens unique entrant)` (suggestion) |
| One way out (junction inspector) | `Sens unique sortant` | `Sens unique, en sortie seulement` (suggestion) |
| Bus lane along the way in (junction inspector) | `Voie réservée aux autobus en entrée` | `Voie réservée aux autobus à l’approche` (suggestion; `À l’approche` is already the approach measures' list) |
| Halfway island (junction inspector heading) | `Îlot à mi-traversée` | `Îlot refuge` (suggestion, shorter) |
| Curb radius (junction inspector) | `Rayon de la bordure` | `Rayon de bordure`, `Rayon du coin` (suggestion) |
| Gate distance upstream (junction inspector) | `Distance de la porte d’autobus en amont` | |
| Tighter (a corner, junction stepper) | `Resserrer` | `Réduire le rayon` (suggestion) |
| Getting across (junction notes heading) | `Traverser` | `Pour traverser`, `Traversées` (suggestion) |
| Feet (the unit, `Units::word()`) | `ft`, as in English | `pi`, the OQLF symbol for `pied`. Owner decision: French shows `ft` today. |
| Raised table (junction) | `Carrefour surélevé` | `Intersection surélevée`; `carrefour` is the word of `Carrefour giratoire`, where the app's own `Jonction` names a place of the city |
| Continuous sidewalk (junction) | `Trottoir continu` | `Trottoir traversant`, `Trottoir prolongé` (suggestion) |
| Bike box (junction) | `Sas cyclable` | `Case avancée pour cyclistes`, `Boîte vélo` (suggestion) |
| Protected corner / corner island (junction) | `Coin protégé`, `Îlot de coin` | `Intersection protégée`, `Îlot d’angle` (suggestion) |
| Section (the view toggle) | `Coupe` | `Coupe transversale` (longer, as the page's heading) |
| 2.5D (the view toggle) | `2,5D` | `2,5 D`, `Vue en 2,5D` (suggestion) |
| Showing the street in 2.5D (announcement) | `Rue affichée en 2,5D` | `Affichage de la rue en 2,5D` (suggestion) |
| Signal timing (junction) | `Réglage des feux` | `Phasage des feux`, `Programmation des feux` (suggestion) |
| Green, yellow, all-red (a signal’s intervals) | `Vert`, `Jaune`, `Rouge intégral` | `Tout rouge` for all-red (suggestion) |
| Transit early green (a head start for buses) | `Avance pour le transport en commun` | `Priorité de départ pour les autobus` (suggestion) |
| Cycle (a signal’s) | `Cycle` | `Durée du cycle` (suggestion) |
| Actuated (a street’s signal phase, CLM-12) | `À la demande` | `Actionné par les véhicules`, `À commande par les véhicules` (suggestion) |
| Vehicle actuation (the section) | `Actionnement par les véhicules` | `Détection des véhicules`, `Feux à la demande` (suggestion) |
| Gap, passage time (an actuated green’s) | `Intervalle de passage` | `Temps de passage`, `Intervalle entre véhicules` (suggestion) |
| Bicycle detection (the section, CLM-13) | `Détection des vélos` | `Détection cycliste` (suggestion) |
| Bike movement | `Mouvement vélo` | `Mouvement cyclable`, `Mouvement des vélos` (suggestion) |
| On detection (a bike movement) | `Sur détection` | `Sur appel` (the pedestrians’ term), `À la demande` (actuation’s) (suggestion) |
| Transit signal priority (the section, CLM-14) | `Priorité aux feux pour le transport en commun` | `Priorité aux feux pour autobus`, `Priorité au transport collectif aux feux` (suggestion) |
| Early green (a bus’s priority) | `Vert hâtif` | `Vert anticipé`, `Rappel prioritaire` (suggestion) |
| Green extension (a bus’s priority) | `Prolongation du vert` | `Prolongement du vert`, `Vert prolongé` (suggestion) |
| Emergency vehicle pre-emption (the section, CLM-15) | `Préemption pour les véhicules d’urgence` | `Priorité aux véhicules d’urgence`, `Préemption des feux` (suggestion) |
| Safe entry (an emergency call’s) | `Entrée sécuritaire` | `Entrée sûre`, `Transition sécuritaire` (suggestion) |
| Time-of-day plans (the section, CLM-16) | `Plans selon l’heure` | `Plans horaires`, `Programmation horaire des feux` (suggestion) |
| Period (of a day's schedule) | `Plage horaire` | `Période` (suggestion) |
| Response settings (a plan's) | `Réglages de réponse` | `Réglages des appels et de la détection` (suggestion) |
| Sign in (header) | `Se connecter` | `Ouvrir une session` (suggestion) |
| Signed in (an announcement) | `Votre session est ouverte.` | Not `Vous êtes connecté.`: it is gendered. Neutral forms pair with `Votre session est fermée.` and `Aucune session n’est ouverte.` |
| link (an account to another) | `associer` | `lier`, `rattacher` (suggestion) |
| unlink (a sign-in from an account) | `dissocier` | `délier`, `détacher` (suggestion) |
| Raised table (street element) | `Plateau surélevé` | `Dos d’âne allongé` (the road-safety term for a speed table; `plateau` is the common Québec municipal word) |
| Raised crossing | `Passage piéton surélevé` | `Traverse surélevée`, `Passage pour piétons surélevé` |
| Raised element (a table or a crossing, in the checks) | `Élément surélevé` | The common word for either kind in the checks' rows (`Éléments surélevés dégagés des arrêts…`) |
| Chicane (street element) | `Chicane` | The usual Québec road-safety word; to confirm |
| Modal filter (street element) | `Filtre modal` | The term used in Québec and France for a barrier that stops motor traffic and lets people on foot and bikes through; to confirm |
| build-out (of a chicane) | `avancée` | `saillie`, `avancée de trottoir` (a curb extension; to confirm) |
| ramp (of a raised table) | `rampe` | `pente` (the slope, not the thing) |
| boarding area (of a stop) | `aire d’embarquement` | `zone d’embarquement` (`zone` is the app's lengthways zone) |
| Timeline page | Milestone | `jalon` | `point de repère`, `version enregistrée`, `instantané` (a snapshot, but it reads as a photo) |
