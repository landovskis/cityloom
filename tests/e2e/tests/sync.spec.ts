// Cloud edits against the real server: two browser contexts are two devices of one account; a context's `setOffline` is
// a device without a network. The fake provider signs a context in as whoever its `fake-login` cookie says, so the same
// `sub` in two contexts is one account.

import type { BrowserContext, Page } from "@playwright/test";

import { chooseProvider, loginAs, newAccount, requireServer, unique } from "./account-helpers";
import {
  anotherBrowser,
  createProject,
  expect,
  live,
  mapReady,
  openStreet,
  pick,
  placesOnMap,
  serveWorld,
  storedPhotos,
  test,
} from "./fixtures";

test.beforeEach(async ({ request }) => requireServer(request));

const SERVER = /Store my work on the server/;

/** What the server holds for the person signed in on this context. */
const serverWork = async (context: BrowserContext) => {
  // `context.request` does not send the Secure `__Host-` session cookie over http, so the header is set by hand.
  const cookie = (await context.cookies()).map((c) => `${c.name}=${c.value}`).join("; ");
  const response = await context.request.get("/api/work?since=0", { headers: { cookie } });
  return { status: response.status(), body: response.status() === 200 ? await response.json() : null };
};

/** Every record the server holds for this context, as `<kind>/<key>`, sorted. */
const serverRecords = async (context: BrowserContext): Promise<string[]> =>
  ((await serverWork(context)).body?.records ?? [])
    .map((r: { kind: string; key: string }) => `${r.kind}/${r.key}`)
    .sort();

/** The kinds of every record the server holds for this context, sorted: the first project's own record (which
 *  `storingAccount` sends) and the places. */
const serverKinds = async (context: BrowserContext): Promise<string[]> =>
  (await serverRecords(context)).map((r) => r.split("/")[0]);

/** The streets this browser holds edits for. */
const editedStreets = (page: Page) =>
  page.evaluate(() =>
    Object.keys(JSON.parse(localStorage.getItem("cityloom-edits@first") ?? '{"streets":{}}').streets),
  );

/** What this browser holds as the streets' edits, whole. */
const streetEdits = (page: Page) =>
  page.evaluate(() => JSON.parse(localStorage.getItem("cityloom-edits@first") ?? '{"streets":{}}').streets);

/** Changes the first piece of the street on the page by one step: wider (`+`) or narrower (`-`). */
async function resize(page: Page, key: "+" | "-") {
  await page.locator("#wrap").focus();
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press(key);
  await expect(page.locator("#tb-changes")).not.toHaveText("0");
}

const widen = (page: Page) => resize(page, "+");
const narrow = (page: Page) => resize(page, "-");

/** A person with an account that stores its work on the server, signed in on this device (the Account page). */
async function storingAccount(page: Page, context: BrowserContext, baseURL: string) {
  const sub = unique();
  await newAccount(page, context, baseURL, { sub });
  await page.getByRole("radio", { name: SERVER }).click();
  // no place waits; only the first project's own record (the fixtures seed it) goes up, and it is no place
  await expect(live(page)).toHaveText("Your work was merged with your account: 0 places sent, 0 places received.");
  expect(await serverRecords(context)).toEqual(["project/first"]);
  return sub;
}

/** The same person on a second device, signed in and on the map. */
async function secondDevice(browser: Parameters<typeof anotherBrowser>[0], baseURL: string, sub: string) {
  const device = await anotherBrowser(browser, baseURL);
  await loginAs(device.context, baseURL, { sub, name: "Ada", email: "ada@example.org" });
  await device.page.goto("/map.html");
  await chooseProvider(device.page, "fake");
  await expect(device.page.locator("#session-btn-label")).toHaveText("Ada");
  return device;
}

/** The tab shows again. */
const shown = (page: Page) => page.evaluate(() => document.dispatchEvent(new Event("visibilitychange")));

