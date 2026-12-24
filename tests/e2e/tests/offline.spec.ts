import { spawn, type ChildProcess } from "node:child_process";
import { appendFileSync, cpSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { createServer, type AddressInfo } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

import type { BrowserContext, Page, Request, Response } from "@playwright/test";

import { expect, FIRST_PROJECT, forgive, mapReady, placesOnMap, PLATEAU_TILE, test } from "./fixtures";
import {
  counter,
  expectMaps,
  heading,
  JUNCTION,
  keep,
  METRO_INDEX,
  serveWorkerWorld,
  stage,
  STREET,
} from "./present-helpers";

// A presentation that runs with no connection (CLM-127): the offline worker (`web/sw.js`), which only a real browser
// runs, between the built page and the real server. What is kept and when it is asked for is tested natively
// (`presentation/tests.rs`). The tests that change the site or need a newer build serve their own copy of it; the
// others use the run's server, over the unpacked archive with `just e2e-archive`.

test.use({ viewport: { width: 1280, height: 720 }, serviceWorkers: "allow" });

const status = (page: Page) => page.locator(".presentation-offline .status-tag");
const make = (page: Page) => page.locator("#presentation-offline-make");
const failure = (page: Page) => page.locator(".presentation-offline [role=alert]");
const READY = /^Ready to run offline \(as of .+ UTC\)$/;

/** A second project, east of the first. */
const SECOND_PROJECT = {
  ...FIRST_PROJECT,
  id: "second",
  name: "Second project",
  area: "area=45.5261,-73.5890&name=East",
};

/** Four tiles, each the Plateau's, narrow enough that the two projects' areas each touch one the other does not. */
const FOUR_TILES = { lon0: -73.6078, lat0: 45.5161, dlon: 0.0064, dlat: 0.018, tiles: ["0_0", "1_0", "2_0", "3_0"] };

/** Gives the browser both projects, each with the presentation of `keep`. */
async function twoProjects(page: Page) {
  await keep(page, "en");
  await page.addInitScript(
    (projects) => {
      localStorage.setItem("cityloom-projects", JSON.stringify({ version: 1, projects }));
      localStorage.setItem("cityloom-presentation@second", localStorage.getItem("cityloom-presentation@first")!);
    },
    [FIRST_PROJECT, SECOND_PROJECT],
  );
}

/** A copy of the built site, served by its own server, which a test may change; its tiles are those of `index`. */
async function ownSite(index: { tiles: string[] } = METRO_INDEX) {
  const root = mkdtempSync(join(tmpdir(), "cityloom-offline-"));
  cpSync(fileURLToPath(new URL("../../../web", import.meta.url)), root, { recursive: true, preserveTimestamps: true });
  mkdirSync(join(root, "data/metro"), { recursive: true });
  writeFileSync(join(root, "data/metro/index.json"), JSON.stringify(index));
  for (const tile of index.tiles) cpSync(PLATEAU_TILE, join(root, `data/metro/${tile}.json`));
  // a port free a moment ago: the server does not say which one it bound, so it cannot be left to choose
  const port = await new Promise<number>((resolve) => {
    const probe = createServer().listen(0, "127.0.0.1", () => {
      const { port } = probe.address() as AddressInfo;
      probe.close(() => resolve(port));
    });
  });
  const server: ChildProcess = spawn(fileURLToPath(new URL("../../../target/e2e/cityloom_server", import.meta.url)), {
    env: { WEB_ROOT: root, E2E_PORT: String(port) },
    stdio: "ignore",
  });
  const origin = `http://127.0.0.1:${port}`;
  const stop = () => {
    server.kill();
    rmSync(root, { recursive: true, force: true });
  };
  try {
    await expect
      .poll(() =>
        fetch(`${origin}/present.html`).then(
          (r) => r.status,
          () => 0,
        ),
      )
      .toBe(200);
  } catch (error) {
    // no test has the site to stop yet
    stop();
    throw error;
  }
  const build = async () =>
    /name="cityloom-build" content="([0-9a-f]+)"/.exec(await (await fetch(`${origin}/present.html`)).text())![1];
  return {
    origin,
    build,
    /** Changes a versioned file, and waits for the server to see it: a newer build of the site. */
    async deploy() {
      const before = await build();
      appendFileSync(join(root, "app.css"), "\n/* a newer build */\n");
      await expect.poll(build, { timeout: 15_000 }).not.toBe(before);
      return build();
    },
    stop,
  };
}

async function open(page: Page, origin = "") {
  await page.goto(`${origin}/present.html?project=first`);
  await expect(page.locator("#present-start")).toBeVisible();
}

async function makeReady(page: Page) {
  await make(page).click();
  await expect(status(page)).toHaveText(READY, { timeout: 30_000 });
}

/** Cuts the network, and sees that it is cut: a page the worker never kept is not answered. */
async function cut(context: BrowserContext, page: Page, errors: string[]) {
  await context.unrouteAll({ behavior: "wait" });
  // Chromium's own cache holds the files under /v/ for a year and would answer for them: what is left must be the
  // worker's doing.
  await (await context.newCDPSession(page)).send("Network.clearBrowserCache");
  await context.setOffline(true);
  const seen = errors.length;
  expect(
    await page.evaluate(() =>
      fetch("about.html").then(
        () => "answered",
        () => "failed",
      ),
    ),
  ).toBe("failed");
  // the browser logs the request just made to fail
  errors.splice(seen);
}

/** Every step of the presentation, the maps and figures of its places drawn. */
async function stepThrough(page: Page) {
  await expect(counter(page)).toHaveText("1 / 4");
  await page.keyboard.press("PageDown");
  await expect(heading(page)).toHaveText(JUNCTION.title);
  await expect(page.locator(".present-figures svg")).toHaveCount(2);
  await page.keyboard.press("PageDown");
  await expect(heading(page)).toHaveText(STREET.title);
  await expectMaps(page);
  await page.keyboard.press("PageDown");
  await expect(stage(page)).toHaveAttribute("data-kind", "closing");
}

/** The paths each of the browser's caches holds. */
const kept = (page: Page) =>
  page.evaluate(async () => {
    const held: Record<string, string[]> = {};
    for (const name of await caches.keys())
      held[name] = (await (await caches.open(name)).keys()).map((r) => new URL(r.url).pathname).sort();
    return held;
  });

/** Whether a request is one a keep makes: the worker passes those to the network only, so a route can fail them. */
const ofKeep = (request: Request) => !!request.headers()["x-cityloom-keep"];

/** Answers the keeps' requests for `url` with `status`, and every other request as before. */
const refuseKeeps = (context: BrowserContext, url: string, status = 404) =>
  context.route(url, (route) => (ofKeep(route.request()) ? route.fulfill({ status }) : route.fallback()));

test("a presentation made ready runs with the network cut", async ({ page, context, errors }) => {
  await serveWorkerWorld(context);
  await keep(page, "en");
  await open(page);
  await expect(status(page)).toHaveText("Not ready to run offline");
  await makeReady(page);

  await cut(context, page, errors);
  const reloaded = await page.reload();
  expect(reloaded!.fromServiceWorker()).toBe(true);
  await expect(status(page)).toHaveText(READY);
  await stepThrough(page);
});

test("a kept page loads when the server answers with an error", async ({ page, context, errors }) => {
  await serveWorkerWorld(context);
  await keep(page, "en");
  await open(page);
  await makeReady(page);
  await context.route("**/present.html*", (route) =>
    route.request().serviceWorker() ? route.fulfill({ status: 502, body: "Bad gateway" }) : route.fallback(),
  );

  const reloaded = await page.reload();
  expect(reloaded!.status()).toBe(200);
  await expect(page.locator("#present-start")).toBeVisible();
  expect(errors).toEqual([]);
});

test("leaving with the network cut goes back where the presentation was opened from", async ({
  page,
  context,
  errors,
}) => {
  await serveWorkerWorld(context);
  await keep(page, "en");
  await open(page);
  await makeReady(page);
  // an address of its own for the page it came from: kept, as the query is ignored
  await page.goto("/present.html?project=first&from=here");
  // a page's own link, not the address bar: only what this site opened is gone back to
  await page.evaluate(() => location.assign("/present.html?project=first"));
  await page.waitForURL(/project=first$/);
  // its own look at what is kept, which asks for the roads' index, is over
  await expect(status(page)).toHaveText(READY);
  await cut(context, page, errors);

  await page.getByRole("button", { name: "Leave" }).click();

  await expect(page).toHaveURL(/from=here$/);
});

test("leaving with the network cut, in a tab of its own, stays at the title and says why", async ({
  page,
  context,
  errors,
}) => {
  await serveWorkerWorld(context);
  await keep(page, "en");
  await open(page);
  await makeReady(page);
  const opening = context.waitForEvent("page");
  await page.evaluate(() => {
    const link = Object.assign(document.createElement("a"), { href: "/present.html?project=first", target: "_blank" });
    document.body.append(link);
    link.click();
  });
  const tab = await opening;
  await expect(status(tab)).toHaveText(READY);
  expect(await tab.evaluate(() => [new URL(document.referrer).pathname, history.length])).toEqual(["/present.html", 1]);
  await cut(context, tab, errors);

  await tab.getByRole("button", { name: "Leave" }).click();

  await expect(tab.locator(".present-notice")).toHaveText(/^There is no connection/);
  await expect(tab).toHaveURL(/present\.html\?project=first$/);
});

test("the editors are unchanged online", async ({ page, context }) => {
  await serveWorkerWorld(context);
  await keep(page, "en");
  await open(page);
  await makeReady(page);
  const before = await kept(page);

  // what the worker itself asked of the network, and what it answered the pages with
  const asked = new Set<string>();
  context.on("request", (r) => {
    if (r.serviceWorker()) asked.add(r.url());
  });
  const answered: Response[] = [];
  page.on("response", (r) => answered.push(r));
  await page.goto("/map.html");
  const { streets } = await placesOnMap(page);
  await page.goto("/" + streets[0]);
  await expect(page.locator("[data-version]")).not.toBeEmpty();

  const fromWorker = answered.filter((r) => r.fromServiceWorker()).map((r) => r.url());
  // it answers for the files a copy may hold only: not for the map page, the street page or the server's API
  const passed = answered.filter((r) => !r.fromServiceWorker()).map((r) => new URL(r.url()).pathname);
  expect(passed).toEqual(expect.arrayContaining(["/map.html", "/api/me"]));
  expect(
    fromWorker.map((u) => new URL(u).pathname).filter((p) => !/^\/(v|data|glyphs)\/|^\/boot\.js$/.test(p)),
  ).toEqual([]);
  // the worker did stand between, and what it was kept for is among what was asked
  expect(fromWorker.some((u) => u.endsWith("/pkg/cityloom_editor_bg.wasm"))).toBe(true);
  // network first: nothing came from a cache without the network being asked
  await expect.poll(() => fromWorker.filter((u) => !asked.has(u))).toEqual([]);
  expect(await kept(page)).toEqual(before);
});

test("a newer build leaves the kept one running with the network cut", async ({ page, context, errors }) => {
  const site = await ownSite();
  try {
    await keep(page, "en");
    await open(page, site.origin);
    const old = await site.build();
    await makeReady(page);
    await site.deploy();

    await cut(context, page, errors);
    const versioned: string[] = [];
    context.on("request", (r) => {
      const path = new URL(r.url()).pathname;
      if (path.startsWith("/v/")) versioned.push(path);
    });
    await page.reload();
    await expect(page.locator("meta[name=cityloom-build]")).toHaveAttribute("content", old);
    await stepThrough(page);
    expect(versioned.length).toBeGreaterThan(3);
    expect(versioned.filter((path) => !path.startsWith(`/v/${old}/`))).toEqual([]);
  } finally {
    site.stop();
  }
});

test("two tabs that keep at once leave a complete cache, though one of them fails", async ({ page, context }) => {
  const site = await ownSite();
  try {
    await keep(page, "en");
    await open(page, site.origin);
    await makeReady(page);
    const build = await site.deploy();
    const second = await context.newPage();
    await keep(second, "en");
    // The first keep is held on a tile, and the second one fails on it: the first request for the tile is the first
    // tab's. It is released once the second tab's keep waits for the lock, which the browser says: a time would be
    // too short on a busy machine, and under the lock the second keep asks for nothing to wait on.
    let asked = 0;
    let release = () => {};
    const released = new Promise<void>((resolve) => (release = resolve));
    await context.route(`${site.origin}/data/metro/0_0.json`, async (route) => {
      if (!ofKeep(route.request())) return route.fallback();
      if (++asked > 1) return route.fulfill({ status: 404 });
      await released;
      await route.fallback();
    });

    // each tab, opened on the new build with an older cache, keeps by itself
    await page.reload();
    await expect.poll(() => asked).toBe(1);
    await open(second, site.origin);
    await expect
      .poll(() => second.evaluate(async () => (await navigator.locks.query()).pending!.length), { timeout: 30_000 })
      .toBe(1);
    await expect(status(second)).toHaveText("Making it ready…");
    release();

    await expect(status(page)).toHaveText(READY, { timeout: 30_000 });
    await expect(status(second)).not.toHaveText("Making it ready…", { timeout: 30_000 });
    const after = await kept(page);
    expect(Object.keys(after)).toEqual([`cityloom-${build}`]);
    expect(after[`cityloom-${build}`]).toEqual(expect.arrayContaining(["/cityloom-kept", "/data/metro/0_0.json"]));
    await second.close();
  } finally {
    site.stop();
  }
});

/** Both projects made ready on the build the site has, then a newer build. */
async function bothReadyThenDeployed(page: Page, site: Awaited<ReturnType<typeof ownSite>>) {
  // the fixture's one-tile index must not answer the first load
  await page.unrouteAll();
  await twoProjects(page);
  for (const project of ["first", "second"]) {
    await page.goto(`${site.origin}/present.html?project=${project}`);
    await makeReady(page);
  }
  return site.deploy();
}

test("keeping one project again after a new build keeps the other's tiles too", async ({ page, context, errors }) => {
  const site = await ownSite(FOUR_TILES);
  try {
    const build = await bothReadyThenDeployed(page, site);

    await open(page, site.origin);
    await expect(status(page)).toHaveText(READY, { timeout: 30_000 });
    await expect.poll(async () => Object.keys(await kept(page))).toEqual([`cityloom-${build}`]);
    expect((await kept(page))[`cityloom-${build}`]).toContain("/data/metro/3_0.json");

    await cut(context, page, errors);
    await page.goto(`${site.origin}/present.html?project=second`);
    await expect(status(page)).toHaveText(READY);
    await expect(heading(page)).toHaveText("Safer streets");
  } finally {
    site.stop();
  }
});

test("an older copy stays where another project's tiles cannot be fetched", async ({ page, context, errors }) => {
  const site = await ownSite(FOUR_TILES);
  try {
    const build = await bothReadyThenDeployed(page, site);
    // the second project's own tile: the first project's keep does not ask for it, only the carrying over does
    await refuseKeeps(context, `${site.origin}/data/metro/3_0.json`);

    await open(page, site.origin);
    await expect(status(page)).toHaveText(READY, { timeout: 30_000 });
    await expect.poll(async () => Object.keys(await kept(page)).length).toBe(2);
    expect(Object.keys(await kept(page))).toContain(`cityloom-${build}`);
    forgive(errors, /status of 404/, /Cache\.addAll\(\) failed/);

    await cut(context, page, errors);
    const asked: string[] = [];
    context.on("request", (request) => {
      if (ofKeep(request)) asked.push(request.url());
    });
    // Chromium's emulated outage does not reach `navigator.onLine` of a document loaded during it, as a real one does
    await page.addInitScript(() => Object.defineProperty(navigator, "onLine", { get: () => false }));
    await page.goto(`${site.origin}/present.html?project=second`);
    await expect(heading(page)).toHaveText("Safer streets");
    // the newer page, with the tile the older copy still holds
    await expect(page.locator("meta[name=cityloom-build]")).toHaveAttribute("content", build);
    // that tile is in the older copy alone: out of date, and with no network no keep is started by itself
    await expect(status(page)).toHaveText("Out of date (new version)", { timeout: 30_000 });
    expect(asked).toEqual([]);
    await expect(failure(page)).toHaveCount(0);
  } finally {
    site.stop();
  }
});

test("a cache whose record cannot be read is passed over", async ({ page, context }) => {
  await serveWorkerWorld(context);
  await keep(page, "en");
  await open(page);
  await page.evaluate(async () => {
    await (await caches.open("cityloom-broken")).put("/cityloom-kept", new Response("not JSON"));
  });
  await page.reload();
  await expect(status(page)).toHaveText("Not ready to run offline");
  await makeReady(page);
  // and the next keep removes it
  expect(Object.keys(await kept(page)).filter((name) => name === "cityloom-broken")).toEqual([]);
});

test("opening a ready presentation after a newer build keeps it again by itself", async ({ page }) => {
  const site = await ownSite();
  try {
    await keep(page, "en");
    await open(page, site.origin);
    await makeReady(page);
    const build = await site.deploy();

    await page.reload();
    await expect(status(page)).toHaveText(READY, { timeout: 30_000 });
    expect(Object.keys(await kept(page))).toEqual([`cityloom-${build}`]);
  } finally {
    site.stop();
  }
});

test("a newer build says the kept one is out of date until it is kept again", async ({ page, context, errors }) => {
  const site = await ownSite();
  try {
    await keep(page, "en");
    await open(page, site.origin);
    const old = await site.build();
    await makeReady(page);
    const build = await site.deploy();
    // the keep the page starts by itself first asks for the page: refuse that
    const refused = `${site.origin}/present.html`;
    let asked = 0;
    await context.route(refused, (route) =>
      ofKeep(route.request()) ? (asked++, route.fulfill({ status: 404 })) : route.fallback(),
    );

    await page.reload();
    await expect.poll(() => asked).toBe(1);
    await expect(status(page)).toHaveText("Out of date (new version)");
    // nobody pressed, so no failure is shown
    await expect(failure(page)).toHaveCount(0);
    expect(Object.keys(await kept(page))).toEqual([`cityloom-${old}`]);
    // the browser logs the refused request
    forgive(errors, /status of 404/);

    await context.unroute(refused);
    await makeReady(page);
    await expect(failure(page)).toHaveCount(0);
    expect(Object.keys(await kept(page))).toEqual([`cityloom-${build}`]);
  } finally {
    site.stop();
  }
});

test("a failed keep leaves the earlier cache, and the page says it could not be made ready", async ({
  page,
  context,
  errors,
}) => {
  const site = await ownSite();
  try {
    await keep(page, "en");
    await open(page, site.origin);
    await makeReady(page);
    const first = await kept(page);
    await refuseKeeps(context, `${site.origin}/data/metro/0_0.json`);

    await make(page).click();
    await expect(failure(page)).toContainText("It could not be made ready to run offline.");
    expect(await kept(page)).toEqual(first);
    // the browser logs the refused request and the addAll it failed
    forgive(errors, /status of 404/, /Cache\.addAll\(\) failed/);

    await cut(context, page, errors);
    await page.reload();
    await expect(status(page)).toHaveText(READY);
    await stepThrough(page);
  } finally {
    site.stop();
  }
});
