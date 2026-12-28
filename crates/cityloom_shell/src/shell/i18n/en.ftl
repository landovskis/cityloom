# What the shell says: the settings menu, the sidebars, the theme and the region.
lang-announced = Language: English.
theme-light = Light
theme-dark = Dark
theme-announced = { $theme } theme.
notes-shown = Notes shown.
not-kept = This browser is not keeping your changes, so other pages will not see them.
read-only-tag = Read-only
read-only-note = This design is open read-only: you can look at it, but not change it.
read-only-refused = This design is open read-only: nothing can be changed.
# Making a copy of a shared design one of the person's projects, to edit (#223).
shell-fork-intro = This design was shared with you. To change it, make a copy of your own.
shell-fork = Edit a copy
shell-fork-hint = Adds a copy of this design to your projects, where you can change it. The shared design stays as it is.
shell-forked = A copy of { $name } is now one of your projects. Open it to make changes.
shell-fork-photos-lost = { $count ->
    [one] 1 photo of the shared design is not in your copy: the link did not carry it, or this browser could not keep it.
   *[other] { $count } photos of the shared design are not in your copy: the link did not carry them, or this browser could not keep them.
}
shell-fork-photos-left = { $count ->
    [one] 1 photo of the shared design was not copied: your copy was changed or deleted while the photos were being copied.
   *[other] { $count } photos of the shared design were not copied: your copy was changed or deleted while the photos were being copied.
}
shell-fork-open = Open your copy
shell-fork-failed = No copy was made: this browser could not keep it. Free some space and try again.
shell-fork-gone = No copy was made: this shared design is no longer kept on this device. Open its link again.
shell-fork-newer = No copy was made: your projects were last changed by a newer CityLoom. Reload the page and try again.
notes-hidden = Notes hidden.
details-shown = { $what } shown.
details-hidden = { $what } hidden.
details-details = details
details-places = places
region-announced = { $region }: traffic keeps { $side }.
region-label = { $region } ({ $side })
drive-left = left
drive-right = right
region-canada = Canada
region-united-states = United States
region-germany = Germany
region-united-kingdom = United Kingdom
region-australia = Australia
region-japan = Japan

# The markup every page shares.
ui-skip-drawing = Skip to the drawing
ui-home = CityLoom, home
# The top bar's links, and the name of the landmark that holds them.
ui-nav = Pages
ui-nav-projects = Projects
ui-nav-about = About
ui-settings = Settings
ui-units = Units
ui-region = Region
ui-theme = Theme
ui-theme-light = Light
ui-theme-dark = Dark
ui-language = Language
ui-how = How this works
ui-print = Print this sheet
ui-report = Download report (PDF)
ui-help = Help
ui-share = Share
ui-keyboard = Keyboard
ui-credits = Credits
# Said by the page itself when its code cannot be loaded or started (web/boot.js shows it; the markup carries a copy).
ui-boot-failed = CityLoom could not load. Reload the page; if that does not help, check your connection.
ui-boot-reload = Reload
ui-version = Version { $version }
ui-notes = Notes
ui-notes-toggle-title = Show or hide the notes ( ] )
ui-notes-sections = Notes sections
ui-tab-impact = Impact
ui-tab-checks = Checks
ui-checks-passing =
    { $n ->
        [one] Show the passing check
       *[other] Show the { $n } passing checks
    }
ui-checks-passing-hide = Hide the passing checks
ui-checks-all-pass =
    { $n ->
        [one] The check passes.
       *[other] All { $n } checks pass.
    }
ui-tab-changes = Changes
ui-tab-claims = Headline numbers
ui-key-shift = Shift
ui-key-ctrl = Ctrl
ui-key-enter = Enter
ui-key-delete = Delete

session-sign-in = Sign in
session-sign-in-with = Sign in with
session-account = Account
session-sign-out = Sign out
session-unavailable = Sign-in is not available right now.
session-signed-out = Signed out.
session-sign-out-failed = Sign-out failed. Try again.
session-outcome-new = Signed in. Choose where your work is kept.
session-outcome-signed-in = Signed in.
session-outcome-linked = Account linked.
session-outcome-already-linked = That account is already linked to yours.
session-outcome-conflict = This { $provider } account is already linked to another CityLoom account.
session-outcome-conflict-any = This account is already linked to another CityLoom account.
session-outcome-cancelled = Sign-in cancelled.
session-outcome-failed = Sign-in failed. Try again.
shell-edits-cleared = The map was rebuilt with one street per block, so your earlier street and junction edits were cleared.
shell-notice-dismiss = Dismiss

# The rail of the editor's categories, on the map pages.
rail-label = Categories
rail-streets = Streets
rail-transit = Transit
rail-cycling = Cycling
