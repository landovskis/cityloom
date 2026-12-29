# Ce que dit la page de la carte de la ville (map/vm/mod.rs, map/view/mod.rs) et son balisage (web/map.html).

## Le balisage de la page
map-page-title = Carte de la ville CityLoom
map-page-description = Voyez toute la ville d’un coup d’œil et ouvrez n’importe quelle rue ou jonction pour la modifier.
map-canvas-label = Carte de la ville, nord en haut
map-does-it-work = Est-ce que ça fonctionne?
map-your-changes = Vos modifications
map-legend = Légende de la carte
map-fine-print = Les rues proviennent d’OpenStreetMap. Tous les seuils qu’utilisent les vérifications sont des exemples pour l’instant, pas de vraies règles.
map-about-city = À propos de cette ville
map-key-search = rechercher
map-key-open = ouvrir un lieu trouvé
map-key-zoom = zoom
map-key-move = déplacer la carte
map-key-whole = toute la ville
map-key-select = cliquer pour sélectionner une rue
map-key-select-found = sélectionner un lieu trouvé
map-key-panels = notes

## L’en-tête, les outils et les panneaux
map-city-map = Carte de la ville
map-view-tools = Vue de la carte
map-zoom-out = Zoom arrière
map-zoom-in = Zoom avant
map-whole-city = Toute la ville
# Le choix des rues dessinées en plan : telles qu’importées d’OpenStreetMap, ou telles que modifiées.
map-design = Aménagement des rues
map-design-before = Avant
map-design-after = Après
map-places = Lieux
map-junctions = Jonctions
map-streets-heading = Rues
map-tb-city = Ville
map-tb-changed = Modifiés

## Compter
map-streets = { $n ->
    [one] { $n } rue
   *[other] { $n } rues
}
map-curb = { $n ->
    [one] { $n } usage du bord de rue
   *[other] { $n } usages du bord de rue
}
map-stops = { $n ->
    [one] { $n } arrêt d’autobus
   *[other] { $n } arrêts d’autobus
}
map-programme = { $curb }, { $stops }
map-zones = { $n ->
    [one] { $n } zone
   *[other] { $n } zones
}
map-junction-count = { $n ->
    [one] { $n } jonction
   *[other] { $n } jonctions
}
# `junctions` est map-junction-count et `streets` est map-streets.
map-counts = { $junctions }, { $streets }

## Un lieu dans une liste : ses précisions, et l’étiquette qui dit où il en est
# `control` est la signalisation de la jonction (un message jn-control-*), `streets` est map-streets.
map-junction-sub = { $control }, { $streets }
map-street-sub = { $ends } · { $width }
map-street-sub-zones = { $ends } · { $width } · en { $zones }
map-street-sub-programme = { $ends } · { $width } · { $programme }
map-street-sub-zones-programme = { $ends } · { $width } · en { $zones } · { $programme }
map-state-works = Fonctionne
map-state-changed = Modifié
map-state-bad = À corriger

