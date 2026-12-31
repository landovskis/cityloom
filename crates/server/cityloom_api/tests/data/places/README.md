# A region's places, for `area_api.rs` and the browser tests (`tests/e2e/playwright.config.ts`)

A folder as `just places` makes it: the Plateau, with the Plateau fixture of the browser tests as its cut, and Westmount,
which names a pre-built city and so has no cut, with what else a place may hold (another name, what it is near).
It holds no mapper's name (the fixture has no `user` or `uid`). Made with, from the repository's root:

```sh
d=crates/server/cityloom_api/tests/data/places
osmium cat tests/e2e/fixtures/plateau.osm.pbf -o "$d/cuts/45.5258,-73.5982.osm.gz"
```

`places.json` is written by hand: the Plateau's position is the middle of the fixture's box.
