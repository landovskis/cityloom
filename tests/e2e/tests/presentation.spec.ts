import { fileURLToPath } from "node:url";

import type { Locator, Page } from "@playwright/test";

import { expect, live, mapReady, mapStill, test } from "./fixtures";

// The presentation of a project (CLM-125), made from the map: places added from their level, worded, reordered and
// removed in the Presentation panel, kept over a reload and only shown where the design is open read-only. What only
// the wasm build does is covered here: where the focus lands after a move or a removal, what is announced, a row drawn
// again after an edit, and the whole panel by keyboard.

const KEY = "cityloom-presentation@first";

const slot = (page: Page) => page.locator("#presentation-slot");
const steps = (page: Page) => page.locator("#presentation-slot .presentation-step");
const stepNames = (page: Page) => page.locator("#presentation-slot .presentation-place");
const titleOf = (step: Locator) => step.locator('input[id^="presentation-step-title-"]');
const lineOf = (step: Locator) => step.locator('input[id^="presentation-step-line-"]');
const upOf = (step: Locator) => step.locator('button[id^="presentation-up-"]');
const downOf = (step: Locator) => step.locator('button[id^="presentation-down-"]');
const removeOf = (step: Locator) => step.locator('button[id^="presentation-remove-"]');

/** The element with exactly this id: a step's holds its place's key, which is no CSS name. */
const byId = (page: Page, id: string) => page.locator(`[id="${id}"]`);

/** The presentation as the browser keeps it. */
const kept = (page: Page) => page.evaluate((key) => localStorage.getItem(key), KEY);

async function openMap(page: Page, query = "") {
  await page.goto(`/map.html${query}`);
  await mapReady(page);
  await expect(page.locator("#map-go-presentation")).toBeVisible();
}

/** Where a place of the `kind` is under the pointer, in page pixels, with nothing else there and no panel over it. */
const spot = (page: Page, kind: "junction" | "street") =>
  page.evaluate((kind) => {
    const map = (window as any).cityloomMap;
    const r = map.getCanvas().getBoundingClientRect();
    const layer = kind === "junction" ? "places-junction" : "places-street";
    for (const f of map.queryRenderedFeatures({ layers: [layer] })) {
      const g = f.geometry;
      // a street: the middles of its segments, as its ends lie on a junction's ground
      const at: number[][] =
        g.type === "Point"
          ? [g.coordinates]
          : g.type === "LineString"
            ? g.coordinates.slice(1).map((c: number[], i: number) => {
                const d = g.coordinates[i];
                return [(c[0] + d[0]) / 2, (c[1] + d[1]) / 2];
              })
            : [];
      for (const c of at) {
        const p = map.project(c);
        const x = r.left + p.x;
        const y = r.top + p.y;
        if (p.x < 8 || p.y < 8 || p.x > r.width - 8 || p.y > r.height - 8) continue;
        if (document.elementFromPoint(x, y) !== map.getCanvas()) continue;
        const box = [
          [p.x - 8, p.y - 8],
          [p.x + 8, p.y + 8],
        ];
        const layers =
          kind === "junction" ? ["places-junction"] : ["places-junction-hit", "places-ground", "places-street"];
        const there = new Set(map.queryRenderedFeatures(box, { layers }).map((h: any) => h.properties.hot));
        if (there.size === 1 && there.has(f.properties.hot)) return { x, y };
      }
    }
    throw new Error(`no ${kind} on the map the pointer can reach`);
  }, kind);

/** Presses a place of the `kind` on the map. Says the name its level gives it. */
async function pick(page: Page, kind: "junction" | "street") {
  await mapStill(page);
  const at = await spot(page, kind);
  await page.mouse.click(at.x, at.y);
  await expect(page.locator("#map-place")).toBeVisible();
  await expect(page.locator("#map-open-place")).toBeVisible();
  return (await page.locator("#map-place .insp-name").innerText()).trim();
}

/** Presses Tab until `target` has the keyboard. */
async function tabTo(page: Page, target: Locator) {
  await expect(target).toBeVisible();
  for (let k = 0; k < 300; k++) {
    if (await target.evaluate((el) => el === document.activeElement)) return;
    await page.keyboard.press("Tab");
  }
  throw new Error(`Tab never reached ${target}`);
}

/** Tab, and the keyboard is now on `target`. */
async function tabOn(page: Page, target: Locator) {
  await page.keyboard.press("Tab");
  await expect(target).toBeFocused();
}

