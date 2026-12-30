---
title: L’éditeur de rue
slug: /street
---

# L’éditeur de rue

Modifier une rue, dessinée en 2,5D : réorganiser ses éléments et lire les vérifications.

## Détails et notes

Le panneau Détails montre ce qui a été choisi en dernier (la rue, une zone, un élément ou un tronçon le long de la rue)
sous le chemin qui y mène, Rue › Zone 1 › Voie de circulation, dont les étapes permettent de remonter. Les détails sont
à droite; les notes sont un tiroir sous le dessin, fermé au départ sur sa poignée (la ligne d’état et les onglets),
qu’un onglet ou la touche ] ouvre. Son onglet Incidence s’ouvre sur une fiche Dernière modification : après chaque
modification, annulation, rétablissement ou retour au départ (une opération groupée comme Rendre piétonne est une seule
modification), elle indique la largeur que chaque usage a gagnée ou perdue, puis les vérifications qui réussissent
maintenant et celles qui échouent maintenant, et dit si les vérifications se sont améliorées, dégradées ou les deux;
c’est une région vivante polie, mise à jour un instant après que les modifications se sont stabilisées. Le tableau des
largeurs est dessous.

## Transformer et les modèles

La boîte de dialogue Transformer, qui montre l’aperçu de chaque changement (la rue maintenant et après, et ce qui
change) avant qu’on l’applique, propose aussi cinq modèles de rue (rue commerciale, rue scolaire, voie verte de
quartier, corridor d’autobus, rue d’accès industriel) : chacun dispose des éléments ordinaires dans la zone choisie,
ajustés à la largeur de la rue, en une seule modification annulable que l’on peut ensuite continuer à modifier; un
modèle qui ne convient pas à la rue (une autoroute, ou une largeur hors de ce que le modèle peut servir) reste affiché,
désactivé, avec sa raison. La rue scolaire crée aussi une zone scolaire, dans la mesure où chaque partie convient : un
tronçon de la rue (ou la zone sélectionnée tout entière lorsqu’elle est trop courte pour en isoler un) avec une limite
de vitesse de 30 km/h et un plateau surélevé en son milieu; elle dit quelles parties elle a appliquées et lesquelles
elle a ignorées, et pourquoi, et un seul Annuler la défait entièrement.

## À hauteur d’yeux

Le bouton À hauteur d’yeux montre la rue telle que la voit une personne debout sur son trottoir, avant et après vos
changements, côte à côte et du même endroit; un curseur fait avancer cette personne le long de la rue, un sélecteur la
place sur l’autre trottoir, et le texte sous chaque image dit ce qu’elle montre.

## Les zones et ce qui longe la rue

Une zone a sa propre limite de vitesse, réglée au niveau de la rue dans le panneau Détails, ou suit celle de la rue. Le
long de la rue, on peut placer des usages du bord de rue, des arrêts d’autobus, des arbres et des plantations (fosses
d’arbre, plates-bandes, jardins de pluie, noues végétalisées). Une rangée Plateaux, passages surélevés, chicanes et
filtres modaux, sous les arrêts, permet d’ajouter, de déplacer, de redimensionner et de retirer des plateaux surélevés,
des traverses surélevées, des chicanes (des avancées depuis des bordures en alternance, qui font dévier la chaussée; on
choisit le côté de la première) et des filtres modaux (une barrière en travers de la chaussée qui bloque la circulation
motorisée et laisse passer les piétons et les cyclistes) le long de la rue, avec des refus qui disent pourquoi et des
vérifications de la longueur, de la limite de vitesse (plus basse pour une chicane), des voies d’autobus et des pistes
cyclables (une chicane ne peut pas en traverser; un filtre modal ne peut pas traverser une voie d’autobus et il lui faut
un trottoir ou une piste cyclable à côté), des arrêts et des jonctions; le 2,5D dessine les plateaux avec leurs rampes,
les chicanes comme des blocs qui avancent dans la chaussée et un filtre modal comme un seul bloc en travers des voies
motorisées.

## Le transport en commun

Quand CityLoom connaît les autobus du secteur, le niveau de la rue du panneau Détails a une section Transport en commun :
les lignes de chaque sens avec leurs autobus par heure à chaque période, la durée prévue du trajet sur la rue et les
arrêts de l’horaire, chacun indiqué comme présent sur votre rue ou non, avec un bouton Ajouter l’arrêt pour celui qui
manque. Sans horaire, les lignes cartographiées dans OpenStreetMap sont énumérées sans fréquence.
