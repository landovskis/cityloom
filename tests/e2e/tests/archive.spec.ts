import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";

import { expect, PLATEAU_TILE, placesOnMap, test } from "./fixtures";

// Run by `just e2e-archive`: the server unpacked the archive `cityloom_streetmodel_builder pack` made of the fixtures, and the
// fixtures do not route the road data (see fixtures.ts), so what the page gets is what the server
// served from it.
test.skip(!process.env.E2E_ARCHIVE, "needs `just e2e-archive`");

test("the server answers the tile index from the unpacked archive", async ({ request }) => {
  const res = await request.get("/data/metro/index.json");
  expect(res.status()).toBe(200);
  expect(res.headers()["cache-control"]).toBe("public, max-age=300, stale-while-revalidate=600");
  const index = await res.json();
  expect(Object.keys(index)).toEqual(["lon0", "lat0", "dlon", "dlat", "tiles", "checksums"]);
  expect(index.tiles).toEqual(["0_0"]);
  const tile = readFileSync(PLATEAU_TILE);
  expect(index.checksums["0_0"]).toBe(createHash("sha256").update(tile).digest("hex").slice(0, 16));
});

test("the tile is the fixture's network, and is read in ranges", async ({ request }) => {
  const tile = readFileSync(PLATEAU_TILE);
  // the server may compress a whole answer; Playwright undoes that, so what is compared is the JSON itself
  const whole = await request.get("/data/metro/0_0.json");
  expect(whole.status()).toBe(200);
  expect(whole.headers()["content-type"]).toContain("application/json");
  expect(await whole.text()).toBe(tile.toString("utf8"));
  // a range is of the tile's own bytes, never of a compressed copy, though the browser says it takes one
  const part = await request.get("/data/metro/0_0.json", {
    headers: { range: "bytes=0-15", "accept-encoding": "gzip, deflate, br, zstd" },
  });
  expect(part.status()).toBe(206);
  expect(part.headers()["content-range"]).toBe(`bytes 0-15/${tile.length}`);
  expect(Buffer.from(await part.body()).equals(tile.subarray(0, 16))).toBe(true);
});

test("the map draws the Plateau from the archive", async ({ page }) => {
  await page.goto("/map.html");
  const places = await placesOnMap(page);
  expect(places.junctions.length).toBeGreaterThan(0);
  expect(places.streets.length).toBeGreaterThan(0);
});
