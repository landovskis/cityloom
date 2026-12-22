import type { Page } from "@playwright/test";

import {
  addFromMenu as addItem,
  expect,
  live,
  menuItem,
  placesOnMap,
  streetLength,
  test,
  SOURCED_EDITS_VERSION,
} from "./fixtures";

// Street trees and green infrastructure: the tools, the Green row, the checks, the 2.5D and the saved document.

// Walking the streets of the city is slow on CI (about twice as slow as here), so each test has room.
test.describe.configure({ timeout: 120_000 });

const SIGHTLINE = "Planting clear of the corners at junctions";

/** Adds an element of `kind` ("Tree", "Planting bed", "Rain garden", "Bioswale") from the Add a piece menu, with the
 *  kind's defaults at the start of the street. It is the chosen element, so its settings are shown. */
async function addFromMenu(page: Page, kind: string) {
  await addItem(page, kind);
  await expect(page.locator("#green-kind")).toBeVisible();
}

/** Whether the street cannot take a tree: the Add a piece menu's Tree is greyed. The menu is closed again. */
async function treeGreyed(page: Page) {
  await page.locator("#add-btn").click();
  await page.locator("#add-search").fill("Tree");
  const tree = menuItem(page, "Tree");
  await expect(tree).toBeVisible();
  const greyed = (await tree.getAttribute("aria-disabled")) === "true";
  await page.keyboard.press("Escape");
  await expect(page.locator("#add-menu")).toBeHidden();
  return greyed;
}

/** Takes back every green edit, one undo at a time. */
async function undoGreen(page: Page) {
  while ((await page.locator("#green-strip").count()) > 0) await page.locator("#undo").click();
}

/** Opens the first street of the city that is at least `minM` metres long and has a sidewalk to put a tree on. */
async function openGreenStreet(page: Page, minM: number) {
  await page.goto("/map.html");
  const streets = (await placesOnMap(page)).streets;
  for (const href of streets) {
    await page.goto("/" + href);
    await expect(page.locator("#plan svg")).toBeVisible();
    if ((await streetLength(page)) < minM) continue;
    if (await treeGreyed(page)) continue;
    // The hosts are listed with the settings of a chosen element: add a tree to see them, and take it back.
    await addFromMenu(page, "Tree");
    const hosts = await page.locator("#green-host option").allTextContents();
    await undoGreen(page);
    if (hosts.some((h) => /^Sidewalk/.test(h))) return;
  }
  throw new Error(`no street of ${minM} m or more with a sidewalk and the tree menu`);
}

/** Chooses the first sidewalk among the chosen element's hosts. */
async function onTheSidewalk(page: Page) {
  const sidewalk = page
    .locator("#green-host option")
    .filter({ hasText: /^Sidewalk/ })
    .first();
  await page.locator("#green-host").selectOption((await sidewalk.getAttribute("value"))!);
}

/** Puts a tree `metres` from the start of the street, on the sidewalk, with the defaults across: added from the menu,
 *  then moved with the tree's settings. */
async function addTree(page: Page, metres: number) {
  await addFromMenu(page, "Tree");
  await page.locator("#green-at").fill(String(metres));
  await onTheSidewalk(page);
  await page.locator("#green-change").click();
}

/**
 * Opens the first street of the city whose start is a junction, which is found rather than assumed: a tree 3 m from the
 * start of each street (that is long enough, with a sidewalk) is tried, and the first whose sightline row fails is the
 * one. It is left open with that tree on it, and its row is returned.
 */
async function openStreetWithAJunctionAtItsStart(page: Page) {
  await page.goto("/map.html");
  for (const href of (await placesOnMap(page)).streets) {
    await page.goto("/" + href);
    await expect(page.locator("#plan svg")).toBeVisible();
    if ((await streetLength(page)) < 30 || (await treeGreyed(page))) continue;
    await addFromMenu(page, "Tree");
    const hosts = await page.locator("#green-host option").allTextContents();
    if (!hosts.some((h) => /^Sidewalk/.test(h))) {
      await undoGreen(page);
      continue;
    }
    await page.locator("#green-at").fill("3");
    await onTheSidewalk(page);
    await page.locator("#green-change").click();
    await page.locator("#t-checks").click();
    const row = page.locator("#checks li").filter({ hasText: SIGHTLINE });
    if ((await row.count()) === 1 && !(await row.evaluate((li) => li.classList.contains("ok")))) return row;
    await undoGreen(page);
  }
  throw new Error("no street of 30 m or more with a sidewalk and a junction at its start");
}

const editsVersion = (page: Page) =>
  page.evaluate(() => JSON.parse(localStorage.getItem("cityloom-edits@first") ?? "{}").version);

const crowns = (page: Page) => page.locator("#drawing .iso-solid.s-crown");

