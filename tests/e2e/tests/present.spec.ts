import type { Page } from "@playwright/test";

import { expect, mapReady, test, installClock } from "./fixtures";
import { counter, expectMaps, heading, JUNCTION, keep, stage, STREET } from "./present-helpers";

// The present page (CLM-126), where only the built page can show it: the keys a clicker sends, Escape back to the map,
// the document's own language, and two still maps. What a step holds is tested natively (`presentation/tests.rs`).

test.use({ viewport: { width: 1280, height: 720 } });

async function open(page: Page, language: "en" | "fr" = "en") {
  await keep(page, language);
  await page.goto("/present.html?project=first");
  // the keys are listened for once the page is mounted
  await expect(page.locator("#present-start")).toBeVisible();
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
  await installClock(page);
  await open(page);
  await page.keyboard.press("PageDown");
  await page.keyboard.press("PageDown");
  await expect(counter(page)).toHaveText("3 / 4");
  await expectMaps(page);
  // `cityloomMap` is the After map; the Before map is ready when the network, which both wait for, is idle
  await page.waitForFunction(() => (window as any).cityloomMap.loaded());
  await page.waitForLoadState("networkidle");

  // A capture makes the browser paint. The first one can come before a map's credit has been drawn, which is not the
  // page changing, so it is thrown away
  await page.screenshot();
  const first = await page.screenshot();
  // time passing is what is tested: no timer and no animation changes anything
  expect(await page.evaluate(() => document.getAnimations().length)).toBe(0);
  await page.clock.runFor(2000);
  const second = await page.screenshot();

  expect(second.equals(first), "the page changed by itself").toBe(true);
});

test("a slide full of long claims keeps its words off the buttons", async ({ page }) => {
  await open(page);
  await page.keyboard.press("PageDown");
  await page.keyboard.press("PageDown");
  await expect(page.locator(".present-claims li").first()).toBeVisible();

  // More than any design says today: three claims of several lines, each with a source and the longest words an
  // advocate may add (140 characters), and the longest line a step may hold (200)
  await page.evaluate(() => {
    const words = (length: number) => "Bus lane for routes 24, 80 and 535 on weekdays. ".repeat(12).slice(0, length);
    const paragraph = (kind: string, length: number) => `<p class="${kind}">${words(length)}</p>`;
    const claim = `<li>${paragraph("", 420)}${paragraph("present-source", 40)}${paragraph("present-note", 140)}</li>`;
    document.querySelector(".present-claims")!.innerHTML = claim.repeat(3);
    document.querySelector(".present-line")!.textContent = words(200);
    const photo = `<img width="400" height="300" alt="" src="data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg'/>">`;
    document.querySelector(".present-photos")!.innerHTML = photo.repeat(3);
  });

  const box = async (selector: string) => (await page.locator(selector).boundingBox())!;
  const [claims, line, buttons] = await Promise.all([".present-claims", ".present-line", ".present-steps"].map(box));
  expect(claims.y + claims.height, "the claims run into the line").toBeLessThanOrEqual(line.y + 1);
  expect(line.y + line.height, "the line runs into the buttons").toBeLessThanOrEqual(buttons.y);
  // the photos give up their room before any of the claims' words are cut off the list
  const hidden = await page.locator(".present-claims").evaluate((list) => list.scrollHeight - list.clientHeight);
  expect(hidden, "a claim is cut off the list").toBeLessThanOrEqual(1);
});

test("one or two long claims are shown whole, since the slide has room for them", async ({ page }) => {
  await open(page);
  await page.keyboard.press("PageDown");
  await page.keyboard.press("PageDown");
  await expect(page.locator(".present-claims li").first()).toBeVisible();

  for (const [count, length] of [
    [1, 420],
    [2, 300],
  ]) {
    const seen = await page.evaluate(
      ([count, length]) => {
        const words = (n: number) => "Bus lane for routes 24, 80 and 535 on weekdays. ".repeat(12).slice(0, n);
        const under = `<p class="present-source">${words(40)}</p><p class="present-note">${words(140)}</p>`;
        const claims = document.querySelector(".present-claims")!;
        claims.innerHTML = `<li><p>${words(length)}</p>${under}</li>`.repeat(count);
        document.querySelector(".present-line")!.textContent = words(200);
        const bottom = document.querySelector(".present-line")!.getBoundingClientRect().bottom;
        return {
          cut: Math.max(
            ...[...claims.querySelectorAll("li > p:first-child")].map((p) => p.scrollHeight - p.clientHeight),
          ),
          hidden: claims.scrollHeight - claims.clientHeight,
          over: bottom - document.querySelector(".present-steps")!.getBoundingClientRect().top,
        };
      },
      [count, length],
    );
    expect(seen.cut, `${count} claims: words are cut off`).toBeLessThanOrEqual(1);
    expect(seen.hidden, `${count} claims: a claim is cut off the list`).toBeLessThanOrEqual(1);
    expect(seen.over, `${count} claims: the line runs into the buttons`).toBeLessThanOrEqual(0);
  }
});
