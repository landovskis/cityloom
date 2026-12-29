import { expect, placesOnMap, test } from "./fixtures";

// The pages open the area of the world that was chosen: before one is, the Plateau Mont-Royal. There are
// no metro tiles in the tests, so one is served: a tile of one place, holding a real extract of the Plateau.

test("the map opens on the default area, made of its real streets", async ({ page }) => {
  await page.goto("/map.html");
  await expect(page.locator("#title-block")).toContainText("Plateau");
  const places = await placesOnMap(page);
  expect(places.streets.length).toBeGreaterThan(50);
  expect(places.junctions.length).toBeGreaterThan(10);
});

test(
  "a junction of the area opens in the junction editor and a street in the street editor",
  { tag: "@smoke" },
  async ({ page }) => {
    await page.goto("/map.html");
    const places = await placesOnMap(page);
    await page.goto("/" + places.junctions[0]);
    await expect(page.locator("#drawing .iso-junction")).toBeVisible();
    await page.goto("/" + places.streets[0]);
    await expect(page.locator("#drawing")).toBeVisible();
  },
);

test("on the map the loader stays until the streets are drawn", { tag: "@smoke" }, async ({ page }) => {
  // What the map had drawn at the moment the loader went.
  await page.addInitScript(() => {
    let shown = false;
    new MutationObserver((_, observer) => {
      const slot = document.getElementById("city-loading");
      if (!slot) return;
      if (slot.childElementCount) shown = true;
      else if (shown) {
        const map = (window as any).cityloomMap;
        (window as any).drawnWhenGone = !!(map?.getSource("places") && map.loaded());
        observer.disconnect();
      }
    }).observe(document, { childList: true, subtree: true });
  });
  await page.goto("/map.html");
  await expect(page.locator("#title-block")).toContainText("Plateau");
  await expect(page.locator("#city-loading")).toBeEmpty();
  expect(await page.evaluate(() => (window as any).drawnWhenGone)).toBe(true);
  // A switch of language once it has gone does not bring it back.
  await page.getByRole("button", { name: "Settings" }).click();
  await page.locator('[data-lang="fr-CA"]').click();
  await expect(page.locator("#city-loading")).toBeEmpty();
});

test("a map that never finishes drawing lets the loader go, and its words follow the language until then", async ({
  page,
}) => {
  // MapLibre's workers never answer, so what the map is given is never drawn.
  await page.addInitScript(() => {
    (window as any).Worker = class extends EventTarget {
      postMessage() {}
      terminate() {}
    };
  });
  await page.goto("/map.html");
  await expect(page.locator("#title-block")).toContainText("Plateau");
  const loader = page.locator("#city-loading").getByRole("status");
  await expect(loader).toHaveText("Loading the streets…");
  await page.getByRole("button", { name: "Settings" }).click();
  await page.locator('[data-lang="fr-CA"]').click();
  await expect(loader).toHaveText("Chargement des rues…");
  await expect(page.locator("#city-loading")).toBeEmpty({ timeout: 15_000 });
});

test("what is kept for the area is kept under its own keys", async ({ page }) => {
  await page.goto("/map.html");
  await expect(page.locator("#title-block")).toContainText("Plateau");
  const keys = await page.evaluate(() => Object.keys(localStorage));
  expect(keys.some((k) => k.startsWith("cityloom-network:45.5261,-73.5978"))).toBe(true);
  expect(keys.filter((k) => k.startsWith("cityloom-city"))).toEqual([]);
  // a visit alone writes no edits document
  const edits = await page.evaluate(() => JSON.parse(localStorage.getItem("cityloom-edits@first") ?? "null"));
  expect(edits).toBeNull();
});

test("an area is made again when the checksum of its tile changes, and not otherwise", async ({ page }) => {
  let checksum = "one";
  await page.route("**/data/metro/index.json", (route) =>
    route.fulfill({
      json: {
        lon0: -73.6078,
        lat0: 45.5161,
        dlon: 0.0257,
        dlat: 0.018,
        tiles: ["0_0"],
        checksums: { "0_0": checksum },
      },
    }),
  );
  let tileReads = 0;
  page.on("request", (request) => {
    if (request.url().endsWith("/data/metro/0_0.json")) tileReads++;
  });
  const key = "cityloom-checksum:45.5261,-73.5978";
  // what is kept is the tile's checksum and the version of the importer (`IMPORTER_VERSION` in crates/streets/cityloom_streetsmodel/src/importer.rs)
  const IMPORTER = "+i20";
  const stored = () => page.evaluate((k) => localStorage.getItem(k), key);

  await page.goto("/map.html");
  await expect(page.locator("#title-block")).toContainText("Plateau");
  expect([tileReads, await stored()]).toEqual([1, `one${IMPORTER}`]);

  await page.reload();
  await expect(page.locator("#title-block")).toContainText("Plateau");
  expect(tileReads, "the same checksum: the roads kept stand").toBe(1);

  checksum = "two";
  await page.reload();
  await expect(page.locator("#title-block")).toContainText("Plateau");
  expect([tileReads, await stored()]).toEqual([2, `two${IMPORTER}`]);
});

test("while the streets of the area are got the page says so with the loader, which goes once it has them", async ({
  page,
}) => {
  // The answer to the request for the tiles' index waits here until the loader has been seen.
  let release = () => {};
  const held = new Promise<void>((done) => (release = done));
  await page.route("**/data/metro/index.json", async (route) => {
    await held;
    await route.fallback();
  });
  await page.goto("/map.html");
  const loader = page.locator("#city-loading").getByRole("status");
  await expect(loader).toBeVisible();
  await expect(loader).toHaveText("Loading the streets…");
  release();
  await expect(page.locator("#title-block")).toContainText("Plateau");
  await expect(page.locator("#city-loading")).toBeEmpty();
});
