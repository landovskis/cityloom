import AxeBuilder from "@axe-core/playwright";
import type { Page } from "@playwright/test";

import {
  chooseCell,
  addFromMenu,
  expect,
  FIRST_PROJECT,
  forgive,
  live,
  mapReady,
  mapStill,
  openAnchoredStreet,
  openLongStreet,
  openStreet,
  placesOnMap,
  makeStretches,
  pickToEnd,
  planBoundaries,
  streetLength,
  streetSpots,
  test,
  transform,
  TRANSIT_ANSWER,
} from "./fixtures";

// The map page works on a real area: the default one, the Plateau Mont-Royal, from a metro tile.

const zoom = (page: Page) => page.evaluate(() => (window as any).cityloomMap.getZoom());
const centre = (page: Page) =>
  page.evaluate(() => {
    const c = (window as any).cityloomMap.getCenter();
    return { lng: c.lng, lat: c.lat };
  });

/** The colour of the ground the places are drawn on. */
const land = (page: Page) =>
  page.evaluate(() => {
    const map = (window as any).cityloomMap;
    return map.getLayer("ground") ? map.getPaintProperty("ground", "background-color") : null;
  });

/** Waits for the ground to have a colour other than `before`, with the places still on it. */
async function restyled(page: Page, before: unknown) {
  await expect.poll(async () => land(page)).not.toBe(before);
  await mapReady(page);
}

type Box = { x: number; y: number; width: number; height: number };
const overlaps = (a: Box, b: Box) =>
  a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height;

/** A junction the pointer can reach, in page pixels: one the floating panels and buttons do not cover, and
 *  the only one drawn where it is. */
const junctionSpot = (page: Page) =>
  page.evaluate(() => {
    const map = (window as any).cityloomMap;
    const r = map.getCanvas().getBoundingClientRect();
    for (const f of map.querySourceFeatures("places")) {
      if (f.geometry.type !== "Point") continue;
      const p = map.project(f.geometry.coordinates);
      const x = r.left + p.x;
      const y = r.top + p.y;
      if (document.elementFromPoint(x, y) !== map.getCanvas()) continue;
      const box = [
        [p.x - 8, p.y - 8],
        [p.x + 8, p.y + 8],
      ];
      const there = map.queryRenderedFeatures(box, { layers: ["places-junction"] });
      if (there.length === 1 && there[0].properties.hot === f.properties.hot) return { x, y, hot: f.properties.hot };
    }
    throw new Error("no junction on the map the pointer can reach");
  });