test(
  "an edit on one device appears on another when its tab is shown again",
  { tag: "@smoke" },
  async ({ page, context, browser, baseURL }) => {
    test.slow(); // two browser contexts on a shared server: 18-25 s under parallel load, against a 30 s timeout
    const sub = await storingAccount(page, context, baseURL!);
    const phone = await secondDevice(browser, baseURL!, sub);
    const href = await openStreet(page, 0);
    await phone.page.goto("/" + href);
    await widen(page);
    await expect.poll(async () => await serverKinds(context)).toEqual(["project", "street"]);
    expect(await editedStreets(phone.page)).toEqual([]);
    await shown(phone.page);
    await expect(live(phone.page)).toHaveText("Updated from another device.");
    expect(await editedStreets(phone.page)).toEqual(await editedStreets(page));
    await phone.context.close();
  },
);

test("an edit made offline is sent when the network returns, and the menu says so", async ({
  page,
  context,
  baseURL,
}) => {
  await storingAccount(page, context, baseURL!);
  await openStreet(page, 0);
  await expect(page.locator("#sync-status")).toHaveText("Synced"); // the page knows the person before the network goes
  await context.setOffline(true);
  await widen(page);
  await expect(page.locator("#sync-status")).toHaveText("Not synced yet");
  // the marked record is the street that was edited, and it waits to be sent
  await expect.poll(async () => (await editedStreets(page)).length).toBe(1);
  const [edited] = await editedStreets(page);
  expect(await page.evaluate(() => JSON.parse(localStorage.getItem("cityloom-sync") ?? "{}").records)).toMatchObject({
    [`street/${edited}`]: { pending: true, deleted: false },
  });
  await context.setOffline(false);
  await page.evaluate(() => window.dispatchEvent(new Event("online")));
  await expect(page.locator("#sync-status")).toHaveText("Synced");
  await expect.poll(async () => await serverKinds(context)).toEqual(["project", "street"]);
  expect(await page.evaluate(() => JSON.parse(localStorage.getItem("cityloom-sync") ?? "{}").records)).toMatchObject({
    [`street/${edited}`]: { pending: false },
  });
});

test("the last edit is sent when the page is left, with nothing else to send it", async ({
  page,
  context,
  baseURL,
}) => {
  await storingAccount(page, context, baseURL!);
  // Which writes to /api/work asked for `keepalive`, noted in storage because the page is gone when it matters.
  await page.addInitScript(() => {
    const real = window.fetch;
    window.fetch = function (input: any, init?: any) {
      // the app passes a Request, whose own `keepalive` is what the browser honours
      const method = String(input?.method ?? init?.method ?? "GET");
      if (String(input?.url ?? input).includes("/api/work") && method !== "GET") {
        const noted = JSON.parse(localStorage.getItem("e2e-work-writes") ?? "[]");
        noted.push(!!(input?.keepalive ?? init?.keepalive));
        localStorage.setItem("e2e-work-writes", JSON.stringify(noted));
      }
      return real.call(this, input, init);
    } as typeof fetch;
  });
  await openStreet(page, 0);
  await widen(page);
  // Nothing else can send it: no other page of the app opens to find it marked. Whether the 250 ms debounce had already
  // sent it first is told by the recorded fetches: the test needs a keepalive one.
  await page.goto("about:blank");
  await expect.poll(async () => await serverKinds(context)).toEqual(["project", "street"]);
  const reader = await context.newPage();
  await reader.goto("/map.html");
  expect(
    await reader.evaluate(() => JSON.parse(localStorage.getItem("e2e-work-writes") ?? "[]")),
    "the writes to /api/work, whether each asked for keepalive",
  ).toContain(true);
});

