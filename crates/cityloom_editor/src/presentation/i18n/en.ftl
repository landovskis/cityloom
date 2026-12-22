# What the presentation panel says (src/presentation/view.rs, src/presentation/vm.rs, src/presentation/text.rs, web/map.html).
presentation-heading = Presentation
presentation-settings = About the presentation
presentation-title = Presentation title
presentation-presenter = Presenter
presentation-closing = Closing ask
presentation-language = Language of the presentation
presentation-language-en = English
presentation-language-fr = Français
presentation-after = Design shown as After
presentation-after-baseline = The design as it is now
presentation-places = Places
presentation-empty = No places yet. Press a place on the map, then choose Add to presentation.
presentation-step-title = Title for place { $n }, { $place }
presentation-step-line = Line for place { $n }, { $place }
presentation-move-up = Move up
presentation-move-up-named = Move up: place { $n }, { $place }
presentation-move-down = Move down
presentation-move-down-named = Move down: place { $n }, { $place }
presentation-remove = Remove
presentation-remove-named = Remove: place { $n }, { $place }
presentation-place-gone-name = A place no longer in the city
presentation-place-unread-name = A place
presentation-step-gone = No longer in the city, so it is left out of the presentation.
presentation-step-lacks = Has no scenario named { $name }, so it shows the design as it is now.
presentation-gone = { $n ->
    [one] One place is no longer in the city. It is left out of the presentation.
   *[other] { $n } places are no longer in the city. They are left out of the presentation.
}
presentation-lacking = { $n ->
    [one] One place has no scenario named { $name }. It shows the design as it is now.
   *[other] { $n } places have no scenario named { $name }. They show the design as it is now.
}
presentation-long = More than { $n } places: the talk may run long.
presentation-added = { $place } added to the presentation, place { $n } of { $count }.
presentation-moved = { $place } moved to place { $n } of { $count }.
presentation-removed = { $count ->
    [0] { $place } removed from the presentation. No places left.
    [one] { $place } removed from the presentation. One place left.
   *[other] { $place } removed from the presentation. { $count } places left.
}
presentation-at-start = This place is already first.
presentation-at-end = This place is already last.
presentation-summary = { $n ->
    [0] None yet
    [one] One place
   *[other] { $n } places
}
presentation-newer = This presentation was made by a newer version of CityLoom, so it cannot be changed here.
presentation-damaged = The presentation kept here could not be read; a new one starts with your next change.
presentation-damaged-read-only = The presentation kept here could not be read.
presentation-replaced = Your change to the presentation was replaced by a later one.
# Why a change was refused.
presentation-refused-too-long = That text is too long.
presentation-refused-too-many = The presentation can hold no more.
presentation-refused-duplicate = That place is already in the presentation.
presentation-refused-unknown = That could not be found.
presentation-refused-unusable = This presentation was made by a newer version of CityLoom, or could not be saved. Nothing was changed.
presentation-refused-read-only = This design is open read-only: the presentation cannot be changed.
presentation-refused-photo-full = The presentation holds as many photos as it can.