test.describe("the city map", () => {
  test.beforeEach(async ({ page }) => {
    await page.goto("/map.html");
    await mapReady(page);
    await mapStill(page); // the city is fitted: the view the tests start from
  });

  test("shows the area on the map, with its streets and junctions as places", { tag: "@smoke" }, async ({ page }) => {
    await expect(page.locator("#title-block")).toContainText("Plateau");
    await expect(page.locator("#map-canvas canvas")).toBeVisible();
    await expect(page.locator("#map-canvas")).toHaveAttribute("aria-label", "Map of the city, north up");
    await expect(page.locator(".map-canvas-note")).toBeHidden();
    await expect(page.locator("#fit")).toHaveText(/ places\. Every check passes\.$/);
    const places = await placesOnMap(page);
    expect(places.streets.length).toBeGreaterThan(50);
    expect(places.junctions.length).toBeGreaterThan(10);
    const kinds = await page.evaluate(() => [
      ...new Set((window as any).cityloomMap.querySourceFeatures("places").map((f: any) => f.geometry.type)),
    ]);
    // streets, junctions and the discs where two streets meet, and the shapes where three or more do
    expect(kinds.sort()).toEqual(["LineString", "Point", "Polygon"]);
  });

  test("asks for the area's timetables and says when there is none", async ({ page }) => {
    await page.route("**/api/transit", (route) => route.fulfill({ json: { available: false } }));
    const asked = page.waitForRequest("**/api/transit");
    await page.reload();
    expect((await asked).postDataJSON()).toEqual({ area: "montreal", tiles: ["0_0"] });
    await expect(page.locator("#map-transit")).toHaveText("No timetable is available.");
  });

  test("has no list of places and no left panel: the map runs to the edge of the window", async ({ page }) => {
    await expect(page.locator("#places-panel")).toHaveCount(0);
    await expect(page.locator("#reset")).toHaveCount(0);
    await expect(page.locator("#areas-panel")).toHaveCount(0);
    const map = (await page.locator("#map-canvas").boundingBox())!;
    expect(map.x).toBe(0);
  });

  test("the button for the Notes is a tab down the right-hand side, outside the header, with vertical text", async ({
    page,
  }) => {
    const tab = page.locator("#notes-toggle");
    await expect(page.locator(".site-header #notes-toggle")).toHaveCount(0);
    expect(await tab.evaluate((el) => getComputedStyle(el).writingMode)).toBe("vertical-rl");
    const open = (await tab.boundingBox())!;
    const notes = (await page.locator("#notes").boundingBox())!;
    expect(open.x + open.width).toBeCloseTo(notes.x, 0); // against the Notes
    await tab.click();
    await expect(page.locator("html")).toHaveAttribute("data-notes", "closed");
    const shut = (await tab.boundingBox())!;
    expect(shut.x + shut.width).toBeCloseTo(page.viewportSize()!.width, 0); // at the window's edge
    expect(shut.height).toBeGreaterThan(shut.width);
  });

  test("pressing a place on the map opens it", { tag: "@smoke" }, async ({ page }) => {
    const spot = await junctionSpot(page);
    await page.mouse.move(spot.x, spot.y);
    // a first press shows the place in the details, with a way to open it; a second on it opens it
    const here = page.url();
    await page.mouse.click(spot.x, spot.y);
    await expect(page.locator("#map-open-place")).toHaveText("Open in the junction editor");
    await expect(page.locator("#map-path-city")).toBeVisible();
    expect(page.url()).toBe(here);
    await page.mouse.click(spot.x, spot.y);
    await expect(page).toHaveURL(new RegExp(`intersection\\.html\\?junction=${spot.hot.slice(2)}&project=first$`));
  });

  test("just past a junction's press target the pointer is on the street, so a short street between two can be reached", async ({
    page,
  }) => {
    await mapStill(page);
    // a spot on a street a few pixels past where its junction's target ends, within a pointer's reach of it
    const spot = await page.evaluate(() => {
      const map = (window as any).cityloomMap;
      const r = map.getCanvas().getBoundingClientRect();
      const at = (layer: string, x: number, y: number, reach = 0) =>
        map
          .queryRenderedFeatures(
            [
              [x - reach, y - reach],
              [x + reach, y + reach],
            ],
            { layers: [layer] },
          )
          .map((f: any) => f.properties.hot);
      // the junction is pressed on its target and on its ground where that is a shape
      const junction = (px: number, py: number) => [
        ...at("places-junction-hit", px, py),
        ...at("places-ground", px, py),
      ];
      for (const j of map.queryRenderedFeatures({ layers: ["places-junction-hit"] })) {
        const c = map.project(j.geometry.coordinates);
        for (const s of map.queryRenderedFeatures({ layers: ["places-street"] })) {
          if (s.geometry.type !== "LineString") continue;
          const cs = s.geometry.coordinates.map((q: number[]) => map.project(q));
          for (const [end, next] of [
            [cs[0], cs[1]],
            [cs[cs.length - 1], cs[cs.length - 2]],
          ]) {
            if (Math.hypot(end.x - c.x, end.y - c.y) > 1) continue;
            const len = Math.hypot(next.x - end.x, next.y - end.y);
            const [ux, uy] = [(next.x - end.x) / len, (next.y - end.y) / len];
            for (let d = 1; d < len - 4; d++) {
              const [x, y] = [end.x + ux * d, end.y + uy * d];
              if (junction(x, y).includes(j.properties.hot)) continue;
              const [px, py] = [x + ux * 2, y + uy * 2]; // past the target's edge
              const street = at("places-street", px, py);
              if (street.length !== 1 || street[0] !== s.properties.hot) break;
              if (junction(px, py).length) break;
              if (px < 8 || py < 8 || px > r.width - 8 || py > r.height - 8) break;
              if (document.elementFromPoint(r.left + px, r.top + py) !== map.getCanvas()) break;
              if (!at("places-junction-hit", px, py, 6).length) break; // the case a reach round the pointer took
              return { x: r.left + px, y: r.top + py, street: s.properties.hot, junction: j.properties.hot };
            }
          }
        }
      }
      return null;
    });
    expect(spot, "a street running on past a junction's target").not.toBeNull();
    await page.mouse.move(spot!.x, spot!.y);
    const hot = (id: string) =>
      page.evaluate((id) => (window as any).cityloomMap.getFeatureState({ source: "places", id }).hot === true, id);
    await expect.poll(() => hot(spot!.street)).toBe(true);
    expect(await hot(spot!.junction)).toBe(false);
  });

  test("a press on a place opens the details where they were closed, and says the place over the notes' own words", async ({
    page,
  }) => {
    await page.locator("#notes-toggle").click();
    await expect(page.locator("html")).toHaveAttribute("data-notes", "closed");
    await mapStill(page); // the map takes the room the details left
    // the map may still be fitting itself into that room: a press that finds nothing under it is taken again where
    // the junction now is (a press on nothing changes nothing here)
    await expect(async () => {
      const spot = await junctionSpot(page);
      await page.mouse.move(spot.x, spot.y);
      await page.mouse.click(spot.x, spot.y);
      await expect(page.locator("html")).toHaveAttribute("data-notes", "open", { timeout: 1500 });
    }).toPass({ timeout: 20_000 });
    await expect(page.locator("#notes-toggle")).toHaveAttribute("aria-expanded", "true");
    await expect(page.locator("#map-place")).toBeVisible();
    await expect(page.locator("#map-open-place")).toBeVisible();
    await expect(live(page)).toHaveText(/\. Press it again, or Open, to edit it\.$/);
  });

  test("a level's row gives the focus to the path's current step, but not once the person has moved on to another control", async ({
    page,
  }) => {
    if ((await page.locator("#notes-toggle").getAttribute("aria-expanded")) === "false") {
      await page.locator("#notes-toggle").click();
    }
    // the row is pressed and the search taken before the next frame, when the step would take the focus
    await page.evaluate(async () => {
      document.getElementById("map-go-areas")!.click();
      document.getElementById("search")!.focus();
      await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
    });
    await expect(page.locator("#map-areas")).toBeVisible();
    await expect(page.locator("#search")).toBeFocused();
    // left where the press put it, the focus goes to the step
    await page.locator("#map-path-city").click();
    await expect(page.locator("#map-path-current")).toBeFocused();
  });

  test("a street added to the selection from its details is listed by its name, with a small Remove beside it", async ({
    page,
  }) => {
    // a street the view holds shows its details, with Add to the selection
    const street = (await streetSpots(page)).find((s) => s.editable)!;
    await page.mouse.move(street.x, street.y);
    await page.mouse.click(street.x, street.y);
    await expect(page.locator("#map-place-select")).toBeVisible();
    await page.locator("#map-place-select").click();
    await expect(page.locator("#map-selection")).toBeVisible();
    const row = page.locator("#selection-list .selection-item").first();
    const [name, remove] = [(await row.locator("span").boundingBox())!, (await row.locator("button").boundingBox())!];
    expect(name.width, "the name takes the row").toBeGreaterThan(remove.width * 2);
    expect(remove.width, "Remove is a button, not the row").toBeLessThan(140);
    expect(remove.x, "beside the name").toBeGreaterThan(name.x + name.width - 1);
  });

  test("a Shift-press on a street adds it to the selection, and another drops it", async ({ page }) => {
    const street = (await streetSpots(page)).find((s) => s.editable)!;
    const selected = () =>
      page.evaluate(
        (id) => (window as any).cityloomMap.getFeatureState({ source: "places", id }).selected === true,
        street.hot,
      );
    const shiftPress = async () => {
      await page.keyboard.down("Shift");
      await page.mouse.click(street.x, street.y);
      await page.keyboard.up("Shift");
    };
    await shiftPress();
    await expect(live(page)).toHaveText(/ added to the selection\. One street selected\.$/);
    await expect.poll(selected).toBe(true);
    await shiftPress();
    await expect.poll(selected).toBe(false);
  });

  test("zooming in and out moves the view and the whole city button brings it back", async ({ page }) => {
    const fitted = await zoom(page);
    await page.locator("#zoom-in").click();
    await expect.poll(() => zoom(page)).toBeGreaterThan(fitted + 0.3);
    await page.locator("#zoom-out").click();
    await page.locator("#zoom-fit").click();
    await expect.poll(async () => Math.abs((await zoom(page)) - fitted)).toBeLessThan(0.05);
    expect(Math.abs((await zoom(page)) - fitted)).toBeLessThan(0.05);
  });

  test("the keys move the map when it has focus: zoom and the four directions", async ({ page }) => {
    const fitted = await zoom(page);
    const start = await centre(page);
    await page.locator("#map-canvas").focus();
    await page.keyboard.press("+");
    await expect.poll(() => zoom(page)).toBeGreaterThan(fitted + 0.3);
    await page.keyboard.press("0");
    await expect.poll(async () => Math.abs((await zoom(page)) - fitted)).toBeLessThan(0.05);
    // Each pan eases for a moment, and a key pressed before it has moved starts from where the map still is:
    // the test lets each one finish, as a person's presses do.
    const pan = async (key: string) => {
      await page.keyboard.press(key);
      await mapStill(page);
    };
    await pan("ArrowRight");
    const east = await centre(page);
    expect(east.lng).toBeGreaterThan(start.lng);
    await pan("ArrowUp");
    expect((await centre(page)).lat).toBeGreaterThan(start.lat);
    await pan("ArrowLeft");
    expect((await centre(page)).lng).toBeLessThan(east.lng);
    await pan("ArrowDown");
    await pan("ArrowDown");
    expect((await centre(page)).lat).toBeLessThan(start.lat);
  });

  test("with reduced motion the camera moves at once, without easing", async ({ page }) => {
    await page.emulateMedia({ reducedMotion: "reduce" });
    await page.reload();
    await mapReady(page);
    const fitted = await zoom(page);
    await page.locator("#map-canvas").focus();
    await page.keyboard.press("+");
    await expect.poll(() => zoom(page)).toBeGreaterThan(fitted + 0.3);
    expect(await page.evaluate(() => (window as any).cityloomMap.isMoving())).toBe(false);
  });

  test("the map is one stop for the keyboard: its canvas is not a second one", async ({ page }) => {
    await expect(page.locator("#map-canvas canvas")).toHaveAttribute("tabindex", "-1");
    await page.locator("#map-canvas").focus();
    await page.keyboard.press("Tab");
    const next = await page.evaluate(() => document.activeElement?.tagName);
    expect(next).not.toBe("CANVAS");
    // Shift+Tab from there comes back to the map itself
    await page.keyboard.press("Shift+Tab");
    await expect(page.locator("#map-canvas")).toBeFocused();
  });

  test("the units change the scale", async ({ page }) => {
    await expect(page.locator(".maplibregl-ctrl-scale")).toContainText(/\d\s*m$/);
    await page.locator("#account-btn").click();
    await page.locator('[data-unit="ft"]').click();
    await expect(page.locator(".maplibregl-ctrl-scale")).toContainText(/(ft|mi)$/);
  });

  test("the scale and the attribution stay clear of the panels, the status bar and the zoom buttons", async ({
    page,
  }) => {
    const box = async (selector: string) => (await page.locator(selector).boundingBox())!;
    await expect(page.locator(".maplibregl-ctrl-scale")).toBeVisible();
    // the attribution starts open, as a line of text
    await expect(page.locator(".maplibregl-ctrl-attrib")).toContainText("OpenStreetMap");
    const rail = await box("nav.category-rail");
    const scale = await box(".maplibregl-ctrl-scale");
    // at the foot of the map's left side, just past the rail of the categories
    expect(scale.x - (rail.x + rail.width)).toBeGreaterThanOrEqual(0);
    expect(scale.x - (rail.x + rail.width)).toBeLessThan(24);
    const attribution = await box(".maplibregl-ctrl-attrib");
    for (const covers of ["#notes", ".statusbar", "#map-tools-slot", "nav.category-rail"]) {
      expect(overlaps(scale, await box(covers)), `the scale under ${covers}`).toBe(false);
      expect(overlaps(attribution, await box(covers)), `the attribution under ${covers}`).toBe(false);
    }
  });

  test("on a phone the scale and the attribution stay clear of the status line and the zoom buttons", async ({
    page,
  }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    const box = async (selector: string) => (await page.locator(selector).boundingBox())!;
    await expect(page.locator(".maplibregl-ctrl-scale")).toBeVisible();
    await expect(page.locator(".maplibregl-ctrl-attrib")).toContainText("OpenStreetMap");
    const [scale, attribution, map] = [
      await box(".maplibregl-ctrl-scale"),
      await box(".maplibregl-ctrl-attrib"),
      await box("#map-canvas"),
    ];
    for (const control of [scale, attribution]) {
      expect(control.x).toBeGreaterThanOrEqual(map.x);
      expect(control.y).toBeGreaterThanOrEqual(map.y);
      expect(control.x + control.width).toBeLessThanOrEqual(map.x + map.width);
      expect(overlaps(control, await box(".statusbar"))).toBe(false);
      expect(overlaps(control, await box("#map-tools-slot"))).toBe(false);
    }
    expect(overlaps(scale, attribution)).toBe(false);
  });

  test("a theme changes the ground and keeps the places, and the pointer on one still lights it", async ({ page }) => {
    const light = await land(page);
    expect(light).not.toBeNull();
    await page.locator("#account-btn").click();
    await page.locator('[data-theme-set="dark"]').click();
    await restyled(page, light);
    // the pointer on a place lights it
    const spot = await junctionSpot(page);
    await page.mouse.move(spot.x, spot.y);
    await expect
      .poll(() =>
        page.evaluate(
          (id) => (window as any).cityloomMap.getFeatureState({ source: "places", id }).hot === true,
          spot.hot,
        ),
      )
      .toBe(true);
  });

  test("a change made in a street's editor shows on the map", async ({ page }) => {
    const href = (await placesOnMap(page)).streets[0];
    await page.goto("/" + href);
    await page.locator("#wrap").focus();
    await page.keyboard.press("ArrowRight");
    await page.keyboard.press("+");
    await expect(live(page)).toContainText("Resize");
    await page.goto("/map.html");
    await mapReady(page);
    // the street, and on a real area perhaps a junction it meets
    await expect(page.locator("#fit")).toHaveText(/^\d+ places? needs? attention: /);
    await expect(page.locator("#fit .tick")).toHaveCount(0);
    const marked = await page.evaluate(() =>
      (window as any).cityloomMap.querySourceFeatures("places").some((f: any) => f.properties.status !== "ok"),
    );
    expect(marked).toBe(true);
    // the changes are a level of the details, reached from the city's row that counts them
    await expect(page.locator("#map-go-changes")).toContainText(/\d+ places?|One place/);
    await page.locator("#map-go-changes").click();
    await expect(page.locator("#map-changes")).toBeVisible();
    await expect(page.locator("#map-path-current")).toHaveText("Changes");
    await expect(page.locator("#changes")).not.toBeEmpty();
  });

  test("a place the open view does not wholly hold is muted and opens nothing, and one that it holds opens", async ({
    page,
  }) => {
    // Zoomed in about the middle of the city, so that the edges of the view cut some streets and hold others.
    await page.evaluate(() => (window as any).cityloomMap.jumpTo({ zoom: 16.8 }));
    await mapStill(page);
    await expect
      .poll(async () => {
        const spots = await streetSpots(page);
        return [spots.some((s) => s.editable), spots.some((s) => !s.editable)];
      })
      .toEqual([true, true]);
    const spots = await streetSpots(page);
    const muted = spots.find((s) => !s.editable)!;
    const here = page.url();
    await page.mouse.click(muted.x, muted.y);
    await expect(live(page)).toHaveText(
      "Not all of this place is in view. Move the map so all of it shows, then try again.",
    );
    expect(page.url()).toBe(here);
    const open = spots.find((s) => s.editable)!;
    await page.mouse.click(open.x, open.y); // shows it
    await page.locator("#map-open-place").click(); // opens it
    await expect(page).toHaveURL(/street\.html\?street=\d+/);
  });

  test("the muted places stay muted when the theme changes", async ({ page }) => {
    await page.evaluate(() => (window as any).cityloomMap.jumpTo({ zoom: 16.8 }));
    await mapStill(page);
    await expect.poll(async () => (await streetSpots(page)).some((s) => !s.editable)).toBe(true);
    const before = await land(page);
    await page.emulateMedia({ colorScheme: "dark" });
    await restyled(page, before);
    expect(await land(page)).not.toEqual(before);
    await expect.poll(async () => (await streetSpots(page)).some((s) => !s.editable)).toBe(true);
  });

  test("on a phone, where the panels stack, the places are not all muted", async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 800 });
    await page.goto("/map.html");
    await mapReady(page);
    await mapStill(page);
    await expect.poll(async () => (await streetSpots(page)).some((s) => s.editable)).toBe(true);
    expect((await streetSpots(page)).length).toBeGreaterThan(0);
  });

  test("the map draws pedestrian streets with a dotted line and says each street's class", async ({ page }) => {
    await page.goto("/map.html");
    await mapReady(page);
    expect(await page.evaluate(() => !!(window as any).cityloomMap.getLayer("places-pedestrian"))).toBe(true);
    const classes: unknown[] = await page.evaluate(() =>
      (window as any).cityloomMap
        .querySourceFeatures("places")
        .filter((f: any) => f.geometry.type === "LineString")
        .map((f: any) => f.properties.class),
    );
    expect(classes.length).toBeGreaterThan(0);
    expect(classes.every((c) => typeof c === "string")).toBe(true);
  });

  test("a street made pedestrian is a pedestrian street on the map", async ({ page }) => {
    const href = await openStreet(page);
    const hot = `s-${href.split("=")[1]}`;
    await transform(page, ".ped-item", "ped");
    await page.goto("/map.html"); // leaving the page keeps what was waiting to be kept
    await mapReady(page);
    const classOfStreet = () =>
      page.evaluate(
        (id) =>
          (window as any).cityloomMap.querySourceFeatures("places").find((f: any) => f.properties.hot === id)
            ?.properties.class,
        hot,
      );
    await expect.poll(classOfStreet).toBe("pedestrian");
    expect(await classOfStreet()).toBe("pedestrian");
  });
});