test("when two devices changed the same place both show the later edit and keep the other as a scenario, and the device that lost says so", async ({
  page,
  context,
  browser,
  baseURL,
}) => {
  test.slow(); // two browser contexts on a shared server: 18-25 s under parallel load, against a 30 s timeout
  const sub = await storingAccount(page, context, baseURL!);
  const phone = await secondDevice(browser, baseURL!, sub);
  const href = await openStreet(page, 0);
  await phone.page.goto("/" + href);
  await expect(phone.page.locator("#sync-status")).toHaveText("Synced"); // the page knows the person before the network goes
  await phone.context.setOffline(true);
  await widen(phone.page); // the phone's change comes first ...
  await narrow(page); // ... the laptop's later, and a different one: two equal bodies are no conflict
  await expect.poll(async () => await serverKinds(context)).toEqual(["project", "street"]);
  const only = (edits: object) => Object.values(edits)[0] as { street: unknown; scenarios?: { design: unknown }[] };
  const [early, later] = [only(await streetEdits(phone.page)).street, only(await streetEdits(page)).street];
  expect(early).not.toEqual(later);
  await phone.context.setOffline(false);
  await shown(phone.page);
  await expect(live(phone.page)).toHaveText(
    "A later change made elsewhere replaced yours. Your version is kept under Scenarios as “Replaced version”.",
  );
  await expect(phone.page.locator("#sync-status")).toHaveText("Synced"); // what it made of the two has gone up
  await shown(page);
  for (const device of [phone.page, page]) {
    await expect(device.locator("#scenario-pick option")).toHaveText([
      "Baseline (what the map shows)",
      "Replaced version",
    ]);
    const { street, scenarios } = only(await streetEdits(device));
    expect([street, scenarios?.map((s) => s.design)]).toEqual([later, [early]]);
  }
  await phone.context.close();
});

test("turning storage off asks first, deletes the server copy, keeps this browser's work and stops the other device", async ({
  page,
  context,
  browser,
  baseURL,
}) => {
  test.slow(); // two browser contexts on a shared server: 18-25 s under parallel load, against a 30 s timeout
  const sub = await storingAccount(page, context, baseURL!);
  const phone = await secondDevice(browser, baseURL!, sub);
  await openStreet(page, 0);
  await widen(page);
  await expect.poll(async () => await serverKinds(context)).toEqual(["project", "street"]);
  await shown(phone.page); // the phone gets the street while the copy is still on the server
  await expect.poll(async () => (await editedStreets(phone.page)).length).toBe(1);
  await page.goto("/account.html");
  await expect(page.locator("#h-privacy")).toBeVisible();
  await page.getByRole("radio", { name: /Keep my work on this device only/ }).click();
  await expect(page.locator("#stop-confirm")).toContainText(
    "This deletes your work from the server and keeps the copy in this browser.",
  );
  await page.locator("#stop-no").click();
  await expect(page.getByRole("radio", { name: SERVER })).toBeChecked();
  expect(await serverKinds(context)).toEqual(["project", "street"]);
  await page.getByRole("radio", { name: /Keep my work on this device only/ }).click();
  await page.locator("#stop-yes").click();
  await expect(live(page)).toHaveText(
    "Your choice is recorded: keep your work on this device only. The copy on the server was deleted.",
  );
  expect((await serverWork(context)).status).toBe(409);
  expect(await editedStreets(page)).toHaveLength(1);
  // the other device learns it the next time it syncs, stops syncing and keeps its own copy
  const phoneEdits = await streetEdits(phone.page);
  // the phone's own page asks the server who it is, and is told that storage is off: the sign it has been told
  const told = phone.page.waitForResponse(
    async (r) => r.url().endsWith("/api/me") && (await r.json()).store_on_server === false,
  );
  await phone.page.goto("/map.html");
  await phone.page.evaluate(() => window.dispatchEvent(new Event("online")));
  await told;
  // the positive sign that the phone has learned it: the status goes away and the server says storage is off
  await expect(phone.page.locator("#sync-status")).toHaveCount(0);
  expect(await phone.page.evaluate(async () => (await (await fetch("/api/me")).json()).store_on_server)).toBe(false);
  // and then its work is as it was, and the server has nothing of it
  await expect.poll(async () => streetEdits(phone.page)).toEqual(phoneEdits);
  expect(phoneEdits).toBeTruthy();
  expect(Object.keys(phoneEdits)).toHaveLength(1);
  expect((await serverWork(context)).status).toBe(409);
  await phone.context.close();
});

