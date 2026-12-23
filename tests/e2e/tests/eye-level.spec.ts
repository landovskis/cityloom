import AxeBuilder from "@axe-core/playwright";
import type { Page } from "@playwright/test";

import { expect, openJunction, openLongStreet, openStreet, test } from "./fixtures";

// The eye-level view (CLM-114): a design before and after, as a person standing on the sidewalk sees it. A dialog on the
// street page and a section of the comparison page.

const WCAG = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"];

const violations = async (page: Page, within: string) => {
  const scan = await new AxeBuilder({ page }).include(within).withTags(WCAG).analyze();
  expect(scan.passes.length, "the scan reached it").toBeGreaterThan(0);
  return scan.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`);
};

/** Opens the view from the keyboard, and waits for its pictures. */
const openEyeLevel = async (page: Page) => {
  await page.locator("#eye-btn").focus();
  await page.keyboard.press("Enter");
  await expect(page.locator("#eye-dialog")).toBeVisible();
  await expect(page.locator("#eye-dialog svg.eye-picture")).toHaveCount(2);
};

const drawings = (page: Page) =>
  page.locator("#eye-dialog svg.eye-picture").evaluateAll((all) => all.map((svg) => svg.innerHTML));

test.describe("a street at eye level", () => {
  test("before and after are drawn from one place, which the keyboard and the pointer move", async ({ page }) => {
    await openLongStreet(page, 60);
    await openEyeLevel(page);
    const dialog = page.locator("#eye-dialog");
    await expect(dialog.locator("figcaption")).toHaveText(["Before", "After"]);
    const [before, after] = await dialog.locator("svg.eye-picture").all();
    const [a, b] = [(await before.boundingBox())!, (await after.boundingBox())!];
    expect([a.width, a.height]).toEqual([b.width, b.height]);
    expect(Math.abs(a.y - b.y)).toBeLessThan(1);

    const slider = page.locator("#eye-along");
    const start = await drawings(page);
    await slider.focus();
    await page.keyboard.press("ArrowRight");
    await expect(slider).toHaveAttribute("aria-valuetext", "1 m from the start");
    await expect(dialog.getByRole("img").first()).toHaveAccessibleName(/^Before, .*right side, 1 m from its start\.$/);
    expect(await drawings(page)).not.toEqual(start);

    const box = (await slider.boundingBox())!;
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    await expect(slider).not.toHaveAttribute("aria-valuetext", "1 m from the start");

    const right = await drawings(page);
    await dialog.getByText("Left", { exact: true }).click();
    await expect(dialog.getByRole("img").first()).toHaveAccessibleName(/left side/);
    expect(await drawings(page)).not.toEqual(right);

    // Escape closes it, and the button has the focus again
    await page.keyboard.press("Escape");
    await expect(dialog).toBeHidden();
    await expect(page.locator("#eye-btn")).toBeFocused();
    await expect(page.locator("svg.eye-picture")).toHaveCount(0);
  });

  test("an edit is seen in After and said in its words, and not in Before", async ({ page }) => {
    await openStreet(page);
    await page.locator("#wrap").focus();
    await page.keyboard.press("ArrowRight");
    await page.keyboard.press("+");
    await expect(page.locator("#undo")).toBeEnabled();
    await openEyeLevel(page);
    const words = page.locator("#eye-dialog .eye-words");
    await expect(words.first()).toContainText("From left to right: ");
    expect(await words.nth(0).innerText()).not.toBe(await words.nth(1).innerText());
  });

  test("it opens in a design shown read-only, and in French", async ({ page }) => {
    const href = await openStreet(page);
    await page.goto(`/${href}&project=first&view=1`);
    await expect(page.locator("#read-only-tag")).toBeVisible();
    await page.locator("#account-btn").click();
    await page.locator('[data-lang="fr-CA"]').click();
    await expect(page.locator("#eye-btn")).toHaveText("À hauteur d’yeux");
    await openEyeLevel(page);
    await expect(page.locator("#eye-dialog figcaption")).toHaveText(["Avant", "Après"]);
    await expect(page.locator("#eye-dialog .eye-words").first()).toContainText("De gauche à droite : ");
    await page.locator("#eye-along").focus();
    await page.keyboard.press("End");
    await expect(page.locator("#eye-along")).toHaveAttribute("aria-valuetext", /^à .* du début$/);
  });

  for (const scheme of ["light", "dark"] as const) {
    test(`the open dialog has no axe violations in ${scheme}`, async ({ page }) => {
      await page.emulateMedia({ colorScheme: scheme });
      await openStreet(page);
      await openEyeLevel(page);
      expect(await violations(page, "#eye-dialog")).toEqual([]);
    });
  }

  test("on a phone the pictures are one under the other, and nothing scrolls sideways", async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 740 });
    await openStreet(page);
    await openEyeLevel(page);
    const [a, b] = await page
      .locator("#eye-dialog svg.eye-picture")
      .evaluateAll((all) => all.map((svg) => svg.getBoundingClientRect().toJSON()));
    expect(b.top).toBeGreaterThan(a.bottom);
    expect(b.right).toBeLessThanOrEqual(360);
    const body = page.locator("#eye-dialog .eye-body");
    expect(await body.evaluate((e) => e.scrollWidth - e.clientWidth)).toBeLessThanOrEqual(0);
  });
});

test("the comparison page shows its two designs of a street at eye level", async ({ page }) => {
  const href = await openStreet(page);
  await page.goto(`/${href.replace("street.html", "compare.html")}`);
  const eye = page.locator("#compare-eye");
  await expect(eye.locator("h2")).toHaveText("At eye level");
  await expect(eye.locator("figcaption")).toHaveText(["A: Baseline", "B: Baseline"]);
  await eye.locator("#eye-along").focus();
  await page.keyboard.press("ArrowRight");
  await expect(eye.locator(".eye-frame").nth(1)).toHaveAccessibleName(/^B: Baseline, .* 1 m from its start\.$/);
  expect(await violations(page, "#compare-eye")).toEqual([]);
});

test.describe("a junction at eye level", () => {
  test("before and after are drawn from one corner, which the keyboard and the pointer choose", async ({ page }) => {
    await openJunction(page);
    await openEyeLevel(page);
    const dialog = page.locator("#eye-dialog");
    await expect(dialog.locator("figcaption")).toHaveText(["Before", "After"]);
    await expect(dialog.locator(".eye-words").first()).toContainText("From this side to the other: ");
    const corner = page.locator("#eye-corner");
    const across = page.locator("#eye-across");
    const frame = dialog.locator(".eye-frame").first();
    const first = await drawings(page);

    // by the keyboard: a menu takes the first letters of a choice
    const other = (await across.locator("option:not(:checked)").first().innerText()).trim();
    await across.focus();
    await page.keyboard.type(other);
    await expect(across.locator("option:checked")).toHaveText(other);
    await expect(frame).toHaveAccessibleName(
      `${(await frame.getAttribute("aria-label"))!.split(", looking")[0]}, looking across ${other}.`,
    );
    const second = await drawings(page);
    expect(second).not.toEqual(first);

    // another corner is another place
    const next = await corner.locator("option:not(:checked)").last().innerText();
    await corner.selectOption({ label: next });
    await expect(frame).toHaveAccessibleName(
      new RegExp(`from the corner ${next.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}, looking`),
    );
    expect(await drawings(page)).not.toEqual(second);

    await page.keyboard.press("Escape");
    await expect(dialog).toBeHidden();
    await expect(page.locator("#eye-btn")).toBeFocused();
  });

  test("an edit changes After and leaves Before as it was", async ({ page }) => {
    await openJunction(page);
    await openEyeLevel(page);
    const [before, after] = await drawings(page);
    await page.keyboard.press("Escape");
    await page.locator('select[aria-labelledby="i-h-control"]').selectOption({ label: "Roundabout" });
    await openEyeLevel(page);
    const now = await drawings(page);
    expect(now[0]).toBe(before);
    expect(now[1]).not.toBe(after);
    await expect(page.locator("#eye-dialog .eye-words").nth(1)).toContainText("Roundabout: ");
  });

  test("the menus say what is pictured, whatever was chosen before the corner changed", async ({ page }) => {
    await openJunction(page);
    await openEyeLevel(page);
    const corner = page.locator("#eye-corner");
    const across = page.locator("#eye-across");
    const [first, second] = await across.locator("option").allInnerTexts();
    await across.selectOption({ label: second });
    await across.selectOption({ label: first });
    for (const name of await corner.locator("option").allInnerTexts()) {
      await corner.selectOption({ label: name });
      const shown = await across.evaluate((e) => (e as HTMLSelectElement).selectedOptions[0].text);
      await expect(page.locator("#eye-dialog .eye-frame").first()).toHaveAccessibleName(
        `Before, the junction seen from the corner ${name}, looking across ${shown}.`,
      );
    }
  });

  test("it opens in a design shown read-only, and in French", async ({ page }) => {
    const href = await openJunction(page);
    await page.goto(`/${href}&project=first&view=1`);
    await expect(page.locator("#read-only-tag")).toBeVisible();
    await page.locator("#account-btn").click();
    await page.locator('[data-lang="fr-CA"]').click();
    await openEyeLevel(page);
    await expect(page.locator("#eye-dialog figcaption")).toHaveText(["Avant", "Après"]);
    await expect(page.locator("#eye-corner")).toBeEnabled();
    await expect(page.locator("#eye-dialog .eye-words").first()).toContainText("De ce côté à l’autre : ");
  });

  for (const scheme of ["light", "dark"] as const) {
    test(`the open dialog has no axe violations in ${scheme}`, async ({ page }) => {
      await page.emulateMedia({ colorScheme: scheme });
      await openJunction(page);
      await openEyeLevel(page);
      expect(await violations(page, "#eye-dialog")).toEqual([]);
    });
  }

  test("on a phone nothing scrolls sideways", async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 740 });
    await openJunction(page);
    await openEyeLevel(page);
    const body = page.locator("#eye-dialog .eye-body");
    expect(await body.evaluate((e) => e.scrollWidth - e.clientWidth)).toBeLessThanOrEqual(0);
  });
});

test("the comparison page shows its two designs of a junction at eye level", async ({ page }) => {
  const href = await openJunction(page);
  await page.goto(`/${href.replace("intersection.html", "compare.html")}`);
  const eye = page.locator("#compare-eye");
  await expect(eye.locator("figcaption")).toHaveText(["A: Baseline", "B: Baseline"]);
  await expect(eye.locator(".eye-frame").nth(1)).toHaveAccessibleName(
    /^B: Baseline, the junction seen from the corner /,
  );
  expect(await violations(page, "#compare-eye")).toEqual([]);
});

test("the comparison page draws the design each side picks, and draws it again when another is picked", async ({
  page,
}) => {
  await openStreet(page);
  await page.locator("#scenario-manage summary").click();
  await page.locator("#scenario-name").fill("Wider sidewalk");
  await page.locator("#scenario-new").click();
  await page.locator("#wrap").focus();
  await page.keyboard.press("Escape");
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("+");
  await expect(page.locator("#undo")).toBeEnabled();
  await page.locator("#scenario-compare").click();
  const eye = page.locator("#compare-eye");
  await expect(eye.locator("figcaption")).toHaveText(["A: Baseline", "B: Wider sidewalk"]);
  const words = eye.locator(".eye-words");
  const wider = await words.nth(1).innerText();
  expect(wider).not.toBe(await words.nth(0).innerText());
  await page.locator("#compare-b").selectOption("base");
  await expect(eye.locator("figcaption").nth(1)).toHaveText("B: Baseline");
  await expect(words.nth(1)).not.toHaveText(wider);
});
