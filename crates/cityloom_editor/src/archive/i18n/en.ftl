# What the design archive section of the Account page says (src/archive/).
archive-heading = Design archive
archive-lead = Save your street, junction, area-rule and presentation work as a file, for a backup or to hand to someone else, or add the work from such a file to this device. The file does not hold your account, your language or theme, or the downloaded street networks.
archive-export = Export design
archive-import = Import design…
archive-import-help = Importing adds what is not on this device yet. A place or a presentation that is here already and differs is never replaced unless you choose to.
archive-part-header = Header
archive-part-edits = Street and junction edits
archive-part-rules = Area rules
archive-exported = Saved { $name } with { $count ->
    [one] one record of your design work.
   *[other] { $count } records of your design work.
}
archive-export-empty = You have no design work to export yet, so no file was made.
archive-export-failed = The file could not be offered for download. Your work on this device was not changed.
archive-imported = Import finished. Added: { $added }. Replaced: { $replaced }. Kept as they were here: { $kept }. Already identical: { $same }.
archive-nothing-new = Nothing to import: everything in this archive is already on this device.
archive-stale-only = Nothing to import: this archive was saved before the map was rebuilt with one street per block, so its street and junction edits no longer apply.
archive-cancelled = Import cancelled. Nothing on this device was changed.
archive-confirm-heading = Some of this archive differs from this device
archive-confirm-summary = In this archive, { $differ } differ from the same work on this device, and { $new } are new here and will be added either way. Nothing has been changed yet.
archive-confirm-detail = Streets: { $streets }. Junctions: { $junctions }. Area rules: { $rules }.
archive-confirm-presentation = The presentation differs.
archive-confirm-keep = Keep mine
archive-confirm-use = Use the archive's
archive-confirm-cancel = Cancel
archive-error-too-large = This file is larger than { $megabytes } MB, more than a CityLoom design archive can be. Nothing on this device was changed.
archive-error-not-json = This file is not a CityLoom design archive: it could not be read as JSON, and may be cut short or damaged. Nothing on this device was changed.
archive-error-not-archive = This file is JSON, but it is not a CityLoom design archive. Choose a file saved with Export design. Nothing on this device was changed.
archive-error-damaged = This archive is damaged: its { $part } cannot be read. Nothing on this device was changed.
archive-error-future-format = This archive uses format version { $version }, made by a newer CityLoom than this one. Update CityLoom and try again. Nothing on this device was changed.
archive-error-edits-newer = The street and junction edits in this archive are version { $version }, saved by a newer CityLoom than this one. Update CityLoom and try again. Nothing on this device was changed.
archive-error-edits-old = The street and junction edits in this archive are version { $version }, older than this CityLoom can read. Nothing on this device was changed.
archive-error-rules-newer = The area rules in this archive are version { $version }, saved by a newer CityLoom than this one. Update CityLoom and try again. Nothing on this device was changed.
archive-error-local-edits-newer = The street and junction edits on this device were saved by a newer CityLoom, so this one does not change them. Nothing was imported and nothing on this device was changed.
archive-error-local-edits-damaged = The street and junction edits on this device cannot be read, so nothing was imported, to protect them. Nothing on this device was changed.
archive-error-local-rules-newer = The area rules on this device were saved by a newer CityLoom, so this one does not change them. Nothing was imported and nothing on this device was changed.
archive-error-local-rules-damaged = The area rules on this device cannot be read, so nothing was imported, to protect them. Nothing on this device was changed.
archive-error-local-presentation-newer = The presentation on this device was saved by a newer CityLoom, so this one does not change it. Nothing was imported and nothing on this device was changed.
archive-error-local-presentation-damaged = The presentation on this device cannot be read, so nothing was imported, to protect it. Nothing on this device was changed.
archive-error-storage = This browser would not keep the imported work; its storage may be full or blocked. What had been written was put back, so nothing on this device was changed.
archive-error-export = Your street and junction edits, area rules, presentation or standards profile on this device cannot be read, so they were not exported. Nothing on this device was changed.

# A project's standards profile travels with its design (CLM-113).
archive-part-profile = Standards profile
archive-error-profile-newer = The standards profile in this archive is version { $version }, saved by a newer CityLoom than this one. Update CityLoom and try again. Nothing on this device was changed.
archive-error-local-profile-newer = This project's standards profile was saved by a newer CityLoom than this one, so the archive's cannot replace it. Update CityLoom and try again. Nothing on this device was changed.
archive-conflict-profile = The profile differs: this project uses { $here }, the design { $there }.
archive-profile-follows-browser = this browser's choice
archive-profile-builtin = the built-in standards
archive-imported-profile-replaced = Import finished. Added: { $added }. Replaced: { $replaced }. Kept as they were here: { $kept }. Already identical: { $same }. The project now uses the archive's standards profile.
archive-imported-profile-kept = Import finished. Added: { $added }. Replaced: { $replaced }. Kept as they were here: { $kept }. Already identical: { $same }. The project keeps its own standards profile.
# The presentation's photos, said after the outcome of an export or an import.
archive-photos-not-exported = { $count ->
    [one] 1 photo is not on this device, so it is not in the file.
   *[other] { $count } photos are not on this device, so they are not in the file.
}
archive-photos-not-imported = { $count ->
    [one] 1 photo could not be imported: the file does not hold a usable copy, or this browser could not keep it.
   *[other] { $count } photos could not be imported: the file does not hold usable copies, or this browser could not keep them.
}
archive-photos-added = Import finished. Photos added: { $count }.
archive-busy = Still working on the last export or import. Try again in a moment.