test("turning storage on merges the work made while signed out and says how many places were sent", async ({
  page,
  context,
  baseURL,
}) => {
  await openStreet(page, 0);
  await widen(page); // signed out: marked, not sent
  await page.goto("/map.html");
  await newAccount(page, context, baseURL!);
  await page.getByRole("radio", { name: SERVER }).click();
  // the street; the first project's own record goes up too, but it is no place
  await expect(live(page)).toHaveText("Your work was merged with your account: 1 place sent, 0 places received.");
  await expect(page.locator("#merge-report")).toHaveText(
    "Your work was merged with your account: 1 place sent, 0 places received.",
  );
  expect(await serverKinds(context)).toEqual(["project", "street"]);
  expect(await serverRecords(context)).toContain("project/first");
});

test("a person who never chose server storage sends nothing and the menu shows no status", async ({
  page,
  context,
  baseURL,
}) => {
  await newAccount(page, context, baseURL!);
  await page.getByRole("radio", { name: /Keep my work on this device only/ }).click();
  await expect(page.getByRole("radio", { name: /Keep my work on this device only/ })).toBeChecked();
  await openStreet(page, 0);
  await widen(page);
  await page.locator("#session-btn").click();
  await expect(page.locator("#sync-status")).toHaveCount(0);
  expect((await serverWork(context)).status).toBe(409);
});

test("deleting the account deletes the server copy and keeps the browser's work", async ({
  page,
  context,
  baseURL,
}) => {
  await storingAccount(page, context, baseURL!);
  await openStreet(page, 0);
  await widen(page);
  await expect.poll(async () => await serverKinds(context)).toEqual(["project", "street"]);
  await page.goto("/account.html");
  await expect(page.getByText("including the work you stored there")).toHaveCount(0);
  await page.locator("#delete-btn").click();
  await expect(page.locator("#delete-warning")).toContainText("including the work you stored there");
  await page.getByRole("button", { name: "Delete my account" }).click();
  await expect(page).toHaveURL(/index\.html$/);
  expect((await serverWork(context)).status).toBe(401);
  expect(await editedStreets(page)).toHaveLength(1);
});

// A "received" count above zero cannot be reached by opting in: stopping deletes the server copy, so an account that is
// not storing on the server holds nothing there. The same merge runs, silently, when a device signs in to an account
// that already stores its work: the device receives what the server holds and sends what only it has.
test("a device that signs in to a storing account receives its places and sends its own", async ({
  page,
  context,
  browser,
  baseURL,
}) => {
  test.slow(); // two browser contexts on a shared server: 18-25 s under parallel load, against a 30 s timeout
  const sub = await storingAccount(page, context, baseURL!);
  await openStreet(page, 0);
  await widen(page);
  await expect.poll(async () => await serverKinds(context)).toEqual(["project", "street"]);
  const [onLaptop] = await editedStreets(page);
  const phone = await anotherBrowser(browser, baseURL!);
  await openStreet(phone.page, 1);
  await widen(phone.page); // signed out: marked, not sent
  await expect.poll(async () => (await editedStreets(phone.page)).length).toBe(1); // kept after the debounce
  const [onPhone] = await editedStreets(phone.page);
  expect(onPhone).not.toBe(onLaptop);
  await loginAs(phone.context, baseURL!, { sub, name: "Ada", email: "ada@example.org" });
  await phone.page.goto("/map.html");
  await chooseProvider(phone.page, "fake");
  await expect(phone.page.locator("#session-btn-label")).toHaveText("Ada");
  await expect.poll(async () => (await editedStreets(phone.page)).sort()).toEqual([onLaptop, onPhone].sort()); // received
  await expect.poll(async () => await serverKinds(context)).toEqual(["project", "street", "street"]); // sent
  await phone.context.close();
});

// Projects: each project's places travel under its own keys, the projects' own records carry their names, and a device
// with a project open learns when it is deleted elsewhere.

