# Normes propres à un projet (#79) : les valeurs qu’un profil peut fixer, pourquoi l’une est refusée, ce qui est plus
# souple que les normes de base, la note d’une vérification et la section Profils de la page de la rue.

standards-field-access-lane = Largeur de la voie d’accès des urgences
standards-field-crossing-clearance = Distance libre à partir d’un passage piéton
standards-field-door-buffer = Marge de portière à côté d’une piste cyclable
standards-field-patio-walk = Passage laissé par une terrasse
standards-field-stop-min = Arrêt de transport en commun le plus court
standards-field-speed-choices = Limites de vitesse proposées
standards-field-width = Largeurs des éléments
standards-field-target-speed = Vitesse cible
standards-field-ramp = Rampe d’un plateau surélevé
standards-field-table-min = Plateau surélevé le plus court
standards-field-plateau-min = Partie plane la plus courte entre les rampes
standards-field-table-speed = Limite de vitesse la plus élevée pour un plateau surélevé
standards-field-calming-stop-clear = Dégagement entre un élément surélevé et un arrêt
standards-field-calming-junction-clear = Dégagement entre un élément surélevé et l’intersection
standards-field-chicane-buildout = Longueur d’une avancée de chicane
standards-field-chicane-gap = Écart entre les avancées d’une chicane
standards-field-chicane-speed = Limite de vitesse la plus élevée pour une chicane
standards-field-filter-min = Filtre modal le plus court
standards-field-clear-path = Dégagement pour circuler à côté des plantations
standards-field-sightline = Dégagement des plantations aux coins d’une intersection
standards-field-bioswale-min = Noue végétalisée la plus courte
standards-field-tree-spacing-s = Espacement des petits arbres
standards-field-tree-spacing-m = Espacement des arbres moyens
standards-field-tree-spacing-l = Espacement des grands arbres
standards-field-tree-soil-s = Surface de terre pour un petit arbre
standards-field-tree-soil-m = Surface de terre pour un arbre moyen
standards-field-tree-soil-l = Surface de terre pour un grand arbre
standards-field-boarding = Largeur de l’aire d’embarquement d’un arrêt
standards-field-shelter-depth = Profondeur d’un abribus
standards-field-island-bike = Piste cyclable derrière un arrêt en îlot
standards-field-stop-junction-clear = Dégagement entre un arrêt et l’intersection
standards-field-transition-speed = Vitesse retenue pour une transition quand la rue n’en a pas

standards-group-street = Rue
standards-group-curbside = Bord de rue
standards-group-stops = Arrêts de transport en commun
standards-group-calming = Apaisement de la circulation
standards-group-green = Arbres et plantations
standards-group-transitions = Transitions entre les zones

standards-refused-name-empty = Donnez un nom au profil.
standards-refused-name-long = Le nom est trop long : { $max } caractères au plus.
standards-refused-name-taken = Un autre profil porte déjà ce nom.
standards-refused-length = { $field } doit se situer entre { $min } et { $max }.
standards-refused-speed = Une vitesse doit se situer entre { $min } et { $max }{" "}km/h.
standards-refused-figure-speed = { $field } doit se situer entre { $min } et { $max }{" "}km/h.
standards-refused-speeds-empty = Indiquez au moins une limite de vitesse.
standards-refused-speeds-many = Indiquez { $max } limites de vitesse au plus.
standards-refused-speeds-order = Indiquez chaque limite de vitesse une seule fois, de la plus basse à la plus élevée.
standards-refused-kind = Aucun genre d’élément ne s’appelle { $id }.
standards-refused-class = Aucune catégorie de rue ne s’appelle { $id }.
standards-refused-width-order = La largeur minimale d’un élément de type { $kind } ne doit pas dépasser sa largeur maximale.
standards-refused-number = Ce n’est pas un nombre.
standards-refused-unknown = Ce profil n’existe plus.
standards-refused-many = Un navigateur garde { $max } profils au plus.
standards-refused-storage = Le navigateur n’a pas gardé le profil; son stockage est peut-être plein ou bloqué.
standards-refused-newer = Les profils ont été enregistrés par une version plus récente de CityLoom, que cette version laisse intacts.
standards-refused-import = Ce texte n’est pas un profil de normes CityLoom exporté.
standards-refused-import-version = Ce fichier est de version { $found }, que cette version de CityLoom ne lit pas.
standards-refused-shipped = Un profil fourni avec CityLoom n’est jamais modifié : copiez-le pour en modifier les valeurs.

standards-warn-length = { $field } : { $value } est plus souple que la valeur de base, { $builtin }.
standards-warn-speeds = { $field } : { $value }{" "}km/h dépasse la limite la plus élevée de base, { $builtin }{" "}km/h.
standards-warn-width = { $field } d’un élément de type { $kind } : de { $min } à { $max } est plus large que la plage de base, de { $builtin_min } à { $builtin_max }.

