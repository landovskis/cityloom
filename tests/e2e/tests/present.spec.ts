import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

import type { Page } from "@playwright/test";

import { expect, mapReady, test } from "./fixtures";

// The present page (CLM-126), where only the built page can show it: the keys a clicker sends, Escape back to the map,
// the document's own language, and two still maps. What a step holds is tested natively (`presentation/tests.rs`).

test.use({ viewport: { width: 1280, height: 720 } });

// A junction and a street of the Plateau tile, by the keys a presentation keeps them under.
const JUNCTION = { place: "n29794113", title: "The school crossing", line: "Children cross here.", photos: [] };
const STREET = {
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
const keep = (page: Page, language: "en" | "fr") =>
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

const stage = (page: Page) => page.locator("#present-stage");
const heading = (page: Page) => page.locator("#present-heading");
const counter = (page: Page) => page.locator(".present-counter");

async function open(page: Page, language: "en" | "fr" = "en") {
  await keep(page, language);
  await page.goto("/present.html?project=first");
  // the keys are listened for once the page is mounted
  await expect(page.locator("#present-start")).toBeVisible();
}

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
async function expectMaps(page: Page) {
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

/** The kinds of the pieces the After map was given for the step's street, the one with a bike lane. */
const afterKinds = (page: Page) =>
  page.evaluate(async () => {
    const data = await (window as any).cityloomMap.getSource("pieces").getData();
    const bikes = new Set(
      data.features.filter((f: any) => f.properties.kind === "bike").map((f: any) => f.properties.hot),
    );
    return { bikes: bikes.size };
  });

test("present opens at the title and Page Down / Page Up step through", async ({ page }) => {
  await open(page);
  await expect(stage(page)).toHaveAttribute("data-kind", "title");
  await expect(heading(page)).toHaveText("Safer streets");
  await expect(counter(page)).toHaveText("1 / 4");

  await page.keyboard.press("PageDown");
  await expect(counter(page)).toHaveText("2 / 4");
  await expect(heading(page)).toHaveText(JUNCTION.title);
  await expect(page.locator(".present-figures svg")).toHaveCount(2);

  await page.keyboard.press("PageDown");
  await expect(counter(page)).toHaveText("3 / 4");
  await expect(heading(page)).toHaveText(STREET.title);
  await expectMaps(page);
  // Before and After differ: in the words for each map, in what the After map was given, and on the screen. The street
  // as imported has parking and no bike lane, which is what the Before map is given.
  await expect(page.locator("#present-before-alt")).toContainText("parking");
  await expect(page.locator("#present-before-alt")).not.toContainText("bike lane");
  await expect(page.locator("#present-after-alt")).toContainText("bike lane");
  expect((await afterKinds(page)).bikes).toBeGreaterThan(0);
  const [before, after] = await Promise.all(
    ["before", "after"].map((side) => page.locator(`#present-${side} canvas`).screenshot()),
  );
  expect(after.equals(before), "the two maps draw the same").toBe(false);

  await page.keyboard.press("PageDown");
  await expect(stage(page)).toHaveAttribute("data-kind", "closing");
  await expect(counter(page)).toHaveText("4 / 4");
  // the last step holds
  await page.keyboard.press("PageDown");
  await expect(counter(page)).toHaveText("4 / 4");

  await page.keyboard.press("PageUp");
  await expect(counter(page)).toHaveText("3 / 4");
  await expect(heading(page)).toHaveText(STREET.title);
  await page.keyboard.press("PageUp");
  await page.keyboard.press("PageUp");
  await expect(stage(page)).toHaveAttribute("data-kind", "title");
  await expect(counter(page)).toHaveText("1 / 4");
});

test("Escape leaves to the map", async ({ page }) => {
  await open(page);
  await page.keyboard.press("PageDown");
  await expect(counter(page)).toHaveText("2 / 4");

  await page.keyboard.press("Escape");

  await expect(page).toHaveURL(/\/map\.html\?project=first$/);
  await mapReady(page);
});

test("the presentation shows in its own language", async ({ page }) => {
  // the pages are in English (`fixtures.ts`), the presentation is in French
  await open(page, "fr");
  expect(await page.evaluate(() => localStorage.getItem("cityloom-lang"))).toBe("en");

  await expect(page.locator("html")).toHaveAttribute("lang", "fr-CA");
  await expect(page.locator("#present-start")).toHaveText("Démarrer en plein écran");
  await expect(page.locator("#present-leave")).toHaveText("Quitter");
  await expect(page.locator("#present-previous")).toHaveText("Précédent");
  await expect(page.locator("#present-next")).toHaveText("Suivant");

  await page.keyboard.press("PageDown");
  await expect(page.locator(".present-figures figcaption")).toHaveText(["Avant", "Après · Safer street"]);
});

test("a press on Previous or Next does not take the keys", async ({ page }) => {
  await open(page);
  await page.locator("#present-next").focus();
  await page.keyboard.press("Enter");
  await expect(counter(page)).toHaveText("2 / 4");
  await page.keyboard.press("ArrowLeft");
  await expect(counter(page)).toHaveText("1 / 4");

  // held down, the key presses the button once
  await page.keyboard.down("Enter");
  await page.keyboard.down("Enter");
  await page.keyboard.down("Enter");
  await page.keyboard.up("Enter");
  await expect(counter(page)).toHaveText("2 / 4");

  // a click leaves the focus where it was, here nowhere: Space then goes on, and does not press Previous again
  await page.evaluate(() => (document.activeElement as HTMLElement).blur());
  await page.locator("#present-previous").click();
  await expect(counter(page)).toHaveText("1 / 4");
  await page.keyboard.press(" ");
  await expect(counter(page)).toHaveText("2 / 4");
});

test("a refused full screen still presents", async ({ page, errors }) => {
  await page.addInitScript(() => {
    Element.prototype.requestFullscreen = () => {
      (window as any).askedForFullscreen = true;
      return Promise.reject(new DOMException("denied", "NotAllowedError"));
    };
  });
  await open(page);
  await page.locator("#present-start").click();
  await expect(counter(page)).toHaveText("2 / 4");
  expect(await page.evaluate(() => (window as any).askedForFullscreen)).toBe(true);
  // an unhandled rejection is a page error, which `errors` collects and the fixture fails on
  expect(errors).toEqual([]);

  // a browser with no full screen to ask for
  await page.addInitScript(() => {
    delete (Element.prototype as any).requestFullscreen;
  });
  await page.reload();
  await expect(counter(page)).toHaveText("1 / 4");
  expect(await page.evaluate(() => typeof document.documentElement.requestFullscreen)).toBe("undefined");
  await page.locator("#present-start").click();
  await expect(counter(page)).toHaveText("2 / 4");
  expect(errors).toEqual([]);
});

test("Start leaves the focus on the stage", async ({ page }) => {
  await open(page);
  await page.locator("#present-start").click();
  await expect(counter(page)).toHaveText("2 / 4");
  await expect(stage(page)).toBeFocused();
});

test("nothing moves by itself", async ({ page }) => {
  await open(page);
  await page.keyboard.press("PageDown");
  await page.keyboard.press("PageDown");
  await expect(counter(page)).toHaveText("3 / 4");
  await expectMaps(page);
  // `cityloomMap` is the After map; the Before map is ready when the network, which both wait for, is idle
  await page.waitForFunction(() => (window as any).cityloomMap.loaded());
  await page.waitForLoadState("networkidle");

  const first = await page.screenshot();
  // the pause is what is tested: nothing changes over it
  await page.waitForTimeout(2000);
  const second = await page.screenshot();

  expect(second.equals(first), "the page changed by itself").toBe(true);
});
