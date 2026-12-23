import type { Page } from "@playwright/test";

import { expect, mapReady, test } from "./fixtures";

// The present page (CLM-126), where only the built page can show it: the keys a clicker sends, Escape back to the map,
// the document's own language, and two still maps. What a step holds is tested natively (`presentation/tests.rs`).

test.use({ viewport: { width: 1280, height: 720 } });

// A junction and a street of the Plateau tile, by the keys a presentation keeps them under.
const JUNCTION = { place: "n437788052", title: "The school crossing", line: "Children cross here.", photos: [] };
const STREET = { place: "w454849660~n9943427192~x~w", title: "Our street", line: "A calmer way home.", photos: [] };

/** Gives the first project this presentation before the page's scripts run. */
const keep = (page: Page, language: "en" | "fr") =>
  page.addInitScript(
    (doc) => localStorage.setItem("cityloom-presentation@first", doc),
    JSON.stringify({
      version: 1,
      language,
      title: "Safer streets",
      presenter: "A neighbour",
      closing: "Thank you.",
      after: null,
      steps: [JUNCTION, STREET],
    }),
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

/** The two maps of a street step are shown and are WebGL maps, not the figures a page without WebGL shows. */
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
}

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
  await expect(page.locator(".present-figures figcaption")).toHaveText(["Avant", "Après · l’aménagement actuel"]);
});

test("nothing moves by itself", async ({ page }) => {
  await open(page);
  await page.keyboard.press("PageDown");
  await page.keyboard.press("PageDown");
  await expect(counter(page)).toHaveText("3 / 4");
  await expectMaps(page);
  // `cityloomMap` is the After map, made after the Before map; the network is what both still wait for
  await page.waitForFunction(() => {
    const map = (window as any).cityloomMap;
    return map.loaded() && map.areTilesLoaded() && !map.isMoving();
  });
  await page.waitForLoadState("networkidle");

  const first = await page.screenshot();
  // the pause is what is tested: nothing changes over it
  await page.waitForTimeout(2000);
  const second = await page.screenshot();

  expect(second.equals(first), "the page changed by itself").toBe(true);
});