test.describe("a page for a project that is not here", () => {
  for (const path of [
    "/map.html?project=zzz",
    "/street.html?street=1&project=zzz",
    "/intersection.html?junction=1&project=zzz",
  ])
    test(`${path} goes to the home page with missing=1, and is not left in the history`, async ({ page }) => {
      await page.goto("/index.html");
      await page.goto(path);
      await expect(page).toHaveURL(/\/index\.html\?missing=1$/);
      // the page that could not open was replaced: going back leaves the list for where the person was
      await page.goBack();
      await expect(page).toHaveURL(/\/index\.html$/);
    });
});

test.describe("when there is no map", () => {
  test("a browser without WebGL is told, and the page and its notes still work", async ({ page }) => {
    await page.addInitScript(() => {
      const getContext = HTMLCanvasElement.prototype.getContext;
      HTMLCanvasElement.prototype.getContext = function (this: HTMLCanvasElement, kind: string, ...rest: unknown[]) {
        return /webgl/.test(kind) ? null : (getContext as any).call(this, kind, ...rest);
      } as typeof getContext;
    });
    await page.goto("/map.html");
    await expect(page.locator(".map-canvas-note")).toContainText("The map could not be started");
    // the city is in the Notes, though there is no map to draw it on
    expect(Number(await page.locator("#tb-places").innerText())).toBeGreaterThan(50);
  });

  test("an area whose roads could not be got says so", async ({ page }) => {
    // no tile holds it
    await page.route("**/data/metro/index.json", (route) =>
      route.fulfill({ json: { lon0: 0, lat0: 0, dlon: 1, dlat: 1, tiles: [] } }),
    );
    await page.goto("/map.html");
    await expect(page.locator(".map-canvas-note")).toHaveText(
      "CityLoom has no street data for Plateau Mont-Royal, Montréal.",
    );
    // no places stand in for the area, and the page names the area it could not load
    await expect(page.locator("#fit")).toHaveText("No roads to show.");
    await expect(page.locator("#title-block")).toContainText("Plateau Mont-Royal");
    await expect(page.locator("#title-block")).not.toContainText("Sample city");
  });
});

// ---- the roads around the place ---------------------------------------------------------------------------

/** The box of the first project's place, as `Area::bounds` makes it: 400 m each way of its middle, in degrees. */
function placeBox() {
  const [lat, lon] = /area=([-\d.]+),([-\d.]+)/.exec(FIRST_PROJECT.area)!.slice(1).map(Number);
  const dlat = 400 / 111_320;
  const dlon = 400 / (111_320 * Math.max(Math.cos((lat * Math.PI) / 180), 0.01));
  return { south: lat - dlat, west: lon - dlon, north: lat + dlat, east: lon + dlon };
}

/** Whether `[lon, lat]` lies strictly inside the box, more than the rounding of a coordinate (six decimals) from its
 *  edges: a road cut at the edge ends on it. */
function inside(box: ReturnType<typeof placeBox>, [lon, lat]: number[]) {
  const hair = 1e-6;
  return box.west + hair < lon && lon < box.east - hair && box.south + hair < lat && lat < box.north - hair;
}

/** The context the map holds (the GeoJSON it was given), or null where it has none. */
const contextData = (page: Page) =>
  page.evaluate(() => (window as any).cityloomMap.getSource("context")?.serialize().data ?? null);

/** Waits for the map to hold the context, and gives its features. */
async function contextOnMap(page: Page) {
  await expect.poll(() => page.evaluate(() => !!(window as any).cityloomMap.getSource("context"))).toBe(true);
  return (await contextData(page)).features as any[];
}

/** The ids of the map's layers, bottom to top. */
const layerIds = (page: Page): Promise<string[]> =>
  page.evaluate(() => (window as any).cityloomMap.getStyle().layers.map((l: any) => l.id));

/** The places' `hot` ids, as the map was given them. */
const placeIds = (page: Page): Promise<string[]> =>
  page.evaluate(() => {
    const data = (window as any).cityloomMap.getSource("places").serialize().data;
    return [...new Set<string>(data.features.map((f: any) => f.properties.hot))].sort();
  });

/** Where the roads around the first project's place are kept: one per area (`city::store::CONTEXT_KEY`). */
const CONTEXT_KEY = "cityloom-context:45.5261,-73.5978";

/** The keys of the roads around a place kept in the browser. */
const contextKeys = (page: Page): Promise<string[]> =>
  page.evaluate(() => Object.keys(localStorage).filter((k) => k.startsWith("cityloom-context")));

/** Forgets the roads around every place, as a browser that kept only the roads does (run in the page). */
const dropContext = () => {
  for (const k of Object.keys(localStorage)) if (k.startsWith("cityloom-context")) localStorage.removeItem(k);
};

/** The tiles of the metro data asked from now on, other than the index, as they are asked. */
function tilesAsked(page: Page): string[] {
  const asked: string[] = [];
  page.on("request", (r) => {
    const path = new URL(r.url()).pathname;
    const at = path.indexOf("/data/metro/");
    if (at >= 0 && !path.endsWith("/index.json")) asked.push(path.slice(at + "/data/metro/".length));
  });
  return asked;
}

test.describe("the roads around the place", () => {
  test("the roads of the tiles the place touches are drawn as context, outside the place's box", async ({ page }) => {
    const asked: string[] = [];
    page.on("request", (r) => {
      const path = new URL(r.url()).pathname;
      const at = path.indexOf("/data/metro/");
      if (at >= 0) asked.push(path.slice(at + "/data/metro/".length));
    });
    await page.goto("/map.html");
    await mapReady(page);
    const features = await contextOnMap(page);
    expect(features.length).toBeGreaterThan(0);
    const box = placeBox();
    for (const f of features) {
      expect(f.geometry.type).toBe("LineString");
      expect(f.properties ?? {}).not.toHaveProperty("hot");
      const within = (f.geometry.coordinates as number[][]).filter((c) => inside(box, c));
      expect(within, "no point of the context inside the place's box").toEqual([]);
    }
    expect([...new Set(asked)].sort()).toEqual(["0_0.json", "index.json"]);
  });

  test("the context lies under every place layer and follows the theme", async ({ page }) => {
    await page.goto("/map.html");
    await mapReady(page);
    await contextOnMap(page);
    const under = async () => {
      const ids = await layerIds(page);
      const light = ids.indexOf("context-light");
      const dark = ids.indexOf("context-dark");
      expect(light, "context-light").toBeGreaterThanOrEqual(0);
      expect(dark, "context-dark").toBeGreaterThanOrEqual(0);
      const drawn = ids.filter((id) => /^(places|areas|curbside|stops)-/.test(id));
      expect(drawn.length).toBeGreaterThan(0);
      for (const id of drawn) {
        expect(light, `context-light under ${id}`).toBeLessThan(ids.indexOf(id));
        expect(dark, `context-dark under ${id}`).toBeLessThan(ids.indexOf(id));
      }
    };
    await under();
    await page.locator("#account-btn").click();
    await page.locator('[data-theme-set="dark"]').click();
    await expect.poll(() => page.evaluate(() => (window as any).cityloomMap.getGlobalState().theme)).toBe("dark");
    await mapReady(page);
    await under();
  });

  test("a press on a context road is a press on nothing", async ({ page }) => {
    await page.goto("/map.html");
    await mapReady(page);
    await mapStill(page);
    await contextOnMap(page);
    // a place pressed is shown in the details
    const spot = await junctionSpot(page);
    await page.mouse.move(spot.x, spot.y);
    await page.mouse.click(spot.x, spot.y);
    await expect(page.locator("#map-place")).toBeVisible();
    const here = page.url();
    // a point of a context road well outside the place's box, on the canvas, clear of the panels and of every place;
    // the map is zoomed out until there is one
    const box = placeBox();
    let road: { x: number; y: number } | null = null;
    for (let step = 0; step < 4 && !road; step++) {
      road = await page.evaluate((box) => {
        const map = (window as any).cityloomMap;
        const r = map.getCanvas().getBoundingClientRect();
        const far = 0.0006; // about 50 m
        const places = map
          .getStyle()
          .layers.map((l: any) => l.id)
          .filter((id: string) => /^(places|areas|curbside|stops)-/.test(id));
        for (const f of map.getSource("context").serialize().data.features)
          for (const [lon, lat] of f.geometry.coordinates) {
            const away = lon < box.west - far || lon > box.east + far || lat < box.south - far || lat > box.north + far;
            if (!away) continue;
            const p = map.project([lon, lat]);
            if (p.x < 16 || p.y < 16 || p.x > r.width - 16 || p.y > r.height - 16) continue;
            if (document.elementFromPoint(r.left + p.x, r.top + p.y) !== map.getCanvas()) continue;
            const near = [
              [p.x - 16, p.y - 16],
              [p.x + 16, p.y + 16],
            ];
            if (map.queryRenderedFeatures(near, { layers: places }).length) continue;
            return { x: r.left + p.x, y: r.top + p.y };
          }
        return null;
      }, box);
      if (!road) {
        await page.evaluate(() =>
          (window as any).cityloomMap.jumpTo({ zoom: (window as any).cityloomMap.getZoom() - 1 }),
        );
        await mapStill(page);
      }
    }
    expect(road, "a context road the pointer can reach").not.toBeNull();
    await page.mouse.move(road!.x, road!.y);
    await page.mouse.click(road!.x, road!.y);
    await expect(page.locator("#map-city")).toBeVisible();
    expect(page.url()).toBe(here);
    expect(new URL(page.url()).pathname).toMatch(/\/map\.html$/);
  });

  test("a tile that cannot be had leaves the map without context and its places as today", async ({ page, errors }) => {
    // the first open keeps the roads and the roads around them; without the latter, the next open asks for the tile
    await page.goto("/map.html");
    await mapReady(page);
    await contextOnMap(page);
    const before = await placeIds(page);
    expect(before.length).toBeGreaterThan(0);
    await page.evaluate(dropContext);
    await page.route("**/data/metro/0_0.json", (route) => route.fulfill({ status: 500 }));
    const refused = page.waitForResponse(
      (r) => new URL(r.url()).pathname.endsWith("/data/metro/0_0.json") && r.status() === 500,
      { timeout: 15_000 },
    );
    await page.reload();
    await refused; // the context asked for the tile, and was refused
    await mapReady(page);
    expect(await placeIds(page)).toEqual(before);
    expect(await page.evaluate(() => (window as any).cityloomMap.getSource("context") === undefined)).toBe(true);
    expect(await contextKeys(page), "nothing partial is kept").toEqual([]);
    forgive(errors, /500|Failed to load resource/);
  });

  test("a later open draws the context kept and asks for no tile", async ({ page }) => {
    await page.goto("/map.html");
    await mapReady(page);
    const first = await contextOnMap(page);
    expect(first.length).toBeGreaterThan(0);
    expect(await contextKeys(page)).toEqual([CONTEXT_KEY]);
    const tiles = tilesAsked(page);
    await page.reload();
    await mapReady(page);
    expect(await contextOnMap(page)).toEqual(first);
    expect(tiles, "the context is drawn as kept").toEqual([]);
  });

  test("roads kept without their context have it fetched once, then kept", async ({ page }) => {
    // as an earlier version kept them: the roads, and nothing around them
    await page.goto("/map.html");
    await mapReady(page);
    await contextOnMap(page);
    await page.evaluate(dropContext);
    const tiles = tilesAsked(page);
    await page.reload();
    await mapReady(page);
    expect((await contextOnMap(page)).length).toBeGreaterThan(0);
    expect(tiles, "the tile, once, for the context").toEqual(["0_0.json"]);
    await expect.poll(() => contextKeys(page)).toEqual([CONTEXT_KEY]);
    tiles.length = 0;
    await page.reload();
    await mapReady(page);
    expect((await contextOnMap(page)).length).toBeGreaterThan(0);
    expect(tiles, "kept since: no tile").toEqual([]);
  });
});

