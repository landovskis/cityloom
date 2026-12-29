---
title: Introduction
slug: /
---

# Introduction

CityLoom is a street, junction and city-map editor. It runs in the browser, which keeps your work. A server offers
optional sign-in; a person who chooses to can store their work there and receive it on each device they sign in on.

The streets come from [OpenStreetMap](https://www.openstreetmap.org/). The rules, rates and thresholds of the
catalogue (what a check measures a street against) are synthetic placeholders, not a standard.

The app is available in English and Canadian French.

## The pages

| Page     | File                    | What it is for                                                                                                                                                       |
| -------- | ----------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Home     | `web/index.html`        | Your projects: create, open, rename and delete them (see [Projects](projects.md)). Every page's top bar links here (Projects) and to About; the logo comes here too. |
| About    | `web/about.html`        | What CityLoom is for, with the streets of the project opened last drawn behind it, and a link to your projects. It opens no map: it is in no project.                |
| Map      | `web/map.html`          | The city's streets and junctions on a map, with checks across the whole city ([The map](map.md))                                                                     |
| Transit  | `web/transit.html`      | The map, for buses ([The map](map.md#transit))                                                                                                                       |
| Cycling  | `web/cycling.html`      | The map, for cycling ([The map](map.md#cycling))                                                                                                                     |
| Street   | `web/street.html`       | Edit one street ([The street editor](street.md))                                                                                                                     |
| Junction | `web/intersection.html` | Edit one junction ([The junction editor](junction.md))                                                                                                               |

The street and junction pages are opened from the map: the map gives each place an address such as `?street=7` or
`?junction=3`, with the project it belongs to (`&project=<id>`). A page opened that way edits one place of the city in
that project, and its edits are kept in the browser's storage, apart from every other project's.

## Where to go next

- [Projects](projects.md) explains how your work is kept in projects.
- [Getting started](../software/getting-started.md) builds and serves the app on your machine.
- [Architecture](../software/architecture/index.md) explains how the code is organised.