/** A browser that has never seen CityLoom: no projects, no work, English. Its page serves the Plateau's tile. */
async function cleanBrowser(browser: Parameters<typeof anotherBrowser>[0], baseURL: string) {
  const context = await browser.newContext({ baseURL, locale: "en-CA", viewport: { width: 1440, height: 900 } });
  await context.addInitScript(() => {
    try {
      if (localStorage.getItem("cityloom-lang") === null) localStorage.setItem("cityloom-lang", "en");
    } catch {
      // storage is blocked: the page falls back to its own default
    }
  });
  const page = await context.newPage();
  await serveWorld(page);
  return { context, page };
}

/** Signs this browser in as `sub` from the home page and comes back to the list. */
async function signInAtHome(page: Page, context: BrowserContext, baseURL: string, sub: string) {
  await loginAs(context, baseURL, { sub, name: "Ada", email: "ada@example.org" });
  await page.goto("/");
  await chooseProvider(page, "fake");
  await expect(page.locator("#session-btn-label")).toHaveText("Ada");
  await page.goto("/");
  await expect(page.locator("#projects-heading")).toBeVisible();
}

/** Opens street `n` of project `id` by the address its map gives it, which names the project. */
async function openStreetIn(page: Page, id: string, n: number) {
  await page.goto(`/map.html?project=${id}`);
  const href = (await placesOnMap(page)).streets[n];
  await page.goto(`/${href}&project=${id}`);
}

/** The streets this browser holds edits for in project `id`, whole. */
const projectEdits = (page: Page, id: string) =>
  page.evaluate((id) => JSON.parse(localStorage.getItem(`cityloom-edits@${id}`) ?? '{"streets":{}}').streets, id);

/** The names of the projects listed on the home page. */
const listedNames = (page: Page) => page.locator("li.record a.record__title").allTextContents();

test("each project's street reaches a clean device in its own project", async ({ page, context, browser, baseURL }) => {
  test.slow(); // two browser contexts on a shared server
  const sub = await storingAccount(page, context, baseURL!);
  const verdun = await createProject(page, "Verdun");
  // a street of the first project, then one of Verdun
  await openStreetIn(page, "first", 0);
  await widen(page);
  await openStreetIn(page, verdun, 1);
  await widen(page);
  await expect.poll(async () => Object.keys(await projectEdits(page, verdun)).length).toBe(1);
  const [inFirst] = Object.keys(await projectEdits(page, "first"));
  const [inVerdun] = Object.keys(await projectEdits(page, verdun));
  // A new project in Quebec starts on the Québec (MTQ) profile, a record of its own (CLM-113); the first project, from
  // before, keeps none.
  await expect
    .poll(async () => await serverRecords(context))
    .toEqual(
      [
        "project/first",
        `project/${verdun}`,
        `standards/${verdun}:current`,
        `street/${inFirst}`,
        `street/${verdun}:${inVerdun}`,
      ].sort(),
    );

  const tablet = await cleanBrowser(browser, baseURL!);
  await signInAtHome(tablet.page, tablet.context, baseURL!, sub);
  await expect.poll(async () => (await listedNames(tablet.page)).sort()).toEqual(["First project", "Verdun"]);
  expect(await projectEdits(tablet.page, "first")).toEqual(await projectEdits(page, "first"));
  expect(await projectEdits(tablet.page, verdun)).toEqual(await projectEdits(page, verdun));
  await tablet.context.close();
});

test("a project renamed on one device is renamed on the other after a sync", async ({
  page,
  context,
  browser,
  baseURL,
}) => {
  test.slow(); // two browser contexts on a shared server
  const sub = await storingAccount(page, context, baseURL!);
  const phone = await secondDevice(browser, baseURL!, sub);
  await phone.page.goto("/");
  await expect(phone.page.getByRole("link", { name: "First project", exact: true })).toBeVisible();
  await page.goto("/");
  await page.getByRole("button", { name: "Rename First project" }).click();
  await page.locator("#project-rename-field").fill("Plateau study");
  await page.locator("#project-rename-field").press("Enter");
  await expect(page.getByRole("link", { name: "Plateau study", exact: true })).toBeVisible();
  await expect
    .poll(async () => (await serverWork(context)).body.records.find((r: { kind: string }) => r.kind === "project").body)
    .toMatchObject({ name: "Plateau study" });
  await shown(phone.page);
  await expect(phone.page.getByRole("link", { name: "Plateau study", exact: true })).toBeVisible();
  await expect(phone.page.getByRole("link", { name: "First project", exact: true })).toHaveCount(0);
  await phone.context.close();
});