// ---- the boundaries of a street's zones ---------------------------------------------------------------------

/** The street's zone boundaries as ticks, as the map holds them. `querySourceFeatures` may give a feature once for
 *  each tile it is cut into, so equal ticks are counted once. */
const ticks = (page: Page) =>
  page.evaluate(() => {
    const seen = new Set<string>();
    return (window as any).cityloomMap
      .querySourceFeatures("zone-ticks")
      .map((f: any) => ({
        type: f.geometry.type,
        coordinates: f.geometry.coordinates,
        band: f.properties.band === true || f.properties.band === "true",
      }))
      .filter((t: any) => {
        const key = JSON.stringify(t.coordinates.map((c: number[]) => c.map((v) => Math.round(v * 1e6))));
        return !seen.has(key) && !!seen.add(key);
      });
  });

/** Makes two stretches of a long street of the city on its page and goes back to the map. Says the street's name. */
async function splitOneStreet(page: Page) {
  await openLongStreet(page, 20);
  const name = ((await page.locator("#street-name").textContent()) ?? "").trim();
  await makeStretches(page, 2);
  await page.goto("/map.html");
  await mapReady(page);
  return name;
}

// The Plateau's blocks that the importer merged into one road (a zone for each piece) have boundaries of their own:
// five, each with a transition, so each is a band. A street the designer splits adds to them.
const MERGED_BOUNDARIES = 5;

test.describe("the zone boundaries on the map", () => {
  test("a street without zones adds no ticks, only the merged blocks' boundaries are there", async ({ page }) => {
    await page.goto("/map.html");
    await mapReady(page);
    await expect.poll(() => page.evaluate(() => !!(window as any).cityloomMap.getLayer("zone-ticks"))).toBe(true);
    const found = await ticks(page);
    expect(found).toHaveLength(MERGED_BOUNDARIES);
    expect(found.every((t: any) => t.band)).toBe(true);
  });

  test("a zone boundary is a tick across its street", async ({ page }) => {
    await splitOneStreet(page);
    await expect
      .poll(() =>
        page.evaluate(() => {
          const m = (window as any).cityloomMap;
          return !!m.getLayer("zone-ticks") && !!m.getLayer("zone-ticks-casing");
        }),
      )
      .toBe(true);
    await expect.poll(async () => (await ticks(page)).length).toBe(MERGED_BOUNDARIES + 1);
    const [tick] = (await ticks(page)).filter((t: any) => !t.band);
    expect(tick.type).toBe("LineString");
    expect(tick.coordinates).toHaveLength(2);
    // the two points lie on opposite sides of the street's centreline
    const side = await page.evaluate(
      ([a, b]) => {
        const hot = (window as any).cityloomMap
          .querySourceFeatures("places")
          .filter((f: any) => String(f.properties.hot).startsWith("s-") && f.geometry.type === "LineString");
        const sideOf = (line: number[][], p: number[]) => {
          let best = Infinity;
          let sign = 0;
          for (let i = 0; i + 1 < line.length; i++) {
            const [x1, y1] = line[i];
            const [x2, y2] = line[i + 1];
            const t = Math.max(
              0,
              Math.min(1, ((p[0] - x1) * (x2 - x1) + (p[1] - y1) * (y2 - y1)) / ((x2 - x1) ** 2 + (y2 - y1) ** 2)),
            );
            const d = Math.hypot(p[0] - (x1 + t * (x2 - x1)), p[1] - (y1 + t * (y2 - y1)));
            if (d < best) {
              best = d;
              sign = Math.sign((x2 - x1) * (p[1] - y1) - (y2 - y1) * (p[0] - x1));
            }
          }
          return { best, sign };
        };
        let found: number[] | null = null;
        let min = Infinity;
        for (const f of hot) {
          const line = f.geometry.coordinates;
          const d = sideOf(line, [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2]).best;
          if (d < min) {
            min = d;
            found = line;
          }
        }
        return [sideOf(found!, a).sign, sideOf(found!, b).sign];
      },
      tick.coordinates as [number[], number[]],
    );
    expect(side[0] * side[1], "opposite sides of the centreline").toBe(-1);
  });

  test("a boundary with a transition is a band along the street", async ({ page }) => {
    await openLongStreet(page, 20);
    await pickToEnd(page, Math.floor((await streetLength(page)) / 2));
    await addFromMenu(page, "Driving lane");
    await expect(planBoundaries(page)).toHaveCount(1);
    await page.goto("/map.html"); // leaving the page flushes the debounced write
    await mapReady(page);
    await expect.poll(async () => (await ticks(page)).filter((t: any) => t.band).length).toBe(MERGED_BOUNDARIES + 1);
    expect(await ticks(page), "the band replaces the tick").toHaveLength(MERGED_BOUNDARIES + 1);
  });

  test("the street's label gives its zone count", async ({ page }) => {
    const name = await splitOneStreet(page);
    await page.locator("#search").fill(name);
    const row = page.locator("#search-results .place-row", { hasText: "2 zones" });
    await expect(row.first()).toBeVisible();
    await expect(row.first().locator("small")).toHaveText(/ \u00b7 2 zones$/);
  });

  test("a theme change keeps the ticks", async ({ page }) => {
    await splitOneStreet(page);
    await expect.poll(async () => (await ticks(page)).length).toBe(MERGED_BOUNDARIES + 1);
    const light = await land(page);
    await page.locator("#account-btn").click();
    await page.locator('[data-theme-set="dark"]').click();
    await restyled(page, light);
    await expect
      .poll(() =>
        page.evaluate(() => {
          const m = (window as any).cityloomMap;
          return (
            !!m.getLayer("zone-ticks") &&
            !!m.getLayer("zone-ticks-casing") &&
            m.querySourceFeatures("zone-ticks").length > 0
          );
        }),
      )
      .toBe(true);
    expect(await ticks(page)).toHaveLength(MERGED_BOUNDARIES + 1);
  });
});

// ---- the pieces of the streets ----------------------------------------------------------------------------------

/** The streets that have a piece drawn in the view, by the layer of a theme's fills. */
const piecesDrawn = (page: Page, theme: "light" | "dark") =>
  page.evaluate((layer) => {
    const map = (window as any).cityloomMap;
    if (!map.getLayer(layer)) return [];
    return [...new Set(map.queryRenderedFeatures({ layers: [layer] }).map((f: any) => f.properties.hot))] as string[];
  }, `pieces-fill-${theme}`);

/** Goes to zoom `z` about a street the view then holds whole and the pointer can reach, and presses it. Says its id.
 *  With `only`, that street (its `hot` id) and no other. */
async function pressStreetAt(page: Page, z: number, only?: string) {
  // the page fits the whole city again, when its panels change, until the person has moved the map themself
  await mapStill(page);
  await page.locator("#zoom-in").click();
  await mapStill(page);
  const all = (await features(page, "places")).filter(
    (f: any) => f.type === "LineString" && (!only || f.properties.hot === only),
  );
  for (const street of all) {
    const line = street.coordinates;
    const mid = [(line[0][0] + line[line.length - 1][0]) / 2, (line[0][1] + line[line.length - 1][1]) / 2];
    await page.evaluate(
      ([center, zoom]) => {
        // the middle of what the panels leave open, over the street's
        const map = (window as any).cityloomMap;
        const notes = document.getElementById("notes")!.getBoundingClientRect();
        const covered = map.getCanvas().getBoundingClientRect().right - notes.left;
        map.jumpTo({ center, zoom });
        map.panBy([Math.max(covered, 0) / 2, 0], { animate: false });
      },
      [mid, z] as [number[], number],
    );
    await mapStill(page);
    const spot = (await streetSpots(page)).find((s) => s.editable && s.hot === street.properties.hot);
    if (!spot) continue;
    await page.mouse.move(spot.x, spot.y);
    await page.mouse.click(spot.x, spot.y);
    return spot.hot;
  }
  throw new Error(`no street the view holds at zoom ${z}`);
}

