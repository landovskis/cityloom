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
# A step's photos.
presentation-photo-add = Add photo
presentation-photo-add-named = Add photo: place { $n }, { $place }
presentation-photo-remove = Remove photo
presentation-photo-remove-named = Remove photo { $p } of place { $n }, { $place }, { $alt }
presentation-photo-missing = not on this device
presentation-photo-not-carried = not carried by this link
presentation-photo-added = Photo added to place { $n }, { $place }.
presentation-photo-removed = Photo removed from place { $n }, { $place }.
presentation-photo-step-full = A place can hold { $n } photos at most.
presentation-photo-unavailable = This browser could not keep the photo. Nothing was changed.
presentation-photo-no-room = This browser has no room left for photos. Nothing was changed.
presentation-photo-not-an-image = That file is not a picture this browser can read.
presentation-photo-too-large = That picture is too large, even made smaller. Choose another one.
# The question asked of a chosen picture: its description.
presentation-alt-question = Describe the photo for place { $n }, { $place }
presentation-alt = Photo description
presentation-alt-left = { $n ->
    [0] No characters left
    [one] One character left
   *[other] { $n } characters left
}
presentation-alt-keep = Keep photo
presentation-alt-cancel = Cancel
presentation-alt-empty = Describe the photo before keeping it.
presentation-alt-too-long = Keep the description to { $n } characters or fewer.
presentation-alt-dropped = The photo that waited for a description was let go.
# The presenting page (src/presentation/present.rs).
presentation-closing-heading = Our request
presentation-counter = { $at } / { $count }
presentation-after-name = After · { $name }
presentation-after-now = After · the design as it is now
presentation-present = Present
presentation-start = Start full screen
presentation-leave = Leave
presentation-leave-offline = There is no connection, so the map cannot be opened. The presentation can be started again.
presentation-before = Before
presentation-no-webgl = This browser cannot draw the map, so the streets are shown in 2.5D.
presentation-not-drawn = This place cannot be drawn.
presentation-places-missing = None of the places of this presentation can be shown here.
presentation-previous = Previous
presentation-next = Next
presentation-newer-unpresentable = This presentation was made by a newer version of CityLoom and cannot be presented by this one.
# A street's map in words, for a screen reader: its pieces in order.
presentation-map-alt = { $name }, seen from above: { $pieces }.
presentation-map-piece = { $kind } { $width }
presentation-map-stretch = { $stretch }: { $pieces }
presentation-map-list = { $first }, { $next }
presentation-map-stretches = { $first }; { $next }
presentation-map-raised = { $kind }
presentation-map-same = Drawn the same as Before.

# Whether the presentation can run with no network (the map's panel and the present page's first step).
# $when: a date and a time, as the timeline writes one.
presentation-offline-checking = Checking whether it can run offline…
presentation-offline-unavailable = This browser cannot keep files to run offline (a private window, or offline storage is turned off).
presentation-offline-quota = It could not be made ready to run offline: there is not enough storage space on this device. Free up space, then try again.
presentation-offline-ready = Ready to run offline (as of { $when })
presentation-offline-not-ready = Not ready to run offline
presentation-offline-out-of-date = Out of date (new version)
presentation-offline-making = Making it ready…
presentation-offline-failed = It could not be made ready to run offline. Check your connection, or reload the page, and try again.
presentation-offline-make-ready = Make ready to run offline