## Comment un lieu est dit à un lecteur d’écran, phrase par phrase
map-label-junction = { $name }, { $control }, { $streets }.
map-label-street = { $street }, { $ends }, { $width } de large.
map-label-street-zones = { $street }, { $ends }, { $width } de large, en { $zones }.
map-label-street-programme = { $street }, { $ends }, { $width } de large, { $programme }.
map-label-street-zones-programme = { $street }, { $ends }, { $width } de large, en { $zones }, { $programme }.
# `pieces` nomme les éléments d’une rue : une virgule entre les éléments, un point-virgule entre les tronçons.
map-label-pieces = Éléments, de gauche à droite : { $pieces }.
map-label-pieces-before = Éléments avant le changement, de gauche à droite : { $pieces }.
# `elements` nomme chaque élément d’apaisement de la circulation d’une rue là où il se trouve, une virgule entre eux.
map-label-calming = Apaisement de la circulation : { $elements }.
map-needs-attention = À corriger : { $failing }.
map-changed = Modifié.
map-opens-junction = Ouvre le plan de la jonction.
map-opens-street = Ouvre la coupe transversale de la rue.
map-not-editable = Ce lieu n’est pas entièrement visible. Déplacez la carte pour qu’il le soit, puis réessayez.
map-picked = { $name }. Appuyez de nouveau, ou sur Ouvrir, pour la modifier.
map-path-label = Ce que montrent les détails
map-path-city = Ville
map-areas-none = Aucune pour l’instant
map-selection-none = Aucune pour l’instant
# Le bouton du niveau d’un lieu.
map-add-to-presentation = Ajouter à la présentation
# La rangée de la ville vers les modifications, et leur niveau.
map-changes-heading = Modifications
map-changes-row-none = Aucune pour l’instant
map-changes-row = { $n ->
    [one] Un lieu
   *[other] { $n } lieux
}
map-work-heading = Votre travail
map-city-hint = Appuyez sur un lieu pour le voir ici; appuyez de nouveau, ou sur Ouvrir, pour le modifier. Pour changer plusieurs rues à la fois, appuyez sur chacune et choisissez Ajouter à la sélection, ou appuyez dessus en tenant Maj.
map-selection-summary = { $n ->
    [one] Une rue
   *[other] { $n } rues
}
map-areas-summary = { $areas ->
    [one] Une zone
   *[other] { $areas } zones
} · { $breaking ->
    [0] chaque rue respecte sa règle
    [one] une rue enfreint sa règle
   *[other] { $breaking } rues enfreignent leur règle
}
map-open-street = Ouvrir dans l’éditeur de rue
map-open-junction = Ouvrir dans l’éditeur de jonction
map-add-selection = Ajouter à la sélection
map-drop-selection = Retirer de la sélection
map-place-failing = Vérifications en échec
map-place-ok = Toutes les vérifications réussissent.
# Les éléments d’une rue, énumérés pour chaque tronçon qui a une même disposition.
map-place-pieces = Éléments, de gauche à droite
map-place-pieces-before = Éléments avant le changement, de gauche à droite
map-place-stretch = De { $from } à { $to }
map-place-piece = { $kind } : { $width }
# L’apaisement de la circulation d’une rue : chaque élément là où il se trouve, depuis la première extrémité de la rue.
map-place-calming = Apaisement de la circulation
map-place-calming-item = { $kind } de { $from } à { $to }

## La recherche
map-search-label = Rechercher des lieux
map-search-go = Rechercher
map-search-results = Lieux trouvés
map-search-no-places = Il n’y a aucun lieu à rechercher.
map-search-none = Aucun lieu ne correspond à « { $query } ». Effacez la recherche pour revoir { $places ->
    [one] l’unique lieu
   *[other] les { $places } lieux
}.
map-search-found = { $n ->
    [one] { $n } lieu correspond
   *[other] { $n } lieux correspondent
}
map-search-found-more = { $n ->
    [one] { $n } lieu correspond
   *[other] { $n } lieux correspondent
} · { $shown } premiers affichés

## Les notes
map-checks-no-places = Il n’y a aucun lieu à vérifier.
map-checks-failing = { $n ->
    [one] { $n } lieu est à corriger. Ouvrez-le pour voir ce qui ne va pas et le corriger.
   *[other] { $n } lieux sont à corriger. Ouvrez-en un pour voir ce qui ne va pas et le corriger.
}
map-checks-pass = { $n ->
    [one] Toutes les vérifications réussissent dans l’unique lieu.
   *[other] Toutes les vérifications réussissent dans les { $n } lieux.
}
map-checks-conflicts = { $streets ->
    [one] Une rue est
   *[other] { $streets } rues sont
} en conflit avec une règle de zone. La ligne Règles de zone, plus haut, { $streets ->
    [one] la
   *[other] les
} liste.
map-changes-no-places = Il n’y a aucun lieu à modifier.
map-changes-some = { $n ->
    [one] { $n } lieu modifié
   *[other] { $n } lieux modifiés
} par rapport à la ville telle que tracée au départ.
map-changes-none = Rien n’a encore été modifié. Ouvrez une rue ou une jonction pour la modifier.
map-still-works = Fonctionne toujours
map-detail-needs-attention = À corriger : { $failing }
# Une rue dans les notes : son nom et son tracé.
map-note-street = { $street }, { $ends }

## La ligne d’état
map-nothing-to-show = Aucune rue à afficher.
map-status-ok = { $n ->
    [one] { $n } lieu. Toutes les vérifications réussissent.
   *[other] { $n } lieux. Toutes les vérifications réussissent.
}
map-status-conflicts = { $n ->
    [one] { $n } lieu.
   *[other] { $n } lieux.
} { $streets ->
    [one] Une rue est
   *[other] { $streets } rues sont
} en conflit avec une règle de zone.
map-status-bad = { $n ->
    [one] { $n } lieu à corriger
   *[other] { $n } lieux à corriger
} : { $names }.
map-status-bad-more = { $n ->
    [one] { $n } lieu à corriger
   *[other] { $n } lieux à corriger
} : { $names } et d’autres.
map-status-ok-own = { $n ->
    [one] { $n } lieu.
   *[other] { $n } lieux.
} Chaque rue et chaque jonction réussit ses propres vérifications.
map-status-listed = { $n ->
    [one] La page Rues l’énumère.
   *[other] La page Rues les énumère.
}

