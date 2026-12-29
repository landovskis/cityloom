---
title: Introduction
slug: /
---

# Introduction

CityLoom est un éditeur de rues, de jonctions et de cartes de ville. Il s’exécute dans le navigateur, qui conserve votre
travail. Un serveur offre une connexion facultative; une personne qui le choisit peut y stocker son travail et le
recevoir sur chaque appareil où elle se connecte.

Les rues viennent d’[OpenStreetMap](https://www.openstreetmap.org/). Les règles, les taux et les seuils du catalogue (ce
à quoi une vérification compare une rue) sont des valeurs provisoires synthétiques, non une norme.

L’application est offerte en anglais et en français canadien.

## Les pages

| Page                | Fichier                 | À quoi elle sert                                                                                                                                                                              |
| ------------------- | ----------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Accueil             | `web/index.html`        | Vos projets : les créer, les ouvrir, les renommer et les supprimer (voir [Projets](projects.md)). La barre du haut de chaque page mène ici (Projets) et à À propos; le logo ramène ici aussi. |
| À propos            | `web/about.html`        | À quoi sert CityLoom, avec les rues du projet ouvert en dernier dessinées derrière, et un lien vers vos projets. Elle n’ouvre aucune carte : elle n’appartient à aucun projet.                |
| Carte               | `web/map.html`          | Les rues et les jonctions de la ville sur une carte, avec des vérifications à l’échelle de la ville ([La carte](map.md))                                                                      |
| Transport collectif | `web/transit.html`      | La carte, pour les autobus ([La carte](map.md#transport-collectif))                                                                                                                           |
| Vélo                | `web/cycling.html`      | La carte, pour le vélo ([La carte](map.md#vélo))                                                                                                                                              |
| Rue                 | `web/street.html`       | Modifier une rue ([L’éditeur de rue](street.md))                                                                                                                                              |
| Jonction            | `web/intersection.html` | Modifier une jonction ([L’éditeur de jonction](junction.md))                                                                                                                                  |

Les pages de la rue et de la jonction s’ouvrent depuis la carte : la carte donne à chaque lieu une adresse comme
`?street=7` ou `?junction=3`, avec le projet auquel il appartient (`&project=<id>`). Une page ouverte ainsi modifie un
lieu de la ville dans ce projet, et ses modifications sont conservées dans le stockage du navigateur, à l’écart de
celles de tout autre projet.

## Pour poursuivre

- [Projets](projects.md) explique comment votre travail est conservé dans des projets.
- [Démarrage](../software/getting-started.md) construit et sert l’application sur votre machine.
- [Architecture](../software/architecture/index.md) explique comment le code est organisé.
