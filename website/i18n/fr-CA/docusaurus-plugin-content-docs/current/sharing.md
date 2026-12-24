---
id: sharing
title: Partager un aménagement
sidebar_position: 3
---

# Partager un aménagement

Un lien de partage permet à quelqu’un d’autre de consulter l’un de vos projets tel qu’il est maintenant, sans compte et
sans pouvoir le modifier. Cette page explique comment en créer un et en ouvrir un, et ce que CityLoom conserve, pour qui
et pendant combien de temps.

## Créer un lien

Sur la page d’accueil, choisissez **Partager** dans la rangée d’un projet. La page de partage
(`share.html?project=<id>`) explique ce qu’un lien montre; choisissez **Créer un lien de partage**.

- Vous devez être connecté : le serveur conserve la copie partagée pour votre compte. Sans connexion, la page le dit et
  ne crée aucun lien.
- Le lien s’affiche dans un champ que vous pouvez sélectionner, avec **Copier le lien** et le jour où il cessera de
  fonctionner. Les liens que vous avez créés y sont de nouveau listés sur le même appareil, du plus récent au plus ancien.
- Quand le projet a une présentation, le lien est accompagné d’un second, **Lien vers la présentation**, avec **Copier le
  lien vers la présentation**. Il ouvre la même copie partagée directement sur la présentation. Un lien créé avant que le
  projet ait une présentation, ou par une version de CityLoom antérieure à celle-ci, n’en a pas : créez un nouveau lien.
- **Supprimer le lien** supprime la copie partagée du serveur avant son expiration. Quiconque ouvre ensuite le lien, ou
  son lien vers la présentation, apprend que la personne qui l’a partagé l’a supprimé.
- Un compte peut avoir au plus 50 liens qui fonctionnent encore et créer au plus 100 liens en 24 heures (les liens
  supprimés comptent aussi), et une copie partagée pèse au plus 1 Mo, présentation comprise : un projet plus lourd
  n’est pas partagé, et n’est jamais tronqué.
- Les photos de la présentation entrent dans le lien dans l’ordre de ses lieux, chacune en entier, tant que la copie
  tient dans 1 Mo. Cela fait habituellement environ trois photos, moins quand les images sont très détaillées. Un lien
  n’est jamais refusé à cause de ses photos : quand certaines ne tiennent pas, ou ne sont pas
  sur votre appareil, la page dit combien ne sont pas dans le lien. Dans la copie partagée, une telle photo est dite
  « non transmise par ce lien ».
- Une photo est réencodée dans votre navigateur au moment de l’ajout, ce qui supprime ses données EXIF, dont le lieu
  de la prise de vue. Ce que l’image montre demeure.

## Ouvrir un lien

Un lien ressemble à `https://…/share.html#<jeton>`. L’ouvrir ne demande aucun compte : la page récupère la copie
partagée, la vérifie, la conserve dans ce navigateur comme une copie à part et ouvre sa carte en lecture seule
(`view=1`), comme tout aménagement ouvert en lecture seule : tout peut être consulté, rien ne peut être modifié. La copie
n’apparaît pas parmi vos projets, n’est jamais envoyée au serveur avec votre travail et est remplacée si vous rouvrez le
même lien. Un navigateur conserve au plus dix de ces copies; la plus ancienne part en premier.

Un lien vers la présentation ressemble à `https://…/share.html?present=1#<jeton>`. Il ouvre la même copie à la première
étape de sa présentation, dans la langue de la présentation quelle que soit celle du navigateur, prête à être montrée
depuis un ordinateur qui n’est pas celui de la personne qui présente. Pendant que le lien est récupéré, et s’il ne peut
pas être ouvert, la page parle la langue du navigateur. À cette première étape, **Préparer pour l’utilisation hors
ligne** conserve dans le navigateur ce dont la présentation a besoin pour fonctionner sans connexion. Le lien
lui-même en demande une : avant de vous déconnecter, laissez la présentation ouverte, ou ajoutez aux favoris la page qu’il
a ouverte (`present.html?project=…`), qui s’ouvre de nouveau sans connexion dans le même navigateur. **Quitter** mène à
la carte de l’aménagement partagé; sans connexion, ce bouton ramène à la première étape. Si la copie partagée ne contient aucune présentation, le lien ouvre la carte.

