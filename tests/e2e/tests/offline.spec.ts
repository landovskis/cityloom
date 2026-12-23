import { spawn, type ChildProcess } from "node:child_process";
import { appendFileSync, cpSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { createServer, type AddressInfo } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

import type { BrowserContext, Page, Response } from "@playwright/test";

import { expect, mapReady, placesOnMap, PLATEAU_TILE, test } from "./fixtures";
import { counter, expectMaps, heading, JUNCTION, keep, stage, STREET } from "./present-helpers";

// A presentation that runs with no connection (CLM-127): the offline worker (`web/sw.js`), which only a real browser
// runs, between the built page and the real server. What is kept and when it is asked for is tested natively
// (`presentation/tests.rs`). The tests that change the site or need a newer build serve their own copy of it; the
// others use the run's server, over the unpacked archive with `just e2e-archive`.

test.use({ viewport: { width: 1280, height: 720 }, serviceWorkers: "allow" });

const METRO_INDEX = {
  lon0: -73.6078,
  lat0: 45.5161,
  dlon: 0.0257,
  dlat: 0.018,
  tiles: ["0_0"],
  checksums: { "0_0": "e2e" },
};

const status = (page: Page) => page.locator(".presentation-offline .status-tag");
const make = (page: Page) => page.locator("#presentation-offline-make");
const failure = (page: Page) => page.locator(".presentation-offline [role=alert]");
const READY = /^Ready to run offline \(as of .+ UTC\)$/;

/** Without the archive the run's server has no road tiles. The worker's requests go past `page.route`, so they are
 *  answered for the whole context; `unrouteAll` before cutting the network, or the routes would still answer. */
async function serveWorkerWorld(context: BrowserContext) {
  if (process.env.E2E_ARCHIVE) return;
  await context.route("**/data/metro/index.json", (route) => route.fulfill({ json: METRO_INDEX }));
  await context.route("**/data/metro/0_0.json", (route) =>
    route.fulfill({ contentType: "application/json", path: PLATEAU_TILE }),
  );
}

/** A copy of the built site, served by its own server, which a test may change. */
async function ownSite() {
  const root = mkdtempSync(join(tmpdir(), "cityloom-offline-"));
  cpSync(fileURLToPath(new URL("../../../web", import.meta.url)), root, { recursive: true, preserveTimestamps: true });
  mkdirSync(join(root, "data/metro"), { recursive: true });
  writeFileSync(join(root, "data/metro/index.json"), JSON.stringify(METRO_INDEX));
  cpSync(PLATEAU_TILE, join(root, "data/metro/0_0.json"));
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
  await expect
    .poll(() =>
      fetch(`${origin}/present.html`).then(
        (r) => r.status,
        () => 0,
      ),
    )
    .toBe(200);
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
    stop() {
      server.kill();
      rmSync(root, { recursive: true, force: true });
    },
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

/** Sends each message to the worker at once, and gives its answers. */
const ask = (page: Page, ...messages: object[]) =>
  page.evaluate(async (messages) => {
    const { active } = await navigator.serviceWorker.ready;
    return Promise.all(
      messages.map(
        (message) =>
          new Promise<any>((resolve) => {
            const channel = new MessageChannel();
            channel.port1.onmessage = (event) => resolve(event.data);
            active!.postMessage(message, [channel.port2]);
          }),
      ),
    );
  }, messages);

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

test("keeps sent at once leave a complete cache, and failed ones leave the older one", async ({ page }) => {
  const site = await ownSite();
  try {
    await keep(page, "en");
    await open(page, site.origin);
    const old = await site.build();
    await makeReady(page);
    const first = await kept(page);
    const build = await site.deploy();
    // a page that asks nothing of the worker by itself
    await page.goto(`${site.origin}/about.html`);
    const files = first[`cityloom-${old}`]
      .filter((path) => path !== "/cityloom-kept")
      .map((path) => path.slice(1).replace(old, build));
    const good = { type: "keep", build, files };
    const bad = { type: "keep", build, files: [...files, "data/metro/missing.json"] };

    expect((await ask(page, bad, bad)).map((reply) => reply.type)).toEqual(["failed", "failed"]);
    expect(await kept(page)).toEqual(first);

    // the one that fails is done first where they run side by side, which would take the other's cache with it
    expect(
      (await ask(page, good, { type: "keep", build, files: ["data/metro/missing.json"] })).map((r) => r.type),
    ).toEqual(["kept", "failed"]);
    const after = await kept(page);
    expect(Object.keys(after)).toEqual([`cityloom-${build}`]);
    expect(after[`cityloom-${build}`]).toEqual([...files.map((file) => `/${file}`), "/cityloom-kept"].sort());
  } finally {
    site.stop();
  }
});

test("a status that cannot be read is still answered", async ({ page, context }) => {
  await serveWorkerWorld(context);
  await keep(page, "en");
  await open(page);
  // a record that is not JSON, which makes the worker's status throw
  await page.evaluate(async () => {
    await (await caches.open("cityloom-broken")).put("cityloom-kept", new Response("not JSON"));
  });
  expect(await ask(page, { type: "status" })).toEqual([null]);
});

test("a newer build says the kept one is out of date until it is kept again", async ({ page, context }) => {
  const site = await ownSite();
  try {
    await keep(page, "en");
    await open(page, site.origin);
    const old = await site.build();
    await makeReady(page);
    const build = await site.deploy();
    // the keep the page starts by itself first asks for the page with no query: refuse that, and only that
    const refused = `${site.origin}/present.html`;
    await context.route(refused, (route) =>
      route.request().serviceWorker() ? route.fulfill({ status: 404 }) : route.fallback(),
    );

    await page.reload();
    await expect(failure(page)).toContainText("It could not be made ready to run offline.");
    await expect(status(page)).toHaveText("Out of date (new version)");
    expect(Object.keys(await kept(page))).toEqual([`cityloom-${old}`]);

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
    await context.route(`${site.origin}/data/metro/0_0.json`, (route) =>
      route.request().serviceWorker() ? route.fulfill({ status: 404 }) : route.fallback(),
    );

    await make(page).click();
    await expect(failure(page)).toContainText("It could not be made ready to run offline.");
    expect(await kept(page)).toEqual(first);

    await cut(context, page, errors);
    await page.reload();
    await expect(status(page)).toHaveText(READY);
    await stepThrough(page);
  } finally {
    site.stop();
  }
});