/** A one-pixel PNG, as a photo to choose. */
const PICTURE = {
  name: "crossing.png",
  mimeType: "image/png",
  buffer: Buffer.from(
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==",
    "base64",
  ),
};

/** Presses `button`, which opens the file chooser, and chooses the picture. */
async function choosePicture(page: Page, button: Locator) {
  const chooser = page.waitForEvent("filechooser");
  await button.press("Enter");
  await (await chooser).setFiles(PICTURE);
}

/** A portrait as a phone takes it, its pixels on their side with EXIF Orientation 6 (`fixtures/make-photo.mjs`). */
const PORTRAIT = fileURLToPath(new URL("../fixtures/photo.jpg", import.meta.url));

/** The photos the browser keeps, each with the size of its own pixels, read as they lie (any orientation tag
 *  ignored), and the colour near its top and its bottom. */
const storedPhotos = (page: Page) =>
  page.evaluate(async () => {
    const asked = <T>(request: IDBRequest<T>) =>
      new Promise<T>((resolve, reject) => {
        request.onsuccess = () => resolve(request.result);
        request.onerror = () => reject(request.error);
      });
    const database = await asked(indexedDB.open("cityloom"));
    const values = await asked(database.transaction("photos").objectStore("photos").getAll());
    database.close();
    return Promise.all(
      values.map(async (value) => {
        const blob = new Blob([value.bytes], { type: value.mime });
        const bitmap = await createImageBitmap(blob, { imageOrientation: "none" });
        const canvas = new OffscreenCanvas(bitmap.width, bitmap.height);
        const context = canvas.getContext("2d")!;
        context.drawImage(bitmap, 0, 0);
        const at = (y: number) => [...context.getImageData(20, y, 1, 1).data.slice(0, 3)];
        const top = at(20);
        const bottom = at(bitmap.height - 20);
        return {
          alt: value.alt as string,
          mime: value.mime as string,
          width: bitmap.width,
          height: bitmap.height,
          skyOnTop: top[2] > 180 && top[2] - top[0] > 60,
          roadBelow: Math.max(...bottom) < 100,
        };
      }),
    );
  });

const naturalSize = (image: Locator) =>
  image.evaluate((img: HTMLImageElement) => [img.naturalWidth, img.naturalHeight]);

/** Counts the object URLs made and given up, from before the page's scripts run; `held` gives those still held. */
const watchAddresses = (page: Page) =>
  page.addInitScript(() => {
    const held = new Set<string>();
    const make = URL.createObjectURL.bind(URL);
    const revoke = URL.revokeObjectURL.bind(URL);
    URL.createObjectURL = (of) => {
      const url = make(of);
      held.add(url);
      return url;
    };
    URL.revokeObjectURL = (url) => {
      held.delete(url);
      revoke(url);
    };
    (window as any).heldAddresses = held;
  });

const held = (page: Page) => page.evaluate(() => [...(window as any).heldAddresses] as string[]);

