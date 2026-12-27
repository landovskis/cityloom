import { readFileSync } from "node:fs";

import AxeBuilder from "@axe-core/playwright";
import type { Browser, Locator, Page, Route } from "@playwright/test";

import {
  noTimetables,
  PLATEAU_TILE,
  createProject,
  expect,
  forgive,
  live,
  openStreet,
  placesOnMap,
  serveWorld,
  test,
} from "./fixtures";

// The home page is the list of the person's projects: made, opened, renamed and deleted there. The work kept from
// before projects becomes the first project. Every test's own context already has that first project (fixtures.ts);
// the tests that need a browser with no project, or with the old work only, make their own.

/** A browser that has never seen CityLoom's projects: its storage starts with `seed` only (once, not on every load),
 *  in `lang`. Its page serves the Plateau's tile and fails the test on an error, as the fixtures' own page does. */
async function freshBrowser(browser: Browser, baseURL: string, seed: Record<string, string> = {}, lang = "en") {
  const context = await browser.newContext({ baseURL, locale: "en-CA", viewport: { width: 1440, height: 900 } });
  await context.addInitScript(
    ({ seed, lang }) => {
      try {
        if (sessionStorage.getItem("seeded") === null) {
          sessionStorage.setItem("seeded", "1");
          localStorage.setItem("cityloom-lang", lang);
          for (const [key, value] of Object.entries(seed)) localStorage.setItem(key, value);
        }
      } catch {
        // storage is blocked: nothing to seed
      }
    },
    { seed, lang },
  );
  const page = await context.newPage();
  const errors: string[] = [];
  page.on("pageerror", (e) => errors.push(e.message));
  page.on("console", (m) => {
    if (m.type() !== "error" || noTimetables(m)) return;
    if (/^\/api\/(me|providers|work)$/.test(new URL(m.location().url || "http://x/").pathname)) return;
    errors.push(m.text());
  });
  await serveWorld(page);
  return { context, page, errors };
}

const rows = (page: Page) => page.locator("li.record");

const placeField = (page: Page) => page.getByRole("combobox", { name: "Town or city" });

/** The Plateau's tile, its frame moved so that what surrounds Montréal's starting place surrounds `at`. */
function plateauTileAt(at: { lat: number; lon: number }) {
  const tile = JSON.parse(readFileSync(PLATEAU_TILE, "utf8"));
  const [north, east] = [at.lat - 45.5261, at.lon - -73.5978];
  for (const side of ["south", "north"]) tile.frame[side] += north;
  for (const side of ["west", "east"]) tile.frame[side] += east;
  return tile;
}

/** The list is drawn once the page's module has run. */
const listed = (page: Page) => expect(page.locator("#projects-heading")).toBeVisible();

