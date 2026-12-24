// The real server, not the stubs of account.spec.ts: sign in, the storage choice, linking, unlinking, signing out and deleting, against the server built with the
// fake OpenID provider (`--features test-provider`) and a Postgres.

import type { Response } from "@playwright/test";

import { chooseProvider, loginAs, newAccount, requireServer, unique } from "./account-helpers";
import { anotherBrowser, expect, live, PLATEAU_TILE, test, tileFrom } from "./fixtures";

const METRO_INDEX = {
  lon0: -73.6078,
  lat0: 45.5161,
  dlon: 0.0257,
  dlat: 0.018,
  tiles: ["0_0"],
  checksums: { "0_0": "e2e" },
};

test.beforeEach(async ({ request }) => requireServer(request));

// The merge ends the announcement of the choice: nothing was waiting on a fresh account (the browser's first project
// goes up too, but a project's own record is no place).
const MERGED = "Your work was merged with your account: 0 places sent, 0 places received.";

test.describe("signed out", () => {
  test("every page offers Sign in and the server says nobody is signed in", async ({ page, request }) => {
    expect((await request.get("/api/me")).status()).toBe(401);
    for (const path of ["/index.html", "/map.html", "/account.html"]) {
      await page.goto(path);
      await expect(page.locator("#session-btn")).toHaveText("Sign in");
    }
  });

  test("the menu lists the providers the server has", async ({ page }) => {
    await page.goto("/map.html");
    await page.locator("#session-btn").click();
    await expect(page.locator("#session-menu [data-provider]")).toHaveText(["Fake", "Fake (form post)"]);
    await page.keyboard.press("Escape");
    await expect(page.locator("#session-menu")).toBeHidden();
  });

  test("saying no at the provider comes back with Sign-in cancelled", async ({ page, context, baseURL }) => {
    await loginAs(context, baseURL!, { sub: unique(), deny: true });
    await page.goto("/map.html");
    await chooseProvider(page, "fake");
    await expect(page).toHaveURL(/\/map\.html$/);
    await expect(live(page)).toHaveText("Sign-in cancelled.");
    await expect(page.locator("#session-btn")).toHaveText("Sign in");
  });
});

test.describe("a first sign-in", () => {
  test("goes to the Account page and asks where the work is kept, with nothing chosen for the person", async ({
    page,
    context,
    baseURL,
  }) => {
    await newAccount(page, context, baseURL!);
    await expect(live(page)).toHaveText("Signed in. Choose where your work is kept.");
    await expect(page.getByRole("radio")).toHaveCount(2);
    await expect(page.getByRole("radio", { checked: true })).toHaveCount(0);
    await expect(page.locator("#h-storage")).toBeFocused();
  });

  test(
    "keeps the choice, and the person stays signed in after a reload",
    { tag: "@smoke" },
    async ({ page, context, baseURL }) => {
      await newAccount(page, context, baseURL!);
      await page.getByRole("radio", { name: /Store my work on the server/ }).click();
      await expect(live(page)).toHaveText(MERGED);
      await expect(page.locator("#merge-report")).toHaveText(MERGED);
      await page.reload();
      await expect(page.locator("#session-btn-label")).toHaveText("Ada");
      await expect(page.getByRole("radio", { name: /Store my work on the server/ })).toBeChecked();
      await page.getByRole("radio", { name: /Keep my work on this device only/ }).click();
      // Stopping deletes the server copy: the press is held back until the person confirms, and "No" changes nothing.
      await expect(page.locator("#stop-confirm")).toContainText("This deletes your work from the server");
      await expect(page.locator("#stop-no")).toBeFocused();
      await expect(page.getByRole("radio", { name: /Store my work on the server/ })).toBeChecked();
      await page.locator("#stop-no").click();
      await expect(page.locator("#stop-confirm")).toHaveCount(0);
      await expect(page.getByRole("radio", { name: /Store my work on the server/ })).toBeChecked();
      await page.getByRole("radio", { name: /Keep my work on this device only/ }).click();
      await page.locator("#stop-yes").click();
      await expect(live(page)).toHaveText(
        "Your choice is recorded: keep your work on this device only. The copy on the server was deleted.",
      );
      await page.reload();
      await expect(page.getByRole("radio", { name: /Keep my work on this device only/ })).toBeChecked();
    },
  );

  test("a sign-in from Apple's form post takes the name sent that once", async ({ page, context, baseURL }) => {
    await loginAs(context, baseURL!, {
      sub: unique(),
      email: "relay@privaterelay.example",
      first_time_user: { name: { firstName: "Grace", lastName: "Hopper" } },
    });
    await page.goto("/map.html");
    await chooseProvider(page, "fake-apple");
    await expect(page.locator("#session-btn-label")).toHaveText("Grace Hopper");
    await expect(page.locator("ul[aria-labelledby=h-linked]")).toContainText("relay@privaterelay.example");
  });
});