test.describe("street trees and green infrastructure", () => {
  test("a tree is added on a sidewalk, drawn in 2.5D, kept over a reload and undone", async ({ page }) => {
    await openGreenStreet(page, 30);
    await expect(page.locator("#green-strip")).toHaveCount(0);
    await addTree(page, 15);

    const cells = page.locator("#green-strip").locator('[role="option"]');
    await expect(cells).toHaveCount(1);
    await expect(cells.first()).toHaveAttribute("aria-label", /^Tree at /);

    await expect(page.locator("#drawing.iso")).toBeAttached();
    await expect(page.locator("#drawing")).toHaveAttribute("aria-label", /Trees and plantings shown: /);
    await expect(crowns(page).first()).toBeAttached();

    // SOURCED_EDITS_VERSION is the document that holds the sources every imported street record carries.
    await expect.poll(() => editsVersion(page)).toBe(SOURCED_EDITS_VERSION);
    await page.reload();
    await expect(page.locator("#green-strip").locator('[role="option"]')).toHaveCount(1);

    // The tree was added at the start of the street, then moved: two steps.
    await undoGreen(page);
    await expect(page.locator("#green-strip")).toHaveCount(0);
  });

  test("a planting bed, a rain garden and a bioswale are added from the menu too", async ({ page }) => {
    await openGreenStreet(page, 30);
    const cells = page.locator("#green-strip").locator('[role="option"]');
    const kinds: [string, RegExp][] = [
      ["Planting bed", /^Planting bed at /],
      ["Rain garden", /^Rain garden at /],
      ["Bioswale", /^Bioswale at /],
    ];
    for (const [n, [kind, label]] of kinds.entries()) {
      await addFromMenu(page, kind);
      await expect(cells).toHaveCount(n + 1);
      await expect(cells.nth(n)).toHaveAttribute("aria-label", label);
    }
  });

  test("Alt with an arrow moves the tree by a metre", async ({ page }) => {
    await openGreenStreet(page, 30);
    await addTree(page, 15);
    const cell = page.locator("#green-strip").locator('[role="option"]').first();
    await expect(cell).toHaveAttribute("aria-label", /15\.0 m to /);
    await page.locator("#green-strip").focus();
    await page.keyboard.press("Alt+ArrowRight");
    await expect(cell).toHaveAttribute("aria-label", /16\.0 m to /);
  });

  test("the roadway is not offered as a host and the settings refuse a place on it", async ({ page }) => {
    await openGreenStreet(page, 30);
    await addFromMenu(page, "Tree");
    const hosts = await page.locator("#green-host option").allTextContents();
    expect(hosts.length).toBeGreaterThan(0);
    for (const h of hosts) expect(h, "a travel lane is not a host").not.toMatch(/^(Travel|Driving|Transit)/);

    // Four metres (400 cm) to either side of the middle of a sidewalk is on the road or off the section, whichever side the
    // sidewalk is on: one of the two is the roadway, and the change refuses it with its sentence.
    await page.locator("#green-at").fill("15");
    await onTheSidewalk(page);
    const refusals: string[] = [];
    for (const fine of ["-400", "400"]) {
      await page.locator("#green-fine").fill(fine);
      await page.locator("#green-change").click();
      await expect(live(page)).toHaveText(/^That /);
      refusals.push((await live(page).textContent()) ?? "");
    }
    expect(refusals).toContain("That cannot stand on the roadway.");
    // The tree stayed where it was added.
    await expect(page.locator("#green-strip").locator('[role="option"]')).toHaveCount(1);
    await expect(page.locator("#green-strip").locator('[role="option"]').first()).toHaveAttribute(
      "aria-label",
      /^Tree at 0\.0 m/,
    );
  });

  test("a tree 3 m from a junction fails the sightline check, naming it", async ({ page }) => {
    const row = await openStreetWithAJunctionAtItsStart(page);
    await expect(row).not.toHaveClass("ok");
    await expect(row).toContainText("Tree at 3.0 m");
    await expect(row).toContainText("from a junction at the end of the street");
  });

  test("the option label is French in French", async ({ page }) => {
    await openGreenStreet(page, 30);
    await addTree(page, 15);
    await page.locator("#account-btn").click();
    await page.locator('[data-lang="fr-CA"]').click();
    await expect(page.locator("html")).toHaveAttribute("lang", "fr-CA");
    await expect(page.locator("#green-strip").locator('[role="option"]').first()).toHaveAttribute(
      "aria-label",
      /^Arbre à /,
    );
  });

  test("the settings and the row work from the keyboard alone, with one tab stop in the row", async ({ page }) => {
    await openGreenStreet(page, 30);
    await addFromMenu(page, "Tree");
    await page.locator("#green-at").fill("15");
    await page.locator("#green-host").selectOption({ index: 0 });
    // Enter in a field changes the chosen element.
    await page.locator("#green-at").press("Enter");
    const strip = page.locator("#green-strip");
    await expect(strip.locator('[role="option"]')).toHaveCount(1);
    // The focus went to the row, which is one tab stop (the listbox), its cells are not.
    await expect(strip).toBeFocused();
    await expect(strip).toHaveAttribute("tabindex", "0");
    await expect(strip.locator('[role="option"]').first()).not.toHaveAttribute("tabindex", /.+/);
    await expect(strip).toHaveAttribute("aria-activedescendant", /^green-0$/);
    await page.keyboard.press("Alt+ArrowRight");
    await expect(strip.locator('[role="option"]').first()).toHaveAttribute("aria-label", /16\.0 m to /);
  });
});