## Recommencer

## Le balisage de la page À propos (web/about.html); la description est aussi celle de la page d’accueil (web/index.html)
# Le titre de la page et celui de sa fenêtre.
map-about-heading = À propos de CityLoom
map-about-skip = Aller à la présentation
map-home-description = Choisissez n’importe quelle rue ou jonction de la ville, réorganisez-la et voyez aussitôt ce qui fonctionne toujours.
map-home-heading = Réaménagez les rues de votre ville.
map-home-lead = Ouvrez un projet, choisissez une rue ou une jonction sur sa carte et réorganisez-la. Vous voyez tout de suite ce qui fonctionne toujours.
map-about-open-projects = Ouvrir vos projets
# La mention est en trois morceaux autour d’un lien : map-home-streets-by, puis le lien map-home-osm-contributors, puis un point dans le balisage.
map-home-streets-by = Rues ©
map-home-osm-contributors = les contributeurs d’OpenStreetMap
map-home-placeholders = Les largeurs et les règles qu’utilisent les vérifications sont provisoires.

## La ville de la page À propos (map/view/home.rs, map/view/svg.rs)
# `city` est le nom de la ville (une donnée), `counts` est map-counts.
map-hero-facts = { $city } : { $counts }.
# Le nom d’une rue modifiée sur le dessin ; `name` est celui de la rue. « Modifié » s’accorde avec « lieu ».
map-svg-name-changed = { $name } · modifié
# L’étiquette sous une jonction modifiée sur le dessin.
map-svg-changed = modifié

## Là où il n’y a pas de carte
map-canvas-missing = La carte n’a pas pu être démarrée. Votre navigateur ne prend peut-être pas en charge WebGL. Rechargez la page pour réessayer.
map-no-roads = Les rues de ce lieu n’ont pas pu être chargées, il n’y a donc pas de carte à afficher.