test.describe("a returning person", () => {
  test("signs out, signs in again to the same account and lands where they were", async ({
    page,
    context,
    baseURL,
  }) => {
    const sub = unique();
    await newAccount(page, context, baseURL!, { sub });
    await page.getByRole("radio", { name: /Store my work on the server/ }).click();
    await expect(live(page)).toHaveText(MERGED);
    await expect(page.locator("#merge-report")).toHaveText(MERGED);
    await page.locator("#session-btn").click();
    await page.getByRole("button", { name: "Sign out" }).first().click();
    await expect(page).toHaveURL(/\/index\.html$/);
    await expect(page.locator("#session-btn")).toHaveText("Sign in");
    await page.reload();
    await expect(page.locator("#session-btn")).toHaveText("Sign in");
    await page.goto("/map.html");
    await chooseProvider(page, "fake");
    await expect(page).toHaveURL(/\/map\.html$/);
    await expect(live(page)).toHaveText("Signed in.");
    await expect(page.locator("#session-btn-label")).toHaveText("Ada");
    await page.goto("/account.html");
    await expect(page.getByRole("radio", { name: /Store my work on the server/ })).toBeChecked();
  });
});

test.describe("linked sign-ins", () => {
  test("a second provider is linked, either signs in afterwards, and one can be unlinked but not the last", async ({
    page,
    context,
    baseURL,
    browser,
  }) => {
    const first = unique();
    const second = unique();
    await newAccount(page, context, baseURL!, { sub: first });
    await expect(page.getByRole("button", { name: "Unlink" })).toHaveCount(0);
    await expect(page.getByText("This is your only sign-in, so it cannot be unlinked.")).toBeVisible();
    await loginAs(context, baseURL!, { sub: second, name: "Ada", email: "second@example.org" });
    await page.getByRole("button", { name: "Link Fake (form post)" }).click();
    await expect(page).toHaveURL(/\/account\.html$/);
    await expect(live(page)).toHaveText("Account linked.");
    await expect(page.locator("ul[aria-labelledby=h-linked] li")).toHaveCount(2);
    // Signing in with the second identity, from a fresh browser context, is the same account.
    const { context: other, page: tab } = await anotherBrowser(browser, baseURL!);
    try {
      await loginAs(other, baseURL!, { sub: second, name: "Ada", email: "second@example.org" });
      await tab.goto("/map.html");
      await chooseProvider(tab, "fake-apple");
      await expect(tab.locator("#session-btn-label")).toHaveText("Ada");
      await tab.goto("/account.html");
      await expect(tab.locator("ul[aria-labelledby=h-linked] li")).toHaveCount(2);
    } finally {
      await other.close();
    }
    // Unlink the first: one is left, and the last cannot be unlinked.
    await page
      .getByRole("button", { name: /^Unlink Fake \(/ })
      .first()
      .click();
    await expect(live(page)).toHaveText("Sign-in unlinked.");
    await expect(page.locator("ul[aria-labelledby=h-linked] li")).toHaveCount(1);
    await expect(page.getByRole("button", { name: "Unlink" })).toHaveCount(0);
  });

  test("an identity that belongs to another account is refused and nothing changes", async ({
    page,
    context,
    baseURL,
    browser,
  }) => {
    const theirs = unique();
    const { context: other, page: tab } = await anotherBrowser(browser, baseURL!);
    try {
      await newAccount(tab, other, baseURL!, { sub: theirs, name: "Bob" });
      await newAccount(page, context, baseURL!);
      await loginAs(context, baseURL!, { sub: theirs });
      // Bob signed in with the provider "fake", so a conflict needs the same provider: every enabled provider is
      // offered for linking, the one already linked included. (`exact`: "Link Fake" is also a prefix of the other.)
      await page.getByRole("button", { name: "Link Fake", exact: true }).click();
      await expect(page).toHaveURL(/\/account\.html$/);
      await expect(live(page)).toContainText("is already linked to another CityLoom account.");
      await expect(page.locator("ul[aria-labelledby=h-linked] li")).toHaveCount(1);
    } finally {
      await other.close();
    }
  });
});

test.describe("the header", () => {
  test("shows the person's name in French too", async ({ page, context, baseURL }) => {
    await page.addInitScript(() => localStorage.setItem("cityloom-lang", "fr"));
    await loginAs(context, baseURL!, { sub: unique(), name: "Zoë", email: "zoe@example.org" });
    await page.goto("/map.html");
    await chooseProvider(page, "fake");
    await expect(page).toHaveURL(/\/account\.html$/);
    await expect(page.locator("html")).toHaveAttribute("lang", "fr-CA");
    await expect(page.locator("#session-btn-label")).toHaveText("Zoë");
  });

  test("signing out from the menu puts focus back on the menu button", async ({ page, context, baseURL }) => {
    await loginAs(context, baseURL!, { sub: unique(), name: "Ada", email: "ada@example.org" });
    await page.goto("/map.html");
    await chooseProvider(page, "fake");
    await expect(page).toHaveURL(/\/account\.html$/);
    await expect(page.locator("#session-btn-label")).toHaveText("Ada");
    await page.goto("/map.html");
    await expect(page.locator("#session-btn-label")).toHaveText("Ada");
    await page.locator("#session-btn").click();
    await page.getByRole("button", { name: "Sign out" }).first().click();
    await expect(page.locator("#session-btn")).toHaveText("Sign in");
    await expect(page.locator("#session-btn")).toBeFocused();
  });
});

test.describe("deleting the account", () => {
  test("asks in the page, never in a dialog, then leaves no account behind", async ({ page, context, baseURL }) => {
    const dialogs: string[] = [];
    page.on("dialog", (d) => {
      dialogs.push(d.message());
      void d.dismiss();
    });
    const sub = unique();
    await newAccount(page, context, baseURL!, { sub });
    await page.getByRole("button", { name: "Delete account…" }).click();
    await expect(page.getByText(/Railway/)).toBeVisible();
    await expect(page.locator("#delete-no")).toBeFocused();
    await page.locator("#delete-no").click();
    await expect(page.locator("#delete-btn")).toBeFocused();
    await expect(page.locator("#session-btn-label")).toHaveText("Ada");
    await page.getByRole("button", { name: "Delete account…" }).click();
    await page.getByRole("button", { name: "Delete my account" }).click();
    await expect(page).toHaveURL(/\/index\.html$/);
    await expect(page.locator("#session-btn")).toHaveText("Sign in");
    // The same identity now makes a brand new account, which asks where to keep the work again.
    await page.goto("/map.html");
    await chooseProvider(page, "fake");
    await expect(page).toHaveURL(/\/account\.html$/);
    await expect(page.getByRole("radio", { checked: true })).toHaveCount(0);
    expect(dialogs).toEqual([]);
  });
});

// The offline worker (CLM-127) answers for the files a copy may hold only: sign-in and the sync go past it.
test.describe("with the offline worker installed", () => {
  test.use({ serviceWorkers: "allow" });

  test("signing in and a round of the sync are not answered by the worker", async ({ page, context, baseURL }) => {
    // the worker's own requests go past `page.route`, which serves the road tiles to every spec
    await context.route("**/data/metro/index.json", (route) => route.fulfill({ json: METRO_INDEX }));
    await context.route("**/data/metro/0_0.json", (route) => route.fulfill(tileFrom(PLATEAU_TILE)));
    await page.goto("/map.html");
    await page.waitForFunction(() => !!navigator.serviceWorker.controller);

    const answered: Response[] = [];
    page.on("response", (response) => answered.push(response));
    await newAccount(page, context, baseURL!);
    await page.getByRole("radio", { name: /Store my work on the server/ }).click();
    await expect(live(page)).toHaveText(MERGED);
    expect(await page.evaluate(() => !!navigator.serviceWorker.controller)).toBe(true);

    const paths = (responses: Response[]) => responses.map((r) => new URL(r.url()).pathname);
    expect(paths(answered)).toEqual(expect.arrayContaining(["/account.html", "/api/me", "/api/work"]));
    const ofWorker = paths(answered.filter((r) => r.fromServiceWorker()));
    // it did stand between, for the site's files
    expect(ofWorker.filter((path) => path.startsWith("/v/")).length).toBeGreaterThan(0);
    expect(ofWorker.filter((path) => !/^\/(v|data|glyphs)\/|^\/boot\.js$/.test(path))).toEqual([]);
  });
});
