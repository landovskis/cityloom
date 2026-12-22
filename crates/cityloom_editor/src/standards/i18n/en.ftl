# Project-specific design standards (#79): the figures a profile can set, why one is refused, what is looser than the
# built-in standards, the note a check carries, and the Profiles section of the street page.

standards-field-access-lane = Emergency access lane width
standards-field-crossing-clearance = Clearance from a crossing
standards-field-door-buffer = Door buffer beside a bike lane
standards-field-patio-walk = Walkway left by a patio
standards-field-stop-min = Shortest transit stop
standards-field-speed-choices = Speed limits offered
standards-field-width = Piece widths
standards-field-target-speed = Target speed
standards-field-ramp = Ramp of a raised table
standards-field-table-min = Shortest raised table
standards-field-plateau-min = Shortest plateau between the ramps
standards-field-table-speed = Highest speed limit for a raised table
standards-field-calming-stop-clear = Clearance between a raised element and a transit stop
standards-field-calming-junction-clear = Clearance between a raised element and the junction
standards-field-chicane-buildout = Length of a chicane’s build-out
standards-field-chicane-gap = Gap between a chicane’s build-outs
standards-field-chicane-speed = Highest speed limit for a chicane
standards-field-filter-min = Shortest modal filter
standards-field-clear-path = Clear path beside planting
standards-field-sightline = Planting’s clearance from a junction’s corners
standards-field-bioswale-min = Shortest bioswale
standards-field-tree-spacing-s = Spacing of small trees
standards-field-tree-spacing-m = Spacing of medium trees
standards-field-tree-spacing-l = Spacing of large trees
standards-field-tree-soil-s = Soil area for a small tree
standards-field-tree-soil-m = Soil area for a medium tree
standards-field-tree-soil-l = Soil area for a large tree
standards-field-boarding = Width of a stop’s boarding area
standards-field-shelter-depth = Depth of a shelter
standards-field-island-bike = Bike lane behind an island stop
standards-field-stop-junction-clear = Clearance between a stop and the junction
standards-field-transition-speed = Speed a transition is sized for when the street has none

standards-group-street = Street
standards-group-curbside = Curbside
standards-group-stops = Transit stops
standards-group-calming = Traffic calming
standards-group-green = Trees and planting
standards-group-transitions = Transitions between zones

standards-refused-name-empty = Give the profile a name.
standards-refused-name-long = The name is too long: { $max } characters at most.
standards-refused-name-taken = Another profile already has that name.
standards-refused-length = { $field } must be between { $min } and { $max }.
standards-refused-speed = A speed must be between { $min } and { $max } km/h.
standards-refused-figure-speed = { $field } must be between { $min } and { $max } km/h.
standards-refused-speeds-empty = List at least one speed limit.
standards-refused-speeds-many = List { $max } speed limits at most.
standards-refused-speeds-order = List each speed limit once, from the lowest to the highest.
standards-refused-kind = There is no kind of piece called { $id }.
standards-refused-class = There is no class of street called { $id }.
standards-refused-width-order = The narrowest width of a { $kind } must not be over its widest.
standards-refused-number = That is not a number.
standards-refused-unknown = That profile is no longer here.
standards-refused-many = A browser keeps { $max } profiles at most.
standards-refused-storage = The browser would not keep the profile; its storage may be full or blocked.
standards-refused-newer = The profiles were saved by a newer version of CityLoom, which this version leaves alone.
standards-refused-import = That text is not an exported CityLoom standards profile.
standards-refused-import-version = That file is version { $found }, which this version of CityLoom does not read.
standards-refused-shipped = A profile that comes with CityLoom is never changed: copy it to change its figures.

standards-warn-length = { $field }: { $value } is looser than the built-in { $builtin }.
standards-warn-speeds = { $field }: { $value } km/h is above the built-in highest, { $builtin } km/h.
standards-warn-width = { $field } of a { $kind }: { $min } to { $max } is wider than the built-in { $builtin_min } to { $builtin_max }.

