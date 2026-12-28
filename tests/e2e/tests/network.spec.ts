import type { Page } from "@playwright/test";

import { expect, live, mapReady, test, transform, streetSpots } from "./fixtures";

// The network checks look across the whole city: a row for each in the city's level of the map's details, with its
// count, leading to the check's own level, where its findings name the places they concern; a place pressed there is
// shown in the details, from where Open opens it. Streets has four on `map.html`; Cycling and Transit have their one on
// `cycling.html` and `transit.html`, and the rail on the three leads from one to another. They are worked out when the
// map reads the city, so an edit made on a street page shows on the map's next load.

/** Each map page's checks. */
const PAGES = [
  { file: "map.html", rules: ["access", "crossings", "lanes", "walking"] },
  { file: "cycling.html", rules: ["cycling"] },
  { file: "transit.html", rules: ["transit"] },
];

/** The city's row for the check `id`. */
const row = (page: Page, id: string) => page.locator(`#network-slot .net-rule[data-rule="${id}"]`);
/** The check shown at its own level. */
const shown = (page: Page) => page.locator("#map-check-slot");

/** The count each check shows on its row, by rule. */
const counts = (page: Page) =>
  page.evaluate(() =>
    Object.fromEntries(
      [...document.querySelectorAll<HTMLElement>("#network-slot .net-rule")].map((s) => [
        s.dataset.rule!,
        Number(s.querySelector(".net-count")!.getAttribute("data-count")),
      ]),
    ),
  );

/** Goes from the city to the check `id`. */
async function openCheck(page: Page, id: string) {
  if (!(await page.locator("#map-city").isVisible())) await page.locator("#map-path-city").click();
  await page.locator(`#net-go-${id}`).click();
  await expect(page.locator("#map-check")).toBeVisible();
  await expect(shown(page).locator(`ul.net-findings[data-rule="${id}"]`)).toHaveCount(1);
}

/** The editor's address of a place a finding names. */
const hrefOf = (hot: string) =>
  hot.startsWith("s-")
    ? `street.html?street=${hot.slice(2)}&project=first`
    : `intersection.html?junction=${hot.slice(2)}&project=first`;

/** Opens a map page and waits for its checks, which are the ones it is given and no other. */
async function openMap(page: Page, file = "map.html") {
  await page.goto(`/${file}`);
  await checksShown(page, file);
}

/** The map page `file` is drawn, with its own checks' rows. */
async function checksShown(page: Page, file: string) {
  await mapReady(page);
  const { rules } = PAGES.find((p) => p.file === file)!;
  await expect(page.locator("#network-slot .net-rule")).toHaveCount(rules.length);
  for (const id of rules) await expect(row(page, id)).toHaveCount(1);
}