test.describe("the list of projects", () => {
  test(
    "starts empty, makes a project, keeps it over a reload and opens its map",
    { tag: "@smoke" },
    async ({ browser, baseURL }) => {
      const { context, page, errors } = await freshBrowser(browser, baseURL!);
      await page.goto("/");
      await listed(page);
      await expect(page.locator("h1")).toHaveText("Your projects");
      await expect(page.locator(".empty-state")).toHaveText(
        "You have no projects yet. Name your first one below to start.",
      );
      await expect(rows(page)).toHaveCount(0);
      // An empty name is refused, and the field says why.
      await page.getByRole("button", { name: "Create project" }).click();
      await expect(page.locator("#project-name-error")).toHaveText("Give the project a name.");
      await expect(page.locator("#project-name")).toHaveAttribute("aria-invalid", "true");
      await expect(page.locator("#project-name")).toBeFocused();

      // A name alone is not enough: the town or city is chosen too.
      await page.getByLabel("Project name").fill("Plateau study");
      await page.keyboard.press("Enter");
      await expect(page.locator("#project-place-error")).toHaveText("Choose a place from the list.");
      await expect(placeField(page)).toBeFocused();
      await expect(rows(page)).toHaveCount(0);
      // Before anything is typed the pre-built cities are offered: the first, Montréal.
      await page.keyboard.press("ArrowDown");
      await page.keyboard.press("Enter");
      await expect(placeField(page)).toHaveValue("Montréal");
      await page.keyboard.press("Enter");
      await expect(rows(page)).toHaveCount(1);
      await expect(page.locator(".empty-state")).toHaveCount(0);
      await expect(page.locator("#project-name")).toHaveValue("");
      await expect(live(page)).toHaveText("Project Plateau study created.");
      const row = page.getByRole("listitem", { name: "Plateau study Montréal" });
      await expect(row).toBeVisible();
      await expect(row.locator(".project-changed")).toHaveText(/^Changed [A-Z][a-z]+ \d{1,2}, \d{4}$/);

      await page.reload();
      await listed(page);
      await expect(rows(page)).toHaveCount(1);
      await expect(page.getByRole("link", { name: "Plateau study", exact: true })).toBeVisible();

      await page.getByRole("link", { name: "Plateau study", exact: true }).click();
      await expect(page).toHaveURL(/\/map\.html\?project=p-[0-9a-f]{12}$/);
      const id = new URL(page.url()).searchParams.get("project");
      expect(await page.evaluate(() => localStorage.getItem("cityloom-project"))).toBe(id);
      expect(errors).toEqual([]);
      await context.close();
    },
  );

  test("a project is made in the city chosen, which its row shows and nothing changes", async ({ page }) => {
    const id = await createProject(page, "Mile End study", "Montréal");
    const row = page.getByRole("listitem", { name: "Mile End study Montréal" });
    await expect(row).toBeVisible();
    await expect(row.locator(".record__detail")).toContainText("Town or city Montréal");
    // Nothing in the row, nor in its rename form, chooses a place: it is fixed.
    await page.getByRole("button", { name: "Rename Mile End study" }).click();
    await expect(row.locator("select, input:not(#project-rename-field)")).toHaveCount(0);
    await expect(page.getByRole("combobox", { name: "Town or city" })).toHaveCount(1);
    await page.keyboard.press("Escape");

    // Its map opens on Montréal's starting place, from the metro tiles.
    await page.getByRole("link", { name: "Mile End study", exact: true }).click();
    await expect(page).toHaveURL(/\/map\.html\?project=p-[0-9a-f]{12}$/);
    await expect(page.locator("#title-block")).toContainText("Plateau Mont-Royal");
    const area = await page.evaluate(
      (id) =>
        JSON.parse(localStorage.getItem("cityloom-projects")!).projects.find((p: { id: string }) => p.id === id).area,
      id,
    );
    expect(area).toBe("area=45.5261,-73.5978&name=Plateau%20Mont-Royal%2C%20Montr%C3%A9al");
  });

  test("a project made in Toronto opens its map on Toronto's own tiles", async ({ page }) => {
    const start = { lat: 43.6547, lon: -79.4005 };
    const tile = plateauTileAt(start);
    await page.route("**/data/metro-toronto/index.json", (route) =>
      route.fulfill({
        json: { lon0: start.lon - 0.01, lat0: start.lat - 0.01, dlon: 0.025, dlat: 0.018, tiles: ["0_0"] },
      }),
    );
    await page.route("**/data/metro-toronto/0_0.json", (route) => route.fulfill({ json: tile }));
    const asked: string[] = [];
    page.on("request", (r) => {
      const path = new URL(r.url()).pathname;
      // the list of places is the form's own, the same whichever city is chosen
      if (path.startsWith("/data/") && path !== "/data/places.json") asked.push(path);
    });

    await createProject(page, "Kensington study", "Toronto");
    const row = page.getByRole("listitem", { name: "Kensington study Toronto" });
    await expect(row.locator(".record__detail")).toContainText("Town or city Toronto");
    await page.getByRole("link", { name: "Kensington study", exact: true }).click();
    await expect(page.locator("#title-block")).toContainText("Kensington Market");
    expect((await placesOnMap(page)).streets.length).toBeGreaterThan(0);
    // Every page preloads Montréal's index, before it knows its project's city; nothing else of Montréal is fetched.
    const others = asked.filter((path) => path !== "/data/metro/index.json");
    expect(new Set(others)).toEqual(new Set(["/data/metro-toronto/index.json", "/data/metro-toronto/0_0.json"]));
  });

  test("renames a project and deletes one only once asked, and says so", async ({ page }) => {
    await page.goto("/");
    await listed(page);
    await createProject(page, "Verdun");
    await expect(rows(page)).toHaveCount(2);

    await page.getByRole("button", { name: "Rename Verdun" }).click();
    const field = page.locator("#project-rename-field");
    await expect(field).toBeFocused();
    await expect(field).toHaveValue("Verdun");
    await field.fill("Verdun south");
    await field.press("Enter");
    await expect(page.getByRole("link", { name: "Verdun south", exact: true })).toBeVisible();
    await expect(page.getByRole("button", { name: "Rename Verdun south" })).toBeFocused();

    await page.getByRole("button", { name: "Delete Verdun south" }).click();
    await expect(page.locator("#project-delete-question")).toHaveText(
      "Delete Verdun south and everything in it? This cannot be undone.",
    );
    await expect(page.locator("#project-delete-safe")).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(page.locator("#project-delete-question")).toHaveCount(0);
    await expect(page.getByRole("button", { name: "Delete Verdun south" })).toBeFocused();
    await expect(rows(page)).toHaveCount(2);

    await page.getByRole("button", { name: "Delete Verdun south" }).click();
    await page.getByRole("button", { name: "Delete the project" }).click();
    await expect(rows(page)).toHaveCount(1);
    await expect(live(page)).toHaveText("Project Verdun south deleted.");
    await expect(page.locator("#projects-heading")).toBeFocused();
    await page.reload();
    await listed(page);
    await expect(rows(page)).toHaveCount(1);
    await expect(page.getByRole("link", { name: "First project", exact: true })).toBeVisible();
  });

  test("makes the work kept from before projects the first project", async ({ page, browser, baseURL }) => {
    // Real work: an edit made on a street of the first project, as an older CityLoom kept it, under the bare key.
    await openStreet(page);
    await page.locator("#wrap").focus();
    await page.keyboard.press("ArrowRight");
    await page.keyboard.press("+");
    await expect(live(page)).toContainText("Resize");
    await expect.poll(() => page.evaluate(() => localStorage.getItem("cityloom-edits@first"))).not.toBeNull();
    const edits = (await page.evaluate(() => localStorage.getItem("cityloom-edits@first")))!;

    const { context, page: legacy, errors } = await freshBrowser(browser, baseURL!, { "cityloom-edits": edits });
    await legacy.goto("/");
    await listed(legacy);
    await expect(rows(legacy)).toHaveCount(1);
    await expect(legacy.getByRole("link", { name: "First project", exact: true })).toHaveAttribute(
      "href",
      "map.html?project=first",
    );
    const kept = await legacy.evaluate(() => ({
      old: localStorage.getItem("cityloom-edits"),
      moved: localStorage.getItem("cityloom-edits@first"),
      last: localStorage.getItem("cityloom-project"),
    }));
    expect(kept).toEqual({ old: "", moved: edits, last: "first" });
    // The pages open it as they opened the old work.
    await legacy.goto("/map.html");
    await expect(legacy).toHaveURL(/\/map\.html$/);
    await expect(legacy.locator("#changes")).not.toBeEmpty();
    expect(errors).toEqual([]);
    await context.close();
  });

  test("a page sent back from a project that is gone says so", async ({ page }) => {
    await page.goto("/map.html?project=zzz");
    await expect(page).toHaveURL(/\/index\.html\?missing=1$/);
    const notice = page.locator("#project-notice");
    await expect(notice).toHaveAttribute("role", "status");
    await expect(notice).toHaveText("That project is no longer here.");
    await expect(rows(page)).toHaveCount(1);
    // The same status follows the language, and goes once the person does something.
    const node = await notice.elementHandle();
    await page.locator("#account-btn").click();
    await page.locator('[data-lang="fr-CA"]').click();
    await expect(notice).toHaveText("Ce projet n’est plus ici.");
    expect(await node!.evaluate((el) => el.isConnected)).toBe(true);
    await page.getByLabel("Nom du projet").fill("Verdun");
    await page.keyboard.press("Enter");
    await expect(notice).toBeHidden();
  });

  test("a name that is refused is said, also when it was sent with Enter", async ({ page }) => {
    await page.goto("/");
    await listed(page);
    await page.getByLabel("Project name").focus();
    await page.keyboard.press("Enter");
    await expect(live(page)).toHaveText("Give the project a name.");
    await expect(page.getByLabel("Project name")).toHaveAttribute("aria-describedby", "project-name-error");
  });

  test("the rename form says which project it renames", async ({ page }) => {
    await page.goto("/");
    await listed(page);
    await page.getByRole("button", { name: "Rename First project" }).click();
    await expect(page.getByRole("form", { name: "Rename First project" })).toBeVisible();
  });

  test("is in French for a French reader, the first project too", async ({ browser, baseURL }) => {
    const { context, page, errors } = await freshBrowser(
      browser,
      baseURL!,
      { "cityloom-edits": '{"version":5,"streets":{},"junctions":{}}' },
      "fr-CA",
    );
    await page.goto("/index.html?missing=1");
    await listed(page);
    await expect(page.locator("html")).toHaveAttribute("lang", "fr-CA");
    await expect(page.locator("h1")).toHaveText("Vos projets");
    // Sent here by a bookmark from before projects: its work is the first project now, so nothing is gone.
    await expect(page.locator("#project-notice")).toBeHidden();
    await expect(page.getByRole("link", { name: "Premier projet", exact: true })).toBeVisible();
    await expect(page.getByRole("button", { name: "Renommer Premier projet" })).toBeVisible();
    await page.getByLabel("Nom du projet").fill("Mile End");
    await page.getByRole("combobox", { name: "Ville ou village" }).fill("Montréal");
    await page.getByRole("option", { name: "Montréal", exact: true }).click();
    await page.getByRole("button", { name: "Créer le projet" }).click();
    await expect(rows(page)).toHaveCount(2);
    await expect(page.locator(".record", { hasText: "Mile End" }).locator(".project-changed")).toHaveText(
      /^Modifié le (1er|\d{1,2}) [a-zéû]+ \d{4}$/,
    );
    await expect(page).toHaveTitle("Projets CityLoom");
    // The switch is followed without a reload.
    await page.locator("#account-btn").click();
    await page.locator('[data-lang="en"]').click();
    await expect(page.locator("h1")).toHaveText("Your projects");
    await expect(page.getByRole("button", { name: "Rename Mile End" })).toBeVisible();
    expect(errors).toEqual([]);
    await context.close();
  });

  test("the first stop is a skip link to the list, and the list's own controls follow its heading", async ({
    page,
  }) => {
    await page.goto("/");
    await listed(page);
    const skip = page.locator(".skip-link");
    await expect(skip).toHaveText("Skip to your projects");
    await page.keyboard.press("Tab");
    await expect(skip).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(page.locator("#projects-heading")).toBeFocused();
    // Then the list's own controls: the first project, then its buttons.
    await page.keyboard.press("Tab");
    await expect(page.getByRole("link", { name: "First project", exact: true })).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(page.getByRole("link", { name: "Timeline of First project" })).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(page.getByRole("link", { name: "Share First project" })).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(page.getByRole("button", { name: "Rename First project" })).toBeFocused();
  });

  test("every control has a name, every field a label, and each id is the page's only one", async ({ page }) => {
    await page.goto("/");
    await listed(page);
    await page.getByRole("button", { name: "Rename First project" }).click();
    const problems = await page.evaluate(() => {
      const out: string[] = [];
      const ids = new Map<string, number>();
      for (const el of document.querySelectorAll("[id]")) ids.set(el.id, (ids.get(el.id) ?? 0) + 1);
      for (const [id, n] of ids) if (n > 1) out.push(`#${id} ×${n}`);
      for (const el of document.querySelectorAll("#projects-slot input, #projects-slot select")) {
        const input = el as HTMLInputElement | HTMLSelectElement;
        if (!input.labels || input.labels.length === 0) out.push(`input #${input.id} has no label`);
      }
      for (const el of document.querySelectorAll("#projects-slot button, #projects-slot a")) {
        const name = (el.getAttribute("aria-label") ?? el.textContent ?? "").trim();
        if (!name) out.push(`${el.tagName} with no name`);
      }
      for (const el of document.querySelectorAll("[aria-labelledby], [aria-describedby]")) {
        for (const ref of `${el.getAttribute("aria-labelledby") ?? ""} ${el.getAttribute("aria-describedby") ?? ""}`
          .split(/\s+/)
          .filter(Boolean))
          if (!document.getElementById(ref)) out.push(`${el.tagName} refers to #${ref}, which is not there`);
      }
      return out;
    });
    expect(problems).toEqual([]);
  });

  test("fits a phone without scrolling sideways", async ({ page }) => {
    await page.setViewportSize({ width: 320, height: 640 });
    await page.goto("/");
    await listed(page);
    await page.getByRole("button", { name: "Delete First project" }).click();
    const overflow = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
    expect(overflow).toBeLessThanOrEqual(0);
  });
});

