import type { Page } from "@playwright/test";

import { expect, live, openStreet, placesOnMap, test } from "./fixtures";

// The street page draws the street in 2.5D only (#139). A press on a piece selects it; its width and kind are
// edited in the inspector and with the keys, since a perspective has no handles to drag.

const pieces = (page: Page) => page.locator("#drawing .iso-piece");
const pressPiece = (page: Page, i: number) =>
  pieces(page).nth(i).locator(".iso-top, .iso-front, polygon").first().click({ force: true });

test.describe("the street in 2.5D", () => {
  test.beforeEach(async ({ page }) => {
    await openStreet(page);
    await expect(page.locator("#drawing")).toBeVisible();
  });

  test("is the only drawing: no toggle, no section, no handles, and V changes nothing", async ({ page }) => {
    await expect(page.locator("#drawing.iso")).toBeVisible();
    await expect(page.locator("#view-mode")).toHaveCount(0);
    await expect(page.locator('#drawing [data-role="seg"]')).toHaveCount(0);
    await expect(page.locator('#drawing [data-role="handle"]')).toHaveCount(0);
    await expect(page.locator("#drawing")).toHaveAttribute(
      "aria-label",
      /in 2\.5D, along a 40 m stretch\. \d+ segments?\.( Speed limit \d+ km\/h\.)?$/,
    );
    await page.locator("#wrap").focus();
    await page.keyboard.press("v");
    await expect(page.locator("#drawing.iso")).toBeVisible();
    await expect(live(page)).toHaveText("");
  });

  test("a view kept by an earlier visit, the section included, does not change what opens", async ({ page }) => {
    await page.evaluate(() => localStorage.setItem("cityloom-street-view", "section"));
    await page.reload();
    await expect(page.locator("#drawing.iso")).toBeVisible();
    await expect(page.locator('#drawing [data-role="seg"]')).toHaveCount(0);
  });

  test("a press on a piece selects it, outlines it, announces it and shows its details", async ({ page }) => {
    await expect(page.locator("#p-street")).toBeVisible();
    await pressPiece(page, 0);
    await expect(page.locator("#drawing .iso-sel")).toHaveCount(1);
    await expect(live(page)).toHaveText(/, [\d.]+ m, \d+ of \d+$/);
    await expect(page.locator("#p-piece")).toBeVisible();
    await expect(page.locator("#wrap")).toBeFocused();
  });

  test("every piece can be pressed, the narrow far ones too", async ({ page }) => {
    const n = await pieces(page).count();
    expect(n).toBeGreaterThan(0);
    for (let i = 0; i < n; i++) {
      await page.keyboard.press("Escape");
      await pressPiece(page, i);
      await expect(page.locator("#drawing .iso-sel"), `piece ${i} is selected`).toHaveCount(1);
    }
  });

  test(
    "the 2.5D follows an edit made with the keys and outlines the selected piece",
    { tag: "@smoke" },
    async ({ page }) => {
      const tops = () =>
        page.locator("#drawing .iso-top").evaluateAll((els) => els.map((e) => e.getAttribute("points")).join("|"));
      // The first edit takes the welcome away, which leaves the drawing more room, and it is drawn larger: compare
      // with the drawing as it is once the welcome has gone.
      await page.locator("#welcome-dismiss").click();
      await expect(page.locator("#welcome")).toBeHidden();
      const before = await tops();
      await page.locator("#wrap").focus();
      await page.keyboard.press("ArrowRight");
      await expect(page.locator("#drawing .iso-sel")).toHaveCount(1);
      await page.keyboard.press("+");
      await expect.poll(tops).not.toBe(before);
      await expect(page.locator("#undo")).toBeEnabled();
      await page.keyboard.press("Control+z");
      await expect.poll(tops).toBe(before);
    },
  );

  test("a piece is made wider in the inspector's width field", async ({ page }) => {
    await pressPiece(page, 0);
    const width = page.locator("#width");
    await expect(width).toBeVisible();
    const before = Number(await width.inputValue());
    await width.fill(String(before + 0.1));
    await width.press("Enter");
    await expect(page.locator("#undo")).toBeEnabled();
    expect(Number(await width.inputValue())).toBeCloseTo(before + 0.1, 1);
  });

  test("choosing another surface material in the inspector changes the selected piece's top in 2.5D", async ({
    page,
  }) => {
    const tops = () =>
      page.locator("#drawing .iso-top").evaluateAll((els) =>
        els.map((el) => {
          const s = getComputedStyle(el);
          const hatch = el.nextElementSibling?.getAttribute("fill") ?? "";
          return { class: el.getAttribute("class") ?? "", fill: s.fill, hatch };
        }),
      );
    await page.locator("#wrap").focus();
    await page.keyboard.press("ArrowRight");
    const before = await tops();
    for (const t of before) {
      const material = /mat-(\w+)/.exec(t.class)?.[1];
      expect(material, t.class).toBeTruthy();
      expect(t.hatch).toBe(`url(#iso-m-${material})`);
    }
    const other = page.locator('#i-h-surface ~ [role="radiogroup"] [role="radio"][aria-checked="false"]').first();
    await other.click();
    const after = await tops();
    expect(after).toHaveLength(before.length);
    const changed = after.filter((t, i) => t.class !== before[i].class);
    expect(changed).toHaveLength(1);
    expect(changed[0].fill).not.toBe(before[after.indexOf(changed[0])].fill);
    expect(changed[0].hatch).toMatch(/^url\(#iso-m-/);
    // The pattern is laid on the ground: its definition carries a transform.
    const id = /#(iso-m-\w+)/.exec(changed[0].hatch)![1];
    await expect(page.locator(`#drawing pattern#${id}`)).toHaveAttribute("patternTransform", /^matrix\(/);
  });
});

test("a street with opposing lanes shows yellow paint in 2.5D, and symbols in place of the section's arrows", async ({
  page,
}) => {
  await page.goto("/map.html");
  const streets = (await placesOnMap(page)).streets;
  let yellow = 0;
  // The first streets of the Plateau: stop at the first with a line between lanes that run opposite ways.
  for (const href of streets.slice(0, 8)) {
    await page.goto("/" + href);
    await expect(page.locator("#drawing .iso-markings")).toHaveCount(1);
    expect(await page.locator("#drawing .iso-mark").count(), "symbols take the arrows' place").toBeGreaterThan(0);
    yellow = await page.locator("#drawing .iso-paint.yellow").count();
    if (yellow > 0) break;
  }
  expect(yellow, "some street of the fixture has opposing lanes").toBeGreaterThan(0);
  // The paint lies on the road: it takes no pointer, so the piece under it is still the one hovered.
  const pointer = await page
    .locator("#drawing .iso-paint")
    .first()
    .evaluate((el) => getComputedStyle(el).pointerEvents);
  expect(pointer).toBe("none");
  // And the paint follows the theme tokens, in both themes: yellow here, with the dark hairline in both.
  const yellowPaint = page.locator("#drawing .iso-paint.yellow").first();
  const look = () =>
    yellowPaint.evaluate((el) => {
      const s = getComputedStyle(el);
      return [s.fill, s.stroke];
    });
  await page.emulateMedia({ colorScheme: "light" });
  expect(await look()).toEqual(["rgb(227, 166, 0)", "rgb(16, 21, 26)"]);
  await page.emulateMedia({ colorScheme: "dark" });
  const [darkFill, darkEdge] = await look();
  expect(darkFill).toBe("rgb(240, 192, 46)");
  expect(darkEdge, "the hairline is in both themes: the materials are the same colour in either").toBe(
    "rgb(16, 21, 26)",
  );
  // A material is the same colour in both themes, and so is its pattern.
  const road = () =>
    page
      .locator("#drawing .iso-piece .iso-top")
      .first()
      .evaluate((el) => getComputedStyle(el).fill);
  await page.emulateMedia({ colorScheme: "light" });
  const lightRoad = await road();
  await page.emulateMedia({ colorScheme: "dark" });
  expect(await road()).toBe(lightRoad);
  // In forced colours the paint is the text colour and the roadway under it is not.
  await page.emulateMedia({ forcedColors: "active" });
  const forced = await page.evaluate(() => {
    const paint = getComputedStyle(document.querySelector("#drawing .iso-paint.yellow")!);
    const road = getComputedStyle(document.querySelector("#drawing .iso-piece .iso-top")!);
    return [paint.fill, paint.stroke, road.fill];
  });
  expect(forced[0]).not.toBe(forced[2]);
  expect(forced[1]).toBe("none");
});

test.describe("with a coarse pointer", () => {
  test.use({ hasTouch: true });

  test("a tap on the narrowest piece selects that piece", async ({ page }) => {
    await openStreet(page);
    await expect(page.locator("#drawing")).toBeVisible();
    // The press targets are what a finger lands on: the drawing keeps the page's panning and zoom for the browser.
    expect(await page.locator("#drawing").evaluate((el) => getComputedStyle(el).touchAction)).toBe("manipulation");
    const targets = page.locator("#drawing .iso-hit");
    expect(await targets.count()).toBeGreaterThan(2);
    const narrowest = await targets.evaluateAll((els) => {
      const sized = els.map((el) => {
        const r = el.querySelector(".iso-hit-area")!.getBoundingClientRect();
        return { uid: el.getAttribute("data-uid"), width: r.width };
      });
      return sized.sort((a, b) => a.width - b.width)[0];
    });
    await page.evaluate(() => (document.querySelector("#drawing") as SVGElement).scrollIntoView({ block: "center" }));
    const box = (await page.locator("#drawing").boundingBox())!;
    // A point well inside the target: the middle across, a fifth of the way up from its foot.
    const at = await page.evaluate((uid) => {
      const r = document.querySelector(`#drawing .iso-hit[data-uid="${uid}"] .iso-hit-area`)!.getBoundingClientRect();
      return { x: r.left + r.width / 2, y: r.bottom - r.height * 0.2 };
    }, narrowest.uid);
    expect(at.x).toBeGreaterThan(box.x);
    // The element a finger lands on there is that piece's target, not a neighbour's.
    const landed = await page.evaluate(
      ({ x, y }) => document.elementFromPoint(x, y)?.closest("[data-uid]")?.getAttribute("data-uid"),
      at,
    );
    expect(landed).toBe(narrowest.uid);
    await page.touchscreen.tap(at.x, at.y);
    await expect(page.locator("#drawing .iso-sel")).toHaveCount(1);
    await expect(page.locator("#p-piece")).toBeVisible();
    await expect(live(page)).toHaveText(/, [\d.]+ m, \d+ of \d+$/);
  });
});

// The piece list (#139): a perspective cannot be read for widths and hides narrow pieces, so every piece is also a
// cell of a list under the drawing.
test.describe("the piece list", () => {
  const cells = (page: Page) => page.locator("#piece-list [role=option]");

  test.beforeEach(async ({ page }) => {
    await openStreet(page);
    await expect(page.locator("#drawing")).toBeVisible();
  });

  test("is a listbox with one tab stop and a cell per piece, naming its kind and its width", async ({ page }) => {
    const list = page.locator("#piece-list");
    await expect(list).toHaveAttribute("role", "listbox");
    await expect(list).toHaveAttribute("aria-label", "Pieces, left to right");
    await expect(page.locator("#piece-list [tabindex]")).toHaveCount(0);
    const n = await page.locator("#drawing .iso-hit").count();
    await expect(cells(page)).toHaveCount(n);
    for (let i = 0; i < n; i++) {
      const cell = cells(page).nth(i);
      await expect(cell.locator(".piece-name")).not.toHaveText("");
      await expect(cell.locator(".piece-width")).toHaveText(/\d/);
      await expect(cell).toHaveAttribute("aria-label", new RegExp(`, ${i + 1} of ${n}$`));
    }
  });

  test("the arrows, Home and End choose a piece as a press on the drawing does", async ({ page }) => {
    await page.locator("#piece-list").focus();
    await page.keyboard.press("End");
    const n = await cells(page).count();
    await expect(cells(page).nth(n - 1)).toHaveAttribute("aria-selected", "true");
    await expect(page.locator("#piece-list")).toHaveAttribute("aria-activedescendant", /^piece-cell-\d+$/);
    await expect(page.locator("#drawing .iso-sel")).toHaveCount(1);
    await expect(live(page)).toHaveText(new RegExp(`, ${n} of ${n}$`));
    await page.keyboard.press("ArrowLeft");
    await expect(cells(page).nth(n - 2)).toHaveAttribute("aria-selected", "true");
    await expect(page.locator("[aria-selected=true]", { has: page.locator(".piece-name") })).toHaveCount(1);
    await page.keyboard.press("Home");
    await expect(cells(page).first()).toHaveAttribute("aria-selected", "true");
    await expect(page.locator("#p-piece")).toBeVisible();
    // The drawing's own selection is the list's.
    await page.keyboard.press("Escape");
    await pressPiece(page, 1);
    const uid = await pieces(page).nth(1).getAttribute("data-uid");
    await expect(page.locator(`#piece-cell-${uid}`)).toHaveAttribute("aria-selected", "true");
  });

  test("every piece can be chosen from the list at 320 px, where the narrow ones are hardly in the picture", async ({
    page,
  }) => {
    await page.setViewportSize({ width: 320, height: 800 });
    const n = await cells(page).count();
    for (let i = 0; i < n; i++) {
      await cells(page).nth(i).click();
      await expect(cells(page).nth(i)).toHaveAttribute("aria-selected", "true");
      await expect(page.locator("#drawing .iso-sel")).toHaveCount(1);
    }
  });
});

// Without a section to read, the widths are in the inspector, the piece list and the Impact tab (its width table), and the status line
// says whether the street is used, over or under (#139).
for (const [width, height] of [
  [1440, 900],
  [1050, 900],
] as const) {
  test(`at ${width} px the widths are written down and the status line stays in view`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    await openStreet(page);
    await expect(page.locator("#drawing")).toBeVisible();
    const fit = page.locator("#fit");
    await expect(fit).toHaveText(/Every metre of the street is used|left to use|too wide/);
    await expect(fit).toBeInViewport();
    // The inspector shows the selected piece's width, the one its cell in the list shows.
    await pressPiece(page, 0);
    const uid = await pieces(page).first().getAttribute("data-uid");
    const shown = parseFloat((await page.locator(`#piece-cell-${uid} .piece-width`).innerText()).replace(",", "."));
    expect(Number(await page.locator("#width").inputValue())).toBeCloseTo(shown, 1);
    // The Impact tab's width table lists each use with its width: together they are the street's pieces.
    const rows = page.locator("#space tbody tr");
    expect(await rows.count()).toBeGreaterThan(0);
    const design = await rows.evaluateAll((trs) => trs.map((tr) => tr.children[2].textContent));
    const total = (await page.locator("#piece-list .piece-width").allInnerTexts()).reduce(
      (a, t) => a + parseFloat(t.replace(",", ".")),
      0,
    );
    expect(design.reduce((a, t) => a + parseFloat((t ?? "").replace(",", ".")), 0)).toBeCloseTo(total, 0);
    // Over: the status says so and stays in view.
    await page.locator("#width").fill("30");
    await page.locator("#width").press("Enter");
    await expect(fit).toHaveText(/too wide/);
    await expect(fit).toBeInViewport();
    await page.locator("#undo").click();
    await expect(fit).not.toHaveText(/too wide/);
    // Under: taking the selected piece away leaves metres to use.
    await page.locator("#wrap").focus();
    await page.keyboard.press("Delete");
    await expect(fit).toHaveText(/is still unused|left to use/);
    await expect(fit).toBeInViewport();
  });
}
