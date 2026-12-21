import { expect, live, mapReady, openJunction, openSignalFolds, openStreet, test } from "./fixtures";
import type { Page } from "@playwright/test";

// A design opened read-only (#222): an address with `view=1` shows its project's map, streets and junctions to look
// at, says so in the top bar, offers no edit, refuses every edit by key, writes nothing the project keeps, and keeps
// the mode on the links between the project's pages.

const VIEW = "project=first&view=1";
const REFUSED = "This design is open read-only: nothing can be changed.";

/** Everything the browser keeps but the language a test switches: the project's documents, its list and the sync's. */
const kept = (page: Page) =>
  page.evaluate(() =>
    Object.keys(localStorage)
      .filter((k) => k !== "cityloom-lang")
      .sort()
      .map((k) => [k, localStorage.getItem(k)]),
  );

/** Widens the first piece of a street, then goes to the map, which keeps the edit: the project holds a design.
 *  Says the street's address. */
const editStreet = async (page: Page) => {
  const href = await openStreet(page);
  await page.locator("#wrap").focus();
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("+");
  await expect(page.locator("#tb-changes")).toHaveText("1");
  await page.goto("/map.html");
  await mapReady(page);
  return href;
};

/** The tag a read-only page has in its top bar says so, in short to the eye and in full to a screen reader. */
const saysReadOnly = async (page: Page, short: string, full: string) => {
  const tag = page.locator("#read-only-tag");
  await expect(tag).toBeVisible();
  await expect(tag.locator("span[aria-hidden]")).toHaveText(short);
  await expect(tag.locator(".sr-only")).toHaveText(full);
};

/** Each option of the radio group `group` is shown disabled, and there are some. */
const radiosDisabled = async (page: Page, group: string) => {
  const radios = page.locator(group).getByRole("radio");
  await expect(radios).not.toHaveCount(0);
  for (const r of await radios.all()) await expect(r).toBeDisabled();
};

const toFrench = async (page: Page) => {
  await page.locator("#account-btn").click();
  await page.locator('[data-lang="fr-CA"]').click();
  await expect(page.locator("html")).toHaveAttribute("lang", "fr-CA");
};

