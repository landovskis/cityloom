---
title: La carte
slug: /map
---

# La carte

Les rues et les jonctions de la ville sur une carte, à côté d’un panneau de détails à niveaux, sous un chemin qui part
de la ville. La carte est la page Rues d’une barre des catégories, Rues, Transport collectif et Vélo, qui mène aux pages
[Transport collectif](#transport-collectif) et [Vélo](#vélo).

## Le panneau de détails

Le niveau de la ville dit si la ville fonctionne, puis donne l’objectif guidé, une ligne par vérification du réseau avec
son compte, et des lignes vers les règles de zone, les rues sélectionnées et les modifications, chacune un niveau à
elle : les règles de zone sont l’endroit où l’on trace une zone sur la carte et lui donne une règle, et les rues
sélectionnées, celui où l’on essaie une transformation sur toutes à la fois avant de l’appliquer. Un appui sur un lieu
le montre dans les détails, avec ses vérifications en échec; un second appui, ou Ouvrir, ouvre son éditeur.

## Vérifications du réseau

Les vérifications du réseau de la carte portent sur toute la ville : rues piétonnes sans trottoir continu, branches sans
passage pour piétons ou avec un passage trop large, nombre de voies qui change brusquement là où deux rues se
rejoignent, et parcours piétons (un trottoir qui s’arrête, une partie de la ville où l’on ne peut pas aller à pied
depuis le reste, et un îlot de plus de 250 m). Elles sont comptées à part des vérifications de chaque lieu, et la ligne
d’une vérification montre ses constats, chacun nommant les lieux concernés.

## Les rues sur la carte

Les usages du bord de rue d’une rue sont dessinés à côté d’elle à partir du zoom 16 et ses arrêts d’autobus à partir du
zoom 15, et un appui sur l’un d’eux montre la rue. Là où il y a un horaire, la couche du transport en commun dessine les
rues selon le [nombre d’autobus par heure](../software/architecture/transit-facts.md#comment-la-carte-les-montre).

## Présentations

C’est aussi ici que se prépare la présentation du projet : un lieu s’y ajoute à partir de son niveau dans les détails,
et le niveau Présentation permet de rédiger son texte, d’ordonner les lieux et de les retirer.

## Transport collectif

La même carte, sous Transport collectif dans la barre, avec l’objectif guidé des autobus et une seule vérification du
réseau : les voies réservées qui s’arrêtent à une jonction. Elle n’a pas de section « Est-ce que ça fonctionne? »; sa
ligne d’état dit si chaque rue et chaque jonction réussit ses propres vérifications, et la page Rues énumère celles qui
n’y réussissent pas. Là où la zone a un horaire ou des lignes d’autobus cartographiées dans OpenStreetMap, deux autres
vérifications suivent chaque ligne : la part du parcours qui a une voie réservée et les endroits où elle s’arrête, puis
les arrêts, dont ceux sans arrêt CityLoom, sans abribus, ou au quai inutilisable, court ou étroit.

## Vélo

La même carte, sous Vélo dans la barre, avec une seule vérification du réseau : les liens cyclables coupés du reste et
les voies cyclables qui s’arrêtent à une jonction. Elle n’a ni objectif guidé ni section « Est-ce que ça fonctionne? »;
sa ligne d’état est comme celle de Transport collectif.
