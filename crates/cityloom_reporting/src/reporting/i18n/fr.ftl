## The Share menu's item (lib.rs)
report-menu = Télécharger le rapport (PDF)

## Le rapport de revue de conception (reporting/vm/report.rs)
report-title = Revue de conception : { $area }
report-cover-title = Rapport de revue de conception
report-when = { $date } { $hours } h { $minutes }
report-exported = Date d’exportation : { $when } UTC
report-version = CityLoom, version { $version }
report-scope = Portée : Ville entière
report-study-notice = Ce rapport provient d’une étude de conception. Ce n’est pas un document d’ingénierie et il ne remplace pas l’examen d’un professionnel qualifié.
report-placeholder-notice = Les règles, les taux et les seuils derrière les vérifications sont des valeurs provisoires et n’ont pas été vérifiés.
report-summary = Sommaire
report-summary-caption = Sommaire de la ville et de ses vérifications
report-col-measure = Mesure
report-col-figure = Chiffre
report-col-result = Résultat
report-row-city = Rues et jonctions de la ville
report-row-edited = Lieux modifiés par rapport au tracé importé
report-row-failing = Lieux dont les vérifications de conception échouent
report-row-problems = Problèmes du réseau
report-row-notices = Avis du réseau
report-figure-city = { $streets ->
    [one] { $streets } rue
   *[other] { $streets } rues
}, { $junctions ->
    [one] { $junctions } jonction
   *[other] { $junctions } jonctions
}
report-pass = Réussite
report-fail = Échec
report-notice = À noter
report-none-found = Aucun problème ni aucun avis du réseau n’a été relevé : { $result }.
report-nothing = Il n’y a rien à rapporter : cette ville n’a ni rue ni jonction.
report-failed = Le rapport n’a pas pu être produit. Réessayez.
report-dismiss = Fermer

# Les pages des lieux modifiés dans le rapport
report-place-before = Avant
report-place-after = Après
report-place-alt = { $which } : { $what }
report-claim-checked = { $claim } ({ $figures })
report-claim-source = { $claim } ({ $source })
report-claim-note = { $claim } — { $note }
report-place-omitted = Quelques petites marques ne sont pas dessinées dans cette figure.
report-place-zones = Cette rue compte { $zones } zones. Les figures la montrent dessinée à sa première zone.
report-place-street-missing = Cette rue n’a pas pu être lue; il n’y a donc rien de plus à montrer ici.
report-place-width = Largeur : { $before } avant, { $after } après.
report-place-class = Classe : { $before } avant, { $after } après.
report-place-speed = Limite de vitesse : { $before } avant, { $after } après.
report-place-pieces = Éléments : { $added ->
    [one] { $added } ajouté
   *[other] { $added } ajoutés
}, { $removed ->
    [one] { $removed } retiré
   *[other] { $removed } retirés
}.
report-place-other = Le changement touche des détails que cette page ne résume pas, comme les zones, les usages en bordure de rue ou les arrêts. Les figures et les vérifications montrent le résultat.
report-place-width-caption = Largeur par mode, avant et après
report-place-col-mode = Mode
report-place-share = { $length } ({ $pct } %)
report-place-checks-intro = « Avant » est la disposition importée d’OpenStreetMap; « Après » est la disposition modifiée.
report-place-na = s. o.
report-place-checks-caption = Vérifications de conception en échec avant ou après le changement
report-place-col-check = Vérification
report-place-col-detail = Détail
report-place-all-pass = { $n ->
    [one] { $n } vérification réussie
   *[other] { $n } vérifications réussies
} : { $result }.
report-place-more = { $n ->
    [one] { $n } autre vérification en échec
   *[other] { $n } autres vérifications en échec
}
report-place-control = Signalisation : { $before } avant, { $after } après.
report-place-control-same = Signalisation : { $after } (inchangée).
report-place-junction-undrawn = Cette jonction n’a pas pu être dessinée, avant ou après le changement; cette page n’a donc pas de figure.
report-place-junction-failing = Vérifications en échec : { $failing }.
report-place-left-out = Le rapport montre les { $shown } premiers lieux modifiés. { $left ->
    [one] { $left } autre lieu modifié n’est pas montré.
   *[other] { $left } autres lieux modifiés ne sont pas montrés.
}
report-sources = Sources
report-sources-intro = Voici les règles qui citent une source. Citer une source indique d’où une formule a été tirée; chaque règle dit si ses chiffres ont été vérifiés auprès d’elle, avec la section et la date pour chacun.
report-feeds = Données de transport en commun
report-feed = { $agency }, horaire du { $date }. Licence : { $licence } { $url }
report-feed-unlisted = { $feed }, horaire du { $date }. Sa licence ne figure pas dans la liste des flux de cette version.
report-licence-own = les conditions propres à l’agence
report-licence-non-commercial = CC BY 4.0, usage non commercial seulement
report-sources-placeholders = Toutes les autres règles et recommandations de CityLoom sont des valeurs provisoires qui lui sont propres, sans source, jusqu’à ce qu’une source faisant autorité les remplace.
report-sources-continued = Sources (suite)
report-source-line = { $status }. { $applies }