## Vérifications du réseau (map/model/network.rs, map/vm/mod.rs)
net-heading = Vérifications du réseau
net-no-places = Il n’y a pas de réseau à vérifier.
net-lead-none = Les vérifications du réseau n’ont rien trouvé dans l’ensemble des rues et des jonctions.
net-lead = { $n ->
    [one] Les vérifications du réseau ont trouvé 1 constat dans l’ensemble des rues et des jonctions.
   *[other] Les vérifications du réseau ont trouvé { $n } constats dans l’ensemble des rues et des jonctions.
}
net-page-lead-none = Les vérifications de cette page n’ont rien trouvé dans l’ensemble des rues et des jonctions.
net-page-lead = { $n ->
    [one] Les vérifications de cette page ont trouvé 1 constat dans l’ensemble des rues et des jonctions.
   *[other] Les vérifications de cette page ont trouvé { $n } constats dans l’ensemble des rues et des jonctions.
}
net-note = Elles portent sur l’ensemble du réseau et sont comptées à part des vérifications de chaque lieu. Un problème veut dire que le réseau enfreint la règle; un point à noter mérite un coup d’œil, puisque la règle peut être respectée autrement. Les règles jugent les rues telles qu’elles sont maintenant, et non par rapport à leur tracé de départ.
net-count-none = aucun constat
net-count-one = 1 constat
net-count = { $n } constats
net-rule-cycling = Liens cyclables
net-rule-access = Accès aux rues piétonnes
net-rule-crossings = Passages pour piétons
net-rule-lanes = Nombre de voies
net-rule-transit = Axes de transport en commun
net-rule-walking = Parcours piétons
net-rule-routes = Voies réservées le long des lignes
net-routes-row = Ligne { $route } ({ $agency }) : voie réservée sur { $after } % (avant : { $before } %) de { $length }
net-routes-row-no-agency = Ligne { $route } : voie réservée sur { $after } % (avant : { $before } %) de { $length }
net-routes-percent = { $n } %
net-routes-partway = La voie réservée de la ligne { $route } s’arrête au milieu du tronçon { $street }.
net-routes-break = { $at } : la ligne { $route } quitte la voie réservée de { $street } et continue sur { $next } sans voie réservée.
net-more-routes = { $n ->
    [one] 1 autre ligne n’est pas affichée.
   *[other] { $n } autres lignes ne sont pas affichées.
}
net-rule-route-stops = Arrêts le long des lignes
net-stops-row = Ligne { $route } ({ $agency }) : { $stops ->
    [one] { $stops } arrêt
   *[other] { $stops } arrêts
}; sans abribus : { $shelter } (avant : { $shelterbefore }); quai inutilisable, court ou étroit : { $size } (avant : { $sizebefore }); sans arrêt CityLoom : { $unmatched } (avant : { $unmatchedbefore })
net-stops-row-no-agency = Ligne { $route } : { $stops ->
    [one] { $stops } arrêt
   *[other] { $stops } arrêts
}; sans abribus : { $shelter } (avant : { $shelterbefore }); quai inutilisable, court ou étroit : { $size } (avant : { $sizebefore }); sans arrêt CityLoom : { $unmatched } (avant : { $unmatchedbefore })
net-stops-line = { $stop } : { $what }
net-stops-matched = arrêt CityLoom { $name }
net-stops-noname = sans nom
net-stops-unnamed = sans nom
net-stops-none = aucun arrêt CityLoom
net-stops-shelterless = sans abribus
net-stops-change = Avant { $before }, Après { $after }
net-stops-unjudged = inconnu
net-stops-unmatched = La ligne { $route } s’arrête à { $stop } sur { $street }, où il n’y a aucun arrêt CityLoom.
net-stops-no-shelter = Ligne { $route } : l’arrêt { $stop } sur { $street } n’a pas d’abribus.
net-stops-measure = Ligne { $route }, arrêt { $stop } sur { $street }. { $what }
net-stops-measure-standard = Ligne { $route }, arrêt { $stop } sur { $street }. { $what } Norme : { $standard }.
net-severity-problem = Problème
net-severity-notice = À noter
net-lanes = { $n ->
    [one] { $n } voie
   *[other] { $n } voies
}
net-cycling-island = { $n ->
    [one] Cette rue a une piste cyclable coupée du reste du réseau cyclable.
   *[other] Ces { $n } rues ont des pistes cyclables coupées du reste du réseau cyclable.
}
net-cycling-ends = { $at } : la piste cyclable de { $street } s’arrête, car aucune autre rue qui s’y rencontre n’en a une.
net-access-broken = Cette rue piétonne n’a pas de trottoir continu de { $need } de large pour les véhicules d’urgence, telle qu’elle est maintenant.
net-crossing-missing = Cette rue amène la circulation à la jonction et n’a pas de passage pour piétons.
net-crossing-wide = Le passage pour piétons fait ici { $width } de large, soit plus que le maximum de { $max }.
net-lanes-change = { $a } compte { $from } là où elle rejoint { $b }, qui en compte { $to } : un changement de plus de { $step } d’un coup.
net-transit-break = { $at } : la voie réservée au transport en commun de { $street } s’arrête, car aucune autre rue qui s’y rencontre n’en a une.
net-walking-ends = { $at } : le trottoir de { $street } s’arrête, car aucune autre rue qui s’y rencontre n’en a un.
net-walking-island = { $n ->
    [one] On ne peut pas aller à pied de cette rue au reste du réseau : une autoroute, une rue sans trottoir ou une branche sans passage pour piétons la coupe du reste.
   *[other] On ne peut pas aller à pied de ces { $n } rues au reste du réseau : une autoroute, une rue sans trottoir ou une branche sans passage pour piétons les coupe du reste.
}
net-walking-block = { $street } fait { $length } de long entre ses extrémités, soit plus que le maximum de { $max } pour un îlot.
net-unreadable = { $n ->
    [one] 1 jonction n’a pas pu être lue; ses passages pour piétons ne sont donc pas vérifiés.
   *[other] { $n } jonctions n’ont pas pu être lues; leurs passages pour piétons ne sont donc pas vérifiés.
}
net-more-findings = { $n ->
    [one] 1 autre constat n’est pas listé.
   *[other] { $n } autres constats ne sont pas listés.
}
net-more-places = { $n ->
    [one] et 1 autre lieu
   *[other] et { $n } autres lieux
}

