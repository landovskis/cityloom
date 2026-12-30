# Pourquoi les rues d’un lieu n’ont pas pu être obtenues (place/loader.rs, crates/util/cityloom_util_place_model/src/tiles.rs).
# `e` est l’erreur d’origine, telle que la formule le navigateur ou une bibliothèque (non traduite). `area` est le nom du lieu.
place-fetch-failed = Les rues de { $area } n’ont pas pu être obtenues ({ $e })
place-no-streets = OpenStreetMap n’a aucune rue autour de { $area }
place-not-covered = CityLoom n’a pas de données de rues pour { $area }.
place-roads-not-kept = Les rues n’ont pas pu être conservées : le stockage est bloqué ou plein
place-roads-not-understood = Les rues n’ont pas été comprises ({ $e })
place-index-not-understood = L’index des tuiles n’a pas été compris ({ $e })
place-index-no-size = L’index des tuiles n’a pas de taille de tuile
# Pourquoi le serveur n’a pas donné les rues d’une ville (place/loader.rs). `area` est le nom du lieu.
place-area-gone = Les rues de { $area } telles qu’elles étaient à la création de ce projet ne sont plus disponibles. Ouvrez Projets pour utiliser les rues actuelles.
place-area-gone-unlisted = Les rues de { $area } telles qu’elles étaient à la création de ce projet ne sont plus disponibles.
place-area-busy = Les rues de nombreuses villes sont demandées en ce moment. Réessayez dans un instant.
place-area-too-many = Trop de demandes sont venues de votre connexion. Patientez une minute, puis réessayez.
place-area-timeout = L’obtention des rues a pris trop de temps. Réessayez.
place-area-unavailable = Les rues ne peuvent pas être obtenues pour le moment. Réessayez plus tard.
place-area-offline = Impossible de joindre CityLoom. Vérifiez votre connexion, puis réessayez.
# Pendant qu’elles sont obtenues (place/view.rs).
place-roads-loading = Chargement des rues…
# Le nom d’une région métropolitaine du catalogue (crates/util/cityloom_util_place_model/src/area.rs), tel que l’affiche la liste des projets.
place-metro-montreal = Montréal
place-metro-toronto = Toronto
place-metro-vancouver = Vancouver
# Un lieu de la liste des lieux (place/gazetteer.rs). `name` est une donnée : il est dit tel quel.
place-name = { $name }
# Ce qu’il est, et le lieu près duquel il est.
place-kind-city = Ville
place-kind-town = Petite ville
place-kind-village = Village
place-kind-hamlet = Hameau
place-kind-neighbourhood = Quartier
place-kind-suburb = Secteur
place-kind-quarter = Secteur
place-kind-municipality = Municipalité
place-near = à proximité : { $name }