test("a project deleted on one device sends the other, which has it open, back to the list", async ({
  page,
  context,
  browser,
  baseURL,
}) => {
  test.slow(); // two browser contexts on a shared server
  const sub = await storingAccount(page, context, baseURL!);
  const verdun = await createProject(page, "Verdun");
  await expect.poll(async () => await serverRecords(context)).toContain(`project/${verdun}`);
  const phone = await secondDevice(browser, baseURL!, sub);
  await phone.page.goto("/");
  await phone.page.getByRole("link", { name: "Verdun", exact: true }).click();
  await expect(phone.page).toHaveURL(new RegExp(`/map\\.html\\?project=${verdun}$`));
  await expect(phone.page.locator("#sync-status")).toHaveText("Synced");

  await page.goto("/");
  await page.getByRole("button", { name: "Delete Verdun" }).click();
  await page.getByRole("button", { name: "Delete the project" }).click();
  await expect(live(page)).toHaveText("Project Verdun deleted.");
  await expect.poll(async () => await serverRecords(context)).toEqual(["project/first"]);

  await shown(phone.page);
  await expect(phone.page).toHaveURL(/\/index\.html\?missing=1$/);
  await expect(phone.page.getByText("That project is no longer here.")).toBeVisible();
  await expect(phone.page.getByRole("link", { name: "Verdun", exact: true })).toHaveCount(0);
  await phone.context.close();
});

test("a device given only rows an older CityLoom wrote, under bare keys, shows them in the first project", async ({
  browser,
  baseURL,
}) => {
  test.slow(); // three browser contexts on a shared server
  // what an older CityLoom kept for a street: its edit, under the place's bare key
  const older = await anotherBrowser(browser, baseURL!);
  await openStreet(older.page, 0);
  await widen(older.page);
  await expect.poll(async () => Object.keys(await projectEdits(older.page, "first")).length).toBe(1);
  const edits = await projectEdits(older.page, "first");
  const [key] = Object.keys(edits);
  await older.context.close();

  // an account storing its work on the server, made on a browser with nothing to send
  const sub = unique();
  const seeder = await cleanBrowser(browser, baseURL!);
  await loginAs(seeder.context, baseURL!, { sub, name: "Ada", email: "ada@example.org" });
  await seeder.page.goto("/");
  await chooseProvider(seeder.page, "fake");
  await expect(seeder.page).toHaveURL(/\/account\.html$/);
  await seeder.page.getByRole("radio", { name: SERVER }).click();
  await expect(live(seeder.page)).toHaveText(
    "Your work was merged with your account: 0 places sent, 0 places received.",
  );
  expect(await serverRecords(seeder.context)).toEqual([]);
  // the older CityLoom's write: the bare key, and no project record
  const cookie = (await seeder.context.cookies()).map((c) => `${c.name}=${c.value}`).join("; ");
  const put = await seeder.context.request.put("/api/work", {
    headers: { cookie, origin: new URL(baseURL!).origin }, // a write needs the site's own Origin
    data: {
      records: [
        { kind: "street", key, base_rev: 0, edited_at: new Date().toISOString(), deleted: false, body: edits[key] },
      ],
    },
  });
  expect(put.status()).toBe(200);
  expect((await put.json()).results[0].status).toBe("accepted");
  expect(await serverRecords(seeder.context)).toEqual([`street/${key}`]);
  await seeder.context.close();

  const tablet = await cleanBrowser(browser, baseURL!);
  await signInAtHome(tablet.page, tablet.context, baseURL!, sub);
  await expect(tablet.page.getByRole("link", { name: "First project", exact: true })).toHaveAttribute(
    "href",
    "map.html?project=first",
  );
  await expect(tablet.page.locator("li.record")).toHaveCount(1);
  expect(await projectEdits(tablet.page, "first")).toEqual(edits);
  await tablet.context.close();
});

