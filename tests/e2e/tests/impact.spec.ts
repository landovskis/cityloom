import type { Page } from "@playwright/test";

import { expect, live, openStreet, showStreetLevel, test, transform, installClock } from "./fixtures";

// The Impact tab's "Last change" card (#64): what the last edit did to the street's space and checks.

const card = (page: Page) => page.locator("#impact-card");
const body = (page: Page) => page.locator("#impact");

/** Selects the first sidewalk by its cell in the piece list and gives the focus back to the drawing, where the keys edit. */
async function selectSidewalk(page: Page) {
  await page
    .locator("#piece-list .piece-cell")
    .filter({ has: page.locator(".piece-name", { hasText: /^(Sidewalk|Trottoir)$/ }) })
    .first()
    .click();
  await page.locator("#wrap").focus();
}

test.describe("the summary of the last change", () => {
  test.beforeEach(async ({ page }) => {
    await openStreet(page);
    await expect(page.locator("#drawing")).toBeVisible();
    // The notes are a tray under the drawing that starts closed to its handle: its Impact tab opens it on the card.
    await page.locator("#t-space").click();
    await expect(card(page)).toBeVisible();
  });

  test("the first tab is Impact, and the card starts by saying nothing has changed", async ({ page }) => {
    await expect(page.locator("#t-space")).toHaveText("Impact");
    await expect(page.locator("#t-space")).toHaveAttribute("aria-selected", "true");
    await expect(page.locator("#h-impact")).toHaveText("Last change");
    await expect(body(page)).toContainText("No change yet.");
    // The width table is still there, under the card.
    await expect(page.locator("#h-space")).toHaveText("Where the width goes");
  });

  test("widening a sidewalk lists the space it took, and the check it broke apart from the ones that pass", async ({
    page,
  }) => {
    await selectSidewalk(page);
    await page.keyboard.press("+");
    // The edit is announced at once, as it always was.
    await expect(live(page)).toContainText("too wide");
    await expect(body(page)).toContainText("Resize sidewalk");
    await expect(body(page).locator(".impact-uses li").first()).toContainText(
      /Walking: [\d.]+ m → [\d.]+ m \(0\.1 m more\)/,
    );
    const failing = body(page).locator("h3", { hasText: "Newly failing" });
    await expect(failing).toBeVisible();
    await expect(body(page).locator("h3", { hasText: "Newly passing" })).toHaveCount(0);
    await expect(body(page).locator("ul.impact-checks li.bad")).toContainText("Fits the street width");
    await expect(body(page).locator(".impact-verdict")).toHaveText("Regressed: 1 check now fails.");
  });

  test("undo shows what undoing changed, as passing checks, and redo shows the edit again", async ({ page }) => {
    await selectSidewalk(page);
    await page.keyboard.press("+");
    await expect(body(page)).toContainText("Newly failing");
    await page.locator("#undo").click();
    await expect(body(page)).toContainText("Undone: Resize sidewalk");
    await expect(body(page).locator("h3", { hasText: "Newly passing" })).toBeVisible();
    await expect(body(page).locator("ul.impact-checks li.ok")).toContainText("Fits the street width");
    await expect(body(page).locator("ul.impact-checks li.bad")).toHaveCount(0);
    await expect(body(page).locator(".impact-verdict")).toHaveText("Improved: 1 check now passes.");
    await expect(body(page).locator(".impact-uses li").first()).toContainText("m less)");
    await page.locator("#redo").click();
    await expect(body(page)).toContainText("Redone: Resize sidewalk");
    await expect(body(page).locator("h3", { hasText: "Newly failing" })).toBeVisible();
  });

  test("start over is summarized as its own change", async ({ page }) => {
    await selectSidewalk(page);
    await page.keyboard.press("+");
    await expect(body(page)).toContainText("Newly failing");
    await page.locator("#reset").click();
    await expect(body(page).locator(".impact-what")).toHaveText("Started over");
    await expect(body(page).locator("h3", { hasText: "Newly passing" })).toBeVisible();
  });

  test("a change to neither space nor checks says so", async ({ page }) => {
    await showStreetLevel(page);
    const current = await page.locator("#speed-limit").inputValue();
    await page.locator("#speed-limit").selectOption(current === "30" ? "40" : "30");
    await expect(body(page)).toContainText("No effect on space or checks");
    await expect(body(page).locator("ul")).toHaveCount(0);
  });

  test("a grouped operation, Make pedestrian, is one change that says what the street became", async ({ page }) => {
    await transform(page, ".ped-item", "ped");
    await expect(body(page).locator(".impact-what")).toHaveText("Made pedestrian");
    await expect(body(page).locator(".impact-uses li", { hasText: "Cars and trucks" })).toBeVisible();
    await expect(body(page).locator(".impact-class")).toContainText("is now a pedestrian street.");
    await page.locator("#undo").click();
    await expect(body(page).locator(".impact-what")).toHaveText("Undone: Made pedestrian");
    await expect(body(page).locator(".impact-class")).toContainText("carries traffic again.");
  });

  test("the card waits for the edits to settle: it does not change while a run of keys goes on", async ({ page }) => {
    await selectSidewalk(page);
    await installClock(page);
    // Time moves only when this test moves it, so a busy machine cannot settle the card between two keys.
    await page.clock.pauseAt(await page.evaluate(() => Date.now() + 1000));
    for (let i = 0; i < 4; i++) {
      await page.keyboard.press("+");
      await page.clock.runFor(100);
      await expect(body(page)).toContainText("No change yet.");
    }
    // Only the last key's change is summarized, once the edits have settled.
    await page.clock.runFor(600);
    await expect(body(page).locator(".impact-uses li").first()).toContainText("(0.1 m more)");
  });

  // At a tall window the notes panel does not scroll; at a short one it does, and Chromium then makes the scroller a
  // keyboard stop of its own (with or without the card). Both are the page's own order, and the card is never a stop.
  for (const height of [900, 420]) {
    test(`the card is a polite live region that no key reaches, so the focus order is the page's own at ${height} px high`, async ({
      page,
    }) => {
      await page.setViewportSize({ width: 1440, height });
      await expect(card(page)).toHaveAttribute("aria-live", "polite");
      await expect(card(page)).toHaveAttribute("aria-atomic", "true");
      await expect(card(page)).not.toHaveAttribute("aria-live", "assertive");
      await selectSidewalk(page);
      await page.keyboard.press("+");
      await expect(body(page)).toContainText("Newly failing");
      await expect(card(page).locator("a, button, input, select, textarea, [tabindex]")).toHaveCount(0);
      // Tab from the tab strip never stops in the card, and goes where it would go with the card out of the way. The
      // card is hidden, not removed: a panel that overflows is a keyboard stop of its own in Chromium (a scroller
      // with no focusable child), and taking the card out would change whether it overflows at this window size.
      const order = async () => {
        await page.locator("#t-space").focus();
        const stops: { stop: string; inCard: boolean }[] = [];
        for (let i = 0; i < 5; i++) {
          await page.keyboard.press("Tab");
          stops.push(
            await page.evaluate(() => ({
              stop: document.activeElement?.id || document.activeElement?.tagName || "",
              inCard: !!document.activeElement?.closest("#impact-card"),
            })),
          );
        }
        return stops;
      };
      const withCard = await order();
      expect(withCard.filter((s) => s.inCard)).toEqual([]);
      await page.evaluate(() => {
        document.getElementById("impact-card")!.style.visibility = "hidden";
      });
      expect(await order()).toEqual(withCard);
    });
  }

  test("the Impact tab is reached by the tab keys and remembered", async ({ page }) => {
    await page.locator("#t-space").focus();
    await page.keyboard.press("ArrowRight");
    await expect(page.locator("#t-checks")).toHaveAttribute("aria-selected", "true");
    await expect(card(page)).toBeHidden();
    await page.keyboard.press("ArrowLeft");
    await expect(page.locator("#t-space")).toHaveAttribute("aria-selected", "true");
    await expect(card(page)).toBeVisible();
    // End reaches the last tab, Headline numbers.
    await page.keyboard.press("End");
    await expect(page.locator("#t-claims")).toHaveAttribute("aria-selected", "true");
    await page.keyboard.press("Home");
    await expect(page.locator("#t-space")).toHaveAttribute("aria-selected", "true");
    // Remembered across a reload, for the Impact tab as for another.
    await page.locator("#t-checks").click();
    await page.reload();
    await expect(page.locator("#t-checks")).toHaveAttribute("aria-selected", "true");
    await page.locator("#t-space").click();
    await page.reload();
    await expect(page.locator("#t-space")).toHaveAttribute("aria-selected", "true");
    await expect(card(page)).toBeVisible();
  });

  test("in French the tab is Incidence and the card is worded in French", async ({ page }) => {
    await page.locator("#account-btn").click();
    await page.locator('[data-lang="fr-CA"]').click();
    await expect(page.locator("#t-space")).toHaveText("Incidence");
    await expect(page.locator("#h-impact")).toHaveText("Dernière modification");
    await selectSidewalk(page);
    await page.keyboard.press("+");
    await expect(body(page)).toContainText("Nouveaux échecs");
    await expect(body(page).locator(".impact-verdict")).toContainText("Dégradation");
    await expect(body(page).locator(".impact-uses li").first()).toContainText("Marche");
  });
});
