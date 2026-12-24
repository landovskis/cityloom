# Ce que dit le panneau de la présentation (src/presentation/view.rs, src/presentation/vm.rs, src/presentation/text.rs, web/map.html).
presentation-heading = Présentation
presentation-settings = À propos de la présentation
presentation-title = Titre de la présentation
presentation-presenter = Présentateur ou présentatrice
presentation-closing = Demande en conclusion
presentation-language = Langue de la présentation
presentation-language-en = English
presentation-language-fr = Français
presentation-after = Aménagement montré comme « Après »
presentation-after-baseline = L’aménagement actuel
presentation-places = Lieux
presentation-empty = Aucun lieu pour l’instant. Appuyez sur un lieu de la carte, puis choisissez Ajouter à la présentation.
presentation-step-title = Titre du lieu { $n }, { $place }
presentation-step-line = Phrase du lieu { $n }, { $place }
presentation-move-up = Monter
presentation-move-up-named = Monter : lieu { $n }, { $place }
presentation-move-down = Descendre
presentation-move-down-named = Descendre : lieu { $n }, { $place }
presentation-remove = Retirer
presentation-remove-named = Retirer : lieu { $n }, { $place }
presentation-place-gone-name = Un lieu qui n’est plus dans la ville
presentation-place-unread-name = Un lieu
presentation-step-gone = N’est plus dans la ville : ce lieu est omis de la présentation.
presentation-step-lacks = N’a pas de scénario nommé { $name } : son aménagement actuel est montré.
presentation-gone = { $n ->
    [one] Un lieu n’est plus dans la ville. Il est omis de la présentation.
   *[other] { $n } lieux ne sont plus dans la ville. Ils sont omis de la présentation.
}
presentation-lacking = { $n ->
    [one] Un lieu n’a pas de scénario nommé { $name }. Son aménagement actuel est montré.
   *[other] { $n } lieux n’ont pas de scénario nommé { $name }. Leur aménagement actuel est montré.
}
presentation-long = Plus de { $n } lieux : l’exposé risque d’être long.
presentation-added = { $place } : ajout à la présentation, lieu { $n } de { $count }.
presentation-moved = { $place } : maintenant au lieu { $n } de { $count }.
presentation-removed = { $count ->
    [0] { $place } : retrait de la présentation. Il ne reste aucun lieu.
    [one] { $place } : retrait de la présentation. Il reste un lieu.
   *[other] { $place } : retrait de la présentation. Il reste { $count } lieux.
}
presentation-at-start = Ce lieu est déjà le premier.
presentation-at-end = Ce lieu est déjà le dernier.
presentation-summary = { $n ->
    [0] Aucun lieu pour l’instant
    [one] Un lieu
   *[other] { $n } lieux
}
presentation-newer = Cette présentation vient d’une version plus récente de CityLoom : elle ne peut pas être modifiée ici.
presentation-damaged = La présentation conservée ici est illisible; une nouvelle commencera à votre prochaine modification.
presentation-damaged-read-only = La présentation conservée ici est illisible.
presentation-replaced = Votre modification de la présentation a été remplacée par une plus récente.
# Pourquoi un changement a été refusé.
presentation-refused-too-long = Ce texte est trop long.
presentation-refused-too-many = La présentation ne peut rien contenir de plus.
presentation-refused-duplicate = Ce lieu est déjà dans la présentation.
presentation-refused-unknown = Introuvable.
presentation-refused-unusable = Cette présentation vient d’une version plus récente de CityLoom, ou n’a pas pu être enregistrée. Rien n’a été changé.
presentation-refused-read-only = Cet aménagement est ouvert en lecture seule : la présentation ne peut pas être modifiée.
presentation-refused-photo-full = La présentation contient déjà le nombre maximal de photos.
# Les photos d’un lieu.
presentation-photo-add = Ajouter une photo
presentation-photo-add-named = Ajouter une photo : lieu { $n }, { $place }
presentation-photo-remove = Retirer la photo
presentation-photo-remove-named = Retirer la photo { $p } du lieu { $n }, { $place }, { $alt }
presentation-photo-missing = absente de cet appareil
presentation-photo-not-carried = non transmise par ce lien
presentation-photo-added = Photo ajoutée au lieu { $n }, { $place }.
presentation-photo-removed = Photo retirée du lieu { $n }, { $place }.
presentation-photo-step-full = Un lieu peut contenir au plus { $n } photos.
presentation-photo-unavailable = Ce navigateur n’a pas pu conserver la photo. Rien n’a été changé.
presentation-photo-no-room = Ce navigateur n’a plus d’espace pour les photos. Rien n’a été changé.
presentation-photo-not-an-image = Ce fichier n’est pas une image que ce navigateur peut lire.
presentation-photo-too-large = Cette image est trop volumineuse, même réduite. Choisissez-en une autre.
# La question posée au sujet d’une image choisie : sa description.
presentation-alt-question = Décrivez la photo du lieu { $n }, { $place }
presentation-alt = Description de la photo
presentation-alt-left = { $n ->
    [0] Il ne reste aucun caractère
    [one] Il reste un caractère
   *[other] Il reste { $n } caractères
}
presentation-alt-keep = Conserver la photo
presentation-alt-cancel = Annuler
presentation-alt-empty = Décrivez la photo avant de la conserver.
presentation-alt-too-long = La description doit compter au plus { $n } caractères.
presentation-alt-dropped = La photo qui attendait une description a été abandonnée.
# La page de présentation (src/presentation/present.rs).
presentation-closing-heading = Notre demande
presentation-counter = { $at } / { $count }
presentation-after-name = Après · { $name }
presentation-after-now = Après · l’aménagement actuel
presentation-present = Présenter
presentation-start = Démarrer en plein écran
presentation-leave = Quitter
presentation-leave-offline = Il n’y a pas de connexion : la carte ne peut pas être ouverte. La présentation peut être relancée.
presentation-before = Avant
presentation-no-webgl = Ce navigateur ne peut pas dessiner la carte : les rues sont montrées en 2,5D.
presentation-not-drawn = Ce lieu ne peut pas être dessiné.
presentation-places-missing = Aucun des lieux de cette présentation ne peut être montré ici.
presentation-previous = Précédent
presentation-next = Suivant
presentation-newer-unpresentable = Cette présentation vient d’une version plus récente de CityLoom : la présente version ne peut pas la présenter.
presentation-map-alt = { $name }, en vue de dessus : { $pieces }.
presentation-map-piece = { $kind } { $width }
presentation-map-stretch = { $stretch } : { $pieces }
presentation-map-list = { $first }, { $next }
presentation-map-stretches = { $first }; { $next }
presentation-map-raised = { $kind }
presentation-map-same = Dessin identique à celui d’avant.

# Si la présentation peut fonctionner sans réseau (le panneau de la carte et la première étape de la page de présentation).
# $when : une date et une heure, comme les écrit la chronologie.
presentation-offline-checking = Vérification du fonctionnement hors ligne…
presentation-offline-unavailable = Ce navigateur ne peut pas conserver de fichiers pour fonctionner hors ligne (fenêtre privée, ou stockage hors ligne désactivé).
presentation-offline-quota = La présentation n’a pas pu être préparée pour fonctionner hors ligne : l’espace de stockage de cet appareil est insuffisant. Libérez de l’espace, puis réessayez.
presentation-offline-ready = Prête à fonctionner hors ligne (en date du { $when })
presentation-offline-not-ready = Pas prête à fonctionner hors ligne
presentation-offline-out-of-date = Périmée (nouvelle version)
presentation-offline-making = Préparation en cours…
presentation-offline-failed = La présentation n’a pas pu être préparée pour fonctionner hors ligne. Vérifiez votre connexion, ou rechargez la page, puis réessayez.
presentation-offline-make-ready = Préparer pour l’utilisation hors ligne