/** The pieces the map was given for a street, first stretch first and left to right. */
const piecesOf = async (page: Page, hot: string) =>
  (await features(page, "pieces")).filter((f: any) => f.properties.hot === hot).map((f: any) => f.properties);

test.describe("the pieces of the streets on the map", () => {
  test("the map draws a picked street as its pieces from zoom 17 and lists them", async ({ page }) => {
    await page.goto("/map.html");
    await mapReady(page);
    const hot = await pressStreetAt(page, 18);
    await expect.poll(async () => (await piecesDrawn(page, "light")).includes(hot)).toBe(true);
    expect(await piecesDrawn(page, "dark"), "one theme's colours at a time").toEqual([]);
    // the details say what is drawn
    await expect(page.locator("#map-place-pieces")).toHaveText("Pieces, left to right");
    const pieces = await piecesOf(page, hot);
    const items = page.locator("ul.map-place-pieces li");
    await expect(items).toHaveCount(pieces.length);
    const said = await items.allTextContents();
    pieces.forEach((p: any, i: number) => {
      const [, width] = said[i].match(/^\S.*: (\d+\.\d) m$/)!;
      expect(Math.abs(Number(width) - p.width_m), said[i]).toBeLessThan(0.051);
    });
    // over the streets, under the junctions' ground, the marks and the uses
    const ids: string[] = await page.evaluate(() =>
      (window as any).cityloomMap.getStyle().layers.map((l: any) => l.id),
    );
    const order = [
      "places-street",
      "pieces-fill-light",
      "places-plan-edge",
      "places-plan-core",
      "places-ground",
      "places-junction-ground",
      "places-pedestrian",
    ];
    expect(ids.filter((id) => order.includes(id))).toEqual(order);
    expect(ids.indexOf("places-plan-edge")).toBeLessThan(ids.indexOf("curbside-casing"));
    // farther out the streets are lines again
    await page.evaluate(() => (window as any).cityloomMap.jumpTo({ zoom: 16.9 }));
    await mapStill(page);
    await expect.poll(() => piecesDrawn(page, "light")).toEqual([]);
    // a junction has no pieces
    const junction = await junctionSpot(page);
    await page.mouse.click(junction.x, junction.y);
    await expect(page.locator("#map-open-place")).toHaveText("Open in the junction editor");
    await expect(page.locator("#map-place-pieces")).toHaveCount(0);
  });

  test("the piece plan works read-only, in the dark theme and in French", async ({ page }) => {
    await page.goto("/map.html"); // makes the project the read-only address names
    await mapReady(page);
    await page.evaluate(() => localStorage.setItem("cityloom-lang", "fr-CA"));
    await page.emulateMedia({ colorScheme: "dark" });
    await page.goto("/map.html?project=first&view=1");
    await mapReady(page);
    const hot = await pressStreetAt(page, 18);
    await expect.poll(async () => (await piecesDrawn(page, "dark")).includes(hot)).toBe(true);
    expect(await piecesDrawn(page, "light")).toEqual([]);
    await expect(page.locator("#map-place-pieces")).toHaveText("Éléments, de gauche à droite");
    const items = page.locator("ul.map-place-pieces li");
    await expect(items).toHaveCount((await piecesOf(page, hot)).length);
    for (const item of await items.allTextContents()) expect(item).toMatch(/^\S.*\u00a0: \d+,\d\u00a0m$/);
    // a change of theme on the open page changes the colours, not what is drawn
    await page.emulateMedia({ colorScheme: "light" });
    await expect.poll(async () => (await piecesDrawn(page, "light")).includes(hot)).toBe(true);
    expect(await piecesDrawn(page, "dark")).toEqual([]);
  });

  test("the pieces of a street not wholly in view are muted", async ({ page }) => {
    await page.goto("/map.html");
    await mapReady(page);
    await page.evaluate(() => (window as any).cityloomMap.jumpTo({ zoom: 17.2 }));
    await mapStill(page);
    const muted = async () => (await streetSpots(page)).find((s) => !s.editable)?.hot;
    await expect.poll(async () => !!(await muted())).toBe(true);
    const hot = (await muted())!;
    expect(await piecesDrawn(page, "light")).toContain(hot);
    const editable = (id: string) =>
      page.evaluate((id) => (window as any).cityloomMap.getFeatureState({ source: "pieces", id }).editable, id);
    await expect.poll(() => editable(hot)).toBe(false);
    // one the view holds whole is not
    const whole = await pressStreetAt(page, 18);
    await expect.poll(() => editable(whole)).toBe(true);
  });
});

// ---- Before / After ---------------------------------------------------------------------------------------------

/** Makes the first street of the map pedestrian on its page and goes back to the map. Says its id. */
async function pedestrianStreet(page: Page) {
  const href = await openStreet(page);
  await transform(page, ".ped-item", "ped");
  await page.goto("/map.html"); // leaving the page keeps what was waiting to be kept
  await mapReady(page);
  return `s-${href.split("=")[1]}`;
}

/** The pieces the map was given for a street, as kind and width. */
const kindsOf = async (page: Page, hot: string) =>
  (await piecesOf(page, hot)).map((p: any) => `${p.kind} ${p.width_m}`);

test.describe("Before and After on the map", () => {
  test("the switch shows from zoom 17, is worked by keyboard and changes the pieces and their list", async ({
    page,
  }) => {
    const hot = await pedestrianStreet(page);
    const after = await kindsOf(page, hot);
    const group = page.getByRole("radiogroup", { name: "Street design" });
    await expect(group).toHaveCount(0); // the whole city is farther out than the pieces
    await pressStreetAt(page, 18, hot);
    await expect(group).toBeVisible();
    const [before, afterRadio] = [
      group.getByRole("radio", { name: "Before" }),
      group.getByRole("radio", { name: "After" }),
    ];
    await expect(afterRadio).toBeChecked();
    await expect(before).not.toBeChecked();
    await expect(page.locator("#map-place-pieces")).toHaveText("Pieces, left to right");
    const listed = await page.locator("ul.map-place-pieces li").allTextContents();
    // by keyboard: the chosen one is the tab stop, an arrow moves the choice
    await afterRadio.focus();
    await page.keyboard.press("ArrowLeft");
    await expect(before).toBeChecked();
    await expect(before).toBeFocused();
    await expect.poll(() => kindsOf(page, hot)).not.toEqual(after);
    const imported = await kindsOf(page, hot);
    await expect(page.locator("#map-place-pieces")).toHaveText("Pieces before the change, left to right");
    await expect(page.locator("ul.map-place-pieces li")).toHaveCount(imported.length);
    expect(await page.locator("ul.map-place-pieces li").allTextContents()).not.toEqual(listed);
    await page.keyboard.press("ArrowRight");
    await expect(afterRadio).toBeChecked();
    await expect.poll(() => kindsOf(page, hot)).toEqual(after);
    await expect(page.locator("ul.map-place-pieces li")).toHaveText(listed);
    // the attribution stands clear of it
    const box = async (selector: string) => (await page.locator(selector).boundingBox())!;
    expect(overlaps(await box(".maplibregl-ctrl-attrib"), await box("#map-tools-slot"))).toBe(false);
    // the street's label for a screen reader, here its Remove in the selected streets, follows the switch
    await page.locator("#map-place-select").click();
    const remove = page.locator("#selection-list .selection-item button").first();
    await expect(remove).toHaveAttribute("aria-label", /Pieces, left to right: /);
    await before.click();
    await expect(remove).toHaveAttribute("aria-label", /Pieces before the change, left to right: /);
    await afterRadio.click();
    await expect(remove).toHaveAttribute("aria-label", /Pieces, left to right: /);
    // farther out it goes again
    await page.evaluate(() => (window as any).cityloomMap.jumpTo({ zoom: 16.5 }));
    await mapStill(page);
    await expect(group).toHaveCount(0);
  });

  test("it works read-only and in French", async ({ page }) => {
    const hot = await pedestrianStreet(page);
    const after = await kindsOf(page, hot);
    await page.evaluate(() => localStorage.setItem("cityloom-lang", "fr-CA"));
    await page.goto("/map.html?project=first&view=1");
    await mapReady(page);
    await pressStreetAt(page, 18, hot);
    const group = page.getByRole("radiogroup", { name: "Aménagement des rues" });
    await group.getByRole("radio", { name: "Avant" }).click();
    await expect(group.getByRole("radio", { name: "Avant" })).toBeChecked();
    await expect.poll(() => kindsOf(page, hot)).not.toEqual(after);
    await expect(page.locator("#map-place-pieces")).toHaveText("Éléments avant le changement, de gauche à droite");
    await group.getByRole("radio", { name: "Après" }).click();
    await expect.poll(() => kindsOf(page, hot)).toEqual(after);
    await expect(live(page)).not.toContainText("lecture seule");
  });
});

// ---- traffic calming ---------------------------------------------------------------------------------------------

/** The streets that have a calming element drawn in the view, by the layer of a theme's slabs. */
const calmingDrawn = (page: Page, theme: "light" | "dark") =>
  page.evaluate((layer) => {
    const map = (window as any).cityloomMap;
    if (!map.getLayer(layer)) return [];
    return [...new Set(map.queryRenderedFeatures({ layers: [layer] }).map((f: any) => f.properties.hot))] as string[];
  }, `calming-slab-${theme}`);

/** What the map was given of a street's calming: each feature's kind and part. */
const calmingOf = async (page: Page, hot: string) =>
  (await features(page, "calming"))
    .filter((f: any) => f.properties.hot === hot)
    .map((f: any) => ({ kind: f.properties.kind, part: f.properties.part, type: f.type }));

/** Opens the first street of at least 30 m with a raised-tables strip and adds a raised table halfway along it (one at
 *  an end would lie under the junction's ground, where neither the pieces nor the calming are drawn), then goes back to
 *  the map. Says the street's `hot` id. */
