import type { Page } from "@playwright/test";

import { expect, mapReady, test } from "./fixtures";

// The Transit page's two network checks that follow transit routes: how much of each route has a transit lane, and each route's stops.
// The server's facts are made here from the roads the map page kept, so they lie on the area's own streets.

/** The project's area: the centre of the default one, and half its side. */
const CENTRE = { lat: 45.5261, lon: -73.5978 };
const HALF_M = 400;
const LAT_M = 111_195;

type Road = {
  edge: { id: number };
  name: string;
  provenance: { way?: { id: number } }[];
  points: [number, number][];
};

/** `[lon, lat]` of a position in metres east and north of the area's south-west corner. */
const lonLat = ([x, y]: [number, number]): [number, number] => {
  const lonM = LAT_M * Math.cos((CENTRE.lat * Math.PI) / 180);
  return [CENTRE.lon + (x - HALF_M) / lonM, CENTRE.lat + (y - HALF_M) / LAT_M];
};

/** The facts of route 24 along every road of the longest named street kept, stopping once at its first road. */
async function facts(page: Page) {
  const roads = await page.evaluate(() => {
    const key = Object.keys(localStorage).find((k) => k.startsWith("cityloom-network"))!;
    return (JSON.parse(localStorage.getItem(key)!) as { roads: Road[] }).roads;
  });
  const inside = (road: Road) => road.points.every(([x, y]) => x >= 0 && y >= 0 && x <= 2 * HALF_M && y <= 2 * HALF_M);
  const length = (road: Road) =>
    road.points.slice(1).reduce((sum, [x, y], i) => sum + Math.hypot(x - road.points[i][0], y - road.points[i][1]), 0);
  const byName = new Map<string, Road[]>();
  for (const road of roads.filter((r) => r.name && inside(r)))
    byName.set(road.name, [...(byName.get(road.name) ?? []), road]);
  const total = (some: Road[]) => some.reduce((sum, road) => sum + length(road), 0);
  const street = [...byName.values()].sort((a, b) => total(b) - total(a))[0];
  const route = {
    source: 0,
    id: "r24",
    short_name: "24",
    long_name: "Test line",
    agency: "STM",
    forward: [[1, 1, 1, 1, 1, 1]],
  };
  return {
    sources: [{ feed: "f", version: "v", fetched: "2026-04-01", agencies: [], seasons: [] }],
    streets: street.map((road, i) => {
      const [a, b] = [road.points[0], road.points[1]];
      const [lon, lat] = lonLat([(a[0] + b[0]) / 2, (a[1] + b[1]) / 2]);
      const stop = { source: 0, id: "s1", name: "Test stop", forward: true, lon, lat, routes: ["r24"] };
      return {
        ways: road.provenance.flatMap((of) => (of.way ? [of.way.id] : [])),
        line: road.points.map(lonLat),
        routes: [route],
        stops: i === 0 ? [stop] : [],
      };
    }),
  };
}

/** The Transit page, with the server answering route 24 on the area's roads. */
async function openWithTransit(page: Page) {
  await page.goto("/transit.html");
  await mapReady(page);
  const answer = { stamp: "e2e", facts: await facts(page) };
  await page.route("**/api/transit", (route) => route.fulfill({ json: answer }));
  await page.reload();
  await mapReady(page);
}

test.describe("the network checks that follow transit routes", () => {
  test("list each route with its share of transit lane and its stops, in English and in French", async ({ page }) => {
    await openWithTransit(page);
    await expect(page.locator("#network-slot .net-rule")).toHaveCount(3);
    const slot = page.locator("#map-check-slot");

    await page.locator("#net-go-routes").click();
    await expect(slot.locator(".net-routes")).toContainText("Route 24 (STM): a transit lane along");

    await page.locator("#map-path-city").click();
    await page.locator("#net-go-route-stops").click();
    await expect(slot.locator(".net-routes")).toContainText("Route 24 (STM): 1 stop;");
    await expect(slot.locator(".net-stops")).toContainText("Test stop: no CityLoom stop");
    await expect(slot.locator(".net-findings")).toContainText("Route 24 stops at Test stop on");

    await page.getByRole("button", { name: "Settings" }).click();
    await page.locator('[data-lang="fr-CA"]').click();
    await expect(slot.locator(".net-routes")).toContainText("Ligne 24 (STM)");
    await expect(slot.locator(".net-stops")).toContainText("Test stop\u00a0: aucun arrêt CityLoom");
    await page.screenshot({ path: test.info().outputPath("route-stops-fr.png") });
  });

  test("are not listed when there is no timetable", async ({ page }) => {
    await page.goto("/transit.html");
    await mapReady(page);
    await expect(page.locator("#map-transit")).toBeVisible();
    await expect(page.locator("#network-slot .net-rule")).toHaveCount(1);
  });
});