## Rues sélectionnées
sel-heading = Rues sélectionnées
sel-empty = Aucune rue sélectionnée. Cliquez sur une rue de la carte en maintenant Maj, ou appuyez sur Maj+Entrée sur un résultat de recherche.
sel-lead = { $count ->
    [one] 1 rue sélectionnée.
   *[other] { $count } rues sélectionnées.
}
sel-added = Ajout à la sélection : { $name }. { $count ->
    [one] Une rue sélectionnée.
   *[other] { $count } rues sélectionnées.
}
sel-removed = Retrait de la sélection : { $name }. { $count ->
    [0] Aucune rue sélectionnée.
    [one] Une rue sélectionnée.
   *[other] { $count } rues sélectionnées.
}
sel-cleared = Sélection effacée.
sel-not-a-street = Seules les rues peuvent être sélectionnées.
sel-remove = Retirer { $name }
sel-remove-short = Retirer
sel-clear = Effacer la sélection
sel-list-label = Rues de la sélection

## Changing the selected streets
corridor-refused-no-motor = Le changement ne convient pas : aucun élément de cette rue ne reçoit de circulation motorisée.
corridor-refused-gone = Cette rue ne fait plus partie de la ville.
corridor-done = { $name } : { $changed ->
    [one] { $changed } rue modifiée.
   *[other] { $changed } rues modifiées.
} { $left ->
    [0] Toutes les rues ont été modifiées.
    [one] { $left } a été laissée telle quelle.
   *[other] { $left } ont été laissées telles quelles.
}
corridor-heading = Modifier les rues sélectionnées
corridor-op-label = Changement à apporter
corridor-review-button = Examiner le changement
corridor-review = { $name } : { $ready ->
    [one] { $ready } rue peut être modifiée.
   *[other] { $ready } rues peuvent être modifiées.
} { $refused ->
    [0] Chaque rue sélectionnée peut le recevoir.
    [one] { $refused } rue ne le peut pas et sera laissée telle quelle.
   *[other] { $refused } rues ne le peuvent pas et seront laissées telles quelles.
}
corridor-apply = { $count ->
    [one] Modifier { $count } rue
   *[other] Modifier { $count } rues
}
corridor-cancel = Annuler
corridor-close = Fermer
corridor-row-ready = Peut être modifiée.
corridor-row-changed = Modifiée.
corridor-row-not-kept = N’a pas pu être conservée : elle est restée telle quelle.
corridor-review-list = Examen du changement, rue par rue
corridor-report-list = Ce qui a été modifié, rue par rue
corridor-done-failed = { $name } : { $changed ->
    [one] { $changed } rue modifiée.
   *[other] { $changed } rues modifiées.
} { $failed ->
    [one] { $failed } rue n’a pas pu être conservée et est restée telle quelle.
   *[other] { $failed } rues n’ont pas pu être conservées et sont restées telles quelles.
} Réessayez.
corridor-undo-button = Annuler : { $name } sur { $count ->
    [one] { $count } rue
   *[other] { $count } rues
}
corridor-undone = Annulation : { $name }. { $count ->
    [one] { $count } rue est revenue à son état antérieur.
   *[other] { $count } rues sont revenues à leur état antérieur.
}
corridor-undo-refused = Rien n’a été annulé : { $count ->
    [one] { $count } rue a été modifiée depuis le changement.
   *[other] { $count } rues ont été modifiées depuis le changement.
}
corridor-undo-failed = { $count ->
    [one] { $count } rue n’a pas pu être rétablie; les autres ont été rétablies.
   *[other] { $count } rues n’ont pas pu être rétablies; les autres ont été rétablies.
}

## La couche du transport en commun : les commandes, la légende et la liste de la carte, et les détails d’une rue
map-transit-heading = Transport en commun
map-transit-show = Afficher les autobus sur la carte
map-transit-period = Plage horaire
map-transit-weekday-am = En semaine, de 6 h à 9 h
map-transit-weekday-midday = En semaine, de 9 h à 15 h
map-transit-weekday-pm = En semaine, de 15 h à 18 h
map-transit-weekday-evening = En semaine, de 18 h à 23 h
map-transit-saturday = Le samedi, de 7 h à 22 h
map-transit-sunday = Le dimanche, de 7 h à 22 h
map-transit-legend = Autobus par heure
map-transit-under5 = Moins de 5
map-transit-from5 = De 5 à moins de 10
map-transit-from10 = De 10 à moins de 20
map-transit-from20 = 20 et plus
map-transit-unknown = Fréquence inconnue
map-transit-streets = Rues selon le nombre d’autobus par heure
map-transit-routes = Lignes d’autobus
map-transit-total = Toutes les lignes
map-transit-per-hour = { $n } autobus par heure
map-transit-no-bus = Aucun autobus pendant cette plage horaire
map-transit-no-number = Ligne sans numéro
map-transit-source = { $agency }, données obtenues le { $date }
map-transit-source-date = Données obtenues le { $date }