async function tableOnAStreet(page: Page) {
  const href = await openAnchoredStreet(page, 30);
  const cells = page.locator("#calming-strip").locator('[role="option"]');
  await pickToEnd(page, Math.floor((await streetLength(page)) / 2)); // the row's stretch at the pick's start
  await addFromMenu(page, "Raised table");
  await expect(cells).toHaveCount(3);
  await page.goto("/map.html"); // leaving the page flushes the debounced write
  await mapReady(page);
  return `s-${href.match(/street=(\d+)/)![1]}`;
}

test.describe("traffic calming on the map", () => {
  test.describe.configure({ timeout: 120_000 });

  test("a raised table added on the street page is drawn from zoom 17 and listed in the street's details", async ({
    page,
  }) => {
    const hot = await tableOnAStreet(page);
    await expect.poll(async () => (await calmingOf(page, hot)).length, { timeout: 30_000 }).toBeGreaterThan(0);
    const given = await calmingOf(page, hot);
    expect(given.every((f) => f.kind === "table")).toBe(true);
    expect(given.filter((f) => f.part === "slab" && f.type === "Polygon").length).toBeGreaterThan(0);
    expect(given.filter((f) => f.part === "ramp" && f.type === "LineString").length).toBeGreaterThan(0);
    // from the zoom the pieces are drawn at, over them and under a junction's ground
    const layers: any[] = await page.evaluate(() => (window as any).cityloomMap.getStyle().layers);
    const ids = layers.map((l) => l.id);
    expect(layers.find((l) => l.id === "calming-slab-light").minzoom).toBe(17);
    expect(ids.indexOf("pieces-fill-light")).toBeLessThan(ids.indexOf("calming-slab-light"));
    expect(ids.indexOf("calming-bollards-dark")).toBeLessThan(ids.indexOf("places-ground"));
    await pressStreetAt(page, 18, hot);
    await expect.poll(async () => (await calmingDrawn(page, "light")).includes(hot)).toBe(true);
    expect(await calmingDrawn(page, "dark"), "one theme's colours at a time").toEqual([]);
    // the details say what is drawn
    await expect(page.locator("#map-place-calming")).toHaveText("Traffic calming");
    const items = page.locator("ul.map-place-calming li");
    await expect(items).toHaveCount(1);
    const [, from, to] = (await items.textContent())!.match(/^Raised table from (\d+\.\d) m to (\d+\.\d) m$/)!;
    expect(Number(to) - Number(from)).toBeCloseTo(7, 1);
    // farther out, none
    await page.evaluate(() => (window as any).cityloomMap.jumpTo({ zoom: 16.9 }));
    await mapStill(page);
    await expect.poll(() => calmingDrawn(page, "light")).toEqual([]);
  });

  test("the calming is drawn and listed read-only, in the dark theme and in French", async ({ page }) => {
    const hot = await tableOnAStreet(page);
    await page.evaluate(() => localStorage.setItem("cityloom-lang", "fr-CA"));
    await page.emulateMedia({ colorScheme: "dark" });
    await page.goto("/map.html?project=first&view=1");
    await mapReady(page);
    await expect.poll(async () => (await calmingOf(page, hot)).length, { timeout: 30_000 }).toBeGreaterThan(0);
    await pressStreetAt(page, 18, hot);
    await expect.poll(async () => (await calmingDrawn(page, "dark")).includes(hot)).toBe(true);
    expect(await calmingDrawn(page, "light")).toEqual([]);
    await expect(page.locator("#map-place-calming")).toHaveText("Apaisement de la circulation");
    await expect(page.locator("ul.map-place-calming li")).toHaveText(
      /^Plateau surélevé de \d+,\d\u00a0m à \d+,\d\u00a0m$/,
    );
  });
});

// ---- the curbside uses and the transit stops --------------------------------------------------------------------

/** The features of a source (`curbside` or `stops`) as the map was given them. The source's own data, not
 *  `querySourceFeatures`: that one reads the tiles in view, and the layers show nothing under their `minzoom`. */
const features = (page: Page, source: string) =>
  page.evaluate(
    (name) =>
      (window as any).cityloomMap
        .getSource(name)
        .serialize()
        .data.features.map((f: any) => ({
          type: f.geometry.type,
          coordinates: f.geometry.coordinates,
          properties: f.properties,
        })),
    source,
  );

/** Opens the first street of the city with a curbside strip and a Stops row on its right that is at least `minM`
 *  metres long. Says the street's number. */
async function openProgrammeStreet(page: Page, minM: number) {
  await page.goto("/map.html");
  const streets = (await placesOnMap(page)).streets;
  for (const href of streets) {
    await page.goto("/" + href);
    await expect(page.locator("#plan svg")).toBeVisible();
    if ((await page.locator("#stop-strip-right").count()) === 0) continue;
    if ((await page.locator("#curb-strip-right").count()) === 0) continue;
    if ((await streetLength(page)) >= minM) return href.split("=")[1];
  }
  throw new Error(`no street of ${minM} m or more with a curbside strip and a Stops row`);
}

/** Adds a 6 m parking-lane use (a patio) to the right curbside strip. With `spacerM`, a tree of that length goes
 *  first, so the patio starts away from the street's end: a use there lies on the junction's ground (its press
 *  targets, `places-junction-hit` and `places-ground`, come first), so a press on it opens the junction, not the street. */
async function addPatio(page: Page, spacerM = 0) {
  const cells = page.locator("#curb-strip-right").locator('[role="option"]');
  let count = 1;
  const add = async (cell: number, use: string, metres: number) => {
    await chooseCell(page, cells.nth(cell));
    await page.locator("#curb-use").selectOption(use);
    await page.locator("#curb-length").fill(String(metres));
    await page.locator("#curb-add").click();
    await expect(cells).toHaveCount(++count);
  };
  if (spacerM) await add(0, "2", spacerM);
  await add(spacerM ? 1 : 0, "5", 6);
}

/** Adds a named stop of 12 m at the start of the right Stops row. */
async function addNamedStop(page: Page, name: string) {
  const cells = page.locator("#stop-strip-right").locator('[role="option"]');
  await chooseCell(page, page.locator("#stop-right-0"));
  await addFromMenu(page, "Curb extension");
  await chooseCell(page, page.locator("#stop-right-0"));
  await page.locator("#stop-length").fill("12");
  await page.locator("#stop-length").press("Enter");
  await expect(cells).toHaveCount(2);
  await chooseCell(page, page.locator("#stop-right-0"));
  await page.locator("#stop-name").fill(name);
  await page.locator("#stop-name").press("Enter");
  await expect(cells.nth(0)).toHaveAttribute("aria-label", new RegExp(`^${name} `));
}

/** Goes to the map, which flushes the street page's debounced write, and waits for the places. */
async function backToMap(page: Page) {
  await page.goto("/map.html");
  await mapReady(page);
}

/** The metres from `p` to the street `hot` and which side of it `p` lies on (-1 right, +1 left, looking from its
 *  first end to its second; the sign of the cross product in longitude and latitude, y north). */
const placeBy = (page: Page, hot: string, p: number[]) =>
  page.evaluate(
    ([id, point]) => {
      const k = [111_320 * Math.cos(((point as number[])[1] * Math.PI) / 180), 111_320];
      const lines = (window as any).cityloomMap
        .querySourceFeatures("places")
        .filter((f: any) => f.properties.hot === id && f.geometry.type === "LineString");
      let best = Infinity;
      let sign = 0;
      for (const f of lines) {
        const line = f.geometry.coordinates;
        for (let i = 0; i + 1 < line.length; i++) {
          const [x1, y1] = [line[i][0] * k[0], line[i][1] * k[1]];
          const [x2, y2] = [line[i + 1][0] * k[0], line[i + 1][1] * k[1]];
          const [px, py] = [(point as number[])[0] * k[0], (point as number[])[1] * k[1]];
          const t = Math.max(
            0,
            Math.min(1, ((px - x1) * (x2 - x1) + (py - y1) * (y2 - y1)) / ((x2 - x1) ** 2 + (y2 - y1) ** 2)),
          );
          const d = Math.hypot(px - (x1 + t * (x2 - x1)), py - (y1 + t * (y2 - y1)));
          if (d < best) {
            best = d;
            sign = Math.sign((x2 - x1) * (py - y1) - (y2 - y1) * (px - x1));
          }
        }
      }
      return { metres: best, sign };
    },
    [hot, p] as [string, number[]],
  );

/** The mean of the corners of a polygon's outer ring (the last, which closes it, left out). */
const centroidOf = (polygon: { coordinates: number[][][] }) => {
  const ring = polygon.coordinates[0].slice(0, -1);
  return [ring.reduce((s, c) => s + c[0], 0) / ring.length, ring.reduce((s, c) => s + c[1], 0) / ring.length];
};