test.describe("the network checks on the map page", () => {
  for (const { file, rules } of PAGES) {
    test(`on ${file} have a heading, a lead, a row with its count for each check, and each check a level`, async ({
      page,
    }) => {
      await openMap(page, file);
      await expect(page.locator("#network-panel")).toBeVisible();
      await expect(page.getByRole("heading", { level: 2, name: "Network checks" })).toBeVisible();
      for (const id of rules) {
        const n = (await counts(page))[id];
        const words = n === 0 ? "no findings" : n === 1 ? "1 finding" : `${n} findings`;
        // the row is a button whose name says the check and its count
        const go = page.locator(`#net-go-${id}`);
        await expect(go).toBeVisible();
        await expect(go).toContainText(words);
        await openCheck(page, id);
        const name = (await go.locator("b").textContent())!;
        await expect(page.getByRole("heading", { level: 2, name })).toBeVisible();
        await expect(page.locator("#map-path-current")).toHaveText(name);
        await expect(shown(page).locator(".net-count")).toHaveText(words);
        await expect(shown(page)).toContainText("These look across the whole network");
        await expect(shown(page).locator("ul.net-findings > li")).toHaveCount(Math.min(n, 50));
        await page.locator("#map-path-city").click();
        await expect(page.locator("#map-city")).toBeVisible();
      }
      const total = Object.values(await counts(page)).reduce((a, b) => a + b, 0);
      await expect(page.locator("#network-lead")).toHaveText(
        total === 0
          ? "The checks on this page found nothing across the streets and junctions."
          : total === 1
            ? "The checks on this page found 1 finding across the streets and junctions."
            : `The checks on this page found ${total} findings across the streets and junctions.`,
      );
    });
  }

  test("are counted apart from the places' own checks", async ({ page }) => {
    await openMap(page);
    const total = Object.values(await counts(page)).reduce((a, b) => a + b, 0);
    expect(total, "the Plateau has findings").toBeGreaterThan(0);
    // the Notes' lead and the status line count places that fail their own checks: none of the findings
    await expect(page.locator("#checks-lead")).not.toContainText("network");
    await expect(page.locator("#fit-slot")).not.toContainText(String(total) + " findings");
  });

  test("each finding says why it failed, and a place it names is shown in the details and opened from there", async ({
    page,
  }) => {
    await openMap(page);
    const id = Object.entries(await counts(page)).find(([, n]) => n > 0)![0];
    await openCheck(page, id);
    const finding = shown(page).locator("li[data-severity]").first();
    await expect(finding.locator("b")).not.toBeEmpty();
    await expect(finding.locator(".net-severity")).toHaveText(/^(Problem|Notice)$/);
    const place = finding.locator(".net-link").first();
    const [hot, name] = [(await place.getAttribute("data-hot"))!, (await place.textContent())!];
    expect(hot).toMatch(/^[sj]-\d+$/);
    await place.focus();
    await page.keyboard.press("Enter");
    await expect(page.locator("#map-place")).toBeVisible();
    // the finding names a street with its ends; the path, by its name
    const here = (await page.locator("#map-path-current").textContent())!;
    expect(here.length).toBeGreaterThan(0);
    expect(name.startsWith(here), `${name} names ${here}`).toBe(true);
    await expect(page.locator("#map-open-place")).toHaveAttribute("href", hrefOf(hot));
    await page.locator("#map-open-place").click();
    await expect(page).toHaveURL(new RegExp(`/${hrefOf(hot).replace("?", "\\?")}$`));
  });

  test("the places of a finding are a list of links that are apart from one another", async ({ page }) => {
    await openMap(page);
    await openCheck(page, "walking");
    const finding = shown(page)
      .locator("li[data-severity]", { has: page.locator("ul.net-links li + li") })
      .first();
    const list = finding.locator("ul.net-links");
    await expect(list).toHaveCSS("display", "flex");
    await expect(list.locator("li").first()).toHaveCSS("display", "block");
    const boxes = await list.locator(".net-link").evaluateAll((els) =>
      els.map((e) => {
        const r = e.getBoundingClientRect();
        return { x: r.x, y: r.y, w: r.width, h: r.height };
      }),
    );
    expect(boxes.length).toBeGreaterThan(1);
    for (let i = 1; i < boxes.length; i++) {
      const [a, b] = [boxes[i - 1], boxes[i]];
      // the next link starts to the right of the one before it, with a gap, or on a line below it
      const apart = b.y >= a.y + a.h - 1 || b.x >= a.x + a.w + 8;
      expect(apart, `link ${i} is apart from the one before`).toBe(true);
    }
    // and no more of them are listed than the panel caps
    expect(await list.locator(".net-link").count()).toBeLessThanOrEqual(8);
  });

  test("a finding goes when the street it concerns is edited, at the map's next load", async ({ page }) => {
    await openMap(page, "cycling.html");
    await openCheck(page, "cycling");
    // the smallest cycling link that is cut off, and the street at the head of it
    const target = await page.evaluate(() => {
      const items = [...document.querySelectorAll<HTMLElement>("#map-check-slot ul.net-findings > li")];
      const islands = items
        .filter((li) => /cut off/.test(li.querySelector("b")!.textContent!))
        .map((li) => ({ places: [...li.querySelectorAll(".net-link")].map((a) => a.getAttribute("data-hot")!) }));
      islands.sort((a, b) => a.places.length - b.places.length);
      return { hot: islands[0].places[0], size: islands[0].places.length };
    });
    const before = await shown(page).innerText();
    await page.goto("/" + hrefOf(target.hot));
    // take every bike lane off the street
    const bikes = page.locator("#drawing .iso-piece:has(.k-bike)");
    await expect(bikes).not.toHaveCount(0); // the street is drawn once the page has started
    for (let guard = 0; (await bikes.count()) > 0 && guard < 4; guard++) {
      // press a bike lane to select it, then take it away
      await bikes.first().locator(".k-bike").first().click({ force: true });
      await page.locator("#wrap").focus();
      await page.keyboard.press("Delete");
    }
    await expect(bikes).toHaveCount(0);
    await openMap(page, "cycling.html"); // leaving the page keeps what was waiting to be kept
    await openCheck(page, "cycling");
    await expect(shown(page).locator(`.net-link[data-hot="${target.hot}"]`)).toHaveCount(0);
    expect(await shown(page).innerText()).not.toEqual(before);
  });

  test("a walking finding names the streets and junctions of its route, and one pressed is shown and opened", async ({
    page,
  }) => {
    await openMap(page);
    await expect(row(page, "walking")).toContainText("Walking routes");
    await openCheck(page, "walking");
    const finding = shown(page).locator("li[data-severity]").first();
    await expect(finding).toBeVisible();
    const hots = await finding.locator(".net-link").evaluateAll((els) => els.map((e) => e.getAttribute("data-hot")!));
    expect(hots.length).toBeGreaterThan(0);
    for (const hot of hots) expect(hot).toMatch(/^[sj]-\d+$/);
    await finding.locator(".net-link").first().click();
    await page.locator("#map-open-place").click();
    await expect(page).toHaveURL(new RegExp(`/${hrefOf(hots[0]).replace("?", "\\?")}$`));
  });

  test("a route cut off at a junction is a finding, and a fix on its street clears it and lowers the lead's count", async ({
    page,
  }) => {
    await openMap(page);
    const total = async () => Object.values(await counts(page)).reduce((a, b) => a + b, 0);
    const island = (street: string) =>
      shown(page).locator(`li[data-severity]:has-text("from this street"):has(.net-link[data-hot="${street}"])`);
    // a street that is a dead end (Rue Waverly, the end of the map to a junction) and walkable: it is found by its long block
    await openCheck(page, "walking");
    const block = shown(page).locator('li[data-severity]:has-text("Rue Waverly is")');
    const street = (await block.locator('.net-link[data-hot^="s-"]').first().getAttribute("data-hot"))!;
    const junction = (await block.locator('.net-link[data-hot^="j-"]').first().getAttribute("data-hot"))!;
    await expect(island(street)).toHaveCount(0);
    const clean = await total();
    // take the street's own crossing off the junction (the panel names the street of the one pressed): its arm
    // can no longer be crossed to, so the street is cut off there
    await page.goto("/" + hrefOf(junction));
    await expect(page.locator("#drawing")).toBeVisible();
    const crossings = page.locator('#drawing path.iso-hit[data-role="crossing"]');
    const n = await crossings.count();
    // The keys step through the junction's parts; the crossing across Rue Waverly says its street when it is selected.
    await page.locator("#wrap").focus();
    let removed = false;
    for (let i = 0; i < 6 * n && !removed; i++) {
      const before = await live(page).innerText();
      await page.keyboard.press("ArrowRight");
      // The status is emptied before it says what is selected: wait for the new words, not for the gap.
      await expect(live(page)).not.toHaveText(before);
      await expect(live(page)).toHaveText(/\S/);
      if (/^(Crossing on|Continuous sidewalk across) .*Waverly/.test(await live(page).innerText())) {
        await page.keyboard.press("Delete");
        removed = true;
      }
    }
    expect(removed, "the junction has a crossing across Rue Waverly").toBe(true);
    await expect(crossings).toHaveCount(n - 1);
    await openMap(page); // leaving the page keeps what was waiting to be kept
    await openCheck(page, "walking");
    await expect(island(street)).toHaveCount(1);
    await expect(island(street).locator(`.net-link[data-hot="${junction}"]`)).toHaveCount(1);
    const cut = await total();
    expect(cut).toBeGreaterThan(clean);
    // a pedestrian street needs no crossing to be walked on to: making the street one joins the route
    await page.goto("/" + hrefOf(street));
    await transform(page, ".ped-item", "ped");
    await openMap(page);
    await openCheck(page, "walking");
    await expect(island(street)).toHaveCount(0);
    expect(await total()).toBeLessThan(cut);
    const now = await total();
    await expect(page.locator("#network-lead")).toContainText(`found ${now === 1 ? "1 finding" : now + " findings"}`);
  });

  test("are worded in French when the page is", async ({ page }) => {
    await page.addInitScript(() => localStorage.setItem("cityloom-lang", "fr-CA"));
    await openMap(page, "cycling.html");
    await expect(page.getByRole("heading", { level: 2, name: "Vérifications du réseau" })).toBeVisible();
    await expect(row(page, "cycling")).toContainText("Liens cyclables");
    await openCheck(page, "cycling");
    await expect(page.getByRole("heading", { level: 2, name: "Liens cyclables" })).toBeVisible();
  });
});

