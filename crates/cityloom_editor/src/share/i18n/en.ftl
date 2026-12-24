# What sharing a design says (src/share/view.rs, src/share/vm.rs, src/share/text.rs, src/share/model.rs, web/share.html).
# The share page's window title.
share-page-title = CityLoom share
share-skip = Skip to sharing
share-heading = Share { $project }
share-back = Back to the map
share-intro = A share link lets anyone who has it see this project as it is now, read-only and with no account: its streets, junctions, area rules and presentation, with its photos. Changes you make later are not in it.
share-retention = The server keeps each shared copy for { $days } days, then deletes it, and its link then says it has expired. You can delete a link sooner here, and deleting your account deletes them all.
share-create = Create a share link
share-links-heading = Links made on this device
share-links-empty = No share link has been made on this device for this project yet.
share-link-label = Share link
share-copy = Copy link
# The second link of a share that carries a presentation, which opens straight into it (CLM-128).
share-presentation-label = Presentation link
share-presentation-hint = Opens straight into the presentation, in its own language.
share-presentation-copy = Copy presentation link
share-delete = Delete link
# The question asked before a link is deleted, naming it by its expiry day (share-date).
share-delete-confirm = { $state ->
    [expired] Delete the share link that expired on { $date }? It already no longer opens the design; it will be removed from this list. This cannot be undone.
    [presents] Delete the share link that works until { $date }, and its presentation link? Anyone who has either will no longer be able to open the design or its presentation. This cannot be undone.
   *[live] Delete the share link that works until { $date }? Anyone who has it will no longer be able to open the design. This cannot be undone.
}
share-delete-yes = Delete the link
share-cancel = Cancel
# The names of a link's field and buttons, by its expiry day (share-date), so rows can be told apart by ear; each
# holds the words the control shows.
share-link-named = { $state ->
    [expired] Share link that expired on { $date }
   *[live] Share link that works until { $date }
}
share-copy-named = { $state ->
    [expired] Copy link that expired on { $date }
   *[live] Copy link that works until { $date }
}
share-presentation-named = Presentation link that works until { $date }
share-presentation-copy-named = Copy presentation link that works until { $date }
share-delete-named = { $state ->
    [expired] Delete link that expired on { $date }
   *[live] Delete link that works until { $date }
}
# Until when a link works: a day, as share-date writes it.
share-until = Works until { $date }
share-expired-on = Expired on { $date }
# A day of the year: April 15, 2027.
share-date = { $month ->
    [1] January
    [2] February
    [3] March
    [4] April
    [5] May
    [6] June
    [7] July
    [8] August
    [9] September
    [10] October
    [11] November
   *[12] December
} { $day }, { $year }
share-created = Share link created. It works until { $date }.
# Said after share-created where the link does not carry every photo of the presentation.
share-photos-left-out = { $count ->
    [one] 1 photo is not in this link. A link holds at most { $megabytes } MB, and only the photos kept on this device.
   *[other] { $count } photos are not in this link. A link holds at most { $megabytes } MB, and only the photos kept on this device.
}
share-copied = Link copied.
share-copy-failed = The link could not be copied. Select it and copy it yourself.
share-deleted = Share link deleted. Anyone who opens it is told it was deleted.
# The page that opens a share link.
share-open-heading = Shared design
share-opening = Opening the shared design…
share-open-projects = Go to your projects
# The copy is kept, but the browser did not take some of its photos.
share-open-photos-lost = { $count ->
    [one] The shared design is open, but this browser could not keep 1 of its photos.
   *[other] The shared design is open, but this browser could not keep { $count } of its photos.
}
share-open-continue = Open the shared design
share-open-continue-presentation = Open the presentation
# Why a link could not be opened, where making or deleting a link says it otherwise: nothing was kept.
share-open-error-network = The server could not be reached. Check your connection and try again. Nothing was kept on this device.
share-open-error-unavailable = The server that keeps shared designs cannot answer now. Try again later. Nothing was kept on this device.
share-open-error-refused = The server refused to open this link. Nothing was kept on this device.
# Why a share could not be opened, made or deleted.
share-error-bad-link = This is not a whole share link. Check that it was copied in full. Nothing was kept on this device.
share-error-not-found = No shared design has this link. It may have been copied wrong, or deleted with the account that shared it. Nothing was kept on this device.
share-error-expired = This shared design has expired: a share link works for { $days } days. Ask the person who shared it for a new link. Nothing was kept on this device.
share-error-deleted = The person who shared this design deleted it. Nothing was kept on this device.
share-error-newer = This shared design was made with a newer CityLoom than this page. Reload the page to get the newest version. Nothing was kept on this device.
share-error-damaged = This shared design is damaged and cannot be opened. Nothing was kept on this device.
share-error-network = The server could not be reached. Check your connection and try again.
share-error-unavailable = The server that keeps shared designs cannot answer now. Try again later.
share-error-storage = This browser could not keep a copy of the shared design: its storage is full or blocked. Nothing was kept on this device.
share-error-signed-out = Sign in to share this project: the server keeps shared copies for your account.
share-error-read-only = This design is open read-only: it cannot be shared from here.
share-error-unusable = This project's work cannot be read, so it cannot be shared.
share-error-too-large = This project is too large to share: a share holds at most { $megabytes } MB.
share-error-full = You have { $count } share links already. Delete one before making another.
share-error-too-many-today = You have made { $count } share links in the last 24 hours, as many as an account may. Try again later.
# Deleting a project's share links before the project (#221) needs the account that made them.
share-error-end-signed-out = Sign in with the account that made them to delete them, or wait until they expire.
share-error-not-yours = Another account made this link: only the account that made it can delete it.
share-error-refused = The server refused the request.