## Les pages d’examen et l’annexe du rapport (reporting/vm/review.rs)
report-network = Effets sur le réseau
report-network-caption = Les vérifications du réseau et leurs résultats
report-col-check = Vérification
report-col-findings = Constats
report-col-severity = Gravité
report-col-finding = Constat
report-col-places = Lieux
report-places-and-more = { $names } { $n ->
    [one] et 1 autre lieu
   *[other] et { $n } autres lieux
}
report-areas = Règles de zone
report-areas-none = Aucune règle de zone n’a été déclarée pour cette ville.
report-areas-intro = Une règle de zone est une règle de circulation tracée sur une partie de la ville. Chaque rue située dans une zone est vérifiée selon sa règle.
report-areas-caption = Les règles de zone et les rues qui s’y trouvent
report-col-area = Zone
report-col-rule = Règle
report-col-inside = Rues dans la zone
report-col-conflicts = En conflit
report-areas-streets-caption = Rues qui ne respectent pas la règle de leur zone
report-col-street = Rue
report-col-why = Raison
report-areas-more = { $n ->
    [one] 1 autre rue n’est pas listée.
   *[other] { $n } autres rues ne sont pas listées.
}
report-appendix = Annexe
report-appendix-thresholds = Seuils et leur statut
report-appendix-thresholds-status = Aucun seuil de ce rapport n’a été vérifié selon la norme d’une ville ou d’un pays. Une réussite ou un échec indique où en est la conception par rapport à un chiffre provisoire, pas si elle respecte quoi que ce soit.
report-appendix-glossary = Glossaire
report-appendix-glossary-caption = Les termes employés dans ce rapport
report-col-term = Terme
report-col-meaning = Sens
report-term-before-after = Avant et Après
report-term-network = Vérification du réseau
report-term-area = Règle de zone
report-term-placeholder = Provisoire
report-def-pass = La conception satisfait à la vérification.
report-def-fail = La conception ne satisfait pas à la vérification.
report-def-problem = Le réseau enfreint une règle qui porte sur plusieurs rues.
report-def-notice = Mérite un coup d’œil : la règle peut être respectée autrement, ou les données sont trop minces pour trancher.
report-def-before-after = Avant est l’aménagement tel qu’importé d’OpenStreetMap; Après est l’aménagement modifié.
report-def-network = Une vérification qui porte sur l’ensemble du réseau de rues et de jonctions, et non sur un seul lieu.
report-def-area = Une règle de circulation tracée sur une partie de la ville, comme la zone sans voitures ou une limite de vitesse.
report-def-placeholder = Un chiffre qui tient lieu du chiffre réel jusqu’à ce qu’une source faisant autorité le remplace.
report-appendix-credits = Crédits
report-credits-osm = Les rues, les voies et les jonctions viennent d’OpenStreetMap, © les contributeurs d’OpenStreetMap, disponible sous la licence Open Database Licence (opendatacommons.org/licenses/odbl). La façon dont CityLoom transforme les données cartographiques en rues et en jonctions vient d’osm2streets (licence Apache 2.0), et ses lignes sont tracées avec geom, la bibliothèque de géométrie d’osm2streets (licence Apache 2.0).
report-credits-atlas = Les mesures de priorité au transport en commun suivent la boîte à outils du Transit Priority Atlas, publié par le Marron Institute. CityLoom n’est ni affilié ni approuvé par l’Atlas ou le Marron Institute.
report-credits-software = Ce rapport est produit avec krilla (licences MIT et Apache 2.0) et composé en Noto Sans, © The Noto Project Authors, sous la licence SIL Open Font License 1.1. Les crédits complets se trouvent sur la page Crédits de l’application.

report-routes-caption = Voies réservées le long de chaque ligne
report-col-route = Ligne
report-col-length = Longueur dans le secteur
report-col-lane-before = Avec voie réservée, Avant
report-col-lane-after = Avec voie réservée, Après
report-stops-caption = Arrêts le long de chaque ligne
report-stops-of = Arrêts de la ligne { $route }
report-col-stops = Arrêts
report-col-shelterless = Sans abribus
report-col-size = Inutilisable, court ou étroit
report-col-unmatched = Sans arrêt CityLoom