test.describe("the presentation", () => {
  test("a person adds a described photo to a place by keyboard, keeps it over a reload and removes it", async ({
    page,
  }) => {
    test.setTimeout(120_000);
    await watchAddresses(page);
    await openMap(page);
    const place = await pick(page, "junction");
    await page.locator("#map-add-to-presentation").click();
    await expect(steps(page)).toHaveCount(1);

    const add = steps(page).locator('button[id^="presentation-photo-add-"]');
    const field = steps(page).locator('input[id^="presentation-alt-"]');
    const image = steps(page).locator(".presentation-photo img");

    // Escape lets the chosen picture go, and the keyboard is back where it was
    await choosePicture(page, add);
    await expect(field).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(field).toHaveCount(0);
    await expect(add).toBeFocused();
    await expect(image).toHaveCount(0);

    // so does Cancel
    await choosePicture(page, add);
    await steps(page).getByRole("button", { name: "Cancel" }).click();
    await expect(field).toHaveCount(0);
    await expect(add).toBeFocused();

    await choosePicture(page, add);
    await expect(field).toBeFocused();
    // a press on Add photo while it is asked starts over, with an empty field that has the keyboard
    await page.keyboard.type("Left behind");
    await choosePicture(page, add);
    await expect(field).toHaveValue("");
    await expect(field).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(steps(page).locator(".presentation-photo-trouble")).toHaveText(
      "Describe the photo before keeping it.",
    );
    await page.keyboard.type("A wide crossing");
    await expect(steps(page).locator('[id^="presentation-alt-left-"]')).toHaveText("135 characters left");
    await page.keyboard.press("Enter");
    await expect(add).toBeFocused();
    await expect(image).toHaveAttribute("alt", "A wide crossing");
    await expect.poll(() => image.evaluate((img: HTMLImageElement) => img.naturalWidth)).toBeGreaterThan(0);
    await expect(live(page)).toHaveText(`Photo added to place 1, ${place}.`);

    // another change to the step leaves the picture's address as it was
    const address = (await image.getAttribute("src"))!;
    await titleOf(steps(page)).fill("Crossing");
    await titleOf(steps(page)).press("Tab");
    await expect(image).toHaveAttribute("src", address);
    expect(await held(page)).toEqual([address]);

    await page.reload();
    await mapReady(page);
    await page.locator("#map-go-presentation").click();
    await expect(image).toHaveAttribute("alt", "A wide crossing");
    await expect.poll(() => image.evaluate((img: HTMLImageElement) => img.naturalWidth)).toBeGreaterThan(0);

    expect(await held(page)).toEqual([await image.getAttribute("src")]);
    const remove = steps(page).getByRole("button", { name: `Remove photo 1 of place 1, ${place}, A wide crossing` });
    await remove.press("Enter");
    await expect(image).toHaveCount(0);
    await expect(add).toBeFocused();
    expect(await held(page), "the address is given up with the thumbnail").toEqual([]);

    // removing the place gives up its thumbnails too
    await choosePicture(page, add);
    await expect(field).toBeFocused();
    await page.keyboard.type("A bench");
    await steps(page).getByRole("button", { name: "Keep photo" }).click();
    await expect(image).toHaveAttribute("alt", "A bench");
    await steps(page).locator('button[id^="presentation-remove-"]').press("Enter");
    await expect(steps(page)).toHaveCount(0);
    expect(await held(page)).toEqual([]);
  });

  test("a photo with alt text is added, survives a reload and is removed", async ({ page }) => {
    test.setTimeout(120_000);
    const alt = "The crossing seen from the sidewalk";
    await openMap(page);
    await pick(page, "junction");
    await page.locator("#map-add-to-presentation").click();
    await expect(steps(page)).toHaveCount(1);
    const image = steps(page).locator(".presentation-photo img");

    // The file input is never put in the page, so the file is given to the chooser it opens.
    const chooser = page.waitForEvent("filechooser");
    await steps(page).locator('button[id^="presentation-photo-add-"]').click();
    await (await chooser).setFiles(PORTRAIT);
    await steps(page).locator('input[id^="presentation-alt-"]').fill(alt);
    await steps(page).getByRole("button", { name: "Keep photo" }).click();

    // Kept upright: the pixels themselves are turned, not only shown so.
    const upright = { alt, mime: "image/jpeg", width: 900, height: 1200, skyOnTop: true, roadBelow: true };
    await expect(image).toHaveAttribute("alt", alt);
    await expect.poll(() => naturalSize(image)).toEqual([900, 1200]);
    expect(await storedPhotos(page)).toEqual([upright]);

    await openMap(page);
    await page.locator("#map-go-presentation").click();
    await expect(image).toHaveAttribute("alt", alt);
    await expect.poll(() => naturalSize(image)).toEqual([900, 1200]);
    expect(await storedPhotos(page)).toEqual([upright]);

    await steps(page)
      .getByRole("button", { name: /^Remove photo 1 / })
      .click();
    await expect(image).toHaveCount(0);
    await expect.poll(() => storedPhotos(page)).toEqual([]);

    await openMap(page);
    await page.locator("#map-go-presentation").click();
    await expect(steps(page)).toHaveCount(1);
    await expect(image).toHaveCount(0);
    expect(JSON.parse((await kept(page))!).steps[0].photos).toEqual([]);
    expect(await storedPhotos(page)).toEqual([]);
  });

  test("a person makes a presentation from the map and it survives a reload", async ({ page }) => {
    test.setTimeout(120_000);
    await openMap(page);

    const first = await pick(page, "junction");
    await page.locator("#map-add-to-presentation").click();
    await expect(page.locator("#map-presentation")).toBeVisible();
    await expect(live(page)).toHaveText(`${first} added to the presentation, place 1 of 1.`);
    const second = await pick(page, "street");
    expect(second).not.toBe(first);
    await page.locator("#map-add-to-presentation").click();
    await expect(live(page)).toHaveText(`${second} added to the presentation, place 2 of 2.`);
    await expect(stepNames(page)).toHaveText([first, second]);

    // An edit is kept, and the row drawn again from what is kept: the spaces around the words are gone.
    await page.locator("#presentation-title").fill("  Safer crossings  ");
    await page.locator("#presentation-title").press("Tab");
    await expect(page.locator("#presentation-title")).toHaveValue("Safer crossings");
    // The same words again, padded, over what is kept: the field shows them trimmed again.
    await page.locator("#presentation-title").fill("  Safer crossings  ");
    await page.locator("#presentation-title").press("Tab");
    await expect(page.locator("#presentation-title")).toHaveValue("Safer crossings");
    // A change the browser cannot store: nothing is drawn again, so the field itself goes back to what is kept.
    await page.evaluate((key) => {
      const set = Storage.prototype.setItem;
      (window as any).storeAgain = () => (Storage.prototype.setItem = set);
      Storage.prototype.setItem = function (k: string, v: string) {
        if (k === key) throw new DOMException("full", "QuotaExceededError");
        set.call(this, k, v);
      };
    }, KEY);
    await page.locator("#presentation-title").fill("Not kept");
    await page.locator("#presentation-title").press("Tab");
    await expect(live(page)).toHaveText(
      "This presentation was made by a newer version of CityLoom, or could not be saved. Nothing was changed.",
    );
    await expect(page.locator("#presentation-title")).toHaveValue("Safer crossings");
    await page.evaluate(() => (window as any).storeAgain());
    await titleOf(steps(page).nth(1)).fill("  Our school street  ");
    await titleOf(steps(page).nth(1)).press("Tab");
    await expect(titleOf(steps(page).nth(1))).toHaveValue("Our school street");
    await lineOf(steps(page).nth(1)).fill("  Children cross here.  ");
    await lineOf(steps(page).nth(1)).press("Tab");
    await expect(lineOf(steps(page).nth(1))).toHaveValue("Children cross here.");

    // Moved up, the step takes its words with it, the keyboard stays on the button pressed and the move is said.
    const up = upOf(steps(page).nth(1));
    const upId = (await up.getAttribute("id"))!;
    await up.click();
    await expect(stepNames(page)).toHaveText([second, first]);
    await expect(live(page)).toHaveText(`${second} moved to place 1 of 2.`);
    await expect(byId(page, upId)).toBeFocused();
    await expect(byId(page, upId)).toHaveAttribute("aria-disabled", "true");
    await expect(titleOf(steps(page).nth(0))).toHaveValue("Our school street");

    const down = downOf(steps(page).nth(0));
    const downId = (await down.getAttribute("id"))!;
    await down.click();
    await expect(stepNames(page)).toHaveText([first, second]);
    await expect(live(page)).toHaveText(`${second} moved to place 2 of 2.`);
    await expect(byId(page, downId)).toBeFocused();
    await upOf(steps(page).nth(1)).click();
    await expect(stepNames(page)).toHaveText([second, first]);

    // Kept over a reload.
    await openMap(page);
    await expect(page.locator("#map-go-presentation")).toContainText("2 places");
    await page.locator("#map-go-presentation").click();
    await expect(page.locator("#presentation-title")).toHaveValue("Safer crossings");
    await expect(stepNames(page)).toHaveText([second, first]);
    await expect(titleOf(steps(page).nth(0))).toHaveValue("Our school street");
    await expect(lineOf(steps(page).nth(0))).toHaveValue("Children cross here.");

    // Read-only: everything is there to read, nothing to change, and no place is offered to be added.
    const before = await kept(page);
    await openMap(page, "?project=first&view=1");
    await pick(page, "junction");
    await expect(page.locator("#map-add-to-presentation")).toHaveCount(0);
    await page.locator("#map-path-city").click();
    await page.locator("#map-go-presentation").click();
    await expect(stepNames(page)).toHaveText([second, first]);
    await expect(titleOf(steps(page).nth(0))).toHaveValue("Our school street");
    // the settings, and each of the two steps
    await expect(slot(page).locator("fieldset.read-only-controls[disabled]")).toHaveCount(3);
    const controls = slot(page).locator("input, select, button");
    await expect(controls).toHaveCount(5 + 2 * 6);
    for (const control of await controls.all()) await expect(control).toBeDisabled();
    expect(await kept(page)).toBe(before);

    // Removed, the keyboard goes to the next step's Remove, then to the list's heading once none is left.
    await openMap(page);
    await page.locator("#map-go-presentation").click();
    const nextRemove = (await removeOf(steps(page).nth(1)).getAttribute("id"))!;
    await removeOf(steps(page).nth(0)).click();
    await expect(stepNames(page)).toHaveText([first]);
    await expect(live(page)).toHaveText(`${second} removed from the presentation. One place left.`);
    await expect(byId(page, nextRemove)).toBeFocused();
    await removeOf(steps(page).nth(0)).click();
    await expect(steps(page)).toHaveCount(0);
    await expect(live(page)).toHaveText(`${first} removed from the presentation. No places left.`);
    await expect(page.locator("#presentation-list-heading")).toBeFocused();
  });

  test("what is typed and not yet entered stays when a sync brings a change from another device", async ({ page }) => {
    // The account side, stubbed: every record sent is accepted, and `elsewhere` is what another device changed.
    let rev = 1;
    let elsewhere: object[] = [];
    await page.route("**/api/me", (route) =>
      route.fulfill({ json: { id: "ada", display_name: "Ada", store_on_server: true, identities: [] } }),
    );
    await page.route(/\/api\/work(\?|$)/, async (route) => {
      if (route.request().method() === "GET") {
        const records = elsewhere;
        elsewhere = [];
        return route.fulfill({ json: { epoch: "e1", rev, more: false, records, user: "ada" } });
      }
      const sent = route.request().postDataJSON();
      const puts: { kind: string; key: string }[] = Array.isArray(sent) ? sent : sent.records;
      const results = puts.map(({ kind, key }) => ({ kind, key, status: "accepted", rev: ++rev }));
      return route.fulfill({ json: { rev, results } });
    });
    await openMap(page);
    await pick(page, "junction");
    await page.locator("#map-add-to-presentation").click();
    await expect(page.locator("#map-presentation")).toBeVisible();
    await expect(page.locator("#sync-status")).toHaveText("Synced");

    /** Another device keeps the presentation with `changes`, and this tab is shown again. */
    const changeElsewhere = async (changes: (p: any) => void) => {
      const body = JSON.parse((await kept(page))!);
      changes(body);
      const record = { kind: "presentation", key: "current", rev: ++rev, deleted: false, body };
      elsewhere = [{ ...record, edited_at: "2040-01-01T00:00:00.000Z" }];
      await page.evaluate(() => document.dispatchEvent(new Event("visibilitychange")));
    };

    const title = page.locator("#presentation-title");
    await title.pressSequentially("Still typing");
    await changeElsewhere((p) => (p.presenter = "A neighbour"));
    await expect(page.locator("#presentation-presenter")).toHaveValue("A neighbour");
    await expect(title).toHaveValue("Still typing");
    await expect(title).toBeFocused();

    const stepTitle = titleOf(steps(page).nth(0));
    await stepTitle.pressSequentially("Half a sen");
    await changeElsewhere((p) => (p.steps[0].line = "Children cross here."));
    await expect(lineOf(steps(page).nth(0))).toHaveValue("Children cross here.");
    await expect(stepTitle).toHaveValue("Half a sen");
  });

  test("the panel is usable by keyboard alone", async ({ page }) => {
    test.setTimeout(120_000);
    await openMap(page);
    await expect(page.locator("#network-slot .net-rule")).toHaveCount(6);
    // A network check that names two places or more: its findings are where the keyboard picks a place of the map.
    const check = await page.evaluate(() => {
      const rows = [...document.querySelectorAll<HTMLElement>("#network-slot .net-rule")];
      return rows.find((r) => Number(r.querySelector(".net-count")!.getAttribute("data-count")) >= 2)?.dataset.rule;
    });
    expect(check, "a network check with two findings or more").toBeTruthy();

    /** From the city, picks the first place the check names that is not one of `not`, and adds it with `key`. */
    const addByKeyboard = async (not: string[], key: "Enter" | "Space") => {
      await tabTo(page, page.locator(`#net-go-${check}`));
      await page.keyboard.press("Enter");
      await expect(page.locator("#map-check")).toBeVisible();
      const links = page.locator("#map-check-slot .net-link");
      await expect(links.first()).toBeVisible();
      const names = (await links.allInnerTexts()).map((n) => n.trim());
      const at = names.findIndex((n) => !not.includes(n));
      expect(at, `a place other than ${not}`).toBeGreaterThanOrEqual(0);
      await tabTo(page, links.nth(at));
      await page.keyboard.press(key);
      await expect(page.locator("#map-place")).toBeVisible();
      const name = (await page.locator("#map-place .insp-name").innerText()).trim();
      await tabTo(page, page.locator("#map-add-to-presentation"));
      await page.keyboard.press(key);
      await expect(page.locator("#map-presentation")).toBeVisible();
      await expect(page.locator("#map-path-current")).toBeFocused();
      return { listed: names[at], name };
    };

    const one = await addByKeyboard([], "Enter");
    await tabTo(page, page.locator("#map-path-city"));
    await page.keyboard.press("Enter");
    const two = await addByKeyboard([one.listed], "Space");
    const [first, second] = [one.name, two.name];
    await expect(stepNames(page)).toHaveText([first, second]);

    // The city's row leads to the panel.
    await tabTo(page, page.locator("#map-path-city"));
    await page.keyboard.press("Space");
    await tabTo(page, page.locator("#map-go-presentation"));
    await page.keyboard.press("Enter");
    await expect(page.locator("#map-path-current")).toBeFocused();

    // Tab goes through every control of the panel, in the order it is read; what is typed is kept on leaving.
    for (const [id, typed] of [
      ["presentation-title", "Safer crossings"],
      ["presentation-presenter", "A neighbour"],
      ["presentation-closing", "Vote yes."],
    ]) {
      await tabOn(page, page.locator(`#${id}`));
      await page.keyboard.type(typed);
    }
    const language = page.locator("#presentation-language");
    await tabOn(page, language);
    await page.keyboard.press("f"); // a list takes the choice whose name starts with what is typed
    await expect(language).toHaveValue("fr");
    await tabOn(page, page.locator("#presentation-after"));
    for (let i = 0; i < 2; i++) {
      const step = steps(page).nth(i);
      await tabOn(page, titleOf(step));
      await page.keyboard.type(`Title ${i + 1}`);
      await tabOn(page, lineOf(step));
      await page.keyboard.type(`Line ${i + 1}`);
      await tabOn(page, step.locator('button[id^="presentation-photo-add-"]'));
      await tabOn(page, upOf(step));
      await tabOn(page, downOf(step));
      await tabOn(page, removeOf(step));
    }
    await expect(page.locator("#presentation-title")).toHaveValue("Safer crossings");
    await expect(titleOf(steps(page).nth(1))).toHaveValue("Title 2");

    // Enter and Space work the buttons, and the keyboard stays where the list leaves it.
    const downId = (await downOf(steps(page).nth(0)).getAttribute("id"))!;
    await tabTo(page, downOf(steps(page).nth(0)));
    await page.keyboard.press("Enter");
    await expect(stepNames(page)).toHaveText([second, first]);
    await expect(live(page)).toHaveText(`${first} moved to place 2 of 2.`);
    await expect(byId(page, downId)).toBeFocused();
    await page.keyboard.press("Enter"); // already last
    await expect(live(page)).toHaveText("This place is already last.");
    const upId = (await upOf(steps(page).nth(1)).getAttribute("id"))!;
    await tabTo(page, upOf(steps(page).nth(1)));
    await page.keyboard.press("Space");
    await expect(stepNames(page)).toHaveText([first, second]);
    await expect(live(page)).toHaveText(`${first} moved to place 1 of 2.`);
    await expect(byId(page, upId)).toBeFocused();

    const nextRemove = (await removeOf(steps(page).nth(1)).getAttribute("id"))!;
    await tabTo(page, removeOf(steps(page).nth(0)));
    await page.keyboard.press("Space");
    await expect(stepNames(page)).toHaveText([second]);
    await expect(live(page)).toHaveText(`${first} removed from the presentation. One place left.`);
    await expect(byId(page, nextRemove)).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(steps(page)).toHaveCount(0);
    await expect(live(page)).toHaveText(`${second} removed from the presentation. No places left.`);
    await expect(page.locator("#presentation-list-heading")).toBeFocused();

    // All of it was kept.
    const stored = JSON.parse((await kept(page))!);
    expect(stored).toMatchObject({
      language: "fr",
      title: "Safer crossings",
      presenter: "A neighbour",
      closing: "Vote yes.",
    });
  });
});
