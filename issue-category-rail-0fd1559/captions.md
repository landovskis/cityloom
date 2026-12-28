# Category rail: evidence (head 0fd15598)

Test data only: the seeded "First project" over the Plateau Mont-Royal e2e fixture, not signed in. Desktop 1440x1000. 01-06 and 08 were taken at f0f66928; the later commits change only the layout under 900px of a page shorter than its window, which does not affect them. 07 was retaken at 0fd15598.

1. `01-streets.png`: opened map.html?project=first. The rail marks Streets; the goal picker offers No goal, Reduce through traffic and Improve a school route (no Buses); "Does it work?" and the four network checks (access, crossings, lane counts, walking routes) are shown.
2. `02-transit.png`: pressed Transit. transit.html?project=first, same project and map; Transit is marked; the picker offers No goal and Prioritize buses; one check (Transit corridors); no "Does it work?".
3. `03-cycling.png`: pressed Cycling. cycling.html?project=first; one check (Cycling links); no goal section; no "Does it work?".
4. `04-back-to-streets.png`: pressed Streets. map.html?project=first; the Streets goals, four checks and "Does it work?" are back.
5. `05-view1-kept.png`: opened map.html?project=first&view=1 and pressed Transit. Address: http://127.0.0.1:8147/transit.html?project=first&view=1; the Read-only badge is shown and all three rail links keep view=1.
6. `06-cycling-fr-dark.png`: on the Cycling page, chose Dark and Français in Settings, then reloaded. Dark theme, rail reads Rues / Transport collectif / Vélo (marked), heading "Carte cyclable CityLoom", one check (Liens cyclables).
7. `07-phone-390x844.png`: 390x844, opened Streets and pressed Transit. The rail is a horizontal bar flush with the bottom of the window, Transit marked; the map fills the room above the footer.
8. `08-phone-375x667.png`: 375x667, same steps. The rail sits under the header, Transit marked. The page is 728 px tall in a 667 px window, so the status line and full-screen button are cut off until scrolled. (origin/main's map.html at this size is 668 px: the other 60 px are the rail and its margin.)

Text captures:
- `addresses.txt`: addresses visited.
- `page-facts.txt`: what each page reported at capture time (address, marked link, goal options, checks, rail box).
- `network-spec.txt`: `just e2e tests/network.spec.ts`, 29 passed, exit status 0 (run with E2E_PORT=8147).