standards-note-length = Standard { $name }: { $value } (built-in { $builtin })
standards-note-speed = Standard { $name }: { $value } km/h (built-in { $builtin } km/h)
standards-note-width = Standard { $name }: { $min } to { $max } (built-in { $builtin_min } to { $builtin_max })
standards-note-width-checked = Standard { $name }: { $min } to { $max } (built-in { $builtin_min } to { $builtin_max }); narrowest from { $title }, { $place }, checked on { $date }
standards-note-target = Standard { $name }: target { $kmh } km/h (the built-in standards set none)
standards-note-speeds = Standard { $name }: speed limits { $list } km/h

standards-heading = Standards
standards-intro = A standards profile changes the thresholds the checks use. With none in force, CityLoom's built-in standards apply. A profile is kept in this browser only.
standards-in-force-label = Standard in force
standards-row = Standard
standards-manage = Manage profiles
standards-import-open = Import a profile
standards-builtin = Built-in standards
standards-active-builtin = The checks use the built-in standards.
standards-active-profile = The checks use the standard "{ $name }".
standards-profiles-label = Profiles
standards-none = No profile yet.
standards-name-label = Name of a new profile
standards-create = Create profile
standards-import-label = Exported profile to import
standards-import = Import profile
standards-edit = Edit
standards-edit-named = Edit { $name }
standards-export = Export
standards-export-named = Export { $name }
standards-exported-label = Exported profile "{ $name }" (copy it, or download it)
standards-download = Download file
standards-remove = Remove
standards-remove-named = Remove { $name }
standards-remove-ask = Remove the profile "{ $name }"?
standards-remove-confirm = Yes, remove it
standards-cancel = Cancel
standards-save = Save
standards-close = Close
standards-editing = Editing "{ $name }"
standards-rename-label = Name
standards-builtin-hint = Built-in: { $value }
standards-builtin-hint-speed = Built-in: { $value } km/h
standards-length-label = { $field } ({ $unit })
standards-speed-label = { $field } (km/h)
standards-speeds-label = Speed limits offered (km/h, separated by commas)
standards-target-label = Target speed for { $class } streets (km/h, blank for none)
standards-width-heading = Piece widths
standards-width-kind-label = Kind of piece
standards-width-min-label = Narrowest ({ $unit })
standards-width-max-label = Widest ({ $unit })
standards-width-set = Set widths
standards-width-none = Every kind of piece keeps its built-in widths.
standards-width-row = { $kind }: { $min } to { $max } (built-in { $builtin_min } to { $builtin_max })
standards-width-clear = Reset { $kind }
standards-warnings-heading = Looser than the built-in standards
standards-said-created = Created the profile "{ $name }".
standards-said-saved = Saved the profile "{ $name }".
standards-said-removed = Removed the profile "{ $name }".
standards-said-imported = Imported the profile "{ $name }".
standards-said-in-force = The checks now use the standard "{ $name }".
standards-said-builtin = The checks now use the built-in standards.
standards-said-widths = Set the widths of a { $kind }.
standards-said-widths-reset = The widths of a { $kind } are the built-in ones again.

# The profiles that come with CityLoom (CLM-112). A profile's name is a proper name, the same in both languages.
standards-profile-qc-mtq = Québec (MTQ)
standards-shipped-label = Profiles that come with CityLoom
standards-shipped-intro = CityLoom keeps these up to date. To change a figure, copy one into a profile of your own.
standards-shipped-badge = Comes with CityLoom
standards-copy = Copy
standards-copy-named = Copy { $name }
standards-copy-name = { $name } (copy)
standards-copy-name-n = { $name } (copy { $n })
standards-said-copied = Copied "{ $from }" as the profile "{ $name }".

# A project keeps the profile it is designed under (CLM-113).
standards-legacy = This project has no profile of its own yet: it uses this browser's last choice. Choosing one keeps it with the project.
standards-legacy-read-only = This project has no profile of its own yet: it uses this browser's last choice.
standards-option-foreign = { $name } (kept with this project)
standards-keep-foreign = Add to my profiles
standards-said-kept-foreign = Added the profile "{ $name }" to your profiles.
standards-said-copies-refused = { $n ->
    [one] 1 project using it could not be updated (the browser refused to save it), so it keeps the previous figures.
   *[other] { $n } projects using it could not be updated (the browser refused to save them), so they keep the previous figures.
  }
standards-keep-current = Keep with this project
