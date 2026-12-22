---
id: projects
title: Projects
sidebar_position: 2
---

# Projects

Your work in CityLoom is kept in projects. A project has a name and a metropolitan area: its map shows streets and
junctions of that area, and its street edits, junction edits, area rules and presentation belong to it alone. Two projects can change the same
street in two different ways.

## The list of projects

The home page (`web/index.html`) lists your projects under **Your projects**, the one changed most recently first. Each
row shows the project's name, its metropolitan area and the day it was last changed.

- **New project**: type a name under **Project name**, choose its **Metropolitan area** and choose **Create project**.
  A name has 1 to 80 characters. The metropolitan areas are Montréal, which is already chosen, Toronto
  and Vancouver. The metropolitan area cannot be changed once the project is created: the list shows it, and nothing
  changes it. A new project's map opens on Plateau Mont-Royal in Montréal, on Kensington Market in Toronto and on Mount
  Pleasant in Vancouver.
- **Open**: choose the project's name. Its map opens (`map.html?project=<id>`), and the streets and junctions you open
  from there are edited in that project.
- **Rename**: choose **Rename**, type the new name and choose **Save the name**. Escape or **Cancel** leaves it as it
  was.
- **Share**: choose **Share** to make a link that shows the project, read-only, to anyone who has it ([Sharing a design](sharing.md)).
- **Delete**: choose **Delete**. The row asks first; **Delete the project** removes the project and everything in it.
  This cannot be undone.

Every page's top bar has **Projects**, which comes back to this list, and **About**, a page that says what CityLoom is
for; the CityLoom logo also comes back here. There is no Map link in the bar: a map is opened from its project.

The map and the editors carry the project in their address. A page opened without one opens the project you opened
last. If that project is no longer there, for example because it was deleted on another device, the page goes back to
the list, which says **That project is no longer here.**

## Work from before projects

Work kept in the browser by a CityLoom that had no projects moves, the first time the list opens, into a project named
**First project**, in the Montréal metropolitan area. Its map opens on the same place as before if that place was in
the Montréal region, else on Plateau Mont-Royal. It opens as it did, so nothing has to be done. [The work from before projects](architecture/data-model-projects.md#the-work-from-before-projects)
says how the move is done.

## Projects on several devices

When you are signed in and chose **Store my work on the server** on the Account page, your projects travel with your
work: each device you sign in on receives every project, each with its own edits, rules and presentation, photos included. A project created, renamed
or deleted on one device is created, renamed or deleted on the others the next time they sync. When you choose server
storage, the message after the merge counts places (streets, junctions, area rules), not the projects themselves.

Work an older CityLoom stored on the server belongs to the first project.

## The design archive

**Export design** on the Account page saves the work of the project you opened last. **Import design** adds the work of
an archive to that project. The archive carries the project's presentation and its photos too (the file can be up to 10 MB; a photo that is not on the device is not in it, and the page says so, as it does for one an import could not bring); where this device already has a
different one, it follows the same choice as the places that differ: **Keep mine** or **Use the archive's**.