// A project in a town of the server's list: its streets are asked of `/api/area`, and the person sees the wait in its
// row. The list and the streets are stubbed; the town is Bedford, near Halifax, far from every pre-built city.
test.describe("a project in any town", () => {
  const BEDFORD = { lat: 44.7311, lon: -63.6556 };
  const DATE = "2026-04-23";
  const NEWER = "2026-10-01";
  const IMPORTER = /IMPORTER_VERSION: u32 = (\d+);/.exec(
    readFileSync(new URL("../../../crates/streets/cityloom_streetsmodel/src/importer.rs", import.meta.url), "utf8"),
  )![1];

  /** Serves the list of places, and holds each request of streets until the test answers it. */
  async function town(page: Page) {
    await page.route("**/data/places.json", (route) =>
      route.fulfill({
        json: {
          data: DATE,
          places: [
            { name: "Bedford", kind: "city", province: "NS", ...BEDFORD },
            { name: "Bedford South", kind: "village", province: "NS", lat: 44.75, lon: -63.69, near: "Bedford" },
          ],
        },
      }),
    );
    const held: Route[] = [];
    await page.route("**/api/area", (route) => {
      held.push(route);
    });
    return {
      /** The oldest request of streets not yet answered, once there is one. */
      async request() {
        await expect.poll(() => held.length).toBeGreaterThan(0);
        return held.shift()!;
      },
      unanswered: () => held.length,
    };
  }

  const streets = (route: Route, date = DATE) =>
    route.fulfill({ headers: { "area-checksum": `${date}+i${IMPORTER}` }, json: plateauTileAt(BEDFORD) });

  /** By the keyboard, from the name field: names the project, chooses Bedford and creates it. */
  async function createByKeyboard(page: Page, name: string) {
    await page.getByLabel("Project name").focus();
    await page.keyboard.type(name);
    await page.keyboard.press("Tab");
    await expect(placeField(page)).toBeFocused();
    await page.keyboard.type("bedf");
    await expect(page.getByRole("option")).toHaveCount(2);
    await page.keyboard.press("ArrowDown");
    await page.keyboard.press("Enter");
    await expect(placeField(page)).toHaveValue("Bedford");
    await expect(rows(page)).toHaveCount(1);
    await page.keyboard.press("Enter");
  }

  const rowOf = (page: Page, name: string) => page.getByRole("listitem", { name: `${name} Bedford` });
  const statusOf = (row: Locator) => row.getByRole("status");
  const GETTING = "Getting the streets… You can leave this page.";

  test("by the keyboard alone: choose it, wait, and its map opens on its streets", async ({ page }) => {
    const server = await town(page);
    const metro: string[] = [];
    page.on("request", (r) => {
      const path = new URL(r.url()).pathname;
      if (path.startsWith("/data/metro")) metro.push(path);
    });
    await page.goto("/");
    await listed(page);
    await createByKeyboard(page, "Fleuve");
    const row = rowOf(page, "Fleuve");
    await expect(statusOf(row)).toHaveText(GETTING);
    await expect(live(page)).toHaveText("Project Fleuve created.");
    const status = await statusOf(row).elementHandle();
    const request = await server.request();
    expect(request.request().postDataJSON()).toEqual({ lat: BEDFORD.lat, lon: BEDFORD.lon, data: DATE });
    await streets(request);
    await expect(live(page)).toHaveText("The map of Fleuve is ready.");
    await expect(statusOf(row)).toHaveText("");
    expect(await status!.evaluate((el) => el.isConnected), "one status node for the row's life").toBe(true);

    await page.getByRole("link", { name: "Fleuve", exact: true }).focus();
    await page.keyboard.press("Enter");
    await expect(page).toHaveURL(/\/map\.html\?project=p-[0-9a-f]{12}$/);
    await expect(page.locator("#title-block")).toContainText("Bedford");
    expect((await placesOnMap(page)).streets.length).toBeGreaterThan(0);
    expect(server.unanswered(), "the streets are kept: not asked again").toBe(0);
    // Every page preloads Montréal's index, before it knows its project's place; no tile is fetched.
    expect(metro.filter((path) => path !== "/data/metro/index.json")).toEqual([]);
  });

  test("a refusal says why in the row, and Try again asks again", async ({ page, errors }) => {
    const server = await town(page);
    await page.goto("/");
    await listed(page);
    await createByKeyboard(page, "Fleuve");
    const row = rowOf(page, "Fleuve");
    await (await server.request()).fulfill({ status: 503, json: { error: "busy" } });
    const busy = "Many towns are being fetched right now. Try again in a moment.";
    await expect(row.locator(".project-error")).toHaveText(busy);
    await expect(live(page)).toHaveText(`Fleuve: ${busy}`);
    await expect(statusOf(row)).toHaveText("");

    await row.getByRole("button", { name: "Try again Fleuve" }).focus();
    await page.keyboard.press("Enter");
    await expect(page.getByRole("link", { name: "Fleuve", exact: true })).toBeFocused();
    await expect(statusOf(row)).toHaveText(GETTING);
    await expect(row.getByRole("button", { name: "Try again Fleuve" })).toHaveCount(0);
    await streets(await server.request());
    await expect(live(page)).toHaveText("The map of Fleuve is ready.");
    await expect(row.locator(".project-error")).toHaveCount(0);
    forgive(errors, /503/);
  });

  test("leaving during the wait, and coming back, asks again and finishes", async ({ page }) => {
    const server = await town(page);
    await page.goto("/");
    await listed(page);
    await createByKeyboard(page, "Fleuve");
    await expect(statusOf(rowOf(page, "Fleuve"))).toHaveText(GETTING);
    await server.request();
    await page.goto("/about.html");
    await page.goto("/");
    await listed(page);
    await expect(statusOf(rowOf(page, "Fleuve"))).toHaveText(GETTING);
    await streets(await server.request());
    await expect(statusOf(rowOf(page, "Fleuve"))).toHaveText("");
    await expect(live(page)).toHaveText("The map of Fleuve is ready.");
  });

  test("data gone meanwhile offers the current streets, and takes their date", async ({ page, errors }) => {
    const server = await town(page);
    await page.goto("/");
    await listed(page);
    await createByKeyboard(page, "Fleuve");
    const row = rowOf(page, "Fleuve");
    await (await server.request()).fulfill({ status: 410, json: { error: "data-gone", current: NEWER } });
    await expect(row.locator(".project-error")).toHaveText(
      "The map data was updated before this project's streets were fetched.",
    );
    await row.getByRole("button", { name: "Use the current streets Fleuve" }).focus();
    await page.keyboard.press("Enter");
    await expect(page.getByRole("link", { name: "Fleuve", exact: true })).toBeFocused();
    await expect(statusOf(row)).toHaveText(GETTING);
    const again = await server.request();
    expect(again.request().postDataJSON().data).toBe(NEWER);
    await streets(again, NEWER);
    await expect(live(page)).toHaveText("The map of Fleuve is ready.");
    forgive(errors, /410/);
  });

  test("two dates of one place are kept apart: each project shows its own streets", async ({ page }) => {
    const names: Record<string, string> = { [DATE]: "Rue du Printemps", [NEWER]: "Rue de l’Automne" };
    let listedDate = DATE;
    await page.route("**/data/places.json", (route) =>
      route.fulfill({
        json: { data: listedDate, places: [{ name: "Bedford", kind: "city", province: "NS", ...BEDFORD }] },
      }),
    );
    const asked: string[] = [];
    await page.route("**/api/area", (route) => {
      const { data } = route.request().postDataJSON();
      asked.push(data);
      const tile = plateauTileAt(BEDFORD);
      // every road of the answer for a date is named after it
      for (const road of Object.values<{ name: string }>(tile.network.roads)) road.name = names[data];
      return route.fulfill({ headers: { "area-checksum": `${data}+i${IMPORTER}` }, json: tile });
    });
    const projects: [string, string][] = [];
    for (const [name, date] of [
      ["Spring", DATE],
      ["Autumn", NEWER],
    ]) {
      listedDate = date;
      projects.push([await createProject(page, name, "Bedford"), names[date]]);
      await expect(live(page)).toHaveText(`The map of ${name} is ready.`);
    }

    /** The street names the places found on the map are called by (the junctions, then the streets). */
    const streetNames = async () => {
      await placesOnMap(page);
      await page.locator("#search").fill("Rue");
      const found = page.locator("#search-results a.place-row b");
      await expect(found.first()).toBeVisible();
      return [...new Set((await found.allTextContents()).map((name) => name.replace(/ junction$/, "")))];
    };
    for (const [id, street] of projects) {
      await page.goto(`/map.html?project=${id}`);
      expect(await streetNames()).toEqual([street]);
    }
    for (const [id, street] of projects) {
      await page.goto(`/map.html?project=${id}`);
      await page.reload();
      expect(await streetNames()).toEqual([street]);
    }
    expect(asked, "each date asked once: what is kept stands").toEqual([DATE, NEWER]);
  });

  test("the map of a project from another device says why it has no streets, and the list offers them", async ({
    browser,
    baseURL,
  }) => {
    // A dated project this browser never made, as a sync brings it: its row was never waiting here.
    const project = {
      id: "p9",
      name: "Elsewhere",
      area: `area=${BEDFORD.lat},${BEDFORD.lon}&name=Bedford&data=${DATE}`,
      created_at: "2026-05-01T00:00:00.000Z",
    };
    const seed = { "cityloom-projects": JSON.stringify({ version: 1, projects: [project] }) };
    const { context, page, errors } = await freshBrowser(browser, baseURL!, seed);
    await page.route("**/api/area", (route) =>
      route.fulfill({ status: 410, json: { error: "data-gone", current: NEWER } }),
    );
    await page.goto("/map.html?project=p9");
    const why =
      "The streets of Bedford as they were when this project was made are no longer available. Open Projects to use the current ones.";
    const note = page.locator(".map-canvas-note");
    await expect(note).toHaveText(why);
    await expect(note).toBeVisible();
    // The page's load has said it: the note is not a second live region.
    await expect(live(page)).toHaveText(why);
    await expect(note).not.toHaveAttribute("role");

    await page.getByRole("link", { name: "Projects", exact: true }).click();
    await expect(page.getByRole("button", { name: "Use the current streets Elsewhere" })).toBeVisible();
    forgive(errors, /410/);
    expect(errors).toEqual([]);
    await context.close();
  });

  test("a row notices the streets another tab got", async ({ page, context, errors }) => {
    const server = await town(page);
    await page.goto("/");
    await listed(page);
    await createByKeyboard(page, "Fleuve");
    const row = rowOf(page, "Fleuve");
    await (await server.request()).fulfill({ status: 503, json: { error: "busy" } });
    await expect(row.getByRole("button", { name: "Try again Fleuve" })).toBeVisible();

    // The project's map, in another tab, asks for the streets and keeps them.
    const map = await row.getByRole("link", { name: "Fleuve", exact: true }).getAttribute("href");
    const other = await context.newPage();
    const theirs = await town(other);
    await other.goto(`/${map}`);
    await streets(await theirs.request());

    await expect(row.getByRole("button", { name: "Try again Fleuve" })).toHaveCount(0);
    await expect(row.locator(".project-error")).toHaveCount(0);
    expect(server.unanswered(), "not asked for again here").toBe(0);
    forgive(errors, /503/);
  });

  test("restored by the Back button, the list is read again and what waits is got", async ({ page }) => {
    const server = await town(page);
    await page.goto("/");
    await listed(page);
    await createByKeyboard(page, "Fleuve");
    await streets(await server.request());
    await expect(live(page)).toHaveText("The map of Fleuve is ready.");

    // What another page did while this one was kept aside fires no storage event when it comes back.
    await page.evaluate((date) => {
      const list = JSON.parse(localStorage.getItem("cityloom-projects")!);
      const area = `area=44.7500,-63.6900&name=Bedford South&data=${date}`;
      list.projects.push({ id: "p9", name: "Est", area, created_at: "2026-05-01T00:00:00.000Z" });
      localStorage.setItem("cityloom-projects", JSON.stringify(list));
      localStorage.setItem("cityloom-getting", JSON.stringify(["p9"]));
    }, DATE);
    const added = page.getByRole("listitem", { name: "Est Bedford South" });
    // A page only shown, not restored, has read nothing again.
    await page.evaluate(() => window.dispatchEvent(new PageTransitionEvent("pageshow", { persisted: false })));
    await expect(added).toHaveCount(0);
    await page.evaluate(() => window.dispatchEvent(new PageTransitionEvent("pageshow", { persisted: true })));
    await expect(statusOf(added)).toHaveText(GETTING);
    expect((await server.request()).request().postDataJSON().lat).toBe(44.75);
  });

  test("a town outside every metropolitan area is not covered", async ({ page }) => {
    await town(page);
    await page.goto("/");
    await listed(page);
    await page.getByLabel("Project name").fill("Acadie");
    await placeField(page).fill("Rimouski");
    await expect(page.locator(".combo-status")).toHaveText(
      "No place matches. CityLoom covers places with named streets in Canada's metropolitan areas, as Statistics Canada defines them.",
    );
    await expect(placeField(page)).toHaveAttribute("aria-expanded", "false");
    await page.keyboard.press("Enter");
    await expect(page.locator("#project-place-error")).toHaveText("Choose a place from the list.");
    await expect(rows(page)).toHaveCount(1);
  });

  test("the same form and row in French", async ({ page }) => {
    const server = await town(page);
    await page.goto("/");
    await listed(page);
    await page.locator("#account-btn").click();
    await page.locator('[data-lang="fr-CA"]').click();
    await page.getByLabel("Nom du projet").fill("Fleuve");
    const field = page.getByRole("combobox", { name: "Ville ou village" });
    await expect(field).toHaveAccessibleDescription(
      "Un lieu qui a des rues nommées dans une région métropolitaine du Canada. Le lieu ne peut plus être changé une fois le projet créé.",
    );
    await field.fill("bedf");
    await expect(page.locator(".combo-status")).toHaveText("2 lieux correspondent, 2 affichés");
    await page.getByRole("option", { name: "Bedford, Ville, NS", exact: true }).click();
    await page.getByRole("button", { name: "Créer le projet" }).click();
    const row = page.getByRole("listitem", { name: "Fleuve Bedford" });
    await expect(statusOf(row)).toHaveText("Chargement des rues… Vous pouvez quitter cette page.");
    await streets(await server.request());
    await expect(live(page)).toHaveText("La carte du projet Fleuve est prête.");
  });

  // One Enter picks and does not submit, a held Enter does nothing, and Enter with nothing active submits.
  test("Enter picks, a held Enter does not submit, and the next one does", async ({ page }) => {
    await town(page);
    await page.goto("/");
    await listed(page);
    await page.getByLabel("Project name").fill("Fleuve");
    await placeField(page).fill("bedf");
    await page.keyboard.press("ArrowDown");
    await page.keyboard.down("Enter");
    await page.keyboard.down("Enter"); // a repeat
    await page.keyboard.down("Enter");
    await page.keyboard.up("Enter");
    await expect(placeField(page)).toHaveValue("Bedford");
    await expect(placeField(page)).toHaveAttribute("aria-expanded", "false");
    await expect(rows(page)).toHaveCount(1);
    await expect(page.locator("#project-name")).toHaveValue("Fleuve");
    await page.keyboard.press("Enter");
    await expect(rows(page)).toHaveCount(2);
    await expect(placeField(page)).toHaveValue("");
  });

  test("Enter with the list open and no option active submits, and asks for a place", async ({ page }) => {
    await town(page);
    await page.goto("/");
    await listed(page);
    await page.getByLabel("Project name").fill("Fleuve");
    await placeField(page).focus();
    await page.keyboard.type("bedf");
    await expect(page.locator("#project-place-list")).toBeVisible();
    await expect(placeField(page)).not.toHaveAttribute("aria-activedescendant", /./);
    await page.keyboard.press("Enter");
    await expect(page.locator("#project-place-error")).toHaveText("Choose a place from the list.");
    await expect(placeField(page)).toHaveValue("bedf");
    await expect(rows(page)).toHaveCount(1);
  });

  test("the list takes the pointer, and Tab and Escape close it", async ({ page }) => {
    await town(page);
    await page.goto("/");
    await listed(page);
    const list = page.locator("#project-place-list");
    await placeField(page).fill("bedf");
    await expect(list).toBeVisible();
    // A press on the list itself (its padding, as on its scrollbar) leaves it open, the focus in the field.
    const box = (await list.boundingBox())!;
    await page.mouse.click(box.x + box.width - 3, box.y + box.height / 2);
    await expect(list).toBeVisible();
    await expect(placeField(page)).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(list).toBeHidden();
    await expect(placeField(page)).toHaveValue("bedf");
    await page.keyboard.press("Escape");
    await expect(placeField(page)).toHaveValue("");

    await placeField(page).fill("bedf");
    await page.keyboard.press("Tab");
    await expect(list).toBeHidden();
    await expect(page.getByRole("button", { name: "Create project" })).toBeFocused();

    await placeField(page).click();
    await page.getByRole("option", { name: "Bedford South, Village, near Bedford, NS", exact: true }).click();
    await expect(placeField(page)).toHaveValue("Bedford South");
    await expect(list).toBeHidden();
  });

  for (const scheme of ["light", "dark"] as const) {
    test(`the open list and a failed row have no axe violations in ${scheme}`, async ({ page, errors }) => {
      await page.emulateMedia({ colorScheme: scheme });
      const server = await town(page);
      await page.goto("/");
      await listed(page);
      const scan = async () => {
        const found = await new AxeBuilder({ page })
          .include("#projects-slot")
          .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"])
          .analyze();
        expect(found.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`)).toEqual(
          [],
        );
      };
      await createByKeyboard(page, "Fleuve");
      await (await server.request()).fulfill({ status: 503, json: { error: "busy" } });
      await expect(rowOf(page, "Fleuve").getByRole("button", { name: "Try again Fleuve" })).toBeVisible();
      await scan();
      await placeField(page).fill("bedf");
      await page.keyboard.press("ArrowDown");
      await expect(page.locator("#project-place-list")).toBeVisible();
      await scan();
      forgive(errors, /503/);
    });
  }

  // The version line at the foot of the page takes no pointer, so it is given one to ask which of the two is on top.
  test("the open list is drawn over the page's foot", async ({ page }) => {
    await town(page);
    await page.goto("/");
    await listed(page);
    await placeField(page).fill("bedf");
    const list = page.locator("#project-place-list");
    await expect(list).toBeVisible();
    const onTop = await list.evaluate((list) => {
      const foot = document.querySelector<HTMLElement>(".site-foot")!;
      foot.style.pointerEvents = "auto";
      // The foot is moved up into the list, wherever the page has put it.
      const [over, box] = [list.getBoundingClientRect(), foot.getBoundingClientRect()];
      foot.style.top = `${over.top + 4 - box.top}px`;
      const at = foot.getBoundingClientRect();
      return list.contains(
        document.elementFromPoint(over.left + 4 > at.left ? over.left + 4 : at.left + 1, at.top + 2),
      );
    });
    expect(onTop).toBe(true);
  });

  test("on a phone, the list is within the page and the active option is scrolled into view", async ({ page }) => {
    await page.setViewportSize({ width: 375, height: 500 });
    await page.route("**/data/places.json", (route) =>
      route.fulfill({
        json: {
          data: DATE,
          places: Array.from({ length: 8 }, (_, i) => ({
            name: `Saint-Exemple-de-la-Longue-Appellation-${i + 1}`,
            kind: "municipality",
            province: "QC",
            ...BEDFORD,
            near: "Saint-Germain-de-Kamouraska",
          })),
        },
      }),
    );
    await page.goto("/");
    await listed(page);
    await placeField(page).fill("saint");
    await expect(page.getByRole("option")).toHaveCount(8);
    for (let i = 0; i < 8; i++) await page.keyboard.press("ArrowDown");
    const last = page.getByRole("option").last();
    await expect(last).toHaveAttribute("aria-selected", "true");
    await expect(last).toBeInViewport({ ratio: 1 });
    const inList = await last.evaluate((el) => {
      const list = el.parentElement!.getBoundingClientRect();
      const option = el.getBoundingClientRect();
      return { above: option.top - list.top, below: list.bottom - option.bottom };
    });
    expect(inList.above).toBeGreaterThanOrEqual(0);
    expect(inList.below).toBeGreaterThanOrEqual(0);
    const overflow = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
    expect(overflow).toBeLessThanOrEqual(0);
  });
});
