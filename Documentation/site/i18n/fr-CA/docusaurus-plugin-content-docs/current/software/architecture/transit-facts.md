---
title: Les renseignements sur le transport en commun
sidebar_label: Transport en commun
slug: /architecture/transit-facts
---

# Les renseignements sur le transport en commun

Cette page suit ce que CityLoom sait des autobus d’une rue ou d’une jonction, des horaires jusqu’à la page. Le
travailleur calcule ces renseignements à l’avance, le serveur les fournit et la page les rattache à ses propres routes.
La provenance des horaires et leur chargement sont décrits sous
[Les flux de transport en commun](./data-model-server.md#les-flux-de-transport-en-commun), et la table qui conserve les
renseignements sous
[Les renseignements sur le transport en commun](./data-model-server.md#les-renseignements-sur-le-transport-en-commun).
Les chemins ci-dessous partent de `crates/`.

La page de la carte montre les lignes d’autobus et les fréquences des rues
([Comment la carte les montre](#comment-la-carte-les-montre)). Les pages de rue et de jonction montrent celles d’une
seule rue ou jonction, et la page de rue aussi les temps de parcours et les arrêts
([Comment les éditeurs les montrent](#comment-les-éditeurs-les-montrent)).

```mermaid
flowchart LR
  feeds[("Horaires chargés<br/>Postgres")]
  site["Le site<br/>tuiles des métropoles"]
  areas[("areas<br/>Postgres")]
  worker["cityloom_worker<br/>FactsJob"]
  facts[("transit_facts<br/>Postgres")]
  api["cityloom_api<br/>POST /api/transit"]
  page["Page<br/>TransitVm"]

  feeds --> worker
  site -- "SITE_URL" --> worker
  areas --> worker
  worker --> facts
  facts --> api
  api --> page
```

## Les unités

Les renseignements sont calculés une unité à la fois (`server/cityloom_worker/src/facts.rs`) :

- une **tuile** de l’une des régions métropolitaines `montreal`, `quebec`, `sherbrooke`, `trois-rivieres`, `saguenay`,
  `drummondville`, `ottawa-gatineau`, `toronto` et `vancouver` (`CITIES`), lue sur le site. Elle possède les rues dont le milieu, et les
  jonctions dont la position, sont dans le carré de la tuile, pour que la marge qu’une tuile partage avec ses voisines
  ne soit pas comptée deux fois;
- un **lieu conservé** de la table `areas`, que le serveur a importé à la demande. Il possède toutes ses rues et
  jonctions.

## Comment ils sont calculés

`unit_facts` (`transit/cityloom_transitmodel_builder/src/aggregate.rs`) reçoit les rues de l’unité, ses trajets
d’autobus d’OpenStreetMap et tous les horaires chargés.

- **Appariement.** La partie du tracé de chaque variante d’une ligne qui est dans l’unité (ou, sans tracé, ses arrêts
  qui s’y trouvent) est appariée aux rues (`matching.rs`); un point du tracé ou un arrêt à plus de 30 m de toute route
  reste non apparié. Seules les rues qui ont une voie (`way`) OpenStreetMap reçoivent des renseignements.
- **Lignes.** Chaque rue que parcourt une ligne reçoit, pour chaque sens et chaque saison du flux, les départs de ses
  variantes dans six périodes : en semaine, la pointe du matin (de 6 h à 9 h), le milieu de journée (de 9 h à 15 h), la
  pointe du soir (de 15 h à 18 h) et la soirée (de 18 h à 23 h), puis le samedi et le dimanche (de 7 h à 22 h). Les
  départs sont comptés au premier arrêt de la variante, le mercredi, le samedi et le dimanche retenus pour la saison.
  Le chiffre d’une rue est ce qui passe en un de ses points : là où une variante se termine sur la rue et qu’une autre
  y commence, comme à un terminus, chaque période retient le point le plus achalandé, et non la somme des deux. Des
  parties qui ont 10 m ou moins en commun ne font que se rejoindre.
- **Temps de parcours.** Pour chaque sens, saison et période, la médiane du temps que les départs mettent à traverser la
  rue, tirée de leurs heures de passage et interpolée entre les arrêts (`aggregate/travel.rs`). Une rue que le tracé
  d’une variante ne traverse pas d’un bout à l’autre n’en reçoit aucun temps.
- **Arrêts.** Chaque arrêt est placé sur la rue à laquelle il est apparié, avec le sens et les lignes qui le
  desservent.
- **Jonctions.** Chaque ligne qui passe par une jonction donne les voies d’où elle vient et où elle va, et indique si
  elle va tout droit, tourne à gauche, tourne à droite ou fait demi-tour, avec les départs de ses variantes pour chaque
  saison et chaque période. Le virage est
  lu sur le tracé des deux rues elles-mêmes, sur les 10 m de chacune les plus près de la jonction, et non à partir de la
  position de la jonction, qui peut être à côté d’elles. Une rue dont le tracé fait moins de 5 m, un reste du recul
  depuis ses jonctions, ne donne aucune direction par elle-même. Quand ses deux jonctions sont à 15 m ou moins, un même
  carrefour scindé en deux, elle prend la direction de la rue suivante que parcourt la ligne; un virage à travers elle
  est donc indiqué à la première d’entre elles. Quand elles sont plus éloignées, sa direction va de la fin de la
  dernière rue avec un tracé qui la précède au début de la suivante. L’éditeur, qui joint ces renseignements à ses rues, ne laisse pas non plus le virage écarter une branche de moins de 5 m
  lorsqu’aucune paire ne convient.
- **OpenStreetMap.** Une rue ou une jonction sans ligne venant d’un flux reçoit les trajets d’autobus qu’OpenStreetMap y
  indique, sans fréquence ni temps de parcours.

Les renseignements (`UnitFacts`, `transit/cityloom_transitmodel/src/facts.rs`) énumèrent leurs sources : le flux, la
version lue, le jour où elle a été récupérée, ses sociétés de transport et ses saisons. Un flux qui ne dit rien de
l’unité n’y figure pas.

## Quand ils sont calculés et comment ils sont conservés

- Après chaque actualisation hebdomadaire des flux, le lundi, toutes les tuiles, puis tous les lieux conservés. Cette
  actualisation n’a lieu qu’avec une `TRANSITLAND_API_KEY`, et aucune n’a lieu au démarrage : après un déploiement, une
  tuile sans renseignements attend la prochaine, à moins que le passage ci-dessous n’ait lieu.
- Au démarrage du travailleur, si des renseignements conservés sont d’une `FACTS_VERSION` antérieure et qu’un horaire
  est chargé, toutes les tuiles, puis tous les lieux conservés, avec ou sans la clé. Si aucun horaire n’est chargé, ils
  restent tels quels.
- Toutes les heures, les lieux conservés qui n’en ont pas, avec ou sans la clé.

Le travailleur lit les tuiles sur le site à l’adresse `SITE_URL`, qui doit être définie pour le travailleur. Sans elle,
les tuiles sont ignorées avec un avertissement, et les lieux sont tout de même calculés. Avec une
`TRANSITLAND_API_KEY` et sans `SITE_URL`, le travailleur l’indique aussi à son démarrage. Si aucun horaire n’est chargé,
les tuiles restent telles quelles.

Chaque ligne de `transit_facts` contient le JSON compressé avec gzip et une `stamp` : une empreinte de la version du
format (`FACTS_VERSION`), de la version de chaque flux et des données de l’unité. Une unité dont la `stamp` resterait la
même n’est pas recalculée; un changement au seul calcul ne prend donc effet que lorsque `FACTS_VERSION` est augmentée.

## Comment ils sont fournis

`POST /api/transit` (`server/cityloom_api/src/api/transit.rs`) répond à tous. Le corps de la requête désigne soit une région
métropolitaine et une à quatre de ses tuiles, `{"area", "tiles"}`, soit un lieu conservé par sa position et la date de
ses données, `{"lat", "lon", "data"}`. Dans les deux cas, il peut contenir `have`, la `stamp` de ce que le demandeur
détient. La réponse est l’une des suivantes :

- `{"stamp", "facts"}` : les renseignements des unités demandées, réunis sur une seule liste de sources;
- `{"unchanged": true}` : la `stamp` est celle du demandeur;
- `{"available": false}` : aucune des unités n’a de renseignements.

La route applique la vérification de l’en-tête `Origin`, sa propre limite de débit par adresse, une limite de 1 Kio pour
le corps de la requête et une limite de 32 Mio pour les renseignements décompressés d’une réponse. Elle construit deux
réponses à la fois; une requête qui attend son tour 5 secondes reçoit une réponse 503. Une position n’est envoyée que
dans le corps de la requête et n’est jamais journalisée.

## Comment la page les rattache

Les pages de la carte, de rue et de jonction font leur demande une fois leurs routes prêtes
(`editor/cityloom_editor/src/lib.rs`, `transit_facts`). Pour
une zone sans date, elles demandent toutes les tuiles situées à 500 m ou moins de la zone, soit la marge des tuiles : une
route appartient à la tuile qui contient son milieu, qui, pour une route entrant dans la zone, peut se trouver au-delà de
la limite d’une tuile. La
tranche du transport en commun (`transit/cityloom_transit/src/transit/`) découpe la réponse à la zone du lieu élargie de 100 m,
la conserve dans le navigateur sous `cityloom-transit:<area key>` et, à la visite suivante, affiche d’abord ce qui est
conservé. Elle
conserve avec eux la `FACTS_VERSION` de sa version, et ne déclare détenir leur empreinte (`have`) que si c’est la
sienne : un onglet resté sur une version antérieure laisse tomber les champs qu’il ne connaît pas.

Les routes de la page ne sont pas celles du travailleur : une rue peut être coupée au bord de la zone ou fusionnée.
`join` (`model.rs`) attribue à une route la rue enregistrée qui partage avec elle une voie OpenStreetMap, passe à 5 m au
plus de son milieu et la longe, la plus proche s’il y en a plusieurs. Elle inverse les sens quand la route va dans
l’autre direction, attribue chaque arrêt à une seule des routes qui ont pris sa rue, et trouve les routes par lesquelles
une ligne entre dans une jonction et en sort. De chaque source, elle montre une seule saison : celle qui comprend la
date du jour, sinon la prochaine, sinon la dernière. Un passage dans une jonction n’a un nombre d’autobus par heure que
si les deux routes qu’il emprunte ont une rue enregistrée, car rien d’autre ne dit dans quel sens il les parcourt.

La carte indique **Aucun horaire n’est disponible** quand les renseignements n’ont aucun flux parmi leurs sources, ou
quand rien n’est conservé et que le serveur n’a pas de renseignements ou n’a pas répondu.

## Comment la carte les montre

La couche **Transport en commun** de la carte (`map/cityloom_map/src/map/vm/transit.rs`) dessine les rues selon le nombre
d’autobus par heure. La carte n’utilise pas la tranche du transport en commun : elle déclare un port, `MapTransit`, que
`editor/cityloom_editor/src/lib.rs` réalise à partir de `TransitVm`. Les renseignements lui sont remis après coup, et la couche
apparaît à leur arrivée. Elle est la même sur les trois pages de carte, Rues (`map.html`), Transport collectif
(`transit.html`) et Vélo (`cycling.html`) : la case et la plage passent de l’une à l’autre.

- **Commandes.** La case **Afficher les autobus sur la carte** et la **Plage horaire**, à côté, sont au niveau de la
  ville dans les détails. Au départ, la couche est masquée et la plage est la pointe du matin en semaine. Les deux choix
  sont conservés dans le navigateur sous [`cityloom-map-transit`](./data-model-projects.md), pour tous les projets, et
  fonctionnent sur une carte en lecture seule. Sans horaire, les deux sont désactivés et la ligne **Aucun horaire n’est
  disponible** dit pourquoi, même là où OpenStreetMap indique des trajets.
- **Nombre.** Le nombre d’une rue est la somme de toutes ses lignes, dans les deux sens, pendant la plage choisie. Les
  tranches sont : moins de 5, de 5 à moins de 10, de 10 à moins de 20, 20 et plus (`transit/cityloom_transitmodel/src/map.rs`). Une rue qui
  a un horaire, mais aucun autobus pendant la plage, n’est pas dessinée.
- **Dessin.** Une tranche est un trait le long de chaque côté de la rue, à l’extérieur de celle-ci : il laisse dégagées
  la couleur, la mise en évidence et la sélection de sa propre rue, mais pas toujours celles des rues voisines
  ([Limites connues](#limites-connues)). Plus il y a d’autobus,
  plus le trait est large et plus sa couleur s’éloigne de celle du fond. Les trajets que seul OpenStreetMap connaît sont
  un trait gris tireté, **Fréquence inconnue**. Les traits passent par-dessus les éléments des rues et les mesures d’apaisement, et sous les usages en
  bordure de rue, les arrêts et les marques des jonctions. Appuyer sur un trait revient à appuyer sur sa rue; là où se
  trouve aussi une rue, un arrêt ou un usage en bordure de rue, c’est lui qui répond.
- **En mots.** Quand la couche est affichée, une légende nomme les tranches et une liste donne les rues de chacune, en
  commençant par celle où passent le plus d’autobus : huit rues, puis le nombre de celles qui restent. Appuyer sur une rue
  la montre.
- **Les détails d’une rue** énumèrent ses lignes, que la couche soit affichée ou non, chacune avec son nombre d’autobus
  par heure pendant la plage, son agence et le jour où son flux a été obtenu. Les trajets que seul OpenStreetMap connaît
  sont énumérés une fois par numéro (ou par nom, à défaut) et par agence, même si OpenStreetMap indique souvent chaque
  sens et chaque variante à part. Avant les lignes, **Toutes les lignes** donne le total de la rue pendant la plage,
  soit la somme qui fixe sa tranche, ou **Aucun autobus pendant cette plage horaire**. Aucun total n’est donné si aucune
  ligne n’a d’horaire, ni si celles qui en ont un ne font passer aucun autobus et que la fréquence d’une autre est
  inconnue. Le total donné ne compte pas les lignes dont la fréquence est inconnue.

## Comment les éditeurs les montrent

Ni la tranche de la rue ni celle de la jonction n’utilisent la tranche du transport en commun : chacune déclare un port,
`StreetTransitSource` et `JunctionTransitSource`, que `editor/cityloom_editor/src/lib.rs` réalise à partir du `TransitVm` de la
page. Rien n’est dessiné tant qu’il n’y a pas de renseignements. Les deux pages nomment la société de transport et le
jour où chaque flux a été récupéré; la page de rue les indique aussi à chaque temps de parcours quand un sens en a plus
d’un, et à chaque arrêt quand il y a plus d’un flux. Un trajet que seul OpenStreetMap connaît n’a ni fréquence ni temps de parcours.

- **La page de rue**, au niveau de la rue dans les détails, énumère les lignes de chaque sens avec leur nombre
  d’autobus par heure dans les six périodes, le temps de parcours prévu à l’horaire et les arrêts de l’horaire. Chaque
  sens est désigné par l’extrémité vers laquelle il va, avec le point cardinal quand les deux extrémités se lisent de la
  même façon, et par les deux extrémités de la rue quand elle forme une boucle. Un arrêt
  de l’horaire est **Sur votre rue** quand la rue en a un qui couvre sa position ou à 20 m ou moins (`STREET_STOP_M`),
  du côté où se fait la circulation dans son sens (de l’un ou l’autre côté là où les voies motorisées de la rue vont
  toutes dans le même sens, sans voie de circulation ni voie d’autobus à double sens), sinon **Absent de votre rue**, ou **Au-delà de cette rue** s’il tombe après une extrémité.
  **Ajouter l’arrêt** en place un de la longueur minimale du profil de normes, nommé comme dans l’horaire, en une seule
  étape qu’Annuler défait. Ce bouton n’est pas offert sur une page en lecture seule.
- **La page de jonction** énumère les passages des lignes dans la jonction, selon la rue par laquelle elles arrivent :
  ligne, virage, rue de sortie et autobus par heure. Le niveau d’une rue énumère les siens. La liste montre les lignes
  telles qu’elles circulent aujourd’hui, quoi que change l’aménagement.
- **La priorité aux feux** d’une rue part du nombre d’autobus par heure que l’horaire fait arriver par elle un matin de
  semaine, limité à 60; sans chiffre, elle part de 12. Le nombre enregistré ne change pas quand des renseignements
  arrivent plus tard. Quand il diffère du chiffre de l’horaire, la page le dit, et un bouton reprend ce chiffre. Ce chiffre est tiré des
  renseignements de la rue : il peut donc différer de la somme des virages énumérés comme arrivant par elle, puisqu’un
  autobus dont le trajet se termine à la jonction compte.

## Limites connues

- **Les lieux créés à la demande n’ont aucun trajet d’autobus d’OpenStreetMap en production.** Les découpes de routes à
  partir desquelles le serveur les importe ne contiennent que des voies (`way`). Là où aucun flux ne couvre un tel lieu,
  il n’a aucun renseignement sur les autobus.
- **Seuls Montréal, Toronto et Vancouver ont des renseignements par tuile.** Parmi les régions métropolitaines
  énumérées sous [Les unités](#les-unités), ce sont les seules dont les tuiles sont préparées à l’avance et déployées.
  Dans les autres, il n’y en a que pour les lieux créés à la demande.
- **Toronto et Vancouver n’ont aucun horaire.** Les flux sont ceux du Québec; leurs renseignements ne contiennent donc
  que les trajets d’autobus indiqués par OpenStreetMap.
- **L’appariement n’a pas été essayé sur des données réelles.** Le calcul est vérifié sur de petits réseaux et horaires
  inventés. Il n’a pas été confronté à un flux réel et à de vraies rues.
- Un morceau d’une rue coupée affiche le temps de parcours de toute la rue enregistrée.
- Au zoom 14, les traits d’une rue très desservie peuvent couvrir des rues voisines (en entier quand elles sont
  courtes) et cacher la couleur de leur état.
- Aux jonctions, les traits se prolongent à travers la rue transversale.