test.describe("the curbside uses and stops on the map", () => {
  // Finding a street with both rows walks the city page by page, and the map draws in software.
  test.describe.configure({ timeout: 120_000 });

  test("a city without a programme adds no curbside or stop features", async ({ page }) => {
    await page.goto("/map.html");
    await mapReady(page);
    await expect
      .poll(() =>
        page.evaluate(() => {
          const m = (window as any).cityloomMap;
          return !!m.getLayer("curbside-fill") && !!m.getLayer("stops-dot");
        }),
      )
      .toBe(true);
    expect(await features(page, "curbside")).toHaveLength(0);
    expect(await features(page, "stops")).toHaveLength(0);
  });

  test("the uses and stops lie over the streets and under the junction marks, the ticks and the draft", async ({
    page,
  }) => {
    await page.goto("/map.html");
    await mapReady(page);
    await expect
      .poll(() =>
        page.evaluate(() => {
          const m = (window as any).cityloomMap;
          return !!m.getLayer("curbside-fill") && !!m.getLayer("stops-dot") && !!m.getLayer("zone-ticks");
        }),
      )
      .toBe(true);
    const ids: string[] = await page.evaluate(() =>
      (window as any).cityloomMap.getStyle().layers.map((l: any) => l.id),
    );
    const at = (id: string) => {
      const i = ids.indexOf(id);
      expect(i, id).toBeGreaterThanOrEqual(0);
      return i;
    };
    expect(at("places-conflict")).toBeLessThan(at("curbside-casing"));
    expect(at("curbside-line")).toBeLessThan(at("stops-platform"));
    expect(at("stops-dot")).toBeLessThan(at("places-junction"));
    expect(at("places-junction")).toBeLessThan(at("zone-ticks-casing"));
  });

  test("a use added on the street page is a polygon beside its street on the map", async ({ page }) => {
    const uid = await openProgrammeStreet(page, 30);
    await addPatio(page);
    await backToMap(page);
    await expect.poll(async () => (await features(page, "curbside")).length, { timeout: 30_000 }).toBe(1);
    const [use] = await features(page, "curbside");
    expect(use.type).toBe("Polygon");
    expect(use.properties).toMatchObject({ hot: `s-${uid}`, use: "patio", side: "right" });
    const { metres, sign } = await placeBy(page, `s-${uid}`, centroidOf(use));
    expect(metres, "beside the street's line").toBeLessThan(12);
    expect(metres, "not on it").toBeGreaterThan(0.5);
    expect(sign, "on the street's right").toBe(-1);
  });

  test("a stop is a dot and a platform, and its name is a property", async ({ page }) => {
    const uid = await openProgrammeStreet(page, 30);
    await addNamedStop(page, "Mont-Royal");
    await backToMap(page);
    await expect.poll(async () => (await features(page, "stops")).length, { timeout: 30_000 }).toBe(2);
    const stops = await features(page, "stops");
    const dots = stops.filter((f: any) => f.type === "Point");
    expect(dots).toHaveLength(1);
    expect(dots[0].properties).toMatchObject({ part: "dot", name: "Mont-Royal", hot: `s-${uid}`, side: "right" });
    const platforms = stops.filter((f: any) => f.type === "Polygon");
    expect(platforms).toHaveLength(1);
    expect(platforms[0].properties).toMatchObject({ part: "platform", hot: `s-${uid}` });
  });

  test("pressing a use opens its street", async ({ page }) => {
    const uid = await openProgrammeStreet(page, 30);
    await addPatio(page, 10);
    await backToMap(page);
    await patioOnMap(page); // drawn on the map
    // the whole street in the open view (a street partly under the details cannot be opened), as close as it fits
    await page.evaluate((uid) => {
      const map = (window as any).cityloomMap;
      const cs = map
        .getSource("places")
        .serialize()
        .data.features.filter((f: any) => f.properties.hot === `s-${uid}` && f.geometry.type === "LineString")
        .flatMap((f: any) => f.geometry.coordinates);
      const xs = cs.map((c: number[]) => c[0]);
      const ys = cs.map((c: number[]) => c[1]);
      const notes = document.getElementById("notes")!.getBoundingClientRect();
      const right = map.getCanvas().getBoundingClientRect().right - notes.left + 40;
      map.fitBounds(
        [
          [Math.min(...xs), Math.min(...ys)],
          [Math.max(...xs), Math.max(...ys)],
        ],
        { padding: { left: 60, right, top: 140, bottom: 140 }, animate: false },
      );
    }, uid);
    await mapStill(page);
    // the use, drawn under the pointer, with nothing of the page over it
    await expect.poll(() => curbsideSpot(page), { timeout: 30_000 }).not.toBeNull();
    const spot = await curbsideSpot(page);
    await page.mouse.move(spot!.x, spot!.y);
    await page.mouse.click(spot!.x, spot!.y); // shows its street
    await page.locator("#map-open-place").click(); // Open does what a second press does
    await expect(page).toHaveURL(new RegExp(`street\\.html\\?street=${uid}&project=first$`));
  });

  test("a use of a street not wholly in view is muted and a press says so", async ({ page }) => {
    const uid = await openProgrammeStreet(page, 40);
    await addPatio(page, 10);
    await backToMap(page);
    await patioOnMap(page);
    // Put the use at the edge of the open view, on the side its street goes on to, so that the street leaves the view.
    await page.evaluate((id) => {
      const map = (window as any).cityloomMap;
      const use = map
        .getSource("curbside")
        .serialize()
        .data.features.find((f: any) => f.properties.hot === id && f.properties.use === "patio")
        .geometry.coordinates[0].slice(0, -1);
      const [cx, cy] = [
        use.reduce((s: number, c: number[]) => s + c[0], 0) / use.length,
        use.reduce((s: number, c: number[]) => s + c[1], 0) / use.length,
      ];
      const lines = map
        .querySourceFeatures("places")
        .filter((f: any) => f.properties.hot === id && f.geometry.type === "LineString")
        .flatMap((f: any) => f.geometry.coordinates);
      map.jumpTo({ center: [cx, cy], zoom: 18 });
      const here = map.project([cx, cy]);
      // the street's end that is farther from the use
      const far = lines
        .map((c: number[]) => map.project(c))
        .reduce((a: any, b: any) =>
          Math.hypot(b.x - here.x, b.y - here.y) > Math.hypot(a.x - here.x, a.y - here.y) ? b : a,
        );
      const [dx, dy] = [far.x - here.x, far.y - here.y];
      const norm = Math.hypot(dx, dy);
      // The open view: where the canvas shows through the panels, found along its middle row and column.
      const canvas = map.getCanvas();
      const box = canvas.getBoundingClientRect();
      const open = (x: number, y: number) => document.elementFromPoint(box.left + x, box.top + y) === canvas;
      const row = [...Array(Math.floor(box.width / 4)).keys()].map((i) => i * 4).filter((x) => open(x, box.height / 2));
      const col = [...Array(Math.floor(box.height / 4)).keys()].map((i) => i * 4).filter((y) => open(box.width / 2, y));
      const [left, right, top, bottom] = [row[0], row[row.length - 1], col[0], col[col.length - 1]];
      const [mx, my] = [(left + right) / 2, (top + bottom) / 2];
      // the farthest point of the open view along the street's direction, less a margin
      const t = Math.min(
        dx > 0 ? (right - 10 - mx) / (dx / norm) : dx < 0 ? (left + 10 - mx) / (dx / norm) : Infinity,
        dy > 0 ? (bottom - 10 - my) / (dy / norm) : dy < 0 ? (top + 10 - my) / (dy / norm) : Infinity,
      );
      const q = { x: mx + (dx / norm) * t, y: my + (dy / norm) * t };
      map.jumpTo({ center: map.unproject([2 * mx - q.x, 2 * my - q.y]), zoom: 18 });
    }, `s-${uid}`);
    await mapStill(page);
    await expect
      .poll(() =>
        page.evaluate(
          (id) => (window as any).cityloomMap.getFeatureState({ source: "curbside", id }).editable,
          `s-${uid}`,
        ),
      )
      .toBe(false);
    await expect.poll(() => curbsideSpot(page), { timeout: 30_000 }).not.toBeNull();
    const spot = await curbsideSpot(page);
    const here = page.url();
    await page.mouse.move(spot!.x, spot!.y);
    await page.mouse.click(spot!.x, spot!.y);
    await expect(live(page)).toHaveText(
      "Not all of this place is in view. Move the map so all of it shows, then try again.",
    );
    expect(page.url()).toBe(here);
  });

  test("a street with a use says so in its row, in English and in French", async ({ page }) => {
    await openProgrammeStreet(page, 30);
    const name = ((await page.locator("#street-name").textContent()) ?? "").trim();
    await addPatio(page);
    await backToMap(page);
    await page.locator("#search").fill(name);
    const row = page.locator("#search-results .place-row", { hasText: "1 curbside use" });
    await expect(row.first().locator("small")).toHaveText(/ · 1 curbside use$/);
    await page.locator("#account-btn").click();
    await page.locator('[data-lang="fr-CA"]').click();
    await expect(page.locator("html")).toHaveAttribute("lang", "fr-CA");
    await page.locator("#search").fill("");
    await page.locator("#search").fill(name);
    await expect(
      page.locator("#search-results .place-row", { hasText: "1 usage du bord de rue" }).first().locator("small"),
    ).toHaveText(/ · 1 usage du bord de rue$/);
  });
});

/** The patio the map was given, once it is the only one. */
async function patioOnMap(page: Page) {
  await expect
    .poll(async () => (await features(page, "curbside")).filter((f: any) => f.properties.use === "patio").length, {
      timeout: 30_000,
    })
    .toBe(1);
  return (await features(page, "curbside")).find((f: any) => f.properties.use === "patio");
}

/** A spot in page pixels on the canvas where a patio is drawn and nothing of the page covers the canvas. */
const curbsideSpot = (page: Page) =>
  page.evaluate(() => {
    const map = (window as any).cityloomMap;
    const r = map.getCanvas().getBoundingClientRect();
    for (const f of map.queryRenderedFeatures({ layers: ["curbside-fill"] })) {
      if (f.properties.use !== "patio") continue;
      const ring: number[][] = f.geometry.coordinates[0];
      const px = ring.map((c) => map.project(c));
      const spots = [...px, ...px.slice(1).map((p, i) => ({ x: (p.x + px[i].x) / 2, y: (p.y + px[i].y) / 2 }))];
      for (const p of spots) {
        if (p.x < 8 || p.y < 8 || p.x > r.width - 8 || p.y > r.height - 8) continue;
        if (document.elementFromPoint(r.left + p.x, r.top + p.y) !== map.getCanvas()) continue;
        const there = map.queryRenderedFeatures(
          [
            [p.x - 6, p.y - 6],
            [p.x + 6, p.y + 6],
          ],
          {
            layers: [
              "places-junction-hit",
              "places-ground",
              "places-street",
              "stops-dot",
              "stops-platform",
              "curbside-fill",
            ],
          },
        );
        if (
          there.every((g: any) => g.properties.hot === f.properties.hot) &&
          there.some((g: any) => g.layer.id === "curbside-fill")
        )
          return { x: r.left + p.x, y: r.top + p.y };
      }
    }
    return null;
  });

// ---- the Transit layer ------------------------------------------------------------------------------------------

/** The one feature of the Transit layer, once the map was given it. */
async function transitStreet(page: Page) {
  await expect.poll(async () => (await features(page, "transit")).length).toBe(1);
  return (await features(page, "transit"))[0];
}

/** The street `line` in the middle of the view at `zoom`, and where the widest band's colour is beside it: `sides` are
 *  how far from the street's middle, in pixels along `normal` and against it, that colour is drawn, and `centre` is the
 *  colour of the middle pixel itself. MapLibre's own query takes the gap between the two lines for a part of them, so
 *  the drawing itself is read. */
