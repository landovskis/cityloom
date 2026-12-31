# Why a place's roads could not be had (place/loader.rs, crates/util/cityloom_util_place_model/src/tiles.rs).
# `e` is the underlying error, as the browser or a library words it (not translated). `area` is the place's name.
place-fetch-failed = The roads of { $area } could not be fetched ({ $e })
place-no-streets = OpenStreetMap has no streets around { $area }
place-not-covered = CityLoom has no street data for { $area }.
place-roads-not-kept = The roads could not be kept: storage is blocked or full
place-roads-not-understood = The roads were not understood ({ $e })
place-index-not-understood = The tile index was not understood ({ $e })
place-index-no-size = The tile index has no tile size
# Why the server did not give the streets of a town (place/loader.rs). `area` is the place's name.
place-area-gone = The streets of { $area } as they were when this project was made are no longer available. Open Projects to use the current ones.
place-area-gone-unlisted = The streets of { $area } as they were when this project was made are no longer available.
place-area-busy = Many towns are being fetched right now. Try again in a moment.
place-area-too-many = Too many requests came from your connection. Wait a minute and try again.
place-area-timeout = Getting the streets took too long. Try again.
place-area-unavailable = The streets cannot be fetched right now. Try again later.
place-area-offline = CityLoom could not be reached. Check your connection and try again.
# While they are got (place/view.rs).
place-roads-loading = Loading the streets…
# The name of a metropolitan area of the catalogue (crates/util/cityloom_util_place_model/src/area.rs), as the list of projects shows it.
place-metro-montreal = Montréal
place-metro-toronto = Toronto
place-metro-vancouver = Vancouver
# A place of the list of places (place/gazetteer.rs). `name` is data: it is said as it is.
place-name = { $name }
# What it is, and the place it is near.
place-kind-city = City
place-kind-town = Town
place-kind-village = Village
place-kind-hamlet = Hamlet
place-kind-neighbourhood = Neighbourhood
place-kind-suburb = District
place-kind-quarter = District
place-kind-municipality = Municipality
place-near = near { $name }