/** A one-pixel PNG, as a photo to choose. */
const PICTURE = {
  name: "crossing.png",
  mimeType: "image/png",
  buffer: Buffer.from(
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==",
    "base64",
  ),
};

/** Opens the map's Presentation level. */
async function openPresentation(page: Page) {
  await page.locator("#map-go-presentation").click();
  await expect(page.locator("#presentation-slot .presentation-step")).toHaveCount(1);
}

test("a photo added on one device is shown on another, and removing it removes it there", async ({
  page,
  context,
  browser,
  baseURL,
}) => {
  test.slow(); // two browser contexts, the map opened twice
  const sub = await storingAccount(page, context, baseURL!);
  await page.goto("/map.html");
  // a step to hold the photo, without picking a place on the map
  await page.evaluate(() =>
    localStorage.setItem(
      "cityloom-presentation@first",
      JSON.stringify({ version: 1, language: "en", title: "Talk", steps: [{ place: "n1" }] }),
    ),
  );
  await page.reload();
  await openPresentation(page);
  const chooser = page.waitForEvent("filechooser");
  await page.locator('#presentation-slot button[id^="presentation-photo-add-"]').click();
  await (await chooser).setFiles(PICTURE);
  await page.locator('#presentation-slot input[id^="presentation-alt-"]').fill("A wide crossing");
  await page.locator("#presentation-slot").getByRole("button", { name: "Keep photo" }).click();
  await expect.poll(async () => await serverKinds(context)).toEqual(["photo", "presentation", "project"]);

  const phone = await secondDevice(browser, baseURL!, sub);
  await openPresentation(phone.page);
  const image = phone.page.locator("#presentation-slot .presentation-photo img");
  await expect(image).toHaveAttribute("alt", "A wide crossing");
  await expect.poll(() => image.evaluate((img: HTMLImageElement) => img.naturalWidth)).toBeGreaterThan(0);
  await expect(phone.page.locator("#sync-status")).toHaveText("Synced");
  expect(await storedPhotos(phone.page)).toHaveLength(1);

  await page.locator('#presentation-slot button[id^="presentation-photo-remove-"]').click();
  // a removal stays as a tombstone, which a pull from the start does not list
  await expect.poll(async () => await serverKinds(context)).toEqual(["presentation", "project"]);
  await shown(phone.page);
  await expect(image).toHaveCount(0);
  // the bytes too: on this device once the server had the removal, on the other once it pulled it
  await expect.poll(() => storedPhotos(page)).toEqual([]);
  await expect.poll(() => storedPhotos(phone.page)).toEqual([]);
  await phone.context.close();
});

/** The line of each step of the presentation this browser keeps. */
const presentationSteps = (page: Page): Promise<string[]> =>
  page.evaluate(() =>
    JSON.parse(localStorage.getItem("cityloom-presentation@first") ?? '{"steps":[]}').steps.map(
      (s: { line?: string }) => s.line ?? "",
    ),
  );

