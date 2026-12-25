// Sharing a design by a link (#221), against the real server: a signed-in person shares a project, and anyone with the
// link (another browser, signed out) opens a copy of it read-only. Links that cannot open say why, in the page's
// language, and keep nothing.

import type { Page } from "@playwright/test";

import { newAccount, requireServer } from "./account-helpers";
import { anotherBrowser, expect, forgive, live, openStreet, placesOnMap, test } from "./fixtures";
import { counter, heading, JUNCTION, keep, serveWorkerWorld, stage } from "./present-helpers";

test.beforeEach(async ({ request }) => requireServer(request));

const RING = [
  [-73.6, 45.52],
  [-73.59, 45.52],
  [-73.59, 45.53],
  [-73.6, 45.52],
];
const RULES = { version: 1, restrictions: { "r-1": { name: "Shared zone", rule: { kind: "car_free" }, ring: RING } } };
const MADE_UP = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
const REFUSED = "This design is open read-only: nothing can be changed.";

/** A street of the first project widened by one step, and an area rule kept beside it. Says the streets' edits. */
async function design(page: Page) {
  await openStreet(page);
  await page.locator("#wrap").focus();
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("+");
  await expect(page.locator("#tb-changes")).toHaveText("1");
  await page.goto("/map.html");
  await page.evaluate((rules) => localStorage.setItem("cityloom-restrictions@first", JSON.stringify(rules)), RULES);
  return page.evaluate(() => JSON.parse(localStorage.getItem("cityloom-edits@first")!).streets);
}

