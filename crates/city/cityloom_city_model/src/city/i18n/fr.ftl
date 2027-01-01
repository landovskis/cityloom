# Les noms que l’application invente pour les lieux et les rues de la ville (city/model.rs).
city-name = { $name }
class-motorway = autoroutière
class-arterial = artérielle
class-collector = collectrice
class-local = locale
class-pedestrian = piétonne
city-unnamed = Rue { $class } sans nom
city-unnamed-motorway = Autoroute sans nom
# Une route sans nom, nommée dans une phrase, pour un lieu qu’aucune route nommée n’atteint.
city-unnamed-in-sentence = une rue { $class } sans nom
city-unnamed-motorway-in-sentence = une autoroute sans nom
# Le bout d’une route sans nom ; `street` est l’un des deux messages ci-dessus.
city-end-of-unnamed = Bout d’{ $street }
city-the-end-of-unnamed = le bout d’{ $street }
city-junction-number = Jonction { $n }
city-junction-of-one = Jonction { $a }
city-junction-of-two = { $a } et { $b }
city-junction-of-three = { $a }, { $b } et { $c }
city-junction-of-many = { $a }, { $b } et { $rest ->
    [one] 1 autre
   *[other] { $rest } autres
  }
city-end-of = Bout de { $street }
city-connection-on = Raccordement sur { $street }
city-map-edge = Limite de la carte
city-the-end-of = le bout de { $street }
city-a-connection-on = un raccordement sur { $street }
city-a-connection = un raccordement
city-the-edge-of-the-map = la limite de la carte
city-edge-between = entre { $from } et { $to }
city-edge-through = à travers la ville
city-edge-name = { $street } · { $ends }
city-cannot-draw = Ne peut pas être dessinée avec les rues telles qu’elles sont
city-junction-today = Jonction aujourd’hui
city-earlier = Modifications antérieures
scenario-heading = Scénarios
scenario-pick = Conception affichée
scenario-baseline = Référence (ce que montre la carte)
scenario-showing-baseline = Référence : les modifications changent la conception que montre la carte.
scenario-showing = Scénario « { $name } » : les modifications ne changent que ce scénario.
scenario-manage = Gérer les scénarios
scenario-name = Nom du scénario
scenario-new = Nouveau à partir de la référence
scenario-duplicate = Dupliquer
scenario-rename = Renommer
scenario-delete = Supprimer
scenario-delete-confirm = Confirmer la suppression
scenario-compare = Comparer les conceptions
scenario-created = Scénario « { $name } » créé à partir de la référence. Vous le modifiez maintenant.
scenario-duplicated = Scénario « { $from } » dupliqué sous le nom « { $name } ». Vous modifiez maintenant la copie.
scenario-renamed = Scénario « { $from } » renommé « { $name } ».
scenario-deleted = Scénario « { $name } » supprimé. La référence est maintenant affichée.
scenario-delete-ask = Supprimer le scénario « { $name } »? Appuyez sur Confirmer la suppression pour le supprimer.
scenario-switched-baseline = La référence est maintenant affichée.
scenario-switched = Le scénario « { $name } » est maintenant affiché.
scenario-name-empty = Donnez un nom au scénario.
scenario-name-too-long = Un nom de scénario compte au plus { $max } caractères.
scenario-name-taken = Un autre scénario s’appelle déjà « { $name } ».
scenario-full = Un lieu garde au plus { $max } scénarios. Supprimez-en un pour en créer un autre.
scenario-missing = Ce scénario n’existe plus.
scenario-gone = Ce scénario n’existe plus : il a été supprimé ailleurs. La référence est maintenant affichée.
scenario-gone-edit = Ce scénario n’existe plus : il a été supprimé ailleurs, et votre dernière modification n’a donc pas été conservée. La référence est maintenant affichée.
scenario-updated = Mis à jour avec une modification faite ailleurs.
scenario-other-kept = Ce lieu a aussi été modifié ailleurs. L’autre version est conservée dans les scénarios sous le nom « { $name } ».
scenario-ours-kept = Une modification plus récente faite ailleurs a remplacé la vôtre. Votre version est conservée dans les scénarios sous le nom « { $name } ».
scenario-others-kept = Ce lieu a aussi été modifié ailleurs. Les autres versions sont conservées dans les scénarios : { $names }.
scenario-ours-kept-several = Des modifications plus récentes faites ailleurs ont remplacé les vôtres. Vos versions sont conservées dans les scénarios : { $names }.
scenario-replaced-kept =
    { $n ->
        [one] Ce lieu a aussi été modifié ailleurs. La version remplacée est conservée dans les scénarios : { $names }.
       *[other] Ce lieu a aussi été modifié ailleurs. Les versions remplacées sont conservées dans les scénarios : { $names }.
    }