/** The rail's link to a category's page. */
const railLink = (page: Page, category: "streets" | "transit" | "cycling") =>
  page.locator(`nav.category-rail a[data-category="${category}"]`);

type Box = { x: number; y: number; width: number; height: number };

/** Whether two boxes share any area. */
const overlap = (a: Box, b: Box) =>
  a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height;

/** The rail shares no area with any of `others`, each of them shown. */
async function expectRailApart(page: Page, others: string[]) {
  const rail = (await page.locator("nav.category-rail").boundingBox())!;
  for (const other of others) {
    await expect(page.locator(other)).toBeVisible();
    const box = (await page.locator(other).boundingBox())!;
    expect(overlap(rail, box), `the rail ${JSON.stringify(rail)} covers ${other} ${JSON.stringify(box)}`).toBe(false);
  }
}

/** What stands over the map on a phone. */
const MAP_CONTROLS = [".zoom-dock", ".maplibregl-ctrl-attrib"];

test.describe("the rail of the editor's categories", () => {
  for (const view of ["", "&view=1"]) {
    test(`leads from page to page in the project${view && ", read-only as it was"}, and marks the one shown`, async ({
      page,
    }) => {
      await page.goto(`/map.html?project=first${view}`);
      await checksShown(page, "map.html");
      for (const [category, file] of [
        ["transit", "transit.html"],
        ["cycling", "cycling.html"],
        ["streets", "map.html"],
      ] as const) {
        await railLink(page, category).click();
        await expect(page).toHaveURL(new RegExp(`/${file.replace(".", "\\.")}\\?project=first${view}$`));
        await checksShown(page, file);
        await expect(railLink(page, category)).toHaveAttribute("aria-current", "page");
        await expect(page.locator("nav.category-rail a[aria-current]")).toHaveCount(1);
      }
    });
  }

  // The tab that opens the notes is fixed at the middle of the right edge: in a small window the rail is there too.
  for (const file of PAGES.map((p) => p.file)) {
    test(`keeps its names clear of the notes tab on ${file} in a 320 px window`, async ({ page }) => {
      await page.setViewportSize({ width: 320, height: 568 });
      await openMap(page, file);
      const tab = (await page.locator("#notes-toggle").boundingBox())!;
      for (const link of await page.locator("nav.category-rail a").all()) {
        for (const part of ["svg", "span"]) {
          const box = (await link.locator(part).boundingBox())!;
          expect(overlap(box, tab), `the tab covers ${await link.innerText()}'s ${part}`).toBe(false);
        }
      }
    });
  }

  test("takes the selected streets, their review and the last change's Undo to the page it opens", async ({ page }) => {
    await openMap(page);
    const spot = (await streetSpots(page)).find((s) => s.editable)!;
    await page.mouse.click(spot.x, spot.y);
    await page.locator("#map-place-select").click();
    await expect(page.locator("#selection-list .selection-item")).toHaveCount(1);
    // by its name alone: what is said of its pieces changes with the change made to it
    const listed = await page.locator("#selection-list .selection-item span").first().innerText();
    const street = new RegExp(`^${listed.split(",")[0]},`);
    await page.locator("#corridor-op").selectOption("pedestrian");
    await page.locator("#corridor-review").click();
    await expect(page.locator("#corridor-apply")).toBeVisible();

    await railLink(page, "transit").click();
    await checksShown(page, "transit.html");
    await page.locator("#map-selection-row-slot button").click();
    await expect(page.locator("#selection-list .selection-item span")).toHaveText([street]);
    await expect(page.locator("#corridor-op")).toHaveValue("pedestrian");
    await page.locator("#corridor-apply").click();
    await expect(page.locator("#corridor-undo")).toBeVisible();

    await railLink(page, "cycling").click();
    await checksShown(page, "cycling.html");
    await page.locator("#map-selection-row-slot button").click();
    await expect(page.locator("#selection-list .selection-item span")).toHaveText([street]);
    await page.locator("#corridor-undo").click();
    await expect(page.locator("#corridor-undo")).toHaveCount(0);

    // a reload is not a press on the rail
    await page.reload();
    await checksShown(page, "cycling.html");
    await page.locator("#map-selection-row-slot button").click();
    await expect(page.locator("#selection-list .selection-item")).toHaveCount(0);
  });

  test("keeps nothing back when a link is opened elsewhere", async ({ page }) => {
    await openMap(page);
    // the press that opens a tab is Meta on a Mac and Control elsewhere
    for (const modifier of ["ControlOrMeta", "Shift"] as const) {
      const opened = page.context().waitForEvent("page");
      await railLink(page, "transit").click({ modifiers: [modifier] });
      await (await opened).close();
      expect(await page.evaluate(() => sessionStorage.getItem("cityloom-handover")), modifier).toBeNull();
    }
  });

  for (const file of ["transit.html", "cycling.html"]) {
    test(`leads to ${file} when the project's area has no roads, which says so`, async ({ page }) => {
      // no tile holds the area
      await page.route("**/data/metro/index.json", (route) =>
        route.fulfill({ json: { lon0: 0, lat0: 0, dlon: 1, dlat: 1, tiles: [] } }),
      );
      await page.goto(`/${file}?project=first`);
      await expect(page.locator(".map-canvas-note")).toHaveText(
        "CityLoom has no street data for Plateau Mont-Royal, Montréal.",
      );
      await expect(page.locator("#fit")).toHaveText("No roads to show.");
      await expect(page.locator("nav.category-rail a")).toHaveCount(3);
    });
  }

  // Where the window is narrow and short the rail stands under the top bar; where it is tall, along the foot, and the
  // page, the notes under the map in it, scrolls behind it and ends above it. A phone starts with the notes closed. A
  // page shorter than a tall window still ends at its foot, and the rail with it.
  for (const file of PAGES.map((p) => p.file)) {
    for (const [size, width, height] of [
      ["short", 375, 667],
      ["tall", 390, 844],
      ["tall", 360, 800],
      ["tall", 800, 1000],
    ] as const) {
      test(`covers neither the notes, the zoom buttons nor the attribution on ${file} in a ${size} ${width}x${height} window`, async ({
        page,
      }) => {
        await page.setViewportSize({ width, height });
        await openMap(page, file);
        await expect(page.locator("#notes")).toBeHidden();
        if (size === "tall") {
          const rail = (await page.locator("nav.category-rail").boundingBox())!;
          expect(
            Math.abs(rail.y + rail.height - height),
            `the rail ${JSON.stringify(rail)} is not at the foot`,
          ).toBeLessThanOrEqual(1);
          // the map takes the room to spare: no empty strip is left between the footer and the rail
          const foot = (await page.locator("footer.site-foot").boundingBox())!;
          expect(rail.y - (foot.y + foot.height), "a gap above the rail").toBeLessThanOrEqual(1);
        }
        await expectRailApart(page, MAP_CONTROLS);
        await page.keyboard.press("]");
        await expect(page.locator("#notes")).toBeVisible();
        if (size === "short") {
          await expectRailApart(page, ["#notes", ...MAP_CONTROLS]);
          return;
        }
        await page.evaluate(() => window.scrollTo(0, document.documentElement.scrollHeight));
        await expect
          .poll(() => page.evaluate(() => document.documentElement.scrollHeight - innerHeight - scrollY))
          .toBeLessThanOrEqual(1);
        // scrolled to the end, the map is above the window: only the notes are left beside the rail
        await expectRailApart(page, ["#notes"]);
      });
    }
  }
});
