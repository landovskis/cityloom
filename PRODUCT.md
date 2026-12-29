# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Stack

Rust compiled to WebAssembly for the web MVP (user's choice), drawn with Leptos (client-side rendering) over a MapLibre map; a Rust server with Postgres serves the files and the optional account side. Native Android and iOS apps are planned to follow the web release; the stack should favor sharing core logic across platforms. Deploy target: Railway, at https://cityloom.app/. A merge to `main` deploys once every check passes, when a file the site is built from has changed. The documentation site is published to GitHub Pages.

## Users

Residents and citizens of a city. Their job is to compose and explore whole-city scenarios: how the city could be laid out or governed differently, and what that would do.

The planned work in Linear (Cityloom 2.0 to 4.0) is described around an advocate who proposes a change to a town council: choosing a few plain claims (CLM-121), presenting them during two or three minutes of public comment (CLM-123), and making the case for bus priority or bike share (CLM-141, CLM-144, CLM-161). Councillors and the town engineer are who the advocate has to convince or satisfy (CLM-114, CLM-106). Undecided: whether the advocate is the resident described above, a second kind of user, or the main one from here on.

## Product Purpose

CityLoom is "Streetmix at city scale". Streetmix lets people design a single street cross-section; CityLoom lifts that to whole-city scenarios that residents can compose and compare. Success means ordinary residents can build a city-wide scenario and understand its outcomes without professional planning tools.

## Positioning

A resident-facing, open tool for composing whole-city scenarios, in the way Streetmix made street design approachable for non-experts.

## Operating Context

Used by non-professional residents, first in a web browser, later in native mobile apps. Built on open-source code and open data.

Planned, for presentation mode, not built: a council meeting, with the project on the chamber screen, stepped through by keyboard or clicker, with no connection to count on (CLM-123), possibly opened on the clerk's computer from a share link (CLM-128).

## Capabilities and Constraints

- Web MVP first; Android and iOS follow.
- Rust and WebAssembly stack.
- Open-source and open data are binding constraints.

### Built

- Projects: a person's work is kept in named projects, each tied to one metropolitan area. It is Montréal, Toronto, Vancouver or a place with named streets in a Canadian metropolitan area, taken as a rectangle round Statistics Canada's. A new project's map opens on one place about 800 m across (the Plateau Mont-Royal, Kensington Market or Mount Pleasant), not on the whole city, and no control chooses another place of those cities.
- Map: the place's streets and junctions, search by name, six network checks (cycling links, pedestrian streets, crossings, lane steps, transit lanes, walking), rules for drawn areas, one change (a street template or Make pedestrian) tried on several selected streets, and a guided goal (through traffic, a school route or buses).
- Street editor: pieces and zones, speed limits, curbside uses, transit stops, trees and planting, traffic calming, templates, and local standards profiles, which the checks of the streets, the junctions and the network read.
- Junction editor: arms, corners, crossings and controls, including roundabouts and signals with phases, time-of-day plans and responsive policies (pedestrian calls, vehicle and bicycle detection, transit priority, emergency pre-emption).
- Outcomes shown: the checks a place passes or fails, the network checks, what a change does to the width given to each use, and the people a street moves per hour, today against the design, from placeholder rates. On a signal with pedestrian calls, actuation, bicycle detection, transit priority or pre-emption, a deterministic model runs the plan over seeded arrivals spread over one hour, at placeholder or edited rates, and reports served and delayed counts, waits and delay moved to other approaches. It compares signal strategies and does not predict real-world delay or safety. A design review report downloads from the map as a PDF. There is no moving-traffic or area-wide simulation (Simulation Mode is planned, CLM-20).
- Scenarios: a street or a junction has up to eight named scenarios beside its baseline, and two designs of one place can be compared side by side. The map and the report read only the baseline. Each project keeps its own edits and area rules. There is no named city-wide scenario and no comparison of two projects.
- Saving and sharing: work is kept in browser storage. A person can keep milestones of a project, and export and import a project's design as a file. Sign-in is optional (the server supports OpenStreetMap, Google, Microsoft and Apple, each offered only when configured), and a signed-in person can store work on the server and sync it across devices. A signed-in person can make a read-only share link that lasts 90 days; opening it needs no account, and neither does editing a copy.
- English and Canadian French on the app's pages, except the Credits page (OpenStreetMap data and the map library's own text also stay as they are). Metres or feet, a choice of region (it sets the side of the road traffic drives on), and light or dark theme.

### Data