Pour modifier un aménagement partagé, choisissez **Modifier une copie** dans l’avis sous la barre du haut. Aucun compte n’est nécessaire : l’aménagement devient un nouveau projet à vous, avec le même nom, la même
zone, les mêmes modifications, les mêmes règles de zone, la même présentation et les photos que le lien a transmises, affiché sur la page d’accueil et synchronisé avec votre
travail comme tout autre projet, et la page propose **Ouvrir votre copie**. Votre projet est indépendant : ce que vous y
changez n’atteint jamais l’aménagement partagé, la personne qui l’a créé ni quiconque ouvre le lien, et rouvrir le lien
remplace la copie en lecture seule, pas votre projet. Une photo que le lien n’a pas transmise est retirée de la
présentation de votre projet, et la page dit combien.

Quand un lien ne peut pas être ouvert, la page dit pourquoi et ne conserve rien : le lien est incomplet, aucun
aménagement partagé n’a ce lien, il a expiré, la personne qui l’a créé l’a supprimé, il a été créé par une version plus
récente de CityLoom, il est endommagé, le réseau ou le serveur est injoignable, ou l’espace de stockage du navigateur a
refusé la copie.

## Confidentialité et conservation

- **Ce qui est partagé** : un instantané du projet entier au moment où le lien a été créé : son nom, sa zone, les
  modifications de ses rues et de ses jonctions, ses règles de zone, sa présentation et le profil de normes que ses
  vérifications utilisent (un profil à vous part en copie sous son nom; la personne qui ouvre le lien voit la conception
  vérifiée selon ce profil), et les photos de la présentation qui y tiennent, habituellement environ trois (une photo peut montrer des personnes et des lieux : regardez-les avant de partager). Ni sa chronologie, ni rien de votre compte, de
  vos réglages ou de vos autres projets. Les modifications apportées au projet ensuite ne sont pas dans le lien : créez-en
  un nouveau pour les partager.
- **Qui peut le consulter** : quiconque a le lien, et personne d’autre. Le secret du lien (256 bits aléatoires) se trouve
  dans la partie de l’adresse qui suit `#`, que les navigateurs n’envoient jamais à un serveur dans une adresse, ni à un
  autre site dans un `Referer`. Pour récupérer l’aménagement, la page de partage envoie le secret au seul serveur de
  CityLoom, dans un en-tête de requête (`Share-Token`) plutôt que dans une adresse, que les mandataires en chemin
  peuvent journaliser; le serveur s’en sert pour retrouver et déchiffrer l’instantané, et ne le conserve pas. Traitez
  un lien comme une clé : la personne à qui vous le donnez peut le transmettre.
- **Ce que le serveur conserve** : l’instantané, chiffré avec une clé tirée du secret du lien, de sorte que le serveur ne
  détient rien qu’il puisse lire sans le lien; une empreinte du secret pour le retrouver; votre compte, comme créateur;
  et les dates de création et d’expiration. Le secret lui-même n’est jamais conservé ni inscrit dans les journaux du
  serveur, qui n’enregistrent aucun en-tête de requête.
- **Pendant combien de temps** : 90 jours à partir de la création du lien. L’instantané est alors supprimé, et le lien
  indique qu’il a expiré. Un lien supprimé ou expiré continue de le dire pendant un an; ensuite, il indique qu’aucun
  aménagement partagé n’a ce lien.
- **Suppression** : vous pouvez supprimer un lien à tout moment depuis la page de partage de l’appareil où vous l’avez
  créé. Supprimer un projet sur la page d’accueil supprime d’abord les liens qui en ont été créés sur cet appareil (vous
  devez être connecté avec le compte qui les a créés); si l’un d’eux ne peut pas l’être, la page dit pourquoi et
  propose de supprimer le projet quand même, ses liens fonctionnant alors, et comptant parmi les 50 liens qu’un compte peut
  avoir, jusqu’à leur expiration : ils ne sont plus listés nulle part. Un projet supprimé sur un autre appareil laisse fonctionner les liens qui en ont été créés sur
  celui-ci jusqu’à leur expiration. Supprimer votre compte supprime d’un coup tous les liens que vous avez créés; ces liens indiquent alors qu’aucun
  aménagement partagé ne les a.
- **Sur l’appareil de la personne qui l’ouvre** : la copie est conservée dans l’espace de stockage de ce navigateur
  seulement, jusqu’à ce qu’elle soit remplacée, que la limite de dix copies la pousse dehors ou que les données du site
  soient effacées.