scenario-replaced-name =
    { $n ->
        [1] Version remplacée
       *[other] Version remplacée { $n }
    }
scenario-replaced-name-of =
    { $n ->
        [1] { $name } (remplacé)
       *[other] { $name } (remplacé { $n })
    }
claim-text = { $text }
claim-list-more = { $first }; { $rest }
claim-route-agency = { $reference } ({ $agency })
claim-meets = { $claim } Conforme à : { $sources }.
claim-source-feed = { $agencies }, horaire du { $date }
claim-source-date = Horaire du { $date }
claim-source-osm = Lignes tirées d’OpenStreetMap
claim-note-too-long = Vos propres mots comptent au plus { $max } caractères.
claims-heading = Chiffres clés
claims-chosen = Affichés pour cet aménagement
claims-offered = Aussi vrai de cet aménagement
claims-none-offered = Rien n’a encore changé ici, il n’y a donc rien à faire valoir.
claims-choose = Choisir
claims-choose-named = Choisir : { $claim }
claims-drop = Retirer
claims-drop-named = Retirer : { $claim }
claims-up = Monter
claims-up-named = Monter : { $claim }
claims-down = Descendre
claims-down-named = Descendre : { $claim }
claims-note-label = Vos propres mots
claims-hidden = { $count ->
    [one] { $count } chiffre choisi ne tient plus et reste caché jusqu’à ce qu’il tienne de nouveau.
   *[other] { $count } chiffres choisis ne tiennent plus et restent cachés jusqu’à ce qu’ils tiennent de nouveau.
}
claims-dropped = { $count ->
    [one] Un chiffre choisi ne tient plus et est caché.
   *[other] { $count } chiffres choisis ne tiennent plus et sont cachés.
}
claims-back = { $count ->
    [one] Un chiffre caché tient de nouveau et est affiché.
   *[other] { $count } chiffres cachés tiennent de nouveau et sont affichés.
}
claims-replaced-both = L’horaire a été remplacé. Ces chiffres viennent de l’horaire du { $old }; l’horaire actuel est celui du { $new }.
claims-replaced-added = Un horaire du { $new } s’est ajouté depuis que ces chiffres ont été conservés.
claims-replaced-gone = L’horaire a été remplacé. L’horaire du { $old }, d’où viennent ces chiffres, n’est plus en vigueur.
claims-replaced = L’horaire a été remplacé depuis que ces chiffres ont été conservés.
claims-update = Mettre à jour les chiffres
claims-updated = Les chiffres ont été mis à jour.
claims-told-chosen = Choisi : { $claim }
claims-told-dropped = Retiré : { $claim }
claims-moved = { $claim } : maintenant { $position } sur { $count }.
cmp-title = Comparer les conceptions · { $place }
cmp-pick-a = Conception A
cmp-pick-b = Conception B
cmp-baseline = Référence
cmp-col-a = A : { $name }
cmp-col-b = B : { $name }
cmp-eye-h = À hauteur d’yeux
cmp-summary-h = Ce qui diffère dans B
cmp-same = { $b } et { $a } sont identiques.
cmp-differs =
    { $n ->
        [one] { $b } diffère de { $a } sur { $n } point.
       *[other] { $b } diffère de { $a } sur { $n } points.
    }
cmp-also = Diffère aussi par : { $list }
# un choix refusé, puis le titre de ce qui diffère, dans la région annoncée
cmp-refused-headline = { $why } { $headline }
cmp-back-street = Retour à la rue
cmp-back-junction = Retour à la jonction
cmp-skip = Passer à la comparaison
cmp-h-space = Espace
cmp-h-lanes = Voies
cmp-h-pieces = Éléments
cmp-h-checks = Vérifications
cmp-h-control = Signalisation
cmp-h-arms = Rues
cmp-h-signal = Feux de circulation
cmp-only-passes = Réussite seulement dans B : { $check }
cmp-only-fails = Échec seulement dans B : { $check }
cmp-other-speed = les limites de vitesse
cmp-other-stretches = les tronçons
cmp-other-curbside = les usages du bord de rue
cmp-other-stops = les arrêts
cmp-other-calming = l’apaisement de la circulation
cmp-other-green = la verdure
cmp-other-ring = l’anneau du carrefour giratoire
cmp-other-raised = le carrefour surélevé
cmp-other-bus = la priorité aux autobus
cmp-other-corners = les coins

# The eye-level view, on the street and junction pages: the design as it was found and as it is planned, seen by a person standing there.
eye-button = À hauteur d’yeux
eye-close = Fermer
eye-before = Avant
eye-after = Après
eye-design = L’aménagement