- Streets and junctions come from OpenStreetMap (ODbL): Geofabrik's Quebec, Ontario and British Columbia extracts, cut to the Montréal, Toronto and Vancouver areas set in their files of `cities/`, imported into tiles the site serves. The browser does not fetch from OpenStreetMap, and a place no tile holds is not covered, unless it is a listed place of a metropolitan area: the server imports its roads from the cuts made by `just places metro-areas`.
- Metro areas: each file of `cities/` holds a rectangle round Statistics Canada's census metropolitan area of 2021, adapted from its boundary files under the Statistics Canada Open Licence.
- The catalogue's rules, rates and thresholds are synthetic placeholders. Some rules name a source (among them MTQ's Tome I, the Ville de Montréal's Répertoire, a York Region standard and the Transit Priority Atlas), and no figure has been verified against one.

### Planned, not built

All of these are in Linear's Backlog (as of 2026-11-29), and several still wait on a person's decision.

- Cityloom 2.0: a built-in Quebec (MTQ) standards profile that says which figures are verified (CLM-106), eye-level and in-plan views, Before and After (CLM-114), headline claims (CLM-119), presentation mode (CLM-123), and a project anywhere in Quebec (CLM-129). Decided: Canada only, Quebec first (CLM-106); new projects have since been opened to every metropolitan area, and places outside one are not covered.
- Cityloom 3.0: Quebec bus timetables from Transitland (CLM-133), buses on the map and in the editors (CLM-141), transit claims (CLM-144) and checks along a route (CLM-147).
- Cityloom 4.0: destinations from OpenStreetMap, population from Statistics Canada and bike share stations from GBFS feeds (CLM-150), cycling stress ratings (CLM-155), low-stress reach (CLM-158), bike share location suggestions (CLM-161) and cycling claims (CLM-165).
- Simulation Mode: a rough simulation of a design, growing from one junction to the whole area, that says it does not model real traffic (CLM-20).
- Decided limits on claims: transit and cycling claims state only what the design, the method and the data support, with no estimate of minutes saved and no claim about riders (CLM-133, CLM-144, CLM-165).
- Decided limit on headline claims: a claim will say "meets MTQ", or that it meets another standard, only when every figure it rests on is Verified; otherwise it will state the measurement alone (CLM-119).

### Undecided

- Licensing: the repository has no licence file for its own code.
- Data: where a new area's data comes from and how long it is kept (CLM-130), which transit feeds and on what terms (CLM-134), and the cycling data sources and their licences (CLM-151).
- Whether places outside a metropolitan area are supported.
- The whole-city scenario model: which levers and outcomes make a city-wide scenario, and how such scenarios are compared.
- Whether sign-in, server storage and share links are turned on at the live site; the repository allows for either.

## Brand Commitments

The name CityLoom only. No logo, voice, or identity assets exist yet.

Visual direction (a standing preference, chosen by the product owner, 2026-10-03): the category standard for a resident-facing map tool, executed at full craft and sitting alongside Streetmix. A light, friendly, plainly familiar interface: a full-bleed map under floating white panels, soft rounded cards, one blue accent, one amber for what needs attention, one plain typeface (Overpass, the logotype's, since 2026-12-21; the system's before). No thematic costume (no drafting sheet, no poster, no game). It applies to every page; pages are moved over one at a time, the city map first, and the earlier drafting-sheet look is retired as each one moves.

## Evidence on Hand

- The app in this repository, with the pipeline that deploys it, and its automated unit and browser tests, which include automated accessibility checks.
- Real street data from OpenStreetMap for the Montréal, Toronto and Vancouver areas, produced by `just prepare <city>` and not kept in the repository. The rules, rates and thresholds it is checked against are placeholders or unverified, so a check's result is not evidence about a real street's compliance or performance. The same holds for the people-per-hour and signal-model figures.
- No evidence about users: no user research, usage data, testimonials, outcome measurements or user benchmarks were found in the repository's documentation or in a search of Linear. That search covered issue titles and the descriptions read, not comments.

Do not fabricate data, outcomes, users, testimonials, or benchmarks.

## Product Principles

- Approachable for non-experts: a resident should be able to act without planning training.
- Whole-city scale: scenarios describe the city, not one street.
- Open by default: open-source code and open data.
- One core, many surfaces: web first, with logic reusable by later native apps.

## Accessibility & Inclusion

An accessibility standard is required for public civic use. The specific level was not stated. WCAG 2.2 AA is assumed and should be confirmed. The repository already treats WCAG 2.2 AA as its target and checks for it (`Documentation/site/docs/software/testing/quality-attributes.md`).
