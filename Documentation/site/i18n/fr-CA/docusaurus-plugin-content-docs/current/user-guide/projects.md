---
title: Projets
slug: /projects
---

# Projets

Votre travail dans CityLoom est conservé dans des projets. Un projet a un nom et un lieu, une ville ou un village : sa
carte montre les rues et les jonctions de ce lieu, et ses modifications de rues, ses modifications de jonctions, ses règles de zone
et sa présentation n’appartiennent qu’à lui. Deux projets peuvent modifier la même rue de deux façons différentes.

## La liste des projets

La page d’accueil (`web/index.html`) présente vos projets sous **Vos projets**, le plus récemment modifié en premier.
Chaque ligne indique le nom du projet, sa ville ou son village et le jour de sa dernière modification.

- **Nouveau projet** : tapez un nom sous **Nom du projet**, choisissez un lieu sous **Ville ou village** et
  choisissez **Créer le projet**. Un nom compte de 1 à 80 caractères. [Choisir un lieu](#choisir-un-lieu) dit ce qui
  peut être choisi.
- **Ouvrir** : choisissez le nom du projet. Sa carte s’ouvre (`map.html?project=<id>`), et les rues et les jonctions
  que vous ouvrez à partir de celle-ci sont modifiées dans ce projet.
- **Renommer** : choisissez **Renommer**, tapez le nouveau nom et choisissez **Enregistrer le nom**. Échap ou
  **Annuler** le laisse tel quel.
- **Partager** : choisissez **Partager** pour créer un lien qui montre le projet, en lecture seule, à quiconque l’a ([Partager un aménagement](sharing.md)).
- **Supprimer** : choisissez **Supprimer**. La ligne demande d’abord une confirmation; **Supprimer le projet** retire
  le projet et tout ce qu’il contient. Cette action est irréversible. Les rues conservées dans le navigateur pour une ville du Québec dont elles
  ont été obtenues pour ce projet sont aussi retirées, sauf si un autre projet ou un aménagement partagé a les mêmes.

La barre du haut de chaque page offre **Projets**, qui ramène à cette liste, et **À propos**, une page qui indique à
quoi sert CityLoom; le logo de CityLoom ramène aussi ici. La barre n’a pas de lien Carte : une carte s’ouvre depuis son
projet.

La carte et les éditeurs portent le projet dans leur adresse. Une page ouverte sans projet ouvre celui que vous avez
ouvert en dernier. Si ce projet n’est plus là, par exemple parce qu’il a été supprimé sur un autre appareil, la page
revient à la liste, qui indique **Ce projet n’est plus ici.**

## Choisir un lieu

Un projet est créé dans un lieu, et ce lieu ne peut plus être changé ensuite : la liste l’affiche, et rien ne le
modifie. Pour un autre lieu, créez un autre projet.

**Ville ou village** accepte :

- tout lieu nommé au Québec qu’OpenStreetMap désigne comme ville, petite ville, village, hameau, quartier, secteur ou
  municipalité, et qui a une rue nommée à environ 400 m ou moins;
- Toronto ou Vancouver.

Avant que vous tapiez, la liste propose Montréal, Toronto et Vancouver. Tapez une partie d’un nom pour chercher : les
majuscules, les accents et les traits d’union ne comptent pas, et le texte peut commencer n’importe quel mot du nom. La
liste montre au plus huit lieux et dit combien de lieux correspondent. Un lieu est trouvé par chacun des noms
qu’OpenStreetMap lui donne : le sien, ses noms français et anglais et ses autres noms; **Quebec City** trouve donc
Québec. Un nom qui ne compte aucune lettre latine est montré après son nom français, à défaut son nom anglais, à défaut
un autre de ses noms : **Kuujjuaq (ᑰᑦᔪᐊᖅ)**. Un lieu du Québec est montré avec ce qu’il est
et, s’il y a lieu, une ville plus grande à proximité; Montréal, Toronto et Vancouver sont montrés par leur seul nom.
Choisissez-en un dans la liste (avec les flèches et Entrée, ou au pointeur) : un texte tapé mais non choisi est refusé
avec **Choisissez un lieu dans la liste.**

La carte d’un projet s’ouvre sur environ 800 m sur 800 m autour du lieu : autour du point qu’OpenStreetMap lui donne,
ou, pour les trois villes, sur le Plateau-Mont-Royal à Montréal, sur Kensington Market à Toronto et sur Mount Pleasant
à Vancouver.

Ce qui ne peut pas encore être choisi :

- un lieu hors du Québec, de Toronto et de Vancouver;
- un quartier ou une autre partie de Toronto ou de Vancouver : chacune s’ouvre sur son seul lieu de départ;
- un lieu sans rue nommée à proximité;
- une adresse, une rue ou un point sur une carte.

Si la liste des lieux ne peut pas être chargée, le champ le dit et ne propose que les trois villes.

## L’obtention des rues d’un lieu

Les rues de Montréal, et des lieux des environs que couvrent les tuiles cartographiques préparées de Montréal, sont prêtes : la carte
du projet peut être ouverte dès sa création. Celles de Toronto et de Vancouver le sont aussi.

Les rues d’une autre ville sont obtenues après la création du projet, et sa ligne dit où cela en est :

- Pendant qu’elles sont obtenues, ou attendent leur tour, la ligne indique **Chargement des rues… Vous pouvez quitter
  cette page.** Un onglet les obtient pour un projet à la fois. Si vous partez avant qu’elles arrivent, la liste les
  redemande à sa prochaine ouverture, et la carte du projet les obtient elle-même si vous l’ouvrez avant.
- Quand elles sont là, la ligne disparaît, et un lecteur d’écran annonce **La carte du projet … est prête.** Rien n’est
  annoncé quand les rues étaient déjà là au moment où la liste y arrive, par exemple parce que la carte du projet les
  avait obtenues.
- Si elles ne peuvent pas être obtenues, la ligne dit pourquoi, et un lecteur d’écran annonce le nom du projet et la
  raison :

| La ligne indique                                                                                  | Ce que vous pouvez faire        |
| ------------------------------------------------------------------------------------------------- | ------------------------------- |
| Les rues de nombreuses villes sont demandées en ce moment. Réessayez dans un instant.             | **Réessayer**                   |
| Trop de demandes sont venues de votre connexion. Patientez une minute, puis réessayez.            | **Réessayer**                   |
| L’obtention des rues a pris trop de temps. Réessayez.                                             | **Réessayer**                   |
| Les rues ne peuvent pas être obtenues pour le moment. Réessayez plus tard.                        | **Réessayer**                   |
| Impossible de joindre CityLoom. Vérifiez votre connexion, puis réessayez.                         | **Réessayer**                   |
| Les rues n’ont pas pu être conservées : le stockage est bloqué ou plein                           | **Réessayer**                   |
| Les rues n’ont pas été comprises (…)                                                              | **Réessayer**                   |
| CityLoom n’a pas de données de rues pour …                                                        | Rien : choisissez un autre lieu |
| OpenStreetMap n’a aucune rue autour de …                                                          | Rien : choisissez un autre lieu |
| Les données cartographiques ont été mises à jour avant que les rues de ce projet soient obtenues. | **Utiliser les rues actuelles** |

Un projet créé sur un autre appareil obtient ses rues quand sa carte y est ouverte pour la première fois.

Une carte qui n’a pas de rues à montrer dit pourquoi à l’écran, à la place de la carte, par exemple **CityLoom n’a pas
de données de rues pour …** ou **Les rues de nombreuses villes sont demandées en ce moment. Réessayez dans un instant.**
Une carte dont les rues sont déjà conservées les montre et ne dit rien d’une actualisation qui a échoué.

## La date des données cartographiques d’un projet

Un projet dans une ville hors des tuiles de Montréal garde la date des données d’OpenStreetMap d’où ses rues sont lues.
Une fois les rues d’un lieu obtenues pour une date, le serveur de CityLoom les conserve : le projet s’ouvre donc sur les
mêmes rues sur tous les appareils, quels que soient les changements ultérieurs des données cartographiques.

La date ne change que dans un cas, et seulement quand vous l’acceptez. Si les données ont été mises à jour avant que les
rues de la date du projet aient jamais été obtenues, ces rues ne peuvent plus l’être. La ligne propose alors **Utiliser
les rues actuelles**; tant que vous ne le choisissez pas, le projet garde sa date. La carte d’un projet qui le constate
dit à l’écran que les rues du lieu telles qu’elles étaient à la création du projet ne sont plus disponibles. Ouvrez
**Projets** : la ligne du projet propose alors **Utiliser les rues actuelles**. La carte d’un aménagement partagé ouvert
à partir d’un lien dit seulement que les rues ne sont plus disponibles : il ne figure pas parmi vos projets.

Un projet à Montréal ou dans les lieux que couvrent ses tuiles, à Toronto ou à Vancouver ne garde aucune date : ses rues
suivent les tuiles de cette ville à mesure qu’elles sont mises à jour.

## Le travail d’avant les projets

Le travail conservé dans le navigateur par une version de CityLoom sans projets est déplacé, à la première ouverture de
la liste, dans un projet nommé **Premier projet**, dans la région métropolitaine de Montréal. Sa carte s’ouvre sur le même lieu
qu’avant si ce lieu se trouvait dans la région de Montréal, sinon sur le Plateau-Mont-Royal. Il s’ouvre comme avant :
vous n’avez rien à faire. [Le travail d’avant les projets](../software/architecture/data-model-projects.md#le-travail-davant-les-projets)
dit comment se fait le déplacement.

## Les projets sur plusieurs appareils

Si vous êtes connecté et avez choisi **Stocker mon travail sur le serveur** sur la page Compte, vos projets suivent
votre travail : chaque appareil sur lequel vous vous connectez reçoit tous les projets, chacun avec ses propres
modifications, règles et présentation, photos comprises. Un projet créé, renommé ou supprimé sur un appareil l’est aussi sur les autres à leur
prochaine synchronisation. Quand vous choisissez le stockage sur le serveur, le message qui suit la fusion compte les
lieux (rues, jonctions, règles de zone), et non les projets eux-mêmes.

Si une rue ou une jonction est modifiée sur deux appareils, ou dans deux onglets, avant que l’un ait la modification de
l’autre, la modification la plus récente est retenue et l’autre version est conservée dans les **Scénarios** sous le nom
« Version remplacée ». Un message le dit. Comparez les deux, puis supprimez celle dont vous n’avez pas besoin.

Une présentation modifiée sur deux appareils réunit les deux versions : les étapes, les textes et les photos ajoutés sur
chacun sont conservés. Si les deux appareils ont réécrit le même texte, ou déplacé les étapes, la modification la plus
récente est retenue, et un message le dit sur la carte si la page est ouverte. L’autre modification n’est pas conservée. Si un
appareil a vidé toute la présentation, la plus récente des deux versions est retenue.

Le travail qu’une version antérieure de CityLoom a stocké sur le serveur appartient au premier projet.

## L’archive de conception

**Exporter la conception**, sur la page Compte, enregistre le travail du projet que vous avez ouvert en dernier.
**Importer une conception** ajoute le travail d’une archive à ce projet. L’archive contient aussi la présentation du projet et ses photos (le fichier peut atteindre 10 Mo; une photo absente de l’appareil n’y est pas, et la page le dit, comme pour une photo qu’une importation n’a pas pu apporter); si cet appareil en a déjà une différente, elle suit le même choix que les lieux qui diffèrent : **Garder les
miens** ou **Utiliser ceux de l’archive**.