test("steps and words put in a presentation on two devices apart are on both", async ({
  page,
  context,
  browser,
  baseURL,
}) => {
  test.slow(); // two browser contexts, the map opened twice
  const sub = await storingAccount(page, context, baseURL!);
  await page.goto("/map.html");
  await mapReady(page);
  await pick(page, "street");
  await page.locator("#map-add-to-presentation").click();
  await expect.poll(async () => await serverKinds(context)).toEqual(["presentation", "project"]);
  const phone = await secondDevice(browser, baseURL!, sub);
  await openPresentation(phone.page);
  await expect(phone.page.locator("#sync-status")).toHaveText("Synced");

  await phone.context.setOffline(true);
  const line = (p: Page) => p.locator('#presentation-slot input[id^="presentation-step-line-"]').first();
  await line(phone.page).fill("From the phone");
  await line(phone.page).blur();
  await expect(phone.page.locator("#sync-status")).toHaveText("Not synced yet");

  const before = (await serverWork(context)).body.rev;
  const added = await pick(page, "junction");
  await page.locator("#map-add-to-presentation").click();
  await expect.poll(async () => (await serverWork(context)).body.rev).toBeGreaterThan(before);

  await phone.context.setOffline(false);
  await phone.page.evaluate(() => window.dispatchEvent(new Event("online")));
  await expect(phone.page.locator("#sync-status")).toHaveText("Synced");
  await shown(page);
  await expect.poll(() => presentationSteps(page)).toEqual(["From the phone", ""]);
  expect(await presentationSteps(phone.page)).toEqual(["From the phone", ""]);
  await expect(line(phone.page)).toHaveValue("From the phone");
  await expect(phone.page.locator("#presentation-slot .presentation-place").nth(1)).toContainText(added);
  await phone.context.close();
});

/** The bodies this page sends to ask for a town's streets, and the pre-built tiles it fetches. */
function roadRequests(page: Page) {
  const areas: unknown[] = [];
  const tiles: string[] = [];
  page.on("request", (r) => {
    const path = new URL(r.url()).pathname;
    if (path === "/api/area") areas.push(r.postDataJSON());
    // every page preloads an index before it knows its project's place
    else if (path.startsWith("/data/metro") && !path.endsWith("/index.json")) tiles.push(path);
  });
  return { areas, tiles };
}

/** The checksum this browser keeps with the streets of the place at `key`. */
const keptChecksum = (page: Page, key: string) =>
  page.evaluate((key) => localStorage.getItem(`cityloom-checksum:${key}`), key);

// The server's own test list and cut (`CITYLOOM_PLACES`, playwright.config.ts): the Plateau, listed with no `city`. It
// lies inside Montréal's box, so only the date its area carries sends both devices to the server rather than the tiles.
test("a project made in a town opens on the same streets on another device", async ({
  page,
  context,
  browser,
  baseURL,
}) => {
  test.slow(); // two browser contexts on a shared server, and the first run imports the place
  const sub = await storingAccount(page, context, baseURL!);
  await page.unroute("**/data/places.json"); // the server's list, not the fixtures' empty one
  const laptop = roadRequests(page);
  const id = await createProject(page, "Town study", "Le Plateau-Mont-Royal");
  await expect(live(page)).toHaveText("The map of Town study is ready.", { timeout: 30_000 });
  const listed = await (await page.request.get("/data/places.json")).json();
  const asked = { lat: 45.5258, lon: -73.5982, data: listed.data };
  expect(laptop.areas).toEqual([asked]);
  await expect.poll(async () => await serverRecords(context)).toContain(`project/${id}`);

  const phone = await secondDevice(browser, baseURL!, sub);
  const errors: string[] = [];
  phone.page.on("pageerror", (e) => errors.push(e.message));
  const tablet = roadRequests(phone.page);
  await phone.page.goto("/");
  await phone.page.getByRole("link", { name: "Town study", exact: true }).click();
  const there = await placesOnMap(phone.page);
  expect(tablet.areas).toEqual([asked]);

  await page.goto(`/map.html?project=${id}`);
  expect(there.streets.length).toBeGreaterThan(0);
  expect(await placesOnMap(page)).toEqual(there);
  const key = `45.5258,-73.5982/${listed.data}`;
  const checksum = await keptChecksum(page, key);
  expect(checksum).toMatch(new RegExp(`^${listed.data}\\+i\\d+$`));
  expect(await keptChecksum(phone.page, key)).toBe(checksum);
  expect([...laptop.tiles, ...tablet.tiles], "no pre-built tile is read").toEqual([]);
  expect(errors).toEqual([]);
  await phone.context.close();
});