test.describe("a design opened read-only", () => {
  test("a street can be looked at and chosen in, and not changed by a control, a key or undo", async ({ page }) => {
    const href = await editStreet(page);
    const before = await kept(page);
    await page.goto(`/${href}&${VIEW}`);
    await saysReadOnly(page, "Read-only", "This design is open read-only: you can look at it, but not change it.");
    // no undo, redo, Start over, Add or Transform
    for (const id of ["#undo", "#redo", "#reset", "#add-btn", "#transform-btn"])
      await expect(page.locator(id)).toHaveCount(0);
    await expect(page.locator("#tb-changes")).toHaveText("1");
    // a piece can be chosen, and its details are shown, disabled
    await page.locator("#wrap").focus();
    await page.keyboard.press("ArrowRight");
    await expect(page.locator("#piece-remove")).toBeVisible();
    await expect(page.locator("#piece-remove")).toBeDisabled();
    await expect(page.locator("#inspector input").first()).toBeDisabled();
    // the keys that edit refuse, and say why
    await page.locator("#wrap").focus();
    await page.keyboard.press("+");
    await expect(live(page)).toHaveText(REFUSED);
    await page.keyboard.press("Delete");
    await page.keyboard.press("Control+z");
    await expect(live(page)).toHaveText(REFUSED);
    await expect(page.locator("#tb-changes")).toHaveText("1");
    // the tag follows the language
    await toFrench(page);
    await saysReadOnly(
      page,
      "Lecture seule",
      "Cet aménagement est ouvert en lecture seule : vous pouvez le consulter, mais pas le modifier.",
    );
    // leaving keeps nothing either
    await page.goto(`/map.html?${VIEW}`);
    await mapReady(page);
    expect(await kept(page)).toEqual(before);
  });

  test("a junction can be looked at, its streets gone to, and not changed", async ({ page }) => {
    // It edits a street, opens the map and a junction twice each, and switches the language: about 28 s alone, past
    // the default 30 s with other workers beside it.
    test.setTimeout(120_000);
    await editStreet(page);
    const href = await openJunction(page);
    await page.goto("/map.html");
    await mapReady(page);
    const before = await kept(page);
    await page.goto(`/${href}&${VIEW}`);
    await saysReadOnly(page, "Read-only", "This design is open read-only: you can look at it, but not change it.");
    for (const id of ["#undo", "#redo", "#reset"]) await expect(page.locator(id)).toHaveCount(0);
    // going to a street of the junction still works; what would change it is disabled
    const go = page.locator("button.jn-go[id^='jn-go-']").first();
    await go.click();
    await expect(page.locator("#jn-path-up-0")).toBeVisible();
    const fields = page.locator("#inspector .stepper input");
    if ((await fields.count()) > 0) await expect(fields.first()).toBeDisabled();
    // its link to the street's cross-section opens that read-only too
    const crossSection = page.locator("#inspector a.btn[href^='street.html']").first();
    await expect(crossSection).toHaveAttribute("href", /&project=first&view=1$/);
    // undo by key refuses, and says why
    await page.locator("#wrap").focus();
    await page.keyboard.press("Control+z");
    await expect(live(page)).toHaveText(REFUSED);
    await toFrench(page);
    await expect(page.locator("#read-only-tag span[aria-hidden]")).toHaveText("Lecture seule");
    await page.goto(`/map.html?${VIEW}`);
    await mapReady(page);
    expect(await kept(page)).toEqual(before);
  });

  test("a junction's signal plan, its pedestrian calls, its actuation, its bicycle detection, its transit priority and its pre-emption can be read, and none of them changed", async ({
    page,
  }) => {
    test.setTimeout(120_000);
    // A signal with a crossing on call, made where the project can be edited, then kept by leaving for the map.
    const href = await openJunction(page);
    await page.locator('select[aria-labelledby="i-h-control"]').selectOption({ label: "Traffic signal" });
    await page.locator("#jn-go-plan").click();
    await openSignalFolds(page);
    const box = page.locator(".call-crossing input[type=checkbox]").first();
    const uid = (await box.getAttribute("id"))!.replace("call-on-", "");
    await box.click();
    await expect(page.locator(`#call-rate-${uid}`)).toBeVisible();
    await page.locator(`#call-detect-${uid}-passive`).check();
    await expect(page.locator(`#call-detect-${uid}-passive`)).toBeChecked();
    // A street made actuated (CLM-12).
    const street = (await page.locator("#signal-actuation .act-mode").first().getAttribute("id"))!.replace(
      "act-mode-",
      "",
    );
    await page.locator(`#act-mode-${street}-actuated`).check();
    await expect(page.locator(`#act-min-${street}`)).toHaveValue("7");
    // A bike movement on detection (CLM-13).
    const bikes = (await page.locator("#signal-bikes .bike-mode").first().getAttribute("id"))!.replace(
      "bike-mode-",
      "",
    );
    await page.locator(`#bike-mode-${bikes}-detection`).check();
    await expect(page.locator(`#bike-rate-${bikes}`)).toHaveValue("30");
    // A street with a bus lane giving its buses both kinds of transit priority (CLM-14).
    await page.locator("#jn-path-up-0").click();
    await page.locator(`#jn-go-${street}`).click();
    await page.locator("#jn-fold-transit summary").click();
    await page.getByRole("checkbox", { name: "Bus lane along the way in" }).click();
    await page.locator("#jn-path-up-0").click();
    await page.locator("#jn-go-plan").click();
    await openSignalFolds(page);
    await page.locator(`#transit-mode-${street}-both`).check();
    await expect(page.locator(`#transit-rate-${street}`)).toHaveValue("12");
    // The same street's emergency calls pre-empting the signal (CLM-15).
    await page.locator(`#preempt-mode-${street}-on`).check();
    await expect(page.locator(`#preempt-rate-${street}`)).toHaveValue("2");
    // A time-of-day plan with that street off pre-emption, run on weekday evenings (CLM-16).
    await page.locator("#plan-new-name").fill("Evening");
    await page.locator("#plan-add").click();
    await expect(page.locator("#plan-shown")).toHaveValue("1");
    await page.locator(`#preempt-mode-${street}-off`).check();
    await expect(page.locator(`#preempt-mode-${street}-off`)).toBeChecked();
    await page.locator("#period-new-start-weekday").fill("18:00");
    await page.locator("#period-new-plan-weekday").selectOption({ label: "Evening" });
    await page.locator("#period-add-weekday").click();
    await expect(page.locator("#period-plan-weekday-1080")).toHaveValue("1");
    await page.locator("#plan-shown").selectOption("0");
    await page.goto("/map.html");
    await mapReady(page);
    const before = await kept(page);
    // Read-only: the plan and its calls are there to read; every box and rate field is disabled.
    await page.goto(`/${href}&${VIEW}`);
    await saysReadOnly(page, "Read-only", "This design is open read-only: you can look at it, but not change it.");
    await page.locator("#jn-go-plan").click();
    await openSignalFolds(page);
    await expect(page.locator("#signal-calls")).toBeVisible();
    await expect(page.locator(`#call-on-${uid}`)).toBeChecked();
    const boxes = page.locator("#signal-calls .call-crossing input[type=checkbox]");
    expect(await boxes.count()).toBeGreaterThan(0);
    for (const b of await boxes.all()) await expect(b).toBeDisabled();
    await expect(page.locator(`#call-rate-${uid}`)).toBeDisabled();
    // The detection is shown, and cannot be changed.
    await expect(page.locator(`#call-detect-${uid}-passive`)).toBeChecked();
    await expect(page.locator(`#call-detect-help-${uid}`)).toContainText(
      "one who leaves after waiting 30 s cancels it",
    );
    await radiosDisabled(page, `#call-detect-${uid}`);
    // The actuated street is shown with its settings, and none can be changed.
    await expect(page.locator(`#act-mode-${street}-actuated`)).toBeChecked();
    await radiosDisabled(page, `#act-mode-${street}`);
    await expect(page.locator(`#act-min-${street}`)).toHaveValue("7");
    await expect(page.locator(`#act-min-${street}`)).toBeDisabled();
    await expect(page.locator(`#act-min-${street}-more`)).toBeDisabled();
    await expect(page.locator("#actuation-phases")).toBeVisible();
    // The bike movement on detection is shown with its cyclists, and cannot be changed.
    await expect(page.locator(`#bike-mode-${bikes}-detection`)).toBeChecked();
    await radiosDisabled(page, `#bike-mode-${bikes}`);
    await expect(page.locator(`#bike-rate-${bikes}`)).toHaveValue("30");
    await expect(page.locator(`#bike-rate-${bikes}`)).toBeDisabled();
    await expect(page.locator("#bikes-totals")).toBeVisible();
    // The transit priority is shown with its buses, and cannot be changed.
    await expect(page.locator(`#transit-mode-${street}-both`)).toBeChecked();
    await radiosDisabled(page, `#transit-mode-${street}`);
    await expect(page.locator(`#transit-rate-${street}`)).toHaveValue("12");
    await expect(page.locator(`#transit-rate-${street}`)).toBeDisabled();
    await expect(page.locator("#transit-totals")).toBeVisible();
    // The pre-emption is shown with its calls, and cannot be changed.
    await expect(page.locator(`#preempt-mode-${street}-on`)).toBeChecked();
    await radiosDisabled(page, `#preempt-mode-${street}`);
    await expect(page.locator(`#preempt-rate-${street}`)).toHaveValue("2");
    await expect(page.locator(`#preempt-rate-${street}`)).toBeDisabled();
    await expect(page.locator("#preempt-totals")).toBeVisible();
    await expect(page.locator("#calls-totals")).toBeVisible();
    // The time-of-day plans and their schedule can be read and asked which runs when, and another plan shown (it only
    // chooses what is shown): its settings are shown, and none of them, nor the plans or the schedule, can be changed.
    await expect(page.locator("#plan-name-1")).toHaveValue("Evening");
    await expect(page.locator("#plan-name-1")).toBeDisabled();
    await expect(page.locator("#plan-remove-1")).toBeDisabled();
    await expect(page.locator("#plan-new-name")).toBeDisabled();
    await expect(page.locator("#plan-add")).toBeDisabled();
    await expect(page.locator("#period-plan-weekday-1080")).toHaveValue("1");
    await expect(page.locator("#period-plan-weekday-1080")).toBeDisabled();
    await expect(page.locator("#period-start-weekday-1080")).toBeDisabled();
    await expect(page.locator("#period-add-weekday")).toBeDisabled();
    await page.locator("#runs-at-time").fill("19:00");
    await expect(page.locator("#runs-at")).toHaveText("At 19:00 on weekdays, plan “Evening” runs.");
    await expect(page.locator("#plan-shown")).toBeEnabled();
    await page.locator("#plan-shown").selectOption("1");
    await expect(live(page)).toHaveText(
      "Showing plan “Evening”: its timing and response settings are shown and edited.",
    );
    await expect(page.locator(`#preempt-mode-${street}-off`)).toBeChecked();
    await radiosDisabled(page, `#preempt-mode-${street}`);
    await page.goto(`/map.html?${VIEW}`);
    await mapReady(page);
    expect(await kept(page)).toEqual(before);
  });

  test("the map can be searched and its places opened, read-only, and offers no area to declare", async ({ page }) => {
    await editStreet(page);
    const before = await kept(page);
    await page.goto(`/map.html?${VIEW}`);
    await mapReady(page);
    await saysReadOnly(page, "Read-only", "This design is open read-only: you can look at it, but not change it.");
    // the area rules can be read, and none declared
    if ((await page.locator("#notes-toggle").getAttribute("aria-expanded")) === "false") {
      await page.locator("#notes-toggle").click();
    }
    await page.locator("#map-go-areas").click();
    await expect(page.locator("#map-areas")).toBeVisible();
    await expect(page.locator("#declare-area")).toHaveCount(0);
    // the top bar's links to the pages outside the project are as they are
    await expect(page.locator(".site-nav a", { hasText: "Projects" })).toHaveAttribute("href", "index.html");
    // a place found opens read-only
    await page.locator("#search").fill("e");
    const found = page.locator("#search-results a.place-row").first();
    await expect(found).toHaveAttribute("href", /&project=first&view=1$/);
    // the row itself is followed: Enter pressed before the list takes it would open nothing
    await found.click();
    await expect(page).toHaveURL(/\.html\?(street|junction)=\d+&project=first&view=1$/);
    await expect(page.locator("#read-only-tag")).toBeVisible();
    expect(await kept(page)).toEqual(before);
  });

  test("a project opened without view=1 can be edited as ever", async ({ page }) => {
    const href = await editStreet(page);
    await page.goto(`/${href}`);
    await expect(page.locator("#read-only-tag")).toHaveCount(0);
    await expect(page.locator("#undo")).toBeEnabled();
    await expect(page.locator("#add-btn")).toBeVisible();
  });
});
