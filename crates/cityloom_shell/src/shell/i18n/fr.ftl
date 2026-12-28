# Ce que dit la coquille : le menu des réglages, les panneaux, le thème et la région.
lang-announced = Langue : français.
theme-light = clair
theme-dark = sombre
theme-announced = Thème { $theme }.
notes-shown = Notes affichées.
not-kept = Ce navigateur ne conserve pas vos modifications, alors les autres pages ne les verront pas.
read-only-tag = Lecture seule
read-only-note = Cet aménagement est ouvert en lecture seule : vous pouvez le consulter, mais pas le modifier.
read-only-refused = Cet aménagement est ouvert en lecture seule : rien ne peut y être modifié.
# Making a copy of a shared design one of the person's projects, to edit (#223).
shell-fork-intro = Cet aménagement a été partagé avec vous. Pour le modifier, faites-en une copie à vous.
shell-fork = Modifier une copie
shell-fork-hint = Ajoute une copie de cet aménagement à vos projets, où vous pourrez la modifier. L’aménagement partagé reste tel quel.
shell-forked = Une copie de { $name } fait maintenant partie de vos projets. Ouvrez-la pour la modifier.
shell-fork-photos-lost = { $count ->
    [one] 1 photo de l’aménagement partagé n’est pas dans votre copie : le lien ne l’a pas transmise, ou ce navigateur n’a pas pu la conserver.
   *[other] { $count } photos de l’aménagement partagé ne sont pas dans votre copie : le lien ne les a pas transmises, ou ce navigateur n’a pas pu les conserver.
}
shell-fork-photos-left = { $count ->
    [one] 1 photo de l’aménagement partagé n’a pas été copiée : votre copie a été modifiée ou supprimée pendant la copie des photos.
   *[other] { $count } photos de l’aménagement partagé n’ont pas été copiées : votre copie a été modifiée ou supprimée pendant la copie des photos.
}
shell-fork-open = Ouvrir votre copie
shell-fork-failed = Aucune copie n’a été faite : ce navigateur n’a pas pu la conserver. Libérez de l’espace et réessayez.
shell-fork-gone = Aucune copie n’a été faite : cet aménagement partagé n’est plus conservé sur cet appareil. Ouvrez de nouveau son lien.
shell-fork-newer = Aucune copie n’a été faite : vos projets ont été modifiés en dernier par une version plus récente de CityLoom. Rechargez la page et réessayez.
notes-hidden = Notes masquées.
details-shown = { $what } affichés.
details-hidden = { $what } masqués.
details-details = détails
details-places = lieux
region-announced = { $region } : la circulation se fait à { $side }.
region-label = { $region } ({ $side })
drive-left = gauche
drive-right = droite
region-canada = Canada
region-united-states = États-Unis
region-germany = Allemagne
region-united-kingdom = Royaume-Uni
region-australia = Australie
region-japan = Japon

# Le balisage que toutes les pages partagent.
ui-skip-drawing = Passer au dessin
ui-home = CityLoom, accueil
# Les liens de la barre du haut, et le nom du repère qui les contient.
ui-nav = Pages
ui-nav-projects = Projets
ui-nav-about = À propos
ui-settings = Réglages
ui-units = Unités
ui-region = Région
ui-theme = Thème
ui-theme-light = Clair
ui-theme-dark = Sombre
ui-language = Langue
ui-how = Comment ça marche
ui-print = Imprimer cette fiche
ui-report = Télécharger le rapport (PDF)
ui-help = Aide
ui-share = Partager
ui-keyboard = Clavier
ui-credits = Crédits
# Said by the page itself when its code cannot be loaded or started (web/boot.js shows it; the markup carries a copy).
ui-boot-failed = CityLoom n’a pas pu se charger. Rechargez la page; si cela ne règle rien, vérifiez votre connexion.
ui-boot-reload = Recharger
ui-version = Version { $version }
ui-notes = Notes
ui-notes-toggle-title = Afficher ou masquer les notes ( ] )
ui-notes-sections = Sections des notes
ui-tab-impact = Incidence
ui-tab-checks = Vérifications
ui-checks-passing =
    { $n ->
        [one] Afficher la vérification réussie
       *[other] Afficher les { $n } vérifications réussies
    }
ui-checks-passing-hide = Masquer les vérifications réussies
ui-checks-all-pass =
    { $n ->
        [one] La vérification réussit.
       *[other] Les { $n } vérifications réussissent.
    }
ui-tab-changes = Modifications
ui-tab-claims = Chiffres clés
ui-key-shift = Maj
ui-key-ctrl = Ctrl
ui-key-enter = Entrée
ui-key-delete = Suppr

session-sign-in = Se connecter
session-sign-in-with = Se connecter avec
session-account = Compte
session-sign-out = Se déconnecter
session-unavailable = La connexion n’est pas disponible pour le moment.
session-signed-out = Votre session est fermée.
session-sign-out-failed = La déconnexion a échoué. Réessayez.
session-outcome-new = Votre session est ouverte. Choisissez où votre travail est conservé.
session-outcome-signed-in = Votre session est ouverte.
session-outcome-linked = Compte associé.
session-outcome-already-linked = Ce compte est déjà associé au vôtre.
session-outcome-conflict = Ce compte { $provider } est déjà associé à un autre compte CityLoom.
session-outcome-conflict-any = Ce compte est déjà associé à un autre compte CityLoom.
session-outcome-cancelled = Connexion annulée.
session-outcome-failed = La connexion a échoué. Réessayez.
shell-edits-cleared = La carte a été reconstruite avec une rue par îlot; vos modifications antérieures des rues et des jonctions ont donc été effacées.
shell-notice-dismiss = Fermer

# La barre des catégories de l’éditeur, sur les pages de la carte.
rail-label = Catégories
rail-streets = Rues
rail-transit = Transport collectif
rail-cycling = Vélo
