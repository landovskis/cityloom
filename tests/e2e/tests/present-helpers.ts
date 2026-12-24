import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

import type { BrowserContext, Page } from "@playwright/test";

import { expect, mapReady, PLATEAU_TILE } from "./fixtures";

// What the specs of the present page share (`present.spec.ts`, `offline.spec.ts`, `share.spec.ts`): a presentation of two
// places of the Plateau, the check that a street step's maps are drawn, and the road tiles for an offline worker.

// A junction and a street of the Plateau tile, by the keys a presentation keeps them under.
export const JUNCTION = { place: "n29794113", title: "The school crossing", line: "Children cross here.", photos: [] };
export const STREET = {
  place: "w19938632~n4311924011~n6997233326",
  title: "Our street",
  line: "A calmer way home.",
  photos: [],
};

// Edits of those two places with a scenario "Safer street" for each, made once in the editors: the junction becomes a
// roundabout, and the street's parking gives way to bike lanes (the neighbourhood greenway template, one driving lane
// widened back to 3.0 m and a sidewalk narrowed for it, so that it passes the checks). A newer importer
// makes them stale; make them again the same way then.
const EDITS = readFileSync(fileURLToPath(new URL("../fixtures/present-edits.json", import.meta.url)), "utf8");

/** Gives the first project those edits and this presentation before the page's scripts run. */
export const keep = (page: Page, language: "en" | "fr") =>
  page.addInitScript(
    ([edits, doc]) => {
      localStorage.setItem("cityloom-edits@first", edits);
      localStorage.setItem("cityloom-presentation@first", doc);
    },
    [
      EDITS,
      JSON.stringify({
        version: 1,
        language,
        title: "Safer streets",
        presenter: "A neighbour",
        closing: "Thank you.",
        after: "Safer street",
        steps: [JUNCTION, STREET],
      }),
    ],
  );

export const METRO_INDEX = {
  lon0: -73.6078,
  lat0: 45.5161,
  dlon: 0.0257,
  dlat: 0.018,
  tiles: ["0_0"],
  checksums: { "0_0": "e2e" },
};

/** Without the archive the run's server has no road tiles. The worker's requests go past `page.route`, so they are
 *  answered for the whole context; `unrouteAll` before cutting the network, or the routes would still answer. */
export async function serveWorkerWorld(context: BrowserContext) {
  if (process.env.E2E_ARCHIVE) return;
  await context.route("**/data/metro/index.json", (route) => route.fulfill({ json: METRO_INDEX }));
  await context.route("**/data/metro/0_0.json", (route) =>
    route.fulfill({ contentType: "application/json", path: PLATEAU_TILE }),
  );
}

export const stage = (page: Page) => page.locator("#present-stage");
export const heading = (page: Page) => page.locator("#present-heading");
export const counter = (page: Page) => page.locator(".present-counter");

/** How many colours the middle of what `selector` shows holds: a map that drew nothing is one flat colour there (its
 *  scale and its credit are in the corners, outside it). */
async function colours(page: Page, selector: string) {
  const box = (await page.locator(selector).boundingBox())!;
  const clip = {
    x: box.x + box.width * 0.2,
    y: box.y + box.height * 0.2,
    width: box.width * 0.6,
    height: box.height * 0.6,
  };
  const png = (await page.screenshot({ clip })).toString("base64");
  return page.evaluate(async (png) => {
    const image = new Image();
    image.src = `data:image/png;base64,${png}`;
    await image.decode();
    const canvas = document.createElement("canvas");
    canvas.width = image.width;
    canvas.height = image.height;
    const context = canvas.getContext("2d")!;
    context.drawImage(image, 0, 0);
    const data = new Uint32Array(context.getImageData(0, 0, image.width, image.height).data.buffer);
    return new Set(data).size;
  }, png);
}

/** The two maps of a street step are shown, are WebGL maps and not the figures a page without WebGL shows, and each has
 *  drawn something. */
export async function expectMaps(page: Page) {
  await expect(page.locator(".present-maps")).toBeVisible();
  await expect(page.locator(".present-notice .notice")).toHaveCount(0);
  for (const side of ["before", "after"]) {
    const canvas = page.locator(`#present-${side} canvas`);
    await expect(canvas).toBeVisible();
    // MapLibre has made its context by now, so asking gives that one back
    expect(await canvas.evaluate((c: HTMLCanvasElement) => !!(c.getContext("webgl2") || c.getContext("webgl")))).toBe(
      true,
    );
  }
  // `cityloomMap` is the After map, made after the Before map, which is not exposed: its pixels are asked instead
  await mapReady(page);
  await page.waitForFunction(() => !(window as any).cityloomMap.isMoving());
  for (const side of ["before", "after"])
    await expect.poll(() => colours(page, `#present-${side}`), { message: `${side} drew nothing` }).toBeGreaterThan(1);
}