/** Shares the first project from its row on the home page; says the link. */
async function share(page: Page) {
  await page.goto("/index.html");
  await page.locator("#project-share-first").click();
  await expect(page).toHaveURL(/\/share\.html\?project=first$/);
  await expect(page.locator("#sharing-heading")).toHaveText("Share First project");
  await expect(page.locator("#sharing-create")).toBeEnabled();
  await page.locator("#sharing-create").click();
  await expect(live(page)).toHaveText(/^Share link created\. It works until \w+ \d+, \d{4}\.$/);
  const field = page.locator(".record input").first();
  await expect(field).toBeFocused();
  const link = await field.inputValue();
  expect(link).toMatch(/\/share\.html#[A-Za-z0-9_-]{43}$/);
  return link;
}

/** The page of the share link `hash` in a browser of its own, signed out. */
async function opened(browser: Parameters<typeof anotherBrowser>[0], baseURL: string, hash: string, lang = "en") {
  const other = await anotherBrowser(browser, baseURL);
  await other.context.addInitScript((lang) => localStorage.setItem("cityloom-lang", lang), lang);
  await other.page.goto(`/share.html#${hash}`);
  return other;
}

test(
  "a project shared by a signed-in person opens read-only, rules and all, for anyone with the link",
  { tag: "@smoke" },
  async ({ page, context, baseURL, browser }) => {
    await newAccount(page, context, baseURL!);
    const streets = await design(page);
    const link = await share(page);
    await expect(page.locator(".record .form-field__hint").first()).toHaveText(/^Works until /);
    // Copying puts the link on the clipboard and says so beside the button.
    await context.grantPermissions(["clipboard-read", "clipboard-write"]);
    await page
      .locator(".record")
      .getByRole("button", { name: /^Copy link/ })
      .click();
    await expect(page.locator(".record .copy-button__outcome")).toHaveText("Link copied.");
    expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(link);

    const other = await anotherBrowser(browser, baseURL!);
    // The link's secret goes to the server in a header only: no address the page fetches holds it (the page's own
    // address keeps it after `#`, which is never sent).
    const token = link.split("#")[1];
    const asked: { url: string; header?: string }[] = [];
    other.page.on("request", (request) => {
      if (request.resourceType() !== "document")
        asked.push({ url: request.url(), header: request.headers()["share-token"] });
    });
    await other.page.goto(link);
    await expect(other.page).toHaveURL(/\/map\.html\?project=s-[0-9a-f]{12}&view=1$/);
    const copy = new URL(other.page.url()).searchParams.get("project")!;
    expect(asked.filter((r) => r.url.includes(token))).toEqual([]);
    expect(asked.filter((r) => r.header === token).map((r) => new URL(r.url).pathname)).toEqual(["/api/share"]);
    await expect(other.page.locator("#read-only-tag")).toBeVisible();
    // the edited street and the area rule are there
    expect(
      await other.page.evaluate((id) => JSON.parse(localStorage.getItem(`cityloom-edits@${id}`)!).streets, copy),
    ).toEqual(streets);
    if ((await other.page.locator("#notes-toggle").getAttribute("aria-expanded")) === "false")
      await other.page.locator("#notes-toggle").click();
    await other.page.locator("#map-go-areas").click();
    await expect(other.page.locator("#areas")).toContainText("Shared zone");
    await expect(other.page.locator("#declare-area")).toHaveCount(0);
    // a street opens read-only, and its edits are refused
    const href = (await placesOnMap(other.page)).streets[0];
    await other.page.goto(`/${href}&project=${copy}&view=1`);
    await expect(other.page.locator("#read-only-tag")).toBeVisible();
    await expect(other.page.locator("#tb-changes")).toHaveText("1");
    await other.page.locator("#wrap").focus();
    await other.page.keyboard.press("ArrowRight");
    await other.page.keyboard.press("+");
    await expect(live(other.page)).toHaveText(REFUSED);
    // even without `view=1` in its address the copy is only looked at
    await other.page.goto(`/${href}&project=${copy}`);
    await expect(other.page.locator("#read-only-tag")).toBeVisible();
    // no new project is listed as the person's own
    await other.page.goto("/index.html");
    await expect(other.page.locator(".record")).toHaveCount(1);
    await expect(other.page.locator(".record")).toContainText("First project");
    await other.context.close();
  },
);

test("a shared design is forked by keyboard into a project of one's own, whose edits leave the shared copy as it was", async ({
  page,
  context,
  baseURL,
  browser,
}) => {
  await newAccount(page, context, baseURL!);
  const streets = await design(page);
  const link = await share(page);

  const other = await opened(browser, baseURL!, link.split("#")[1]);
  await expect(other.page).toHaveURL(/\/map\.html\?project=s-[0-9a-f]{12}&view=1$/);
  const copy = new URL(other.page.url()).searchParams.get("project")!;
  const href = (await placesOnMap(other.page)).streets[0];
  await other.page.goto(`/${href}&project=${copy}&view=1`);
  await expect(other.page.locator("#read-only-tag")).toBeVisible();
  const fork = other.page.locator("#fork-btn");
  await expect(fork).toHaveText("Edit a copy");
  await expect(fork).toHaveAccessibleDescription(/^Adds a copy of this design to your projects/);
  await fork.focus();
  await other.page.keyboard.press("Enter");
  await expect(live(other.page)).toHaveText(
    "A copy of First project is now one of your projects. Open it to make changes.",
  );
  const open = other.page.locator("#fork-open");
  await expect(open).toBeFocused();
  await expect(fork).toHaveCount(0);
  // said where it can be seen too, in place of the invitation
  await expect(other.page.locator(".fork-notice p")).toHaveText(
    "A copy of First project is now one of your projects. Open it to make changes.",
  );
  const forked = new URL(await open.getAttribute("href")!, baseURL).searchParams.get("project")!;
  expect(forked).toMatch(/^p-[0-9a-f]{12}$/);

  // the fork opens on the same street, to edit: not read-only, the shared edit there, and a new edit taken
  await other.page.keyboard.press("Enter");
  await expect(other.page).toHaveURL(new RegExp(`project=${forked}$`));
  await expect(other.page.locator("#read-only-tag")).toHaveCount(0);
  await expect(other.page.locator("#tb-changes")).toHaveText("1");
  await other.page.locator("#wrap").focus();
  await other.page.keyboard.press("ArrowRight");
  await other.page.keyboard.press("+");
  // the shared change and this one: the edit is taken, not refused as on the copy
  await expect(other.page.locator("#tb-changes")).toHaveText("2");
  await expect(live(other.page)).not.toHaveText(REFUSED);
  await expect
    .poll(() => other.page.evaluate((id) => JSON.parse(localStorage.getItem(`cityloom-edits@${id}`)!).streets, forked))
    .not.toEqual(streets);
  // the shared copy is as it was shared, and still only looked at
  expect(
    await other.page.evaluate((id) => JSON.parse(localStorage.getItem(`cityloom-edits@${id}`)!).streets, copy),
  ).toEqual(streets);
  // the fork is listed as the person's own; rules came with it
  await other.page.goto("/index.html");
  await expect(other.page.locator(".record")).toHaveCount(2);
  expect(
    await other.page.evaluate((id) => JSON.parse(localStorage.getItem(`cityloom-restrictions@${id}`)!), forked),
  ).toEqual(RULES);
  // what the creator shared is unchanged: the link still opens the design as it was
  const again = await opened(browser, baseURL!, link.split("#")[1]);
  await expect(again.page).toHaveURL(/\/map\.html\?project=s-[0-9a-f]{12}&view=1$/);
  const fresh = new URL(again.page.url()).searchParams.get("project")!;
  expect(
    await again.page.evaluate((id) => JSON.parse(localStorage.getItem(`cityloom-edits@${id}`)!).streets, fresh),
  ).toEqual(streets);
  await again.context.close();
  await other.context.close();
});

test("the fork is offered and said in French", async ({ page, context, baseURL, browser }) => {
  await newAccount(page, context, baseURL!);
  await design(page);
  const link = await share(page);
  const other = await opened(browser, baseURL!, link.split("#")[1], "fr-CA");
  await expect(other.page).toHaveURL(/\/map\.html\?project=s-[0-9a-f]{12}&view=1$/);
  await expect(other.page.locator("#fork-btn")).toHaveText("Modifier une copie");
  await other.page.locator("#fork-btn").focus();
  await other.page.keyboard.press("Enter");
  await expect(live(other.page)).toHaveText(
    "Une copie de First project fait maintenant partie de vos projets. Ouvrez-la pour la modifier.",
  );
  await expect(other.page.locator("#fork-open")).toHaveText("Ouvrir votre copie");
  await other.context.close();
});

test("a made-up link says no shared design has it, in English and in French, and keeps nothing", async ({
  page,
  errors,
}) => {
  for (const [lang, words] of [
    ["en", "No shared design has this link."],
    ["fr-CA", "Aucun aménagement partagé n’a ce lien."],
  ]) {
    await page.goto("/index.html");
    await page.evaluate((lang) => localStorage.setItem("cityloom-lang", lang), lang);
    const before = await page.evaluate(() => Object.keys(localStorage).sort());
    await page.goto(`/share.html#${MADE_UP}`);
    await expect(page.getByRole("alert")).toContainText(words);
    await expect(page).toHaveURL(new RegExp(`/share\\.html#${MADE_UP}$`));
    expect(await page.evaluate(() => Object.keys(localStorage).sort())).toEqual(before);
  }
  forgive(errors, /status of 404/);
});

test("a link that is not whole is refused without asking the server", async ({ page }) => {
  let asked = false;
  await page.route("**/api/share", (route) => {
    asked = true;
    return route.continue();
  });
  await page.goto("/share.html#short");
  await expect(page.getByRole("alert")).toContainText("This is not a whole share link.");
  expect(asked).toBe(false);
});

test("a share its creator deleted says so", async ({ page, context, baseURL, browser }) => {
  await newAccount(page, context, baseURL!);
  const link = await share(page);
  const token = link.split("#")[1];
  await page.locator(`#sharing-delete-${token}`).click();
  await expect(page.locator("#sharing-delete-safe")).toBeFocused();
  await expect(page.locator("#sharing-delete-question")).toHaveText(
    /^Delete the share link that works until \w+ \d+, \d{4}\? Anyone who has it will no longer be able to open the design\./,
  );
  await page.keyboard.press("Escape");
  await expect(page.locator(`#sharing-delete-${token}`)).toBeFocused();
  await expect(page.locator(".record")).toHaveCount(1);
  await page.locator(`#sharing-delete-${token}`).click();
  await page.locator("#sharing-delete-yes").click();
  await expect(live(page)).toHaveText("Share link deleted. Anyone who opens it is told it was deleted.");
  await expect(page.locator(".record")).toHaveCount(0);
  await expect(page.locator("#sharing-create")).toBeFocused();

  const other = await opened(browser, baseURL!, token);
  await expect(other.page.getByRole("alert")).toContainText("The person who shared this design deleted it.");
  await other.context.close();
});

test("an expired share says it has expired, in English and in French", async ({ page, errors }) => {
  await page.route("**/api/share", (route) => route.fulfill({ status: 410, json: { error: "expired" } }));
  await page.goto(`/share.html#${MADE_UP}`);
  await expect(page.getByRole("alert")).toContainText(
    "This shared design has expired: a share link works for 90 days. Ask the person who shared it for a new link.",
  );
  await page.locator("#account-btn").click();
  await page.locator('[data-lang="fr-CA"]').click();
  await expect(page.getByRole("alert")).toContainText("Cet aménagement partagé a expiré");
  forgive(errors, /status of 410/);
});

test("signed out, the share page says to sign in and makes no link", async ({ page }) => {
  await page.goto("/share.html?project=first");
  await expect(page.locator("#sharing-blocked")).toHaveText(
    "Sign in to share this project: the server keeps shared copies for your account.",
  );
  await expect(page.locator("#sharing-create")).toBeDisabled();
});

test("deleting a project deletes its share links first, so its link then says it was deleted", async ({
  page,
  context,
  baseURL,
  browser,
}) => {
  await newAccount(page, context, baseURL!);
  const link = await share(page);
  const token = link.split("#")[1];
  await page.goto("/index.html");
  await page.locator("#project-delete-first").click();
  await expect(page.locator("#project-delete-question")).toHaveText(
    "Delete First project and everything in it? Its share link made on this device stops working too. This cannot be undone.",
  );
  await page.locator("#project-delete-yes").click();
  await expect(live(page)).toHaveText("Project First project deleted.");

  const other = await opened(browser, baseURL!, token);
  await expect(other.page.getByRole("alert")).toContainText("The person who shared this design deleted it.");
  await other.context.close();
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

/** The one photo of the presentation the map page shows: there, described and drawn. */
async function photoIsShown(page: Page) {
  await page.locator("#map-go-presentation").click();
  const image = page.locator("#presentation-slot .presentation-photo img");
  await expect(image).toHaveAttribute("alt", "A wide crossing");
  await expect.poll(() => image.evaluate((img: HTMLImageElement) => img.naturalWidth)).toBeGreaterThan(0);
}

test("a presentation's photo travels in the link to the copy, and from the copy to the fork", async ({
  page,
  context,
  baseURL,
  browser,
}) => {
  test.slow(); // two browsers, the map opened three times
  await newAccount(page, context, baseURL!);
  await page.goto("/map.html");
  // a step to hold the photo, without picking a place on the map
  await page.evaluate(() =>
    localStorage.setItem(
      "cityloom-presentation@first",
      JSON.stringify({ version: 1, language: "en", title: "Talk", steps: [{ place: "n1" }] }),
    ),
  );
  await page.reload();
  await page.locator("#map-go-presentation").click();
  const chooser = page.waitForEvent("filechooser");
  await page.locator('#presentation-slot button[id^="presentation-photo-add-"]').click();
  await (await chooser).setFiles(PICTURE);
  await page.locator('#presentation-slot input[id^="presentation-alt-"]').fill("A wide crossing");
  await page.locator("#presentation-slot").getByRole("button", { name: "Keep photo" }).click();
  await expect(page.locator("#presentation-slot .presentation-photo img")).toHaveCount(1);
  const link = await share(page);

  const other = await opened(browser, baseURL!, link.split("#")[1]);
  await expect(other.page).toHaveURL(/\/map\.html\?project=s-[0-9a-f]{12}&view=1$/);
  await photoIsShown(other.page);
  await other.page.locator("#fork-btn").click();
  await other.page.locator("#fork-open").click();
  await expect(other.page).toHaveURL(/project=p-[0-9a-f]{12}$/);
  await photoIsShown(other.page);
  await other.context.close();
});

test("the presentation link opens the presentation at its first step, in its language, read-only, and it can be made ready offline", async ({
  page,
  context,
  baseURL,
  browser,
}) => {
  test.slow(); // two browsers, and the files kept
  await newAccount(page, context, baseURL!);
  await page.goto("/map.html");
  // no presentation yet: a link opens the design, and no other is offered
  await share(page);
  await expect(page.locator(".record input")).toHaveCount(1);
  await keep(page, "fr");
  const link = await share(page);
  const token = link.split("#")[1];
  const field = page.locator(`#sharing-present-${token}`);
  await expect(field).toHaveAccessibleName(/^Presentation link that works until /);
  // the link made before the presentation still offers none
  await expect(page.locator(".record")).toHaveCount(2);
  await expect(page.getByRole("button", { name: /^Copy presentation link/ })).toHaveCount(1);
  await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  await page.getByRole("button", { name: /^Copy presentation link/ }).click();
  await expect(page.locator(".copy-button__outcome", { hasText: "Link copied." })).toBeVisible();
  const present = await page.evaluate(() => navigator.clipboard.readText());
  expect(present).toBe(await field.inputValue());
  expect(present).toBe(link.replace("/share.html#", "/share.html?present=1#"));

  // The clerk's computer: no account, in English, its first visit. The streets are held back, to see the wait.
  const clerk = await anotherBrowser(browser, baseURL!, { locale: "en-US", serviceWorkers: "allow" });
  await serveWorkerWorld(clerk.context);
  let arrive = () => {};
  const held = new Promise<void>((resolve) => (arrive = resolve));
  await clerk.page.route("**/data/metro/index.json", async (route) => {
    await held;
    await route.fallback();
  });
  await clerk.page.goto(present);
  await expect(clerk.page).toHaveURL(/\/present\.html\?project=s-[0-9a-f]{12}&view=1$/);
  await expect(clerk.page.locator("#city-loading")).toHaveText("Chargement des rues…");
  await expect(clerk.page.locator("html")).toHaveAttribute("lang", "fr-CA");
  arrive();
  await expect(stage(clerk.page)).toHaveAttribute("data-kind", "title");
  await expect(heading(clerk.page)).toHaveText("Safer streets");
  await expect(counter(clerk.page)).toHaveText("1 / 4");
  await expect(clerk.page.locator("html")).toHaveAttribute("lang", "fr-CA");
  await expect(clerk.page.locator("#present-start")).toHaveText("Démarrer en plein écran");
  expect(await clerk.page.evaluate(() => localStorage.getItem("cityloom-lang"))).toBe("en");

  // leaving goes to the shared design, only to read
  await clerk.page.keyboard.press("Escape");
  await expect(clerk.page).toHaveURL(/\/map\.html\?project=s-[0-9a-f]{12}&view=1$/);
  await expect(clerk.page.locator("#read-only-tag")).toBeVisible();

  // the link again, made ready, and the copy runs with no connection
  await clerk.page.goto(present);
  await expect(clerk.page.locator("#present-start")).toBeVisible();
  await clerk.page.locator("#presentation-offline-make").click();
  const ready = clerk.page.locator(".presentation-offline .status-tag");
  await expect(ready).toHaveText(/^Prête à fonctionner hors ligne/, { timeout: 30_000 });
  await clerk.page.unrouteAll({ behavior: "wait" });
  await clerk.context.unrouteAll({ behavior: "wait" });
  await clerk.context.setOffline(true);
  expect((await clerk.page.reload())!.fromServiceWorker()).toBe(true);
  await expect(ready).toHaveText(/^Prête à fonctionner hors ligne/);
  await clerk.page.keyboard.press("PageDown");
  await expect(counter(clerk.page)).toHaveText("2 / 4");
  await expect(heading(clerk.page)).toHaveText(JUNCTION.title);

  // leaving has no page to go back to: the presentation stays, at its title, and says why
  await clerk.page.locator("#present-leave").click();
  await expect(counter(clerk.page)).toHaveText("1 / 4");
  await expect(clerk.page.locator(".present-notice")).toHaveText(/^Il n’y a pas de connexion/);
  await expect(clerk.page).toHaveURL(/\/present\.html\?project=s-[0-9a-f]{12}&view=1$/);
  await expect(clerk.page.locator("#present-start")).toBeVisible();
  await clerk.context.close();
});