standards-note-length = Norme { $name } : { $value } (de base : { $builtin })
standards-note-speed = Norme { $name } : { $value }{" "}km/h (de base : { $builtin }{" "}km/h)
standards-note-width = Norme { $name } : de { $min } à { $max } (de base : de { $builtin_min } à { $builtin_max })
standards-note-width-checked = Norme { $name } : de { $min } à { $max } (de base : de { $builtin_min } à { $builtin_max }); largeur minimale tirée de { $title }, { $place }, vérifiée le { $date }
standards-note-target = Norme { $name } : cible de { $kmh }{" "}km/h (les normes de base n’en fixent aucune)
standards-note-speeds = Norme { $name } : limites de vitesse { $list }{" "}km/h

standards-heading = Normes
standards-intro = Un profil de normes change les seuils qu’utilisent les vérifications. Sans profil en vigueur, les normes de base de CityLoom s’appliquent. Un profil est gardé dans ce navigateur seulement.
standards-in-force-label = Norme en vigueur
standards-row = Norme
standards-manage = Gérer les profils
standards-import-open = Importer un profil
standards-builtin = Normes de base
standards-active-builtin = Les vérifications utilisent les normes de base.
standards-active-profile = Les vérifications utilisent la norme « { $name } ».
standards-profiles-label = Profils
standards-none = Aucun profil pour l’instant.
standards-name-label = Nom d’un nouveau profil
standards-create = Créer un profil
standards-import-label = Profil exporté à importer
standards-import = Importer le profil
standards-edit = Modifier
standards-edit-named = Modifier { $name }
standards-export = Exporter
standards-export-named = Exporter { $name }
standards-exported-label = Profil exporté « { $name } » (copiez-le ou téléchargez-le)
standards-download = Télécharger le fichier
standards-remove = Retirer
standards-remove-named = Retirer { $name }
standards-remove-ask = Retirer le profil « { $name } »?
standards-remove-confirm = Oui, le retirer
standards-cancel = Annuler
standards-save = Enregistrer
standards-close = Fermer
standards-editing = Modification de « { $name } »
standards-rename-label = Nom
standards-builtin-hint = De base : { $value }
standards-builtin-hint-speed = De base : { $value }{" "}km/h
standards-length-label = { $field } ({ $unit })
standards-speed-label = { $field } (km/h)
standards-speeds-label = Limites de vitesse proposées (km/h, séparées par des virgules)
standards-target-label = Vitesse cible des rues de type { $class } (km/h, vide pour aucune)
standards-width-heading = Largeurs des éléments
standards-width-kind-label = Genre d’élément
standards-width-min-label = Minimale ({ $unit })
standards-width-max-label = Maximale ({ $unit })
standards-width-set = Fixer les largeurs
standards-width-none = Chaque genre d’élément garde ses largeurs de base.
standards-width-row = { $kind } : de { $min } à { $max } (de base : de { $builtin_min } à { $builtin_max })
standards-width-clear = Rétablir { $kind }
standards-warnings-heading = Plus souple que les normes de base
standards-said-created = Profil « { $name } » créé.
standards-said-saved = Profil « { $name } » enregistré.
standards-said-removed = Profil « { $name } » retiré.
standards-said-imported = Profil « { $name } » importé.
standards-said-in-force = Les vérifications utilisent maintenant la norme « { $name } ».
standards-said-builtin = Les vérifications utilisent maintenant les normes de base.
standards-said-widths = Largeurs fixées pour un élément de type { $kind }.
standards-said-widths-reset = Les largeurs d’un élément de type { $kind } sont de nouveau celles de base.

# The profiles that come with CityLoom (CLM-112). A profile's name is a proper name, the same in both languages.
standards-profile-qc-mtq = Québec (MTQ)
standards-shipped-label = Profils fournis avec CityLoom
standards-shipped-intro = CityLoom les tient à jour. Pour en modifier une valeur, copiez-en un dans un profil à vous.
standards-shipped-badge = Fourni avec CityLoom
standards-copy = Copier
standards-copy-named = Copier { $name }
standards-copy-name = { $name } (copie)
standards-copy-name-n = { $name } (copie { $n })
standards-said-copied = Profil « { $from } » copié dans le profil « { $name } ».

# A project keeps the profile it is designed under (CLM-113).
standards-legacy = Ce projet n’a pas encore de profil à lui : il suit le dernier choix de ce navigateur. En choisir un le garde avec le projet.
standards-legacy-read-only = Ce projet n’a pas encore de profil à lui : il suit le dernier choix de ce navigateur.
standards-option-foreign = { $name } (gardé avec ce projet)
standards-keep-foreign = Ajouter à mes profils
standards-said-kept-foreign = Profil « { $name } » ajouté à vos profils.
standards-said-copies-refused = { $n ->
    [one] 1 projet qui l’utilise n’a pu être mis à jour (le navigateur a refusé de l’enregistrer) : il garde les valeurs précédentes.
   *[other] { $n } projets qui l’utilisent n’ont pu être mis à jour (le navigateur a refusé de les enregistrer) : ils gardent les valeurs précédentes.
  }
standards-keep-current = Garder avec ce projet