async function bandBeside(page: Page, line: number[][], zoom: number) {
  const at = await page.evaluate(
    async ([line, zoom]) => {
      const map = (window as any).cityloomMap;
      const [a, b] = [line[0], line[line.length - 1]];
      map.jumpTo({ center: [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2], zoom });
      await new Promise((resolve) => map.once("idle", resolve));
      const [p, q] = [map.project(a), map.project(b)];
      const length = Math.hypot(q.x - p.x, q.y - p.y);
      const r = map.getCanvas().getBoundingClientRect();
      return {
        middle: { x: r.left + (p.x + q.x) / 2, y: r.top + (p.y + q.y) / 2 },
        normal: { x: -(q.y - p.y) / length, y: (q.x - p.x) / length },
        pixelsPerMetre: 2 ** zoom / (78_271.517 * Math.cos((a[1] * Math.PI) / 180)),
      };
    },
    [line, zoom] as [number[][], number],
  );
  const half = 60;
  const clip = { x: at.middle.x - half, y: at.middle.y - half, width: 2 * half, height: 2 * half };
  const png = (await page.screenshot({ clip })).toString("base64");
  const read = await page.evaluate(
    async ([png, normal, half]) => {
      const bytes = Uint8Array.from(atob(png), (c) => c.charCodeAt(0));
      const bitmap = await createImageBitmap(new Blob([bytes], { type: "image/png" }));
      const context = new OffscreenCanvas(bitmap.width, bitmap.height).getContext("2d")!;
      context.drawImage(bitmap, 0, 0);
      const colour = (away: number) => {
        const [x, y] = [half + away * normal.x, half + away * normal.y].map(Math.floor);
        return [...context.getImageData(x, y, 1, 1).data.slice(0, 3)].join();
      };
      const sides = [-1, 1].map((side) => [...Array(half).keys()].filter((away) => colour(side * away) === "59,7,100"));
      return { sides, centre: colour(0) };
    },
    [png, at.normal, half] as [string, { x: number; y: number }, number],
  );
  return { ...at, ...read };
}

test.describe("the Transit layer (CLM-142)", () => {
  // The map draws in software, and is opened twice in one of these.
  test.describe.configure({ timeout: 60_000 });

  test.beforeEach(async ({ page }) => {
    await page.route("**/api/transit", (route) => route.fulfill({ json: TRANSIT_ANSWER }));
  });

  test("turned on, it draws a street by its buses per hour, with a legend and a list, and is kept", async ({
    page,
  }) => {
    await page.goto("/map.html");
    await mapReady(page);
    const shown = page.getByRole("checkbox", { name: "Show buses on the map" });
    const period = page.getByRole("combobox", { name: "Time period" });
    await expect(shown).toBeEnabled();
    await expect(shown).not.toBeChecked();
    await expect(page.locator("#map-transit-legend")).toHaveCount(0);
    await expect.poll(() => features(page, "transit")).toHaveLength(0);

    // from the keyboard, and the control keeps the focus as the legend and the list are drawn under it
    await shown.focus();
    await page.keyboard.press("Space");
    expect((await transitStreet(page)).properties.band).toBe("from20");
    await expect(shown).toBeFocused();
    await expect(page.locator("#map-transit-legend li")).toHaveText([
      "Under 5",
      "5 to under 10",
      "10 to under 20",
      "20 and over",
      "Frequency unknown",
    ]);
    await expect(page.locator("#map-transit-list h4")).toHaveText(["20 and over"]);

    await period.focus();
    await period.selectOption({ label: "Weekdays, 9 a.m. to 3 p.m." });
    await expect.poll(async () => (await transitStreet(page)).properties.band).toBe("under5");
    await expect(period).toBeFocused();
    await expect(page.locator("#map-transit-list h4")).toHaveText(["Under 5"]);

    await page.reload();
    await mapReady(page);
    await expect(shown).toBeChecked();
    await expect(period).toHaveValue("1");
    const { band, hot } = (await transitStreet(page)).properties;
    expect(band).toBe("under5");

    await page.locator("#map-transit-list").getByRole("button").click();
    await expect(page.locator("#map-path-current")).toBeFocused();
    await expect(page.locator("#map-open-place")).toHaveAttribute(
      "href",
      new RegExp(`street\\.html\\?street=${hot.slice(2)}&`),
    );
    await expect(page.getByRole("heading", { name: "Bus routes" })).toBeVisible();
    await expect(page.locator("#map-place")).toContainText("Weekdays, 9 a.m. to 3 p.m.");
    await expect(page.locator(".map-place-transit-total")).toHaveText("All routes 2.0 buses per hour");
    await expect(page.locator(".map-place-transit li")).toHaveText(
      /^24\s*2\.0 buses per hour\s*Test Transit, data fetched on December 1, 2026$/,
    );
  });

  test("turned on, it is shown on every page of the rail, in the period chosen", async ({ page }) => {
    await page.goto("/map.html");
    await mapReady(page);
    await page.locator("#map-transit-on").check();
    await page.locator("#map-transit-period").selectOption("1");
    for (const [category, file] of [
      ["transit", "transit.html"],
      ["cycling", "cycling.html"],
    ]) {
      await page.locator(`nav.category-rail a[data-category="${category}"]`).click();
      await expect(page).toHaveURL(new RegExp(`/${file.replace(".", "\\.")}\\?`));
      await mapReady(page);
      await expect(page.locator("#map-transit-on")).toBeChecked();
      await expect(page.locator("#map-transit-period")).toHaveValue("1");
      expect((await transitStreet(page)).properties.band).toBe("under5");
      await expect(page.locator("#map-transit-legend")).toBeVisible();
      await page.locator("#map-transit-list").getByRole("button").click();
      await expect(page.locator(".map-place-transit li")).toHaveCount(1);
    }
  });

  test("left on, it appears when the timetable comes, over the calming and under the uses and the junction marks", async ({
    page,
  }) => {
    let answer = () => {};
    const asked = new Promise<void>((resolve) => (answer = resolve));
    await page.route("**/api/transit", async (route) => {
      await asked;
      await route.fulfill({ json: TRANSIT_ANSWER });
    });
    await page.addInitScript(() => localStorage.setItem("cityloom-map-transit", '{"on":true,"period":0}'));
    await page.goto("/map.html");
    await mapReady(page);
    await expect(page.locator("#map-transit-on")).toHaveCount(0);
    await page.locator("#map-go-areas").focus();
    answer();
    await transitStreet(page);
    await expect(page.locator("#map-transit-on")).toBeChecked();
    await expect(page.locator("#map-go-areas")).toBeFocused();

    const ids: string[] = await page.evaluate(() =>
      (window as any).cityloomMap.getStyle().layers.map((l: any) => l.id),
    );
    const places = (prefix: string) => {
      const found = ids.flatMap((id, i) => (id.startsWith(prefix) ? [i] : []));
      expect(found.length, prefix).toBeGreaterThan(0);
      return found;
    };
    const [first, last] = [Math.min(...places("transit-")), Math.max(...places("transit-"))];
    expect(Math.max(...places("calming-"))).toBeLessThan(first);
    expect(Math.max(...places("places-conflict"))).toBeLessThan(first);
    expect(last).toBeLessThan(Math.min(...places("curbside-casing")));
    expect(last).toBeLessThan(Math.min(...places("stops-platform")));
    const junction = ids.indexOf("places-junction");
    expect(junction, "places-junction").toBeGreaterThanOrEqual(0);
    expect(last).toBeLessThan(junction);
    expect(last).toBeLessThan(Math.min(...places("places-selected")));
  });

  test("the widest band runs beside its street and leaves the street's middle clear, far out and close", async ({
    page,
  }) => {
    await page.addInitScript(() => localStorage.setItem("cityloom-map-transit", '{"on":true,"period":0}'));
    await page.goto("/map.html");
    await mapReady(page);
    const street = await transitStreet(page);
    for (const zoom of [14, 17]) {
      const { sides, centre, pixelsPerMetre } = await bandBeside(page, street.coordinates, zoom);
      expect(centre, `zoom ${zoom}: the transit casing covers the street`).not.toBe("255,255,255");
      for (const drawn of sides) {
        expect(drawn.length, `zoom ${zoom}`).toBeGreaterThanOrEqual(5);
        expect(drawn[0], `zoom ${zoom}`).toBeGreaterThan((street.properties.width_m / 2) * pixelsPerMetre);
        expect(drawn[0], `zoom ${zoom}`).toBeGreaterThan(1);
      }
    }
  });

  // each side on a map of its own: a press moves the view to the street it opens
  for (const [side, sign] of [-1, 1].entries()) {
    test(`a press on the band ${side ? "after" : "before"} its street, past the reach of the street's own line, goes to the street`, async ({
      page,
    }) => {
      await page.addInitScript(() => localStorage.setItem("cityloom-map-transit", '{"on":true,"period":0}'));
      await page.goto("/map.html");
      await mapReady(page);
      const street = await transitStreet(page);
      const { hot } = street.properties;
      const { sides, middle, normal } = await bandBeside(page, street.coordinates, 17);
      const away = sign * sides[side][sides[side].length - 1];
      const spot = { x: middle.x + away * normal.x, y: middle.y + away * normal.y };
      // the spot is the band's alone: the map, and nothing a press reaches the street by
      const others = await page.evaluate(({ x, y }) => {
        const map = (window as any).cityloomMap;
        if (document.elementFromPoint(x, y) !== map.getCanvas()) return "covered";
        const r = map.getCanvas().getBoundingClientRect();
        const [px, py] = [x - r.left, y - r.top];
        const near = [
          [px - 6, py - 6],
          [px + 6, py + 6],
        ];
        const layers = ["places-junction-hit", "places-ground", "places-street"];
        return map.queryRenderedFeatures(near, { layers }).length;
      }, spot);
      expect(others).toBe(0);
      await expect(page.locator("#map-open-place")).toHaveCount(0);

      await page.mouse.move(spot.x, spot.y);
      await expect(page.locator("#map-canvas canvas")).toHaveCSS("cursor", "pointer");
      await page.mouse.click(spot.x, spot.y);
      await expect(page.locator("#map-open-place")).toHaveAttribute(
        "href",
        new RegExp(`street\\.html\\?street=${hot.slice(2)}&`),
      );
    });
  }

  for (const scheme of ["light", "dark"] as const) {
    test(`its controls, legend, list and a street's routes have no axe violations in ${scheme}`, async ({ page }) => {
      await page.emulateMedia({ colorScheme: scheme });
      await page.goto("/map.html");
      await mapReady(page);
      await page.locator("#map-transit-on").check();
      const scan = async (part: string) => {
        await expect(page.locator(part)).toBeVisible();
        const found = await new AxeBuilder({ page })
          .include(part)
          .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"])
          .analyze();
        expect(
          found.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`),
          part,
        ).toEqual([]);
      };
      await expect(page.locator("#map-transit-list").getByRole("button")).toBeVisible();
      await scan(".map-transit-layer");
      await page.locator("#map-transit-list").getByRole("button").click();
      await expect(page.locator(".map-place-transit li")).toHaveCount(1);
      await scan("#map-place");
    });
  }
});
