---
title: Projects
slug: /projects
---

# Projects

Your work in CityLoom is kept in projects. A project has a name and a place, a town or a city: its map shows the streets
and junctions of that place, and its street edits, junction edits, area rules and presentation belong to it alone. Two projects can change the same
street in two different ways.

## The list of projects

The home page (`web/index.html`) lists your projects under **Your projects**, the one changed most recently first. Each
row shows the project's name, its town or city and the day it was last changed.

- **New project**: type a name under **Project name**, choose a place under **Town or city** and choose **Create
  project**. A name has 1 to 80 characters. [Choosing a place](#choosing-a-place) says what can be chosen.
- **Open**: choose the project's name. Its map opens (`map.html?project=<id>`), and the streets and junctions you open
  from there are edited in that project.
- **Rename**: choose **Rename**, type the new name and choose **Save the name**. Escape or **Cancel** leaves it as it
  was.
- **Share**: choose **Share** to make a link that shows the project, read-only, to anyone who has it ([Sharing a design](sharing.md)).
- **Delete**: choose **Delete**. The row asks first; **Delete the project** removes the project and everything in it.
  This cannot be undone. The streets kept in the browser for a town of Quebec whose streets were fetched for it go too,
  unless another project or a shared design has the same ones.

Every page's top bar has **Projects**, which comes back to this list, and **About**, a page that says what CityLoom is
for; the CityLoom logo also comes back here. There is no Map link in the bar: a map is opened from its project.

The map and the editors carry the project in their address. A page opened without one opens the project you opened
last. If that project is no longer there, for example because it was deleted on another device, the page goes back to
the list, which says **That project is no longer here.**

## Choosing a place

A project is made in one place, and its place cannot be changed afterwards: the list shows it, and nothing changes it.
For another place, make another project.

**Town or city** takes:

- any named place in Quebec that OpenStreetMap marks as a city, town, village, hamlet, neighbourhood, district or
  municipality, and that has a named street within about 400 m;
- Toronto or Vancouver.

Before you type, the list offers Montréal, Toronto and Vancouver. Type part of a name to search: capitals, accents and
hyphens do not matter, and the text may begin any word of the name. The list shows at most eight places and says how
many match. A place is found by any of the names OpenStreetMap gives it: its own, its French and English names and its
alternative ones, so **Quebec City** finds Québec. A name written in no Latin letter is shown after its French name,
else its English one, else another of them: **Kuujjuaq (ᑰᑦᔪᐊᖅ)**. A place of Quebec is shown with what it is and, where there is one, a larger town or city near it; Montréal,
Toronto and Vancouver are shown by name alone. Choose one from the list (with the arrows and Enter, or the pointer):
text that is typed and not chosen is refused with **Choose a place from the list.**

A project's map opens on about 800 m by 800 m around the place: around the point OpenStreetMap gives it, or, for the
three cities, on Plateau Mont-Royal in Montréal, on Kensington Market in Toronto and on Mount Pleasant in Vancouver.

What cannot be chosen yet:

- a place outside Quebec, Toronto and Vancouver;
- a neighbourhood or any other part of Toronto or Vancouver: each opens on its one starting place;
- a place with no named street nearby;
- an address, a street, or a point on a map.

If the list of places cannot be loaded, the field says so and offers only the three cities.

## Getting the streets of a place

The streets of Montréal, and of the places around it that Montréal's pre-built map tiles cover, are ready: the project's map can be
opened as soon as the project is made. So are Toronto's and Vancouver's.

The streets of another town are fetched after the project is made, and its row says where that stands:

- While they are fetched, or wait for their turn, the row says **Getting the streets… You can leave this page.** A tab
  fetches them for one project at a time. If you leave before they have come, the list asks again the next time you open
  it, and the project's map fetches them itself if you open it first.
- Once they are there, the line goes, and a screen reader is told **The map of … is ready.** Nothing is announced where
  the streets were already there when the list came to them, for example because the project's map had fetched them.
- If they cannot be had, the row says why, and a screen reader is told the project's name and the reason:

| The row says                                                              | What you can do               |
| ------------------------------------------------------------------------- | ----------------------------- |
| Many towns are being fetched right now. Try again in a moment.            | **Try again**                 |
| Too many requests came from your connection. Wait a minute and try again. | **Try again**                 |
| Getting the streets took too long. Try again.                             | **Try again**                 |
| The streets cannot be fetched right now. Try again later.                 | **Try again**                 |
| CityLoom could not be reached. Check your connection and try again.       | **Try again**                 |
| The roads could not be kept: storage is blocked or full                   | **Try again**                 |
| The roads were not understood (…)                                         | **Try again**                 |
| CityLoom has no street data for …                                         | Nothing: choose another place |
| OpenStreetMap has no streets around …                                     | Nothing: choose another place |
| The map data was updated before this project's streets were fetched.      | **Use the current streets**   |

A project made on another device gets its streets when its map is first opened there.

A map that has no streets to show says why on screen, in place of the map, for example **CityLoom has no street data for
…** or **Many towns are being fetched right now. Try again in a moment.** A map whose streets are already kept shows
them and says nothing of a refresh that failed.

## The date of a project's map data

A project in a town outside Montréal's tiles keeps the date of the OpenStreetMap data its streets are read from. Once
the streets of a place have been fetched for a date, CityLoom's server keeps them, so the project opens on the same
streets on every device, however the map data changes later.

The date changes in one case only, and only when you accept it. If the data was updated before the streets of the
project's date were ever fetched, those streets can no longer be had. The row then offers **Use the current streets**;
until you choose it, the project keeps its date. A project's map that finds this says on screen that the streets of the
place as they were when the project was made are no longer available. Open **Projects**: the project's row then offers
**Use the current streets**. The map of a shared design opened from a link says only that the streets are no longer
available: it is not among your projects.

A project in Montréal or in the places its tiles cover, in Toronto or in Vancouver keeps no date: its streets follow
that city's tiles as they are updated.

## Work from before projects

Work kept in the browser by a CityLoom that had no projects moves, the first time the list opens, into a project named
**First project**, in the Montréal metropolitan area. Its map opens on the same place as before if that place was in
the Montréal region, else on Plateau Mont-Royal. It opens as it did, so nothing has to be done. [The work from before projects](../software/architecture/data-model-projects.md#the-work-from-before-projects)
says how the move is done.

## Projects on several devices

When you are signed in and chose **Store my work on the server** on the Account page, your projects travel with your
work: each device you sign in on receives every project, each with its own edits, rules and presentation, photos included. A project created, renamed
or deleted on one device is created, renamed or deleted on the others the next time they sync. When you choose server
storage, the message after the merge counts places (streets, junctions, area rules), not the projects themselves.

If a street or a junction is changed on two devices, or in two tabs, before either has the other's change, the later
change stands and the other version is kept under **Scenarios** as "Replaced version". A message says so. Compare the
two, then delete the one you do not need.

A presentation changed on two devices is put together from both: the steps, words and photos added on each are kept.
Where both rewrote the same text, or both moved the steps, the later change stands, and a message on the map says so if
the page is open. The earlier change is not kept. If one device emptied the whole presentation, the later of the two
versions stands.

Work an older CityLoom stored on the server belongs to the first project.

## The design archive

**Export design** on the Account page saves the work of the project you opened last. **Import design** adds the work of
an archive to that project. The archive carries the project's presentation and its photos too (the file can be up to 10 MB; a photo that is not on the device is not in it, and the page says so, as it does for one an import could not bring); where this device already has a
different one, it follows the same choice as the places that differ: **Keep mine** or **Use the archive's**.
