import AxeBuilder from "@axe-core/playwright";
import {
  addFromMenu,
  chooseCell,
  EDITOR_TRANSIT_ANSWER,
  expectFirstFiguresInView,
  expect,
  live,
  openJunction,
  openPlaceAt,
  openSignalFolds,
  openStreet,
  pickRunAt,
  pickToEnd,
  placesOnMap,
  planBoundaries,
  streetLength,
  test,
  tileFrom,
  transform,
  TRANSIT_PLACES,
  TURBO_TILE,
  installClock,
} from "./fixtures";

import type { Locator, Page } from "@playwright/test";

const turns = (page: Page) => page.locator("#turns button.turn");

// A press where the pointer is, for what is aria-disabled: `click` would wait for it to be enabled.
async function pressAt(page: Page, target: Locator) {
  await target.scrollIntoViewIfNeeded();
  const box = (await target.boundingBox())!;
  await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
}

// The editor is reached from the map: a junction of the Plateau, the first the map lists.
test.describe("the junction editor on a junction of the city", () => {
  test.beforeEach(async ({ page }) => {
    await openJunction(page);
    await expect(page.locator("#drawing")).toBeVisible();
  });

  test("is named for the junction, links back to the map, and has no streets to add or pages to go to", async ({
    page,
  }) => {
    const name = (await page.locator("#street-name").innerText()).trim();
    expect(name).not.toBe("");
    await expect(page.locator("a.back")).toHaveAttribute("href", "map.html?project=first");
    await expect(page).toHaveTitle(`${name} · CityLoom`);
    await expect(page.locator(".lower")).toHaveCount(0);
    await expect(page.locator('.site-nav a[href="street.html"]')).toHaveCount(0);
  });

  test("the Headline numbers tab claims what an edit changes, and keeps the choice while it no longer holds", async ({
    page,
  }) => {
    await page.locator("#t-claims").click();
    await expect(page.locator("#claims-slot h2")).toHaveText("Headline numbers");
    await expect(page.locator("#claims-slot")).toContainText(
      "Nothing here has changed yet, so there is nothing to claim.",
    );
    // a new control is claimed, chosen by default; dropped, it is offered again; Undo takes the claim away
    await page.locator("#inspector select").first().selectOption({ label: "Roundabout" });
    const chosen = page.locator("#claims-slot ol.claims-chosen > li");
    await expect(chosen).toHaveCount(1);
    await expect(chosen.first()).toContainText(/Control: .+ before, Roundabout after\./);
    await page.locator("#claim-drop-control").click();
    await expect(chosen).toHaveCount(0);
    await expect(page.locator("#claim-choose-control")).toBeFocused();
    await page.locator("#claim-choose-control").click();
    await expect(chosen).toHaveCount(1);
    await page.locator("#undo").click();
    await expect(page.locator("#claims-slot")).toContainText(
      "1 chosen claim no longer holds and is hidden until it does.",
    );
    await expect(chosen).toHaveCount(0);
    await page.locator("#redo").click();
    await expect(chosen).toHaveCount(1);
    await expect(page.locator("#claims-slot")).not.toContainText("no longer holds");
  });

  test("a level's button gives the focus to the path's current step, but not once the person has moved on to another control", async ({
    page,
  }) => {
    // the plan's button is pressed and the drawing taken before the next frame, when the step would take the focus
    await page.evaluate(async () => {
      document.getElementById("jn-go-plan")!.click();
      document.getElementById("wrap")!.focus();
      await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
    });
    await expect(page.locator("#signal-plan-state")).toBeVisible();
    await expect(page.locator("#wrap")).toBeFocused();
    // left where the press put it, the focus goes to the step
    await page.locator("#jn-path-up-0").click();
    await expect(page.locator("#jn-path-current")).toBeFocused();
  });

  test("a raised table is switched on from the details and drawn with its ramps", async ({ page }) => {
    await expect(page.locator("#drawing .iso-ramp")).toHaveCount(0);
    await page.getByRole("checkbox", { name: "Raise the whole junction to sidewalk height" }).check();
    await expect(page.locator("#drawing .iso-ramp.k-travel").first()).toBeVisible();
  });

  test("a street's crossing is made a continuous sidewalk from its details and drawn with ramps", async ({ page }) => {
    await page.locator("#wrap").focus();
    await page.keyboard.press("ArrowRight");
    await expect(page.locator("#drawing .iso-ramp.k-sidewalk")).toHaveCount(0);
    // the crossing is a step further in from the street's details
    await page.locator("#i-cross-go").click();
    await expect(page.locator("#jn-path-current")).toHaveText("Crossing");
    await page.getByRole("checkbox", { name: "Sidewalk runs on across the street" }).check();
    await expect(page.locator("#drawing .iso-ramp.k-sidewalk").first()).toBeVisible();
  });

  test("a street with a bike lane is given a bike box from its details and it is drawn", async ({ page }) => {
    await page.locator("#wrap").focus();
    // The box is a bike-coloured surface across the lanes, laid with the street's own pieces.
    const bikeSurfaces = page.locator("#drawing .iso-flat.k-bike");
    const before = await bikeSurfaces.count();
    const box = page
      .locator("#inspector")
      .getByRole("checkbox", { name: /^(Waiting box for cyclists ahead of the cars|Bike box \()/ });
    // Each street takes three presses (the street, its crossing, the corner): find the first with a bike lane to reach a box from.
    await page.keyboard.press("ArrowRight");
    for (let i = 0; i < 16 && !(await box.isEnabled({ timeout: 500 }).catch(() => false)); i++)
      await page.keyboard.press("ArrowRight");
    await box.check();
    await expect(bikeSurfaces).toHaveCount(before + 1);
  });

  test("a corner can be protected from its details, or says why it cannot", async ({ page }) => {
    await page.locator("#wrap").focus();
    const protect = page
      .locator("#inspector")
      .getByRole("checkbox", { name: /^(Bike track round a corner island|Protected corner \()/ });
    // The panel of a corner has the switch: arrow through the streets, crossings and corners until one shows.
    for (let i = 0; i < 16 && !(await protect.isVisible().catch(() => false)); i++)
      await page.keyboard.press("ArrowRight");
    await expect(protect).toBeVisible();
    if (await protect.isEnabled()) {
      await protect.check();
      // The bike track round the corner is laid on it, and its island stands, both pressed as the corner.
      await expect(page.locator('#drawing .iso-flat.k-bike[data-role="corner"]').first()).toBeAttached();
      await expect(page.locator('#drawing .iso-solid[data-role="corner"]')).not.toHaveCount(0);
    } else {
      await expect(protect).toHaveAccessibleName(/^Protected corner \(/);
    }
  });

  test(
    "starts as the city lays it out and says how many streets meet and whether it works",
    { tag: "@smoke" },
    async ({ page }) => {
      await expect(page.locator("#arm-count")).toHaveText(/^[3-5] streets$/);
      await expect(page.locator("#fit")).toContainText(/^[3-5] streets, /);
      await expect(page.locator("#drawing")).toHaveAttribute(
        "aria-label",
        /^2\.5D view of the junction\. [3-5] streets/,
      );
      await expect(page.locator("#undo")).toBeDisabled();
      await expect(page.locator("#redo")).toBeDisabled();
      await expect(page.locator("#reset")).toBeDisabled();
    },
  );

  test(
    "the control is changed from the details, announced, and can be undone and redone",
    { tag: "@smoke" },
    async ({ page }) => {
      const before = await page.locator("#fit").innerText();
      await page.locator("#inspector select").first().selectOption({ label: "Roundabout" });
      await expect(page.locator("#fit")).toHaveText(/roundabout/i);
      await expect(live(page)).toContainText("roundabout");
      await expect(page.locator("#undo")).toBeEnabled();
      await expect(page.locator("#reset")).toBeEnabled();
      await page.locator("#undo").click();
      await expect(live(page)).toHaveText("Undone.");
      await expect(page.locator("#fit")).toHaveText(before);
      await expect(page.locator("#redo")).toBeEnabled();
      await page.locator("#redo").click();
      await expect(page.locator("#fit")).toHaveText(/roundabout/i);
    },
  );

  test("start over puts the junction back as it is today and leaves nothing to undo", async ({ page }) => {
    const before = await page.locator("#fit").innerText();
    await page.locator("#inspector select").first().selectOption({ label: "Roundabout" });
    await page.locator("#reset").click();
    await expect(live(page)).toHaveText("Started over from the junction as it is today.");
    await expect(page.locator("#fit")).toHaveText(before);
    await expect(page.locator("#reset")).toBeDisabled();
    await expect(page.locator("#undo")).toBeDisabled();
  });

  test("a turn is banned and allowed again from the table, and Ctrl+Z undoes it", async ({ page }) => {
    await page.locator("#t-space").click();
    const turn = turns(page).first();
    await expect(turn).toHaveClass(/\bon\b/);
    await turn.click();
    await expect(turn).not.toHaveClass(/\bon\b/);
    await expect(live(page)).not.toBeEmpty();
    await page.keyboard.press("Control+z");
    await expect(turn).toHaveClass(/\bon\b/);
  });

  test("the arrow keys select a street, which the details then show", async ({ page }) => {
    await page.locator("#wrap").focus();
    await page.keyboard.press("ArrowRight");
    await expect(live(page)).toHaveText(/^.+ \(.+\), \d+ degrees$/);
    await expect(page.locator("#inspector .insp-empty")).toHaveCount(0);
    await page.keyboard.press("Escape");
    await expect(page.locator("#inspector .insp-empty")).toBeVisible();
  });

  test("Shift and an arrow turn the selected street, and Delete cannot take it away", async ({ page }) => {
    const count = await page.locator("#arm-count").innerText();
    await page.locator("#wrap").focus();
    await page.keyboard.press("ArrowRight");
    // A street turns only where it keeps clear of its neighbours: one way or the other.
    await page.keyboard.press("Shift+ArrowRight");
    if (!/bearing/.test(await live(page).innerText())) await page.keyboard.press("Shift+ArrowLeft");
    await expect(live(page)).toContainText("bearing");
    await page.keyboard.press("Delete");
    await expect(page.locator("#arm-count")).toHaveText(count);
  });

  test("the drawing is the 2.5D, has no toggle, no grips and no V, and follows an edit", async ({ page }) => {
    await expect(page.locator("#drawing .iso")).toHaveCount(1);
    await expect(page.locator("#drawing .plan")).toHaveCount(0);
    await expect(page.locator("#drawing .iso-top").first()).toBeVisible();
    // Each top is in its material's colour and pattern, the pattern laid on the ground.
    await expect(page.locator("#drawing .iso-top").first()).toHaveClass(/mat-\w+/);
    await expect(page.locator("#drawing pattern#iso-m-asphalt")).toHaveAttribute("patternTransform", /^matrix\(/);
    await expect(page.locator("#drawing .iso-name").first()).toBeVisible();
    await expect(page.locator("#drawing [data-role^='grip']")).toHaveCount(0);
    await expect(page.locator("#view-mode, #view-plan, #view-iso")).toHaveCount(0);
    await expect(page.locator("#keys kbd", { hasText: /^V$/ })).toHaveCount(0);

    // The keyboard edits the junction, and the picture follows.
    await page.locator("#wrap").focus();
    await page.keyboard.press("ArrowRight");
    await expect(page.locator("#drawing .sel-box")).toHaveCount(1);
    const selected = await page.locator("#drawing").innerHTML();
    // A street turns only where it keeps clear of its neighbours: one way or the other. The first turn is
    // waited for before the second is tried, or the two could cancel. The status is emptied before it says
    // anything (so the same words are heard twice), so "changed" is not enough: wait for the answer itself,
    // the new bearing or the refusal.
    await page.keyboard.press("Shift+ArrowRight");
    await expect(live(page)).toHaveText(/bearing:|too close/);
    if (!/bearing/.test(await live(page).innerText())) await page.keyboard.press("Shift+ArrowLeft");
    await expect(live(page)).toContainText("bearing");
    await expect.poll(async () => page.locator("#drawing").innerHTML()).not.toBe(selected);
    await expect(page.locator("#drawing .iso")).toHaveCount(1);

    // V does nothing here: the drawing stays the 2.5D and nothing is announced.
    const said = await live(page).innerText();
    await installClock(page);
    await page.keyboard.press("v");
    await page.clock.runFor(250);
    await expect(page.locator("#drawing .iso")).toHaveCount(1);
    expect(await live(page).innerText()).toBe(said);

    // A choice of the plan or the 2.5D kept by an earlier build is ignored.
    await page.evaluate(() => localStorage.setItem("cityloom-junction-view", "plan"));
    await page.reload();
    await expect(page.locator("#drawing .iso")).toHaveCount(1);
    await expect(page.locator("#drawing .plan")).toHaveCount(0);
  });

  test("the notes list the checks and the changes made, over where the junction came from", async ({ page }) => {
    await page.locator("#t-checks").click();
    await expect(page.locator("#checks li")).not.toHaveCount(0);
    await page.locator("#inspector select").first().selectOption({ label: "Roundabout" });
    await page.locator("#t-changes").click();
    await expect(page.locator("#revs li")).toHaveCount(2);
    // where the junction came from is in the title block, under every tab: there is no tab of its own
    await expect(page.locator("#title-block #tb-state")).toBeVisible();
    await expect(page.locator("#t-provenance")).toHaveCount(0);
  });
});

// Each junction measure of the Atlas: set on an arm from the inspector, it shows its code in the drawing.
const JUNCTION_MEASURES = [
  { code: "G1", list: "At the approach", name: "Offset queue-jump lane", busLane: false },
  { code: "G2", list: "At the approach", name: "Curbside queue-jump lane", busLane: false },
  { code: "G3", list: "At the approach", name: "Virtual queue-jump lane", busLane: false },
  { code: "H1", list: "At the approach", name: "Signal-controlled bus gate", busLane: true },
  { code: "H2", list: "At the approach", name: "Yield-controlled bus gate", busLane: true },
  { code: "M1", list: "Bus stop", name: "Bus bulb", busLane: false },
  { code: "M2", list: "Bus stop", name: "Signal-protected on-street platform", busLane: false },
  { code: "L1", list: "Turns", name: "Indirect left turn via alternative itinerary", busLane: false },
  { code: "L2", list: "Turns", name: "Indirect left turn within the intersection", busLane: false },
  { code: "L3", list: "Turns", name: "Right-in/right-out", busLane: false },
  { code: "L4", list: "Turns", name: "Dead-ending of a lateral street", busLane: false },
  { code: "N1", list: null, name: "Transit modal filter", busLane: false },
];

test.describe("the junction measures of the Atlas", () => {
  for (const m of JUNCTION_MEASURES) {
    test(`${m.code} ${m.name} is set on an arm and its code is in the drawing`, async ({ page }) => {
      await openJunction(page);
      // The first street, as the keys reach it.
      await page.locator("#wrap").focus();
      await page.keyboard.press("ArrowRight");
      const tag = page.locator("#drawing text.measure-tag", { hasText: new RegExp(`^${m.code}$`) });
      await expect(tag).toHaveCount(0);
      // the measures are folded on the street's level, the fold saying what is set
      await expect(page.locator("#jn-fold-transit summary")).toContainText("None set");
      await page.locator("#jn-fold-transit summary").click();
      if (m.busLane) {
        await page.getByRole("checkbox", { name: "Bus lane along the way in" }).click();
      }
      if (m.list) {
        await page.getByLabel(m.list, { exact: true }).selectOption({ label: `${m.code} ${m.name}` });
      } else {
        await page.getByRole("checkbox", { name: `${m.code} ${m.name}` }).click();
      }
      await expect(tag.first()).toBeVisible();
    });
  }
});

test.describe("what the junction editor keeps in the city", () => {
  test("says which OpenStreetMap nodes it was made from, and whether it has been changed", async ({ page }) => {
    await openJunction(page);
    const block = page.locator("#title-block");
    await expect(block.locator('a[href^="https://www.openstreetmap.org/node/"]').first()).toHaveText(
      /^node \d+( v\d+)?$/,
    );
    await expect(block.locator("#tb-state")).toHaveText("As imported");
    await page.locator("#t-space").click();
    await turns(page).first().click();
    await expect(block.locator("#tb-state")).toHaveText("Edited");
    await page.reload();
    await expect(block.locator("#tb-state")).toHaveText("Edited");
  });

  test("what is changed is kept across a reload and shown on the map", async ({ page }) => {
    await openJunction(page);
    await page.locator("#t-space").click();
    const turn = turns(page).first();
    await expect(turn).toHaveClass(/\bon\b/);
    await turn.click();
    await expect(turn).not.toHaveClass(/\bon\b/);
    await page.reload();
    await expect(turns(page).first()).not.toHaveClass(/\bon\b/);
    await page.goto("/map.html");
    await page.locator("#map-go-changes").click();
    await expect(page.locator("#changes")).not.toBeEmpty();
  });

  test("a change is kept even when the page is left at once", async ({ page }) => {
    const href = await openJunction(page);
    await page.locator("#t-space").click();
    await turns(page).first().click();
    await page.goto("/map.html");
    await page.goto(`/${href}`);
    await expect(turns(page).first()).not.toHaveClass(/\bon\b/);
  });

  test("a junction that is not in the city goes back to the map", async ({ page }) => {
    await page.goto("/intersection.html?junction=999");
    await expect(page).toHaveURL(/map\.html\?project=first$/);
  });

  test("the page without a junction goes back to the map", async ({ page }) => {
    await page.goto("/intersection.html");
    await expect(page).toHaveURL(/map\.html\?project=first$/);
  });

  test("a street change made elsewhere shows in the junction at its end", async ({ page }) => {
    await openStreet(page);
    const end = (await page.locator('#street a[href^="intersection.html"]').first().getAttribute("href"))!;
    const street = page.url();
    await page.goto(`/${end}`);
    await expect(page.locator("#drawing")).toBeVisible();
    const before = await page.locator("#drawing").innerHTML();
    await page.goto(street);
    await page.locator("#wrap").focus();
    await page.keyboard.press("ArrowRight");
    await page.keyboard.press("-");
    await expect(live(page)).toContainText("Resize");
    await page.goto(`/${end}`);
    await expect(page.locator("#drawing")).toBeVisible();
    expect(await page.locator("#drawing").innerHTML()).not.toBe(before);
  });
});

// A number field takes the decimal mark of the page's language, and a point too.
const cycleWidth = async (page: Page, control: string, track: RegExp) => {
  await page.locator("#inspector select").first().selectOption({ label: control });
  await page.getByRole("checkbox", { name: track }).click();
  return page.locator('#inspector input[aria-labelledby="i-h-cycle-width"]');
};

test.describe("a length typed in a junction number field", () => {
  test("is read with a decimal comma in French and shown with one", async ({ page }) => {
    await page.addInitScript(() => localStorage.setItem("cityloom-lang", "fr-CA"));
    await openJunction(page);
    const width = await cycleWidth(page, "Carrefour giratoire", /Piste tout autour/);
    await expect(width).toHaveAttribute("inputmode", "decimal");
    await expect(width).toHaveAttribute("type", "text");
    await width.fill("2,5");
    await width.press("Enter");
    await expect(width).toHaveValue("2,5");
    await width.press("ArrowDown");
    await expect(width).toHaveValue("2,0");
    await width.press("ArrowUp");
    await expect(width).toHaveValue("2,5");
    await width.fill("abc");
    await width.press("Enter");
    await expect(width).toHaveValue("2,5");
    await width.fill("9,5");
    await width.press("Enter");
    await expect(width).toHaveValue("2,5");
  });

  test("is read with a point in English", async ({ page }) => {
    await openJunction(page);
    const width = await cycleWidth(page, "Roundabout", /Track around the outside/);
    await width.fill("2.5");
    await width.press("Enter");
    await expect(width).toHaveValue("2.5");
    await width.press("ArrowDown");
    await expect(width).toHaveValue("2.0");
  });
});

test.describe("a junction of a street made pedestrian", () => {
  test("loses the crossing of that street's arm", async ({ page }) => {
    await openStreet(page);
    const end = page.locator('#street-sub a[href^="intersection.html"]').first();
    const href = (await end.getAttribute("href")) ?? "";
    expect(href).not.toBe("");
    await end.click();
    await expect(page.locator("#drawing")).toBeVisible();
    // One shape to press for each crossing.
    const crossingShapes = page.locator('#drawing path.iso-hit[data-role="crossing"]');
    const crossings = await crossingShapes.count();
    expect(crossings).toBeGreaterThan(0);
    await page.goBack();
    await transform(page, ".ped-item", "ped");
    // leaving the page keeps what was waiting to be kept
    await page.locator('#street-sub a[href^="intersection.html"]').first().click();
    await expect(page.locator("#drawing")).toBeVisible();
    await expect(crossingShapes).toHaveCount(crossings - 1);
  });
});

/** Opens the signal plan, a level of the junction's details of its own (from the Junction level, nothing chosen), and
 *  its options' folds (CLM-49), to reach what is inside them; `{ folds: false }` leaves them closed. */
async function openPlan(page: Page, { folds = true }: { folds?: boolean } = {}) {
  await page.locator("#jn-go-plan").click();
  await expect(page.locator("#signal-plan-state")).toBeVisible();
  if (folds) await openSignalFolds(page);
}

test.describe("signal timing on a junction of the city", () => {
  test.beforeEach(async ({ page }) => {
    await openJunction(page);
    await expect(page.locator("#drawing")).toBeVisible();
    await page.locator('select[aria-labelledby="i-h-control"]').selectOption({ label: "Traffic signal" });
    await openPlan(page);
  });

  test("the signal plan's options are folds, closed, each saying what is set; Enter on one opens it", async ({
    page,
  }) => {
    await page.reload();
    await openPlan(page, { folds: false });
    // the options' own folds; the sample has no bike lane, so no bicycles fold
    const folds = page.locator('#inspector details.jn-fold[id^="jn-fold-"]');
    await expect(folds).toHaveCount(5);
    for (const d of await folds.all()) await expect(d).not.toHaveAttribute("open", "");
    // the phases come before every option but the plans
    const phases = await page.locator("#i-h-signal").boundingBox();
    const calls = await page.locator("#jn-fold-calls").boundingBox();
    expect(phases!.y).toBeLessThan(calls!.y);
    await expect(page.locator("#jn-fold-calls summary")).toContainText("Pedestrian calls");
    await expect(page.locator("#jn-fold-calls summary")).toContainText("None on call");
    await expect(page.locator("#signal-calls")).toBeHidden();
    await page.locator("#jn-fold-calls summary").focus();
    await page.keyboard.press("Enter");
    await expect(page.locator("#signal-calls")).toBeVisible();
    // no signal, no folds; a signal again, and each fold holds its section again
    await page.locator("#jn-path-up-0").click();
    const control = page.locator('select[aria-labelledby="i-h-control"]');
    await control.selectOption({ index: 0 });
    await control.selectOption({ label: "Traffic signal" });
    await openPlan(page);
    await expect(page.locator("#jn-fold-calls #signal-calls")).toBeVisible();
    await expect(page.locator("#jn-fold-preemption #signal-preemption")).toBeVisible();
  });

  test("a street's green is typed, the cycle follows, and a reload keeps it", async ({ page }) => {
    const cycle = page.locator("#inspector").getByText(/^Cycle: \d+ s$/);
    await expect(cycle).toBeVisible();
    const before = Number((await cycle.innerText()).match(/\d+/)![0]);
    await page.locator("#inspector .signal-list button").first().click();
    const green = page.locator('#inspector input[aria-labelledby="i-h-green"]');
    await expect(green).toHaveValue("25");
    await green.fill("30");
    await green.press("Enter");
    await expect(green).toHaveValue("30");
    // (wait for the edit to be kept the way the neighbouring persistence test does, then:)
    await page.reload();
    await expect(page.locator("#drawing")).toBeVisible();
    await openPlan(page); // a reload does not keep the plan open
    await expect(page.locator("#inspector").getByText(`Cycle: ${before + 5} s`)).toBeVisible();
  });

  test("each phase is drawn, the Suggested label goes with an edit and returns with Restore, and a drawing and its street select each other", async ({
    page,
  }) => {
    const cards = page.locator("#inspector .signal-phases .phase-card");
    await expect(cards).toHaveCount(2);
    await expect(page.locator("#signal-plan-state")).toHaveText("Suggested plan");
    await expect(cards.first()).toContainText("Phase 1:");
    await expect(cards.first()).toContainText(/Cars go: /);
    await expect(cards.first().locator("svg.phase-svg")).toHaveAttribute("aria-hidden", "true");
    await expect(cards.first()).toHaveAccessibleName(/^Phase 1: .*Cars go: /);
    await expect(cards.first()).not.toHaveAttribute("aria-current");

    // Pressing a drawing selects its street in the inspector, and the drawing is pressed there.
    await cards.nth(1).focus();
    await page.keyboard.press("Enter");
    await expect(page.locator('#inspector input[aria-labelledby="i-h-green"]')).toBeVisible();
    await expect(cards.nth(1)).toHaveAttribute("aria-current", "true");
    await expect(cards.first()).not.toHaveAttribute("aria-current");
    // The panel swapped to the street's, and the focus is on the same card in it, not lost to the page.
    await expect(cards.nth(1)).toBeFocused();
    // The other drawing selects the other street, and keeps the focus too.
    await page.keyboard.press("Shift+Tab");
    await expect(cards.first()).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(cards.first()).toBeFocused();
    await cards.first().click();
    await expect(cards.first()).toHaveAttribute("aria-current", "true");
    await expect(cards.nth(1)).not.toHaveAttribute("aria-current");

    // Editing the plan drops the label; Restore brings it back.
    await page.locator("#wrap").focus();
    await page.keyboard.press("Escape");
    await openPlan(page); // letting the street go returns to the Junction level
    await page.locator("#sig-remove-1").click();
    await expect(page.locator("#signal-plan-state")).toHaveText("Edited plan");
    await expect(page.locator("#inspector .signal-phases .phase-card")).toHaveCount(1);
    await page.locator("#signal-restore").click();
    await expect(page.locator("#signal-plan-state")).toHaveText("Suggested plan");
    await expect(page.locator("#inspector .signal-phases .phase-card")).toHaveCount(2);
  });

  test("pressing the later card of a street that has two phases keeps the focus on that card", async ({ page }) => {
    const cards = page.locator("#inspector .signal-phases .phase-card");
    const before = await cards.count();
    await page
      .getByRole("button", { name: /^Add a phase for / })
      .first()
      .focus();
    await page.keyboard.press("Enter");
    await expect(live(page)).toContainText("added for");
    await expect(cards).toHaveCount(before + 1);
    const last = cards.nth(before);
    await last.focus();
    await page.keyboard.press("Enter");
    await expect(page.locator('#inspector input[aria-labelledby="i-h-green"]')).toBeVisible();
    // The street has two cards; only its first is marked, and the focus stays on the one that was pressed.
    await expect(last).toBeFocused();
    await expect(last).not.toHaveAttribute("aria-current");
    await expect(page.locator("#inspector .signal-phases .phase-card[aria-current='true']")).toHaveCount(1);
  });

  test("a phase is given a ready-made pattern from a radio group with one tab stop, and undo and redo follow", async ({
    page,
  }) => {
    const group = page.getByRole("radiogroup", { name: /^Pattern for phase 1, / });
    const radios = group.getByRole("radio");
    const names = await radios.allInnerTexts();
    expect(names.map((n) => n.trim())).toEqual([
      "Through only",
      "All movements",
      "Protected turn across traffic, then through",
      "Pedestrian scramble",
    ]);
    await expect(radios.last()).toHaveText(/Pedestrian scramble/);
    expect(await radios.count()).toBeGreaterThanOrEqual(2);
    // The suggestion is all of the street's movements; the checked radio is the one tab stop.
    await expect(group.locator('[role=radio][aria-checked="true"]')).toHaveCount(1);
    await expect(group.locator('[role=radio][tabindex="0"]')).toHaveCount(1);
    await expect(group.locator('[role=radio][aria-checked="true"]')).toHaveAttribute("tabindex", "0");
    const cards = page.locator("#inspector .signal-phases .phase-card");
    const second = await cards.nth(1).innerText();
    await expect(cards.first()).toContainText("Cars go:");
    await expect(group).toContainText("Every movement of the street goes");

    // End chooses the last pattern: nobody drives, everybody crosses. It is announced, the drawing's card follows, the
    // other card does not, and the focus stays on the group (on the chosen radio).
    await group.locator('[role=radio][aria-checked="true"]').focus();
    await page.keyboard.press("End");
    const scramble = group.getByRole("radio", { name: /Pedestrian scramble/ });
    await expect(scramble).toHaveAttribute("aria-checked", "true");
    await expect(scramble).toBeFocused();
    await expect(live(page)).toContainText(/Phase 1 for .* set to pedestrian scramble/);
    await expect(cards.first()).not.toContainText("Cars go:");
    await expect(cards.first()).toContainText("People cross:");
    expect(await cards.nth(1).innerText()).toBe(second);
    await expect(page.locator("#signal-plan-state")).toHaveText("Edited plan");

    // Home chooses the first; Arrow keys wrap. Each is one edit.
    await page.keyboard.press("Home");
    await expect(radios.first()).toHaveAttribute("aria-checked", "true");
    await expect(radios.first()).toBeFocused();
    await expect(cards.first()).toContainText("Cars go:");
    await page.keyboard.press("ArrowLeft");
    await expect(scramble).toHaveAttribute("aria-checked", "true");
    await expect(scramble).toBeFocused();
    await page.keyboard.press("ArrowRight");
    await expect(radios.first()).toHaveAttribute("aria-checked", "true");
    // Pressing a key that chooses the pattern already chosen says nothing more (Home on the first). The last
    // choice's announcement is waited for before the live region is emptied, or it could land after the emptying.
    await expect(live(page)).toContainText("set to through only");
    await live(page).evaluate((el) => (el.textContent = ""));
    await page.keyboard.press("Home");
    await expect(live(page)).toHaveText("");

    // Undo and redo step back through the choices.
    await page.locator("#undo").click();
    await expect(scramble).toHaveAttribute("aria-checked", "true");
    await page.locator("#undo").click();
    await expect(radios.first()).toHaveAttribute("aria-checked", "true");
    await page.locator("#redo").click();
    await expect(scramble).toHaveAttribute("aria-checked", "true");
    await expect(cards.first()).toContainText("People cross:");
  });

  test("a chosen pattern is kept across a reload, and the group is in French", async ({ page }) => {
    const group = page.getByRole("radiogroup", { name: /^Pattern for phase 1, / });
    await group.getByRole("radio", { name: /Pedestrian scramble/ }).click();
    await expect(page.locator("#signal-plan-state")).toHaveText("Edited plan");
    // The crossings are checked and cannot be changed; the group says why, and is described by it.
    const walks = page.getByRole("group", { name: /^People walking in phase 1, / });
    await expect(walks.getByRole("checkbox").first()).toBeDisabled();
    await expect(walks).toContainText(
      "This phase is a pedestrian scramble: everyone crosses every street. Choose another pattern to set crossings one by one.",
    );
    await expect(walks).toHaveAccessibleDescription(
      "This phase is a pedestrian scramble: everyone crosses every street. Choose another pattern to set crossings one by one.",
    );
    // The reason comes first, on a line of its own above the boxes.
    const noteBox = await walks.locator(".phase-moves-note").boundingBox();
    const firstBox = await walks.getByRole("checkbox").first().boundingBox();
    expect(noteBox!.y + noteBox!.height).toBeLessThanOrEqual(firstBox!.y);
    await page.reload();
    await expect(page.locator("#drawing")).toBeVisible();
    await openPlan(page); // a reload does not keep the plan open
    const again = page.getByRole("radiogroup", { name: /^Pattern for phase 1, / });
    await expect(again.getByRole("radio", { name: /Pedestrian scramble/ })).toHaveAttribute("aria-checked", "true");
    await expect(page.locator("#inspector .signal-phases .phase-card").first()).not.toContainText("Cars go:");
  });

  test("a phase whose movements match no pattern shows Custom, checked and not chosen, until a pattern is chosen", async ({
    page,
  }) => {
    const group = page.getByRole("radiogroup", { name: /^Pattern for phase 1, / });
    await group.getByRole("radio", { name: /Protected turn/ }).click();
    const custom = group.getByRole("radio", { name: /^Custom/ });
    await expect(custom).toHaveCount(0);
    // Switch on a crossing the pattern does not walk: the people the phase lets cross are no longer the pattern's.
    const off = page
      .getByRole("group", { name: /^People walking in phase 1, / })
      .locator("input:not(:checked)")
      .first();
    await off.focus();
    await page.keyboard.press("Space");
    // The edit says that the phase it changed no longer follows its pattern.
    await expect(live(page)).toContainText(/Phase 1 no longer follows a ready-made pattern\./);
    await expect(custom).toHaveCount(1);
    await expect(custom).toHaveAttribute("aria-checked", "true");
    await expect(custom).toHaveAttribute("aria-disabled", "true");
    await expect(group.locator('[role=radio][tabindex="0"]')).toHaveCount(1);
    await expect(group.getByRole("radio", { name: /Through only/ })).toHaveAttribute("aria-checked", "false");
    // Pressing Custom chooses nothing; an arrow key from it goes to a real pattern.
    await pressAt(page, custom); // aria-disabled, so `click` would wait for it to be enabled
    await expect(custom).toHaveCount(1);
    await custom.focus();
    await page.keyboard.press("Home");
    await expect(custom).toHaveCount(0);
    await expect(group.getByRole("radio").first()).toHaveAttribute("aria-checked", "true");
  });

  test("the pattern group speaks French and announces a choice in French", async ({ page }) => {
    await page.evaluate(() => localStorage.setItem("cityloom-lang", "fr-CA"));
    await page.reload();
    await expect(page.locator("#drawing")).toBeVisible();
    await openPlan(page); // a reload does not keep the plan open
    const group = page.getByRole("radiogroup", { name: /^Modèle de la phase 1, / });
    await expect(group).toBeVisible();
    await group.getByRole("radio", { name: /Phase piétonne exclusive/ }).click();
    await expect(live(page)).toContainText(/Phase 1 de .*\s: phase piétonne exclusive/);
  });

  test("a crossing is switched in a phase from a checklist, kept even where cars conflict, shows Custom, can be off everywhere and fails the check", async ({
    page,
  }) => {
    const walks = (n: number) => page.getByRole("group", { name: new RegExp(`^People walking in phase ${n}, `) });
    const boxes = walks(1).getByRole("checkbox");
    expect(await boxes.count()).toBeGreaterThanOrEqual(1);
    const card = page.locator("#inspector .signal-phases .phase-card").first().locator("svg.phase-svg");
    const patterns = page.getByRole("radiogroup", { name: /^Pattern for phase 1, / });
    await expect(patterns.getByRole("radio", { name: /^Custom/ })).toHaveCount(0);

    // The street whose own cars go in phase 1 has its crossing off there; switch it on with Space (a conflict: kept as chosen).
    const off = walks(1).locator("input:not(:checked)").first();
    await expect(off).toBeVisible();
    const id = await off.getAttribute("id");
    await expect(off).toHaveAccessibleName(/^People walk across /);
    const drawn = await card.innerHTML();
    await off.focus();
    await page.keyboard.press("Space");
    const box = page.locator(`#${id}`);
    await expect(box).toBeChecked();
    await expect(box).toBeFocused();
    await expect(live(page)).toContainText("now walk across");
    await expect(live(page)).toContainText(/Phase 1 no longer follows a ready-made pattern\./);
    await expect(page.locator("#signal-plan-state")).toHaveText("Edited plan");
    expect(await card.innerHTML()).not.toBe(drawn);
    await expect(patterns.getByRole("radio", { name: /^Custom/ })).toHaveAttribute("aria-checked", "true");

    // It is kept across a reload; undo and redo follow.
    await page.reload();
    await expect(page.locator("#drawing")).toBeVisible();
    await openPlan(page); // a reload does not keep the plan open
    await expect(page.locator(`#${id}`)).toBeChecked();
    await page.locator("#undo").click();
    await expect(page.locator(`#${id}`)).not.toBeChecked();
    await expect(card).toBeVisible();
    await page.locator("#redo").click();
    await expect(page.locator(`#${id}`)).toBeChecked();

    // Every crossing off in every phase: the Checks list says the time to cross is short.
    const phases = await page.locator("#inspector .signal-phases .phase-card").count();
    for (let n = 1; n <= phases; n++) {
      const on = walks(n).locator("input:checked");
      while ((await on.count()) > 0) {
        await on.first().focus();
        await page.keyboard.press("Space");
      }
      await expect(walks(n).locator("input:checked")).toHaveCount(0);
    }
    await expect(live(page)).toContainText("no longer walk across");
    await page.locator("#t-checks").click();
    await expect(page.locator("#t-checks-panel")).toContainText("Not enough time to cross at");
  });

  test("movements that meet in a phase are warned about on the card, the drawing and the checks, said aloud, never refused, and the warning goes with its cause", async ({
    page,
  }) => {
    const walks = page.getByRole("group", { name: /^People walking in phase 1, / });
    const card = page.locator("#inspector .signal-phases .phase-card").first();
    const warning = page.locator("#inspector .phase-conflicts");
    const meetCheck = page.locator("#t-checks-panel li", { hasText: "Movements that meet" });

    // The suggested plan meets nothing: no list, no mark, a passing check.
    await expect(warning).toHaveCount(0);
    await expect(card.locator("svg.phase-svg .ph-move.warn")).toHaveCount(0);
    await page.locator("#t-checks").click();
    await expect(meetCheck).toHaveClass(/ok/);
    await expect(meetCheck).toContainText("No phase puts movements together that meet");

    // Switch on the crossing of the street whose own cars go in phase 1: allowed (the box stays checked), and warned about.
    const off = walks.locator("input:not(:checked)").first();
    const id = await off.getAttribute("id");
    await off.focus();
    await page.keyboard.press("Space");
    await expect(page.locator(`#${id}`)).toBeChecked();
    await expect(live(page)).toContainText(/Warning: /);
    await expect(live(page)).toContainText(/meet people walking across on the/);
    await expect(warning.first()).toContainText("Phase 1: cars from the");
    await expect(page.getByRole("list", { name: "Warnings for phase 1" })).toBeVisible();
    // The movement is dashed as well as coloured.
    const marked = card.locator("svg.phase-svg .ph-move.warn .ph-line");
    expect(await marked.count()).toBeGreaterThanOrEqual(1);
    await expect(marked.first()).toHaveAttribute("stroke-dasharray", /\d/);
    await page.locator("#t-checks").click();
    await expect(meetCheck).not.toHaveClass(/ok/);
    await expect(meetCheck).toContainText("meet people walking across");

    // A later edit that leaves the warning alone does not say it again.
    await page.locator("#undo").click();
    await page.locator("#redo").click();
    await page.evaluate(() => {
      document.querySelector("#live")!.textContent = "";
    });
    const other = page
      .getByRole("group", { name: /^People walking in phase 2, / })
      .locator("input:checked")
      .first();
    await other.focus();
    await page.keyboard.press("Space");
    await expect(live(page)).toContainText("no longer walk across");
    await expect(live(page)).not.toContainText("Warning");
    await page.keyboard.press("Space");

    // Removing the cause removes the warning.
    await page.locator(`#${id}`).focus();
    await page.keyboard.press("Space");
    await expect(page.locator(`#${id}`)).not.toBeChecked();
    await expect(warning).toHaveCount(0);
    await expect(card.locator("svg.phase-svg .ph-move.warn")).toHaveCount(0);
    await page.locator("#t-checks").click();
    await expect(meetCheck).toHaveClass(/ok/);
  });

  test("the warning about movements that meet is in French", async ({ page }) => {
    await page.evaluate(() => localStorage.setItem("cityloom-lang", "fr-CA"));
    await page.reload();
    await expect(page.locator("#drawing")).toBeVisible();
    await openPlan(page); // a reload does not keep the plan open
    const walks = page.getByRole("group", { name: /^Piétons en marche à la phase 1, / });
    const off = walks.locator("input:not(:checked)").first();
    await off.focus();
    await page.keyboard.press("Space");
    await expect(live(page)).toContainText(/Attention\s:\s/);
    await expect(live(page)).toContainText("rencontrent les piétons qui traversent du côté");
    await expect(page.getByRole("list", { name: "Avertissements de la phase 1" })).toBeVisible();
    await page.locator("#t-checks").click();
    await expect(page.locator("#t-checks-panel li", { hasText: "Mouvements qui se rencontrent" })).toContainText(
      "rencontrent les piétons",
    );
  });

  test("the walking checklist is in French and announces a switch in French", async ({ page }) => {
    await page.evaluate(() => localStorage.setItem("cityloom-lang", "fr-CA"));
    await page.reload();
    await expect(page.locator("#drawing")).toBeVisible();
    await openPlan(page); // a reload does not keep the plan open
    const group = page.getByRole("group", { name: /^Piétons en marche à la phase 1, / });
    await expect(group).toBeVisible();
    await group.locator("input:not(:checked)").first().focus();
    await page.keyboard.press("Space");
    await expect(live(page)).toContainText(/traversent maintenant/);
    await expect(live(page)).toContainText(/La phase 1 ne suit plus un modèle prêt à l’emploi\./);
  });

  test("a phase drawing is small, and two cards share a row where the inspector is wide enough", async ({ page }) => {
    const cards = page.locator("#inspector .signal-phases .phase-card");
    await expect(cards).toHaveCount(2);
    const svg = await cards.first().locator("svg.phase-svg").boundingBox();
    expect(svg!.height).toBeLessThanOrEqual(160);
    expect(svg!.width).toBeLessThanOrEqual(160);
    const [a, b] = [await cards.nth(0).boundingBox(), await cards.nth(1).boundingBox()];
    const room = (await page.locator("#inspector .signal-phases").boundingBox())!.width;
    expect(room).toBeGreaterThanOrEqual(2 * 120 + 8); // the e2e window is wide enough for two
    expect(Math.abs(a!.y - b!.y)).toBeLessThan(2);
  });

  test("the row of drawings fits a 900 px window and works in forced colours", async ({ page }) => {
    await page.setViewportSize({ width: 900, height: 800 });
    await page.emulateMedia({ forcedColors: "active" });
    const cards = page.locator("#inspector .signal-phases .phase-card");
    await expect(cards).toHaveCount(2);
    await cards.first().click();
    await expect(cards.first()).toHaveAttribute("aria-current", "true");
    await expect(cards.first()).toHaveCSS("outline-style", "solid");
    expect(
      await page.evaluate(() => document.documentElement.scrollWidth <= document.documentElement.clientWidth),
    ).toBe(true);
    await page.setViewportSize({ width: 360, height: 800 });
    expect(
      await page.evaluate(() => document.documentElement.scrollWidth <= document.documentElement.clientWidth),
    ).toBe(true);
  });

  test("a bad typed time changes nothing and a long cycle fails its check", async ({ page }) => {
    await page.locator("#inspector .signal-list button").first().click();
    const green = page.locator('#inspector input[aria-labelledby="i-h-green"]');
    await green.fill("abc");
    await green.press("Enter");
    await expect(green).toHaveValue("25");
    await green.fill("120");
    await green.press("Enter");
    await expect(green).toHaveValue("120");
    await page.locator("#t-checks").click();
    await expect(page.locator("#t-checks-panel")).toContainText("Signal cycle");
    await expect(page.locator("#t-checks-panel")).toContainText("over the 120 s");
  });

  test("stepping a time with the keyboard keeps the focus on the button, so it can be stepped again", async ({
    page,
  }) => {
    await page.locator("#inspector .signal-list button").first().click();
    const green = page.locator("#inspector section", { has: page.locator("#i-h-green") });
    const longer = green.getByRole("button", { name: "Longer by 1 s" });
    await longer.focus();
    await page.keyboard.press("Enter");
    await expect(green.locator("input")).toHaveValue("26");
    await expect(longer).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(green.locator("input")).toHaveValue("27");
  });

  test("phases are added, moved, removed and restored from the keyboard, with undo, redo, announcements and a reload", async ({
    page,
  }) => {
    const rows = page.locator("#inspector .signal-list > li");
    const state = page.locator("#signal-plan-state");
    // The city's junction has two streets that traffic enters from, so two phases.
    await expect(rows).toHaveCount(2);
    await expect(state).toHaveText("Suggested plan");
    await expect(page.locator("#signal-restore")).toBeDisabled();
    const firstStreet = (await rows.first().locator("button").first().innerText()).split(":")[0];
    const lastStreet = (await rows.last().locator("button").first().innerText()).split(":")[0];

    // Move the first phase later with the keyboard alone; the focus follows it.
    await page.locator("#sig-later-0").focus();
    await page.keyboard.press("Enter");
    await expect(live(page)).toContainText("moved later, now 2 of 2");
    await expect(page.locator("#sig-earlier-1")).toBeFocused();
    await expect(state).toHaveText("Edited plan");
    await expect(rows.nth(1).locator("button").first()).toContainText(firstStreet);
    await page.keyboard.press("Enter");
    await expect(live(page)).toContainText("moved earlier, now 1 of 2");
    await expect(page.locator("#sig-later-0")).toBeFocused();
    await expect(rows.first().locator("button").first()).toContainText(firstStreet);
    // The first phase cannot go earlier, nor the last later: those buttons are off.
    await expect(page.locator("#sig-earlier-0")).toBeDisabled();
    await expect(page.locator("#sig-later-1")).toBeDisabled();

    // Remove the last one: the street it served is flagged, and a phase for it can be added back.
    await page.locator("#sig-remove-1").focus();
    await page.keyboard.press("Enter");
    await expect(rows).toHaveCount(1);
    await expect(live(page)).toContainText("removed");
    await expect(page.locator("#sig-remove-0")).toBeFocused();
    await page.locator("#t-checks").click();
    await expect(page.locator("#t-checks-panel")).toContainText("No phase serves the traffic entering from");
    await page
      .getByRole("button", { name: new RegExp(`^Add a phase for ${lastStreet.replace(/[()]/g, "\\$&")}`) })
      .focus();
    await page.keyboard.press("Enter");
    await expect(rows).toHaveCount(2);
    await expect(live(page)).toContainText("added for");

    // Undo and redo take the steps back and forward.
    await page.locator("#undo").click();
    await expect(rows).toHaveCount(1);
    await page.locator("#redo").click();
    await expect(rows).toHaveCount(2);

    // A reload keeps the edited plan.
    await page.reload();
    await expect(page.locator("#drawing")).toBeVisible();
    await openPlan(page); // a reload does not keep the plan open
    await expect(page.locator("#signal-plan-state")).toHaveText("Edited plan");
    await expect(page.locator("#inspector .signal-list > li")).toHaveCount(2);

    // Restore the suggestion.
    await page.locator("#signal-restore").focus();
    await page.keyboard.press("Enter");
    await expect(live(page)).toContainText("restored to the suggestion");
    await expect(page.locator("#signal-plan-state")).toHaveText("Suggested plan");
    await expect(page.locator("#signal-restore")).toBeDisabled();
    // The button that held the focus is disabled now, so the focus moves to the plan's state, not to the body.
    await expect(state).toBeFocused();
  });

  test("the last phase stays, and the phase buttons speak French", async ({ page }) => {
    await page.locator("#account-btn").click();
    await page.getByRole("button", { name: "Français" }).click();
    await expect(page.locator("#signal-plan-state")).toHaveText("Plan suggéré");
    await page.locator("#sig-later-0").focus();
    await page.keyboard.press("Enter");
    await expect(live(page)).toContainText("reculée, maintenant 2 sur 2");
    await expect(page.locator("#signal-plan-state")).toHaveText("Plan modifié");
    await page.locator("#sig-remove-0").focus();
    await page.keyboard.press("Enter");
    await expect(page.locator("#inspector .signal-list > li")).toHaveCount(1);
    await page.locator("#sig-remove-0").focus();
    await page.keyboard.press("Enter");
    await expect(live(page)).toContainText("garde au moins une phase");
    await page.locator("#signal-restore").focus();
    await page.keyboard.press("Enter");
    await expect(live(page)).toContainText("rétabli à la suggestion");
  });

  test("a crossing goes on call only where a phase walks it, and the plan says how an hour of its calls is served, in English and French", async ({
    page,
  }) => {
    const section = page.locator("#signal-calls");
    await expect(page.locator("#jn-fold-calls")).toContainText("Pedestrian calls");
    await expect(page.locator("#calls-bounds")).toHaveText(
      "Placeholder figures: walk 7 s, then clearance at 1.0 m/s, rounded up to the second; a green is extended by at most 15 s; with passive detection a pedestrian leaves after waiting 30 s; the calls are spread over one hour.",
    );
    const boxes = section.locator(".call-crossing input[type=checkbox]");
    expect(await boxes.count()).toBeGreaterThanOrEqual(2);
    // Every crossing is on recall to begin with, and says that calls cannot change its service.
    await expect(section.getByText(/^On recall: walked every time its phases run/)).toHaveCount(await boxes.count());
    await expect(page.locator("#calls-none")).toBeVisible();
    const uid = async (n: number) => (await boxes.nth(n).getAttribute("id"))!.replace("call-on-", "");
    const [first, second] = [await uid(0), await uid(1)];

    // Take the first crossing out of every phase: no phase walks it, so on call is refused and says why.
    const walks = page.locator(`#inspector input[id^="sig-walks-"][id$="-${first}"]`);
    for (let i = 0; i < (await walks.count()); i++) {
      if (await walks.nth(i).isChecked()) {
        await walks.nth(i).uncheck();
        await expect(walks.nth(i)).not.toBeChecked();
      }
    }
    await expect(page.locator(`#call-status-${first}`)).toHaveText(
      "No phase walks this crossing, so it cannot be on call.",
    );
    await page.locator(`#call-on-${first}`).click();
    await expect(live(page)).toHaveText(
      "No phase of the plan walks this crossing, so it cannot be on call: walk it in a phase first.",
    );
    await expect(page.locator(`#call-on-${first}`)).not.toBeChecked();

    // A crossing a phase walks goes on call, with 12 calls an hour until a rate is typed.
    await page.locator(`#call-on-${second}`).click();
    await expect(page.locator(`#call-on-${second}`)).toBeChecked();
    await expect(live(page)).toContainText(/on call\. .* 12 calls in the hour; served \d+, delayed \d+/);
    const rate = page.locator(`#call-rate-${second}`);
    await expect(rate).toHaveValue("12");
    await expect(page.locator(`#call-status-${second}`)).toHaveText(
      /^On call: walk 7 s \+ clearance \d+ s = \d+ s of green\.$/,
    );
    await rate.fill("30");
    await rate.press("Enter");
    await expect(rate).toHaveValue("30");
    await expect(live(page)).toContainText("30 calls an hour");
    await rate.fill("61");
    await rate.press("Enter");
    await expect(live(page)).toHaveText("That many calls an hour is outside the placeholder bound shown.");
    await expect(rate).toHaveValue("30");

    // The totals: one row for the crossing on call, its calls served or delayed, adding up to 30.
    const totals = page.locator("#calls-totals tbody tr");
    await expect(totals).toHaveCount(1);
    const cells = (await totals.first().locator("td").allInnerTexts()).map((t) => t.trim());
    expect(cells[0]).toBe("30");
    expect(Number(cells[1]) + Number(cells[2])).toBe(30);
    expect(cells[3]).toBe("0"); // cancelled: a push button cancels nothing
    expect(cells[4]).toBe("0"); // not served
    expect(cells[6]).toBe("0"); // walks skipped
    await expect(totals.first().locator("td").last()).toHaveText(/^\d+ s$/);
    // Every call, one row each, in a fold.
    const rows = page.locator("#calls-rows");
    await expect(rows.locator("summary")).toHaveText("Every call, one row each (30)");
    await rows.locator("summary").click();
    await expect(rows.locator("tbody tr")).toHaveCount(30);
    await expect(rows.locator("tbody tr").first().locator("td").first()).toHaveText(/^\d+ min \d+ s$/);
    await expect(rows.locator("tbody tr").first().locator("td").last()).toHaveText(/^(Served after|Delayed) \d+ s/);
    await expect(page.locator("#calls-findings")).toHaveCount(0);

    // The same in French.
    await page.locator("#account-btn").click();
    await page.getByRole("button", { name: "Français" }).click();
    await expect(page.locator("#jn-fold-calls")).toContainText("Appels piétons");
    await expect(page.locator("#calls-bounds")).toContainText("Valeurs provisoires");
    await expect(page.locator("#calls-bounds")).toContainText("1,0 m/s");
    await expect(page.locator(`#call-status-${first}`)).toHaveText(
      "Aucune phase n’ouvre ce passage\u00a0: il ne peut pas être sur appel.",
    );
    await expect(page.locator("#calls-totals caption")).toHaveText("Appels en une heure, par passage");
    await expect(rows.locator("summary")).toHaveText("Chaque appel, une ligne par appel (30)");
    await expect(section).not.toContainText("On recall");
  });

  test("a crossing on call detected passively cancels the calls of people who leave and skips walks nobody waits for, in English and French", async ({
    page,
  }) => {
    // The second crossing, which a phase walks (as in the test above).
    const box = page.locator(".call-crossing input[type=checkbox]").nth(1);
    const uid = (await box.getAttribute("id"))!.replace("call-on-", "");
    // On recall a crossing has no detection to choose.
    await expect(page.locator(`#call-detect-${uid}`)).toHaveCount(0);
    await box.click();
    await expect(box).toBeChecked();
    const push = page.locator(`#call-detect-${uid}-push-button`);
    const passive = page.locator(`#call-detect-${uid}-passive`);
    await expect(push).toBeChecked();
    await expect(page.locator(`#call-detect-help-${uid}`)).toContainText("the call stays placed after they leave");
    const row = page.locator("#calls-totals tbody tr").first();
    const cells = async () => (await row.locator("td").allInnerTexts()).map((t) => t.trim());
    const pushed = await cells();
    expect([pushed[3], pushed[6]]).toEqual(["0", "0"]);

    // Passive: the same 12 calls, the people who waited past 30 s cancelled, and the walks nobody waited for skipped.
    await passive.check();
    await expect(passive).toBeChecked();
    await expect(push).not.toBeChecked();
    await expect(live(page)).toContainText(/: passive detection\./);
    await expect(live(page)).toContainText(/Passive detection: \d+ calls? cancelled, \d+ walks? skipped\./);
    await expect(page.locator(`#call-detect-help-${uid}`)).toHaveText(
      "Radar, infrared or video at the curb places the call while a pedestrian waits; one who leaves after waiting 30 s cancels it, and a walk with nobody left waiting is skipped. Walk and clearance are never shortened.",
    );
    await expect.poll(async () => Number((await cells())[3])).toBeGreaterThan(0);
    const sensed = await cells();
    const n = (c: string[], i: number) => Number(c[i]);
    expect(n(sensed, 0)).toBe(12);
    // Every call is still counted: those cancelled are taken from the served and the delayed, nothing else changes.
    expect(n(sensed, 1) + n(sensed, 2) + n(sensed, 3)).toBe(n(pushed, 1) + n(pushed, 2));
    expect(n(sensed, 6)).toBeGreaterThan(0);
    const rows = page.locator("#calls-rows");
    await rows.locator("summary").click();
    await expect(rows.locator("tbody tr").filter({ hasText: "Cancelled: left after waiting 30 s" })).toHaveCount(
      n(sensed, 3),
    );

    // The same in French.
    await page.locator("#account-btn").click();
    await page.getByRole("button", { name: "Français" }).click();
    await page.keyboard.press("Escape");
    await expect(page.locator(`#call-detect-h-${uid}`)).toHaveText("Détection");
    await expect(page.locator(`#call-detect-${uid}-passive`)).toHaveAccessibleName("Détection passive");
    await expect(page.locator(`#call-detect-help-${uid}`)).toContainText(
      "celui qui part après 30 s d’attente l’annule",
    );
    await expect(page.locator("#calls-totals thead th").nth(4)).toHaveText("Annulés");
    await expect(page.locator("#calls-totals thead th").nth(7)).toHaveText("Marches omises");
    await expect(
      rows.locator("tbody tr").filter({ hasText: "Annulé\u00a0: parti après 30 s d’attente" }).first(),
    ).toBeVisible();

    // Back to a push button: every call stays placed, as before.
    await push.check();
    await expect(push).toBeChecked();
    await expect.poll(cells).toEqual(pushed);
  });

  test("passive detection refused on a crossing no phase walks leaves its push button chosen", async ({ page }) => {
    const box = page.locator(".call-crossing input[type=checkbox]").nth(1);
    const uid = (await box.getAttribute("id"))!.replace("call-on-", "");
    await box.click();
    await expect(box).toBeChecked();
    // Take the crossing out of every phase: it stays on call, and its detection is still offered.
    const walks = page.locator(`#inspector input[id^="sig-walks-"][id$="-${uid}"]`);
    for (let i = 0; i < (await walks.count()); i++) {
      if (await walks.nth(i).isChecked()) {
        await walks.nth(i).uncheck();
        await expect(walks.nth(i)).not.toBeChecked();
      }
    }
    await expect(box).toBeChecked();
    const push = page.locator(`#call-detect-${uid}-push-button`);
    const passive = page.locator(`#call-detect-${uid}-passive`);
    await expect(push).toBeChecked();
    // Chosen anyway, passive is refused with why, and the radios show the push button the crossing kept.
    await passive.click();
    await expect(live(page)).toHaveText(
      "No phase of the plan walks this crossing, so passive detection cannot serve it: walk it in a phase first.",
    );
    await expect(passive).not.toBeChecked();
    await expect(push).toBeChecked();
    await expect(page.locator(`#call-detect-help-${uid}`)).toContainText("the call stays placed after they leave");
  });

  test("a street made actuated shows its trigger, its bounds and how its phase ran, keeps them on reload, and speaks French (CLM-12)", async ({
    page,
  }) => {
    const section = page.locator("#signal-actuation");
    await expect(page.locator("#jn-fold-actuation")).toContainText("Vehicle actuation");
    await expect(page.locator("#actuation-bounds")).toHaveText(
      "Placeholder figures: a street made actuated has a minimum green of 7 s, a gap of 3 s, a maximum green of 45 s and 300 vehicles an hour, spread over one hour. A walk being served holds the green as long as it needs; the yellow and all-red are never shortened.",
    );
    await expect(page.locator("#actuation-none")).toBeVisible();
    const uid = (await section.locator(".act-mode").first().getAttribute("id"))!.replace("act-mode-", "");
    const recall = page.locator(`#act-mode-${uid}-recall`);
    const actuated = page.locator(`#act-mode-${uid}-actuated`);
    const status = page.locator(`#act-status-${uid}`);
    await expect(recall).toBeChecked();
    await expect(status).toHaveText(/^Phase on recall: runs every cycle at its green/);
    await expect(page.locator(`#act-min-${uid}`)).toHaveCount(0);

    // Actuated: its trigger and bounds, its four settings, and the hour of its phase and its approach.
    await actuated.check();
    await expect(actuated).toBeChecked();
    await expect(live(page)).toContainText(": actuated.");
    await expect(live(page)).toContainText(/\d+ vehicles in the hour; served \d+, not served \d+/);
    await expect(status).toContainText("vehicles detected on its approach call its phase");
    await expect(status).toContainText("Its green runs at least 7 s, each vehicle holds it 3 s more, up to 45 s.");
    const field = (f: string) => page.locator(`#act-${f}-${uid}`);
    for (const [f, value] of [
      ["min", "7"],
      ["gap", "3"],
      ["max", "45"],
      ["rate", "300"],
    ]) {
      await expect(field(f)).toHaveValue(value);
    }
    await expect(field("min")).toHaveAccessibleName("Minimum green");
    await expect(field("min")).toHaveAccessibleDescription("5 to 30 s (placeholder bound)");
    await expect(field("rate")).toHaveAccessibleDescription("0 to 1800 vehicles an hour (placeholder bound)");
    await expect(page.locator("#actuation-none")).toHaveCount(0);
    const phase = page.locator("#actuation-phases tbody tr");
    const approach = page.locator("#actuation-approaches tbody tr");
    await expect(phase).toHaveCount(1);
    await expect(approach).toHaveCount(1);
    await expect(page.locator("#actuation-phases thead th")).toHaveText([
      "Phase",
      "Served",
      "Skipped",
      "Extended",
      "Extended by",
      "Ended early",
    ]);
    await expect(page.locator("#actuation-approaches thead th")).toHaveText([
      "Approach",
      "Vehicles",
      "Served",
      "Not served",
      "Average wait",
      "Longest wait",
    ]);
    await expect(approach.locator("td").first()).toHaveText("300");
    await expect(page.locator(`#act-effect-${uid}`)).toHaveText(
      /^In the hour its green was given \d+ times, skipped \d+, extended \d+ times by \d+ s in all, and ended early \d+ times\.$/,
    );

    // A stepper and an arrow key change a setting; a minimum above the maximum is refused and the field keeps its value.
    await page.locator(`#act-max-${uid}-more`).click();
    await expect(field("max")).toHaveValue("46");
    await field("min").focus();
    await page.keyboard.press("ArrowUp");
    await expect(field("min")).toHaveValue("8");
    await expect(live(page)).toContainText(": minimum green 8 s.");
    await field("max").fill("20");
    await field("max").press("Enter");
    await expect(field("max")).toHaveValue("20");
    await field("min").fill("25");
    await field("min").press("Enter");
    await expect(live(page)).toHaveText("The minimum green cannot be longer than the maximum green.");
    await expect(field("min")).toHaveValue("8");

    // With no vehicles at all, nothing calls its phase: it is never given its green, only skipped.
    await field("rate").fill("0");
    await field("rate").press("Enter");
    await expect(field("rate")).toHaveValue("0");
    await expect(live(page)).toContainText("no vehicle was served");
    await expect(phase.locator("td").first()).toHaveText("0");
    await expect.poll(async () => Number(await phase.locator("td").nth(1).innerText())).toBeGreaterThan(0);
    await expect(approach.locator("td").last().locator("[aria-hidden=true]")).toHaveText("–");
    await field("rate").fill("600");
    await field("rate").press("Enter");
    await expect(field("rate")).toHaveValue("600");

    // Kept: a reload opens it actuated with its settings.
    await page.reload();
    await expect(page.locator("#drawing")).toBeVisible();
    await openPlan(page);
    await expect(actuated).toBeChecked();
    await expect(field("min")).toHaveValue("8");
    await expect(field("max")).toHaveValue("20");
    await expect(field("rate")).toHaveValue("600");

    // The same in French.
    await page.locator("#account-btn").click();
    await page.getByRole("button", { name: "Français" }).click();
    await page.keyboard.press("Escape");
    await expect(page.locator("#i-h-actuation")).toHaveText("Actionnement par les véhicules");
    await expect(page.locator(`#act-mode-${uid}-actuated`)).toHaveAccessibleName("À la demande");
    await expect(page.locator(`label[for=act-min-${uid}]`)).toHaveText("Vert minimal");
    await expect(page.locator(`label[for=act-gap-${uid}]`)).toHaveText("Intervalle de passage");
    await expect(status).toContainText(
      "Son vert dure au moins 8 s, chaque véhicule le retient 3 s de plus, jusqu’à 20 s.",
    );
    await expect(page.locator("#actuation-phases thead th").nth(5)).toHaveText("Terminées tôt");

    // Back on recall: the settings and the hour's tables go.
    await page.locator(`#act-mode-${uid}-recall`).check();
    await expect(recall).toBeChecked();
    await expect(field("min")).toHaveCount(0);
    await expect(page.locator("#actuation-phases")).toHaveCount(0);
    await expect(page.locator("#actuation-none")).toBeVisible();
  });

  test("a bike movement put on detection shows its trigger, its bound and how its cyclists fared, keeps them on reload, and speaks French (CLM-13)", async ({
    page,
  }) => {
    const section = page.locator("#signal-bikes");
    await expect(page.locator("#jn-fold-bikes")).toContainText("Bicycle detection");
    await expect(page.locator("#bikes-bounds")).toContainText(
      "Placeholder figures: a bike movement put on detection has 30 cyclists an hour, spread over one hour. Each call needs a minimum green of 5 s, then a clearance at 4.0 m/s",
    );
    await expect(page.locator("#bikes-none")).toBeVisible();
    const uid = (await section.locator(".bike-mode").first().getAttribute("id"))!.replace("bike-mode-", "");
    const recall = page.locator(`#bike-mode-${uid}-recall`);
    const detection = page.locator(`#bike-mode-${uid}-detection`);
    const status = page.locator(`#bike-status-${uid}`);
    const rate = page.locator(`#bike-rate-${uid}`);
    await expect(section.locator(".bike-name").first()).toHaveText(/^Bikes from .+/);
    await expect(recall).toBeChecked();
    await expect(status).toHaveText(/^On recall: runs with every phase that lets it go/);
    await expect(rate).toHaveCount(0);

    // On detection: its trigger and bound, its cyclists an hour, and how its calls fared over the hour.
    await detection.check();
    await expect(detection).toBeChecked();
    await expect(live(page)).toContainText(": on detection.");
    await expect(live(page)).toContainText(/\d+ calls in the hour; served \d+, delayed \d+/);
    await expect(status).toContainText("a cyclist detected on the approach calls the movement");
    await expect(status).toHaveText(
      /Each call needs a minimum green of 5 s \+ a clearance of \d+ s over [\d.,]+ (m|ft) = \d+ s of green; a phase's green is extended by at most 15 s for it\.$/,
    );
    await expect(rate).toHaveValue("30");
    await expect(rate).toHaveAccessibleName("Cyclists an hour");
    await expect(rate).toHaveAccessibleDescription("0 to 120 cyclists an hour (placeholder bound)");
    await expect(page.locator("#bikes-none")).toHaveCount(0);
    const row = page.locator("#bikes-totals tbody tr");
    await expect(row).toHaveCount(1);
    await expect(page.locator("#bikes-totals thead th")).toHaveText([
      "Bike movement",
      "Calls",
      "Served",
      "Delayed",
      "Extended",
      "Longest wait",
    ]);
    await expect(row.locator("td").first()).toHaveText("30");
    await expect(row.locator("td").nth(3)).toHaveText(/^\d+ \(\d+ s\)$/);
    await expect(page.locator(`#bike-effect-${uid}`)).toHaveText(
      /^In the hour 30 calls: served \d+, delayed \d+, green extended \d+ times by \d+ s in all, not served \d+\.$/,
    );
    await expect(page.getByRole("region", { name: "Cyclists' calls in one hour, by bike movement" })).toHaveAttribute(
      "tabindex",
      "0",
    );
    await expect(page.locator("#bikes-rows summary")).toHaveText("Every cyclist's call, one row each (30)");

    // An arrow key changes the rate; one past the bound is refused and the field keeps its value.
    await rate.focus();
    await page.keyboard.press("ArrowUp");
    await expect(rate).toHaveValue("31");
    await expect(live(page)).toContainText(": 31 cyclists an hour.");
    await rate.fill("121");
    await rate.press("Enter");
    await expect(live(page)).toHaveText("That many cyclists an hour is outside the placeholder bound shown.");
    await expect(rate).toHaveValue("31");
    // No cyclists at all: nothing to serve, and no wait to give.
    await rate.fill("0");
    await rate.press("Enter");
    await expect(rate).toHaveValue("0");
    await expect(live(page)).toContainText("no call was served");
    await expect(row.locator("td").last().locator("[aria-hidden=true]")).toHaveText("–");
    await rate.fill("60");
    await rate.press("Enter");
    await expect(rate).toHaveValue("60");

    // Kept: a reload opens it on detection with its cyclists.
    await page.reload();
    await expect(page.locator("#drawing")).toBeVisible();
    await openPlan(page);
    await expect(detection).toBeChecked();
    await expect(rate).toHaveValue("60");

    // The same in French.
    await page.locator("#account-btn").click();
    await page.getByRole("button", { name: "Français" }).click();
    await page.keyboard.press("Escape");
    await expect(page.locator("#i-h-bikes")).toHaveText("Détection des vélos");
    await expect(page.locator(`#bike-mode-${uid}-detection`)).toHaveAccessibleName("Sur détection");
    await expect(page.locator(`label[for=bike-rate-${uid}]`)).toHaveText("Cyclistes par heure");
    await expect(status).toContainText("Chaque appel demande un vert minimal de 5 s");
    await expect(page.locator("#bikes-totals thead th").first()).toHaveText("Mouvement vélo");

    // Back on recall: the rate and the hour's table go.
    await recall.check();
    await expect(recall).toBeChecked();
    await expect(rate).toHaveCount(0);
    await expect(page.locator("#bikes-totals")).toHaveCount(0);
    await expect(page.locator("#bikes-none")).toBeVisible();
  });

  test("a street with transit gives its buses an early green or a green extension, shows the trigger, bounds and how its buses fared, keeps it on reload, and speaks French (CLM-14)", async ({
    page,
  }) => {
    // No street has transit: no section, as actuation and bicycle detection have none with nothing to list.
    const section = page.locator("#signal-transit");
    await expect(page.locator("#signal-bikes")).toBeVisible();
    await expect(section).toHaveCount(0);
    // A bus lane on a street with a phase of its own gives it transit.
    const uid = (await page.locator("#signal-actuation .act-mode").first().getAttribute("id"))!.replace(
      "act-mode-",
      "",
    );
    await page.locator("#jn-path-up-0").click();
    await page.locator(`#jn-go-${uid}`).click();
    await page.locator("#jn-fold-transit summary").click();
    await page.getByRole("checkbox", { name: "Bus lane along the way in" }).click();
    await page.locator("#jn-path-up-0").click();
    await openPlan(page);
    const off = page.locator(`#transit-mode-${uid}-off`);
    const early = page.locator(`#transit-mode-${uid}-early-green`);
    const both = page.locator(`#transit-mode-${uid}-both`);
    const status = page.locator(`#transit-status-${uid}`);
    const rate = page.locator(`#transit-rate-${uid}`);
    await expect(page.locator("#jn-fold-priority")).toContainText("Transit signal priority");
    await expect(page.locator("#transit-bounds")).toContainText(
      "Placeholder figures: a street given priority has 12 buses an hour to begin with, or the timetable’s figure where it has one; they are spread over one hour. An early green brings the street's green forward by at most 10 s, and an extension holds it by at most 10 s",
    );
    await expect(section.locator(".transit-name").first()).toHaveText(/^Buses on .+/);
    await expect(off).toBeChecked();
    await expect(status).toHaveText("No priority: a bus waits for the street's green like other traffic.");
    await expect(page.locator("#transit-none")).toContainText("No street gives its buses priority");
    await expect(rate).toHaveCount(0);

    // An early green: its trigger and bound, its buses an hour, and how they fared over the hour.
    await early.check();
    await expect(early).toBeChecked();
    await expect(live(page)).toContainText(": early green.");
    await expect(live(page)).toContainText(
      /12 buses in the hour; on arrival \d+, early green \d+, extended \d+, delayed \d+/,
    );
    await expect(status).toHaveText(
      "Early green: a bus coming while the street is red cuts short the greens of the phases before its own, by at most 10 s in all, never below their minimum green, a walk and its clearance or a bicycle clearance. Not for two greens running.",
    );
    await expect(rate).toHaveValue("12");
    await expect(rate).toHaveAccessibleName("Buses an hour");
    await expect(rate).toHaveAccessibleDescription("0 to 60 buses an hour (placeholder bound)");
    await expect(page.locator("#transit-none")).toHaveCount(0);
    await expect(page.locator(`#transit-effect-${uid}`)).toHaveText(
      /^In the hour 12 buses: on arrival \d+, early green \d+, extended 0, delayed \d+, not served \d+; delay moved to other approaches \d+ s\.$/,
    );
    const row = page.locator("#transit-totals tbody tr");
    await expect(row).toHaveCount(1);
    await expect(page.locator("#transit-totals thead th")).toHaveText([
      "Street",
      "Buses",
      "On arrival",
      "Early green",
      "Extended",
      "Delayed",
      "Longest wait",
      "Delay moved to others",
    ]);
    await expect(row.locator("td").first()).toHaveText("12");
    await expect(row.locator("td").last()).toHaveText(/^\d+ s$/);
    await expect(page.getByRole("region", { name: "Buses in one hour, by street" })).toHaveAttribute("tabindex", "0");
    await expect(page.locator("#transit-rows summary")).toHaveText("Every bus, one row each (12)");
    await page.locator("#transit-rows summary").click();
    await expect(page.locator("#transit-rows thead th")).toHaveText(["Bus", "Arrived", "Outcome", "Wait"]);

    // An arrow key changes the rate; one past the bound is refused and the field keeps its value.
    await rate.focus();
    await page.keyboard.press("ArrowUp");
    await expect(rate).toHaveValue("13");
    await expect(live(page)).toContainText(": 13 buses an hour.");
    await rate.fill("61");
    await rate.press("Enter");
    await expect(live(page)).toHaveText("That many buses an hour is outside the placeholder bound shown.");
    await expect(rate).toHaveValue("13");
    // No bus at all: nothing to serve.
    await rate.fill("0");
    await rate.press("Enter");
    await expect(rate).toHaveValue("0");
    await expect(live(page)).toContainText("no bus was served");
    await rate.fill("30");
    await rate.press("Enter");
    await expect(rate).toHaveValue("30");
    // Both: the rate is kept.
    await both.check();
    await expect(both).toBeChecked();
    await expect(live(page)).toContainText(": early green and green extension.");
    await expect(rate).toHaveValue("30");

    // Kept: a reload opens it with both and its buses.
    await page.reload();
    await expect(page.locator("#drawing")).toBeVisible();
    await openPlan(page);
    await expect(both).toBeChecked();
    await expect(rate).toHaveValue("30");

    // The same in French.
    await page.locator("#account-btn").click();
    await page.getByRole("button", { name: "Français" }).click();
    await page.keyboard.press("Escape");
    await expect(page.locator("#i-h-transit-priority")).toHaveText("Priorité aux feux pour le transport en commun");
    await expect(page.locator(`#transit-mode-${uid}-both`)).toHaveAccessibleName("Les deux");
    await expect(page.locator(`#transit-mode-${uid}-early-green`)).toHaveAccessibleName("Vert hâtif");
    await expect(page.locator(`label[for=transit-rate-${uid}]`)).toHaveText("Autobus par heure");
    await expect(status).toContainText("Vert hâtif et prolongation du vert");
    await expect(page.locator("#transit-totals thead th").first()).toHaveText("Rue");

    // None: the rate and the hour's table go.
    await off.check();
    await expect(off).toBeChecked();
    await expect(rate).toHaveCount(0);
    await expect(page.locator("#transit-totals")).toHaveCount(0);
    await expect(page.locator("#transit-none")).toBeVisible();
  });

  test("a street with a phase of its own lets its emergency calls pre-empt the signal, shows the trigger, priority, safe entry and how its calls fared, keeps it on reload, and speaks French (CLM-15)", async ({
    page,
  }) => {
    const section = page.locator("#signal-preemption");
    await expect(page.locator("#jn-fold-preemption")).toContainText("Emergency vehicle pre-emption");
    await expect(section).toContainText("Pre-emption has the highest priority of all");
    await expect(page.locator("#preempt-bounds")).toContainText(
      "Placeholder figures: a street given pre-emption has 2 emergency calls an hour, spread over one hour, and its green then runs at least 20 s for the vehicle",
    );
    await expect(page.locator("#preempt-none")).toContainText("No street has pre-emption on");
    const uid = (await section.locator(".preempt-mode").first().getAttribute("id"))!.replace("preempt-mode-", "");
    const off = page.locator(`#preempt-mode-${uid}-off`);
    const on = page.locator(`#preempt-mode-${uid}-on`);
    const status = page.locator(`#preempt-status-${uid}`);
    const rate = page.locator(`#preempt-rate-${uid}`);
    await expect(section.locator(".preempt-name").first()).toHaveText(/^Emergency vehicles on .+/);
    await expect(off).toBeChecked();
    await expect(status).toHaveText("Off: an emergency vehicle waits for the street's green like other traffic.");
    await expect(rate).toHaveCount(0);

    // On: its trigger, highest priority, the clearance it respects, the safe entry, its calls an hour and the hour.
    await on.check();
    await expect(on).toBeChecked();
    await expect(live(page)).toContainText(": pre-emption on.");
    await expect(live(page)).toContainText(
      /2 emergency calls in the hour; longest time to green \d+ s, safe entry \d+ s/,
    );
    await expect(status).toHaveText(
      /^On, the highest priority: an emergency call on this street ends the green running and gives the street its green, above every other policy\. A walk still showing is cut short, but a pedestrian or bicycle clearance under way, the yellow and the all-red run in full first, so the green comes at most \d+ s after the call \(the safe entry\)\. It then runs at least 20 s, and the plan goes on with the phase after the one interrupted\.$/,
    );
    await expect(rate).toHaveValue("2");
    await expect(rate).toHaveAccessibleName("Emergency calls an hour");
    await expect(rate).toHaveAccessibleDescription("0 to 12 emergency calls an hour (placeholder bound)");
    await expect(page.locator("#preempt-none")).toHaveCount(0);
    await expect(page.locator(`#preempt-effect-${uid}`)).toHaveText(
      /^In the hour 2 emergency calls: longest time to green \d+ s; pre-empted .+; delayed .+\.$/,
    );
    const row = page.locator("#preempt-totals tbody tr");
    await expect(row).toHaveCount(1);
    await expect(page.locator("#preempt-totals thead th")).toHaveText([
      "Street",
      "Calls",
      "Longest time to green",
      "Pre-empted",
      "Delayed",
    ]);
    await expect(row.locator("td").first()).toHaveText("2");
    await expect(row.locator("td").nth(1)).toHaveText(/^\d+ s$/);
    await expect(page.getByRole("region", { name: "Emergency calls in one hour, by street" })).toHaveAttribute(
      "tabindex",
      "0",
    );
    await expect(page.locator("#preempt-rows summary")).toHaveText("Every emergency call, one row each (2)");
    await page.locator("#preempt-rows summary").click();
    await expect(page.locator("#preempt-rows thead th")).toHaveText([
      "Call",
      "Arrived",
      "Time to green",
      "Pre-empted",
      "Delayed",
    ]);
    await expect(page.locator("#preempt-rows tbody tr")).toHaveCount(2);

    // An arrow key changes the rate; one past the bound is refused and the field keeps its value.
    await rate.focus();
    await page.keyboard.press("ArrowUp");
    await expect(rate).toHaveValue("3");
    await expect(live(page)).toContainText(": 3 emergency calls an hour.");
    await rate.fill("13");
    await rate.press("Enter");
    await expect(live(page)).toHaveText("That many emergency calls an hour is outside the placeholder bound shown.");
    await expect(rate).toHaveValue("3");
    // No call at all: nothing to serve.
    await rate.fill("0");
    await rate.press("Enter");
    await expect(rate).toHaveValue("0");
    await expect(live(page)).toContainText("no call was served");
    await rate.fill("6");
    await rate.press("Enter");
    await expect(rate).toHaveValue("6");

    // Kept: a reload opens it on, with its calls.
    await page.reload();
    await expect(page.locator("#drawing")).toBeVisible();
    await openPlan(page);
    await expect(on).toBeChecked();
    await expect(rate).toHaveValue("6");

    // The same in French.
    await page.locator("#account-btn").click();
    await page.getByRole("button", { name: "Français" }).click();
    await page.keyboard.press("Escape");
    await expect(page.locator("#i-h-preemption")).toHaveText("Préemption pour les véhicules d’urgence");
    await expect(page.locator(`#preempt-mode-${uid}-on`)).toHaveAccessibleName("Activée");
    await expect(page.locator(`#preempt-mode-${uid}-off`)).toHaveAccessibleName("Désactivée");
    await expect(page.locator(`label[for=preempt-rate-${uid}]`)).toHaveText("Appels d’urgence par heure");
    await expect(status).toContainText("Activée, la plus haute priorité");
    await expect(status).toContainText("(l’entrée sécuritaire)");
    await expect(page.locator("#preempt-totals thead th").nth(2)).toHaveText("Délai avant le vert le plus long");

    // Off: the rate and the hour's table go.
    await off.check();
    await expect(off).toBeChecked();
    await expect(rate).toHaveCount(0);
    await expect(page.locator("#preempt-totals")).toHaveCount(0);
    await expect(page.locator("#preempt-none")).toBeVisible();
  });

  test("a street turned into another compass point is named so in the totals and every call, as in the list", async ({
    page,
  }) => {
    const first = page.locator(".call-crossing input[type=checkbox]").first();
    const uid = (await first.getAttribute("id"))!.replace("call-on-", "");
    await first.click();
    await expect(first).toBeChecked();
    const listed = page
      .locator(`#call-on-${uid}`)
      .locator("xpath=ancestor::div[contains(@class,'call-crossing')]")
      .locator(".call-name");
    const was = (await listed.innerText()).trim();
    // Turn its street a step at a time until its compass point changes: a step that small leaves the phases, and so the
    // numbers, as they were, and only the name changes.
    const bearing = page.locator('#inspector input[aria-labelledby="i-h-bearing"]');
    const toStreet = async () => {
      await page.locator("#jn-path-up-0").click(); // the plan's path: back to the Junction level
      await page.locator(`#jn-go-${uid}`).click();
      if (!(await bearing.isVisible())) await page.locator("#jn-fold-position summary").click();
    };
    const totalsBefore = await page.locator("#calls-totals tbody td").allInnerTexts();
    turning: for (const way of ["clockwise", "anticlockwise"]) {
      for (let step = 0; step < 12; step++) {
        await toStreet();
        const at = await bearing.inputValue();
        await page.getByRole("button", { name: new RegExp(`^Turn ${way} by`) }).click();
        if ((await bearing.inputValue()) === at) break; // too close to a neighbour that way
        await page.locator("#wrap").focus();
        await page.keyboard.press("Escape");
        await openPlan(page);
        if ((await listed.innerText()).trim() !== was) break turning;
      }
    }
    const name = (await listed.innerText()).trim();
    expect(name).not.toBe(was);
    // The case that matters: the same numbers, a new name.
    expect(await page.locator("#calls-totals tbody td").allInnerTexts()).toEqual(totalsBefore);
    await expect(page.locator("#calls-totals tbody th")).toHaveText([name]);
    await page.locator("#calls-rows summary").click();
    const rows = page.locator("#calls-rows tbody th");
    expect(new Set((await rows.allInnerTexts()).map((t) => t.trim()))).toEqual(new Set([name]));
    // Undo and redo with the plan open: the rows keep their numbers, and follow the name back and forth.
    for (const [button, now] of [
      ["#undo", was],
      ["#redo", name],
    ]) {
      await page.locator(button).click();
      await expect(listed).toHaveText(now);
      await expect(page.locator("#calls-totals tbody th")).toHaveText([now]);
      await expect.poll(async () => [...new Set((await rows.allInnerTexts()).map((t) => t.trim()))]).toEqual([now]);
    }
  });

  test("a crossing too long for any phase's green, even extended by 15 s, is a finding", async ({ page }) => {
    // The fourth junction of the Plateau has a crossing that takes 14 s to clear: walk 7 s + 14 s = 21 s, more than
    // the shortest green (5 s) and the most it can be extended (15 s).
    await openJunction(page, 3);
    await expect(page.locator("#drawing")).toBeVisible();
    await page.locator('select[aria-labelledby="i-h-control"]').selectOption({ label: "Traffic signal" });
    await openPlan(page);
    // Every crossing on call (one no phase walks is refused, and stays on recall).
    for (const box of await page.locator(".call-crossing input[type=checkbox]").all()) await box.click();
    const crossing = page.locator(".call-crossing").filter({ hasText: "clearance 14 s" });
    await expect(crossing).toHaveCount(1);
    await expect(page.locator("#calls-findings")).toHaveCount(0);
    // Every phase's green at its least.
    const phases = await page.locator("#inspector .signal-list > li").count();
    for (let i = 0; i < phases; i++) {
      await page.locator("#inspector .signal-list > li > button").nth(i).click();
      const green = page.locator('#inspector input[aria-labelledby="i-h-green"]');
      await green.fill("5");
      await green.press("Enter");
      await expect(green).toHaveValue("5");
      await page.locator("#wrap").focus();
      await page.keyboard.press("Escape");
      await openPlan(page);
    }
    const name = (await crossing.locator(".call-name").innerText()).trim();
    await expect(page.locator("#calls-findings")).toHaveText(
      `The crossing of ${name} cannot be served safely: its walk and clearance need 21 s of green, and no phase that walks it can give more than 20 s.`,
    );
    // the calls' fold says so on its line, apart from what is set, and so does its name for a screen reader (CLM-49)
    await expect(page.locator("#jn-fold-calls > summary .jn-fold-warn")).toHaveText("· 1 warning");
    await expect(page.locator("#jn-fold-calls > summary")).toHaveAccessibleName(
      /^Pedestrian calls\s*\d+ crossings on call\s*· 1 warning$/,
    );
    // Its totals count its calls and mark them not served, with no wait to report.
    const row = page.locator("#calls-totals tbody tr").filter({ hasText: name });
    await expect(page.locator("#calls-totals thead th")).toHaveText([
      "Crossing",
      "Calls",
      "Served",
      "Delayed",
      "Cancelled",
      "Not served",
      "Green extended",
      "Walks skipped",
      "Longest wait",
    ]);
    await expect(row.locator("td")).toHaveText(["12", "0", "0", "0", "12", "0", "0", "–none served"]);
    await expect(row.locator("td").last().locator("[aria-hidden=true]")).toHaveText("–");
    await expect(row.locator("td").nth(4)).toHaveClass("bad");
    await page.locator("#calls-rows summary").click();
    await expect(page.locator("#calls-rows tbody tr").filter({ hasText: name }).first()).toContainText("Not served");
  });

  test("time-of-day plans are added, shown, edited alone, scheduled by day and time, asked which runs when, kept on reload, removed, and speak French (CLM-16)", async ({
    page,
  }) => {
    test.setTimeout(90_000);
    const chooser = page.locator("#plan-shown");
    const cycle = page.locator("#inspector").getByText(/^Cycle: \d+ s$/);
    const cycleOf = async () => Number((await cycle.innerText()).match(/\d+/)![0]);
    await expect(page.locator("#i-h-plans")).toHaveText("Time-of-day plans");
    await expect(chooser).toHaveValue("0");
    await expect(chooser.locator("option")).toHaveText(["Default plan"]);
    await expect(page.locator("#plan-0")).toContainText("default, cannot be removed");
    await expect(page.locator("#plan-remove-0")).toHaveCount(0);
    await expect(page.locator("#runs-at")).toHaveText("At 08:00 on weekdays, plan “Default plan” runs.");
    await expect(page.locator("#plans-transition")).toContainText("takes effect at the end of the cycle running");
    const before = await cycleOf();

    // A plan is added, a copy of the default, and shown at once.
    await page.locator("#plan-new-name").fill("Night");
    await page.locator("#plan-add").click();
    await expect(live(page)).toContainText("Add plan “Night”.");
    await expect(live(page)).toContainText(
      "Showing plan “Night”: its timing and response settings are shown and edited.",
    );
    await expect(chooser).toHaveValue("1");
    await expect(page.locator("#plan-name-1")).toHaveValue("Night");
    await expect(page.locator("#plan-summary-1")).toHaveText(new RegExp(`^Cycle of ${before} s, `));
    // A name another plan has is refused, and says why.
    await page.locator("#plan-new-name").fill("night");
    await page.locator("#plan-add").click();
    await expect(live(page)).toHaveText("Another plan already has that name.");
    await page.locator("#plan-new-name").fill("");

    // A street's green edited in the plan shown changes it alone.
    await page.locator("#inspector .signal-list button").first().click();
    await expect(page.locator("#plan-viewing-note")).toHaveText("Timing and response settings of plan “Night”.");
    const green = page.locator('#inspector input[aria-labelledby="i-h-green"]');
    await green.fill("60");
    await green.press("Enter");
    await expect(live(page)).toContainText(", in plan “Night”");
    await page.locator("#jn-path-up-0").click();
    await openPlan(page);
    await expect(cycle).toHaveText(`Cycle: ${before + 35} s`);
    await chooser.selectOption({ label: "Default plan" });
    await expect(live(page)).toHaveText(
      "Showing plan “Default plan”: its timing and response settings are shown and edited.",
    );
    await expect(cycle).toHaveText(`Cycle: ${before} s`);
    await expect(page.locator("#plan-summary-1")).toHaveText(new RegExp(`^Cycle of ${before + 35} s, `));

    // The night plan scheduled from 22:00 on weekdays: the day's first period then ends at 22:00.
    await page.locator("#period-new-start-weekday").fill("22:00");
    await page.locator("#period-new-plan-weekday").selectOption({ label: "Night" });
    await page.locator("#period-add-weekday").click();
    await expect(live(page)).toContainText("“Night” from 22:00 on weekdays.");
    const weekdays = page.locator("#schedule-weekday tbody tr");
    await expect(weekdays).toHaveCount(2);
    await expect(weekdays.first().locator("td").first()).toHaveText("22:00");
    await expect(page.locator("#period-plan-weekday-1320")).toHaveValue("1");
    await expect(page.locator("#period-start-weekday-1320")).toHaveValue("22:00");
    // Two periods never start at once: a start another period has is refused and the field keeps its time.
    await page.locator("#period-new-start-weekday").fill("22:00");
    await page.locator("#period-add-weekday").click();
    await expect(live(page)).toHaveText("Another period already starts at that time on that day.");
    await page.locator("#period-new-start-weekday").fill("");

    // Which plan runs at a day and time.
    await page.locator("#runs-at-time").fill("23:00");
    await expect(page.locator("#runs-at")).toHaveText("At 23:00 on weekdays, plan “Night” runs.");
    await page.locator("#runs-at-day").selectOption("saturday");
    await expect(page.locator("#runs-at")).toHaveText("At 23:00 on Saturdays, plan “Default plan” runs.");

    // Kept: a reload opens the plan and its period, the default shown.
    await page.reload();
    await expect(page.locator("#drawing")).toBeVisible();
    await openPlan(page);
    await expect(chooser).toHaveValue("0");
    await expect(page.locator("#plan-name-1")).toHaveValue("Night");
    await expect(page.locator("#period-plan-weekday-1320")).toHaveValue("1");

    // The same in French.
    await page.locator("#account-btn").click();
    await page.getByRole("button", { name: "Français" }).click();
    await page.keyboard.press("Escape");
    await expect(page.locator("#i-h-plans")).toHaveText("Plans selon l’heure");
    await expect(page.locator("label[for=plan-shown]")).toHaveText("Plan affiché et modifié");
    await expect(page.locator("#schedule-weekday-caption")).toHaveText("En semaine (du lundi au vendredi)");
    await expect(page.locator("#runs-at")).toHaveText("À 08:00 en semaine, le plan « Plan par défaut » s’applique.");
    await page.locator("#account-btn").click();
    await page.getByRole("button", { name: "English" }).click();
    await page.keyboard.press("Escape");

    // Removed: its period runs the default, and the default stays.
    await page.locator("#plan-remove-1").click();
    await expect(live(page)).toContainText("Remove plan “Night”: its period runs the default plan.");
    await expect(page.locator("#plan-1")).toHaveCount(0);
    await expect(page.locator("#period-plan-weekday-1320")).toHaveValue("0");
    await expect(chooser.locator("option")).toHaveText(["Default plan"]);
  });

  test("the timing is French in French", async ({ page }) => {
    await page.locator("#account-btn").click();
    await page.getByRole("button", { name: "Français" }).click();
    await expect(page.locator("#inspector")).toContainText("Réglage des feux");
    await expect(page.locator("#inspector")).toContainText(/Cycle\s*:\s*\d+\s*s/);
  });
});

// Gives the one crossing of `fixtures/turbo.osm.pbf` (served as its network tile) (four streets with room for two entry lanes each) the basic turbo
// layout from its details. The Plateau's own junctions have no room for it, so the tile is served in their place.
async function basicTurbo(page: Page, lang: "en" | "fr-CA" = "en") {
  const say = {
    en: { streets: "4 streets", roundabout: "Roundabout", basic: "Basic" },
    "fr-CA": { streets: "4 rues", roundabout: "Carrefour giratoire", basic: "De base" },
  }[lang];
  await page.route("**/data/metro/0_0.json", (route) => route.fulfill(tileFrom(TURBO_TILE)));
  await openJunction(page);
  await expect(page.locator("#arm-count")).toHaveText(say.streets);
  await page.locator('select[aria-labelledby="i-h-control"]').selectOption({ label: say.roundabout });
  await page.getByRole("radio", { name: say.basic, exact: true }).click();
}

test("a roundabout is given the basic turbo layout from its details and drawn with its painted divider", async ({
  page,
}) => {
  await basicTurbo(page);
  // The divider is cut where each street meets the ring, so it is drawn in several pieces (more than one; the count
  // depends on the crossing): a double line, so two lines of quads, none joined to the first (a test of the picture
  // pins that it is open).
  const dividers = page.locator("#drawing .iso-paint.white");
  await expect(dividers.first()).toBeAttached();
  expect(await dividers.count()).toBeGreaterThan(1);
  expect((await dividers.count()) % 2).toBe(0);
  await expect(page.locator("#drawing")).toHaveAttribute("aria-label", /Basic turbo roundabout, \w+ size\.$/);
  await expect(page.getByRole("radio", { name: "Basic", exact: true })).toHaveAttribute("aria-checked", "true");
  await expect(page.getByText("Turbo size")).toBeVisible();
  await page.locator("#undo").click();
  await expect(page.locator("#drawing .iso-paint.white")).toHaveCount(0);
});

test("a turbo roundabout shows its painted dividers and its name", async ({ page }) => {
  await basicTurbo(page);
  const paint = page.locator("#drawing .iso-paint.white").first();
  await expect(paint).toBeAttached();
  await expect(page.locator("#drawing")).toHaveAttribute("aria-label", /Basic turbo roundabout, \w+ size\.$/);
  // In the light colour scheme the paint carries its dark edge.
  await page.emulateMedia({ colorScheme: "light" });
  const stroke = await paint.evaluate((el) => getComputedStyle(el).stroke);
  expect(stroke).not.toMatch(/^(none|transparent|rgba\(0, 0, 0, 0\))$/);
});

test("the turbo layouts are a radio group: one tab stop, the arrow keys choose, re-choosing says nothing", async ({
  page,
}) => {
  await basicTurbo(page);
  const basic = page.getByRole("radio", { name: "Basic", exact: true });
  await basic.focus();
  await expect(basic).toBeFocused();
  await expect(basic).toHaveAttribute("aria-checked", "true");

  // Choosing the layout already chosen changes nothing: the live region is unchanged, and the one Undo that follows
  // goes back to the plain roundabout, so the choice added no history step.
  // (The live region fills 40 ms after a change, so wait for the first choice's words and again before comparing.)
  await expect(live(page)).toContainText("basic turbo");
  const said = await live(page).innerText();
  await installClock(page);
  await page.keyboard.press("Enter");
  await page.clock.runFor(250);
  await expect(basic).toHaveAttribute("aria-checked", "true");
  expect(await live(page).innerText()).toBe(said);
  await page.locator("#undo").click();
  await expect(page.locator("#drawing .iso-paint.white")).toHaveCount(0);
  await expect(basic).toHaveAttribute("aria-checked", "false");

  await basic.click();
  await expect(basic).toHaveAttribute("aria-checked", "true");
  await expect(basic).toBeFocused();

  await page.keyboard.press("ArrowDown");
  await expect(basic).toHaveAttribute("aria-checked", "false");
  const checked = page.locator('[role="radio"][aria-checked="true"]');
  await expect(checked).toHaveCount(1);
  await expect(checked).toBeFocused();
  await expect(page.locator('[role="radio"][tabindex="0"]')).toHaveCount(1);

  await page.keyboard.press("ArrowUp");
  await expect(basic).toHaveAttribute("aria-checked", "true");
  await expect(basic).toBeFocused();
  await expect(page.locator('[role="radio"][tabindex="0"]')).toHaveCount(1);
});

for (const lang of ["en", "fr-CA"] as const) {
  test(`the turbo layouts are tiles, three across, each with its whole name clear of its tick (${lang})`, async ({
    page,
  }) => {
    await page.addInitScript((l) => localStorage.setItem("cityloom-lang", l), lang);
    await basicTurbo(page, lang);
    const tiles = page.locator('[role="radiogroup"][aria-labelledby="i-h-turbo"] [role="radio"]');
    const boxes = await tiles.evaluateAll((all) =>
      all.map((t) => {
        const name = t.querySelector("span")!.getBoundingClientRect();
        const tick = t.querySelector(".tick")!.getBoundingClientRect();
        const marked =
          tick.left < name.right && tick.right > name.left && tick.top < name.bottom && tick.bottom > name.top;
        return { name: t.textContent, top: t.getBoundingClientRect().top, cut: t.scrollWidth > t.clientWidth, marked };
      }),
    );
    expect(boxes.length).toBeGreaterThan(3);
    expect(new Set(boxes.slice(0, 3).map((b) => b.top)).size).toBe(1);
    expect(boxes[3].top).toBeGreaterThan(boxes[0].top);
    expect(boxes.filter((b) => b.cut || b.marked)).toEqual([]);
  });
}

// ---- approaches: what lies beyond an arm's end zone ---------------------------------------------------------

test.describe("the approach of an arm whose street is divided", () => {
  const line = (page: Page) => page.locator("#plan .plan-boundary-line");

  /** Opens, from the map, the junction whose first arm is the street `name` running to `toward`, and that street, by
   *  the arm's "Open the cross-section" link. Leaves the page on the street, and says the junction's address and the
   *  street's. The street is named, not found by its length: whether halving a street puts its end zone where this test
   *  needs it depends on how far its stop line and its transition reach, which no length says. */
  const junctionWithStreet = async (page: Page, name: string, toward: string) => {
    await page.goto("/map.html");
    for (const junction of (await placesOnMap(page)).junctions) {
      await page.goto("/" + junction);
      await expect(page.locator("#drawing")).toBeVisible();
      await page.locator("#wrap").focus();
      await page.keyboard.press("ArrowRight"); // the first street
      const link = page.locator('#inspector a.btn[href^="street.html?street="]');
      await expect(link).toBeVisible();
      const street = await link.getAttribute("href");
      await link.click();
      await expect(page.locator("#plan svg")).toBeVisible();
      const named = (await page.locator("#street-name").innerText()).trim() === name;
      if (named && (await page.locator("#street-sub").innerText()).includes(toward))
        return { junction, street: street! };
    }
    throw new Error(`no junction's first street is ${name} toward ${toward}`);
  };

  /** Zone 2 must differ from zone 1 in its section. Removing the first piece (a sidewalk) does that in one exact step:
   *  the zone is left with width to use, which `Street::beyond` draws (only a zone wider than the street draws none).
   *  The fit text is awaited, not the key presses counted. */
  const changeZone = async (page: Page) => {
    const fit = page.locator("#fit");
    await page.locator("#wrap").focus();
    await page.keyboard.press("Escape");
    await page.keyboard.press("ArrowRight"); // the first piece
    await page.keyboard.press("Delete");
    await expect(fit).toContainText(/m of the street is still unused\./);
    await expect(fit).not.toContainText(/too wide/);
  };

  const checkRow = (page: Page) => page.locator("#checks li", { hasText: "Approaches" });

  test("draws the transition and its marks, passes the check, then fails it when the end zone is short", async ({
    page,
  }) => {
    // It looks for the junction, then goes between the street and the junction pages up to six times: about 30 s on
    // CI's runner, the default timeout.
    test.setTimeout(120_000);
    // An interior street (both its ends OSM nodes: a junction and a connection, none where the area's box cuts it) of
    // 41 m. Halved, its end zone reaches 20 m from the centre, past what its stop line and arrows need, and with its
    // 9.3 m transition it ends inside the 36 m an arm is drawn to.
    const { junction, street } = await junctionWithStreet(page, "Rue Saint-Viateur Ouest", "Rue Saint-Urbain");
    // The street's second half loses its first piece, so its section differs from the first half's.
    await pickToEnd(page, Math.floor((await streetLength(page)) / 2));
    await installClock(page);
    await changeZone(page);
    await expect(planBoundaries(page)).toHaveCount(1);
    await page.clock.runFor(500); // past the debounced write (250 ms)

    await page.goto("/" + junction);
    await expect(page.locator("#drawing")).toBeVisible();
    // The two marks across the arm, where the taper begins and ends, on a casing (the taper's own pieces are checked
    // by the unit tests of the picture: they have no shape of their own to find here).
    await expect(page.locator("#drawing path.approach-mark")).toHaveCount(2);
    await expect(page.locator("#drawing .iso-casing").first()).toBeAttached();
    await page.locator("#t-checks").click();
    await page.locator("#checks-passing").click(); // a passing check is folded until asked for
    await expect(checkRow(page)).toBeVisible();
    await expect(checkRow(page)).not.toHaveClass(/bad/);
    await expect(checkRow(page)).toContainText("Every end zone reaches past its stop line");

    // The first press selects the street we divided: the arm says where its end zone reaches.
    await page.locator("#wrap").focus();
    await page.keyboard.press("ArrowRight");
    await expect(live(page)).toContainText(
      /Its end zone reaches .* from the centre, then a transition of .* into Zone/,
    );
    const arm = (await live(page).innerText()).split(" (")[0];

    // Cut the end zone short from the street page: push the boundary one way, then the other, until the zone at the
    // junction is under what its stop line and arrows need.
    let failed = false;
    for (const [key, presses] of [
      ["Shift+Alt+ArrowRight", 12],
      ["Shift+Alt+ArrowLeft", 24],
    ] as const) {
      await page.goto("/" + street);
      await expect(planBoundaries(page)).toHaveCount(1);
      // The run after the boundary: Alt and the arrows move the boundary at its left end.
      await pickRunAt(page, Math.floor(await streetLength(page)) - 1);
      const before = await line(page).getAttribute("x1");
      for (let i = 0; i < presses; i++) await page.keyboard.press(key);
      // The presses are handled synchronously; the boundary's place on the plan shows they took effect.
      await expect(line(page)).not.toHaveAttribute("x1", before!);
      await page.clock.runFor(500); // past the debounced write (250 ms)
      await page.goto("/" + junction);
      await expect(page.locator("#drawing")).toBeVisible();
      await page.locator("#t-checks").click();
      if (await checkRow(page).evaluate((e) => e.classList.contains("bad"))) {
        failed = true;
        await expect(checkRow(page)).toContainText(arm);
        await expect(checkRow(page)).toContainText(/ends .* from the centre, short of the/);
        break;
      }
    }
    expect(failed, "a short end zone fails the Approaches check").toBe(true);
  });
});

/** The junction at the end of the street on its page that positions along it are measured from, as the plan says
 *  (`data-from-end`): its number, as the header's link to it gives it; "" when that end is not a junction. */
const anchoredJunction = (page: Page) =>
  page.evaluate(() => {
    const last = document.querySelector("#plan svg")!.getAttribute("data-from-end") === "last";
    const sub = document.getElementById("street-sub")!;
    const text = (sub.textContent ?? "").replace(/\s+/g, " ").trim();
    const links = [...sub.querySelectorAll("a")];
    // The header names the first end, then the last; either may be a junction (a link) or not.
    const firstIsLink = !!links[0] && text.startsWith(`between ${(links[0].textContent ?? "").trim()}`);
    const end = last ? (firstIsLink ? links[1] : links[0]) : firstIsLink ? links[0] : undefined;
    return /junction=(\d+)/.exec(end?.getAttribute("href") ?? "")?.[1] ?? "";
  });

/** The number of the junction at the address `junction` (`intersection.html?junction=…`). */
const junctionNumber = (junction: string) => /junction=(\d+)/.exec(junction)?.[1];

// ---- transit stops on an arm ---------------------------------------------------------------------------------

test.describe("a street's transit stop on the arm that meets it", () => {
  const STOP_M = 12;
  const clear = "Bus stops clear of the junction";
  const lanes = "Buses at a stop are not trapped in a turning lane";

  /** Finds a junction whose first arm has two entering lanes (a stop's lane can then be trapped in a turning lane)
   *  and a street of 50 m or more with a Stops row on the side where traffic enters the junction. Traffic keeps
   *  right, so a bus enters on the street's left half where the junction is at the end the stops are measured from,
   *  and on its right half at the other end. The end is read from the street page: its header links the junction at
   *  the end it measures from. Says where the stop goes. Leaves the page on the street. */
  const nearSideArm = async (page: Page) => {
    await page.goto("/map.html");
    for (const junction of (await placesOnMap(page)).junctions) {
      await page.goto("/" + junction);
      await expect(page.locator("#drawing")).toBeVisible();
      await page.locator("#wrap").focus();
      await page.keyboard.press("ArrowRight"); // the first street
      const link = page.locator('#inspector a.btn[href^="street.html?street="]');
      await expect(link).toBeVisible();
      if ((await page.locator("#inspector .lane-row").count()) < 2) continue;
      await link.click();
      await expect(page.locator("#plan svg")).toBeVisible();
      const length = await streetLength(page);
      const origin = (await anchoredJunction(page)) === junctionNumber(junction);
      const side = origin ? "left" : "right";
      if (length >= 50 && (await page.locator(`#stop-strip-${side}`).count()) === 1) {
        return { junction, length, origin, side };
      }
    }
    throw new Error("no junction has an arm with two entering lanes and a street with a stop row on its entering side");
  };

  /** Adds a stop of `STOP_M` metres on the street page's `side` row, `near` metres from the junction's centre to its
   *  near edge. The stop is added at the street's origin, then moved a step at a time, awaiting the label each time. */
  const placeStop = async (page: Page, arm: { length: number; origin: boolean; side: string }, near: number) => {
    const strip = page.locator(`#stop-strip-${arm.side}`);
    const used = strip.locator('[role="option"].stop-cell:not(.gap)');
    await chooseCell(page, page.locator(`#stop-${arm.side}-0`));
    await addFromMenu(page, "Curb stop");
    await chooseCell(page, page.locator(`#stop-${arm.side}-0`));
    await page.locator("#stop-length").fill(String(STOP_M));
    await page.locator("#stop-length").press("Enter");
    await expect(used).toHaveCount(1);
    await expect(used).toHaveAttribute("aria-label", new RegExp(`, 0\\.0 m to ${STOP_M}\\.0 m,`));
    await chooseCell(page, used);
    await strip.focus();
    await moveStop(page, strip, 0, arm.origin ? near : Math.floor(arm.length - STOP_M - near));
  };

  /** Moves the stop in `strip` from `at` to `target` metres along the street, by 10 m (Shift+Alt) and 1 m (Alt). */
  const moveStop = async (page: Page, strip: Locator, at: number, target: number) => {
    const used = strip.locator('[role="option"].stop-cell:not(.gap)');
    while (at !== target) {
      const d = target - at;
      const big = Math.abs(d) >= 10;
      const step = Math.sign(d) * (big ? 10 : 1);
      await page.keyboard.press(`${big ? "Shift+" : ""}Alt+Arrow${step > 0 ? "Right" : "Left"}`);
      at += step;
      await expect(used).toHaveAttribute("aria-label", new RegExp(`, ${at}\\.0 m to ${at + STOP_M}\\.0 m,`));
    }
  };

  /** Waits until the document in storage holds a stop that starts at `fromM` metres (the write is debounced). */
  const kept = (page: Page, fromM: number) =>
    expect
      .poll(() =>
        page.evaluate(
          (m) => (localStorage.getItem("cityloom-edits@first") ?? "").includes(`"from_mm":${m * 1000}`),
          fromM,
        ),
      )
      .toBe(true);

  const checkRow = (page: Page, label: string) => page.locator("#checks li").filter({ hasText: label });

  test("a stop too near the junction is drawn and fails the checks, and passes 20 m out", async ({ page }) => {
    // It looks through the junctions for an arm, then goes between the street and the junction pages four times.
    test.setTimeout(120_000);
    const arm = await nearSideArm(page);
    const street = page.url();

    // No stop on the street: nothing drawn on the arm.
    await page.goto("/" + arm.junction);
    await expect(page.locator("#drawing")).toBeVisible();
    await expect(page.locator("#drawing .stop-pad")).toHaveCount(0);

    // A stop 6 m from the centre.
    await page.goto(street);
    await expect(page.locator("#plan svg")).toBeVisible();
    await placeStop(page, arm, 6);
    const near = arm.origin ? 6 : Math.floor(arm.length - STOP_M - 6);
    await kept(page, near);

    await page.goto("/" + arm.junction);
    await expect(page.locator("#drawing")).toBeVisible();
    // The drawing has the stop's platform, the bus's dwell and its post, and marks a stop that fails its check.
    await expect(page.locator("#drawing .stop-pad")).toHaveCount(1);
    await expect(page.locator("#drawing .stop-dwell")).toHaveCount(1);
    await expect(page.locator("#drawing .stop-pad.stop-bad")).toHaveCount(1);
    await expect(page.locator("#drawing .stop-post")).toHaveCount(1);
    await page.locator("#t-checks").click();
    await expect(checkRow(page, clear)).toHaveClass("bad");
    await page.locator("#wrap").focus();
    await page.keyboard.press("ArrowRight"); // the street
    await expect(live(page)).toContainText(/from the centre/);
    const name = (await live(page).innerText()).split(" (")[0];
    await expect(checkRow(page, clear)).toContainText(name);

    // The street page reads the junctions when it opens: with the stop kept, it now judges it, and the same stop
    // 20 m out is clear on both pages.
    await page.goto(street);
    await expect(page.locator("#plan svg")).toBeVisible();
    await page.locator("#t-checks").click();
    await expect(checkRow(page, "Stops clear of the junction")).toHaveClass("bad");
    const strip = page.locator(`#stop-strip-${arm.side}`);
    await chooseCell(page, strip.locator('[role="option"].stop-cell:not(.gap)'));
    await strip.focus();
    const to = arm.origin ? 20 : Math.floor(arm.length - STOP_M - 20);
    await moveStop(page, strip, near, to);
    await kept(page, to);
    await expect(checkRow(page, "Stops clear of the junction")).toHaveClass("ok");

    await page.goto("/" + arm.junction);
    await expect(page.locator("#drawing .stop-pad")).toHaveCount(1);
    await expect(page.locator("#drawing .stop-pad.stop-bad")).toHaveCount(0);
    await page.locator("#t-checks").click();
    await expect(checkRow(page, clear)).not.toHaveClass(/bad/);
    await expect(checkRow(page, lanes)).not.toHaveClass(/bad/);
  });

  test("a bus stopped in a lane that only turns fails, and passes when the lane goes straight on", async ({ page }) => {
    test.setTimeout(120_000);
    const arm = await nearSideArm(page);
    await placeStop(page, arm, 20);
    await kept(page, arm.origin ? 20 : Math.floor(arm.length - STOP_M - 20));

    await page.goto("/" + arm.junction);
    await expect(page.locator("#drawing .stop-pad")).toHaveCount(1);
    await page.locator("#t-checks").click();
    await expect(checkRow(page, lanes)).not.toHaveClass(/bad/);

    // The curb lane is the last: it turns left only, then goes straight on again.
    await page.locator("#wrap").focus();
    await page.keyboard.press("ArrowRight");
    const curb = page.locator("#inspector .lane-row").last();
    await expect(curb.locator("button.dest")).toHaveCount(2);
    const [turn, ahead] = [
      curb.getByRole("button", { name: /, left$/ }),
      curb.getByRole("button", { name: /, straight on$/ }),
    ];
    await turn.click();
    await expect(turn).toHaveAttribute("aria-pressed", "true");
    await ahead.click();
    await expect(ahead).toHaveAttribute("aria-pressed", "false");
    await expect(checkRow(page, lanes)).toHaveClass(/bad/);
    await expect(checkRow(page, lanes)).toContainText("only turns left");

    await ahead.click();
    await expect(ahead).toHaveAttribute("aria-pressed", "true");
    await turn.click();
    await expect(turn).toHaveAttribute("aria-pressed", "false");
    await expect(checkRow(page, lanes)).not.toHaveClass(/bad/);
  });
});

// ---- curbside uses on an arm ---------------------------------------------------------------------------------

test.describe("a street's curbside use on the arm that meets it", () => {
  const PARKING = "0";
  const USE_M = 6;
  const label = "Curbside clear of crossings";

  /** Finds a junction whose first street is measured from the junction itself (so a use placed at the street's
   *  origin stands at the junction's centre) and has a curbside strip. Leaves the page on the street. */
  const originArm = async (page: Page) => {
    await page.goto("/map.html");
    for (const junction of (await placesOnMap(page)).junctions) {
      await page.goto("/" + junction);
      await expect(page.locator("#drawing")).toBeVisible();
      await page.locator("#wrap").focus();
      await page.keyboard.press("ArrowRight");
      const link = page.locator('#inspector a.btn[href^="street.html?street="]');
      await expect(link).toBeVisible();
      await link.click();
      await expect(page.locator("#plan svg")).toBeVisible();
      if (
        (await anchoredJunction(page)) === junctionNumber(junction) &&
        (await streetLength(page)) >= 50 &&
        (await page.locator(".curb-strip").count()) > 0
      ) {
        return { junction, street: page.url() };
      }
    }
    throw new Error("no junction has a first street measured from it with a curbside lane");
  };

  const kept = (page: Page, fromM: number) =>
    expect
      .poll(() =>
        page.evaluate(
          (m) => (localStorage.getItem("cityloom-edits@first") ?? "").includes(`"from_mm":${m * 1000}`),
          fromM,
        ),
      )
      .toBe(true);

  const checkRow = (page: Page) => page.locator("#checks li").filter({ hasText: label });

  test("parking at the centre fails the check, and drawn 30 m out it passes", async ({ page }) => {
    test.setTimeout(120_000);
    const arm = await originArm(page);

    await page.goto("/" + arm.junction);
    await expect(page.locator("#drawing")).toBeVisible();
    // A use lies in its lane in its own kind's surface; the arm's own parking is drawn too, so count what there is.
    const parking = page.locator("#drawing .iso-flat.k-parking");
    const base = await parking.count();

    // A parking use at the street's origin: it stands on the crossing, which the junction says.
    await page.goto(arm.street);
    await expect(page.locator("#plan svg")).toBeVisible();
    const strip = page.locator(".curb-strip").first();
    const cells = strip.locator('[role="option"]');
    await chooseCell(page, cells.nth(0));
    await page.locator("#curb-use").selectOption(PARKING);
    await page.locator("#curb-length").fill(String(USE_M));
    await page.locator("#curb-add").click();
    await expect(cells).toHaveCount(2);
    await kept(page, 0);

    await page.goto("/" + arm.junction);
    await expect(page.locator("#drawing")).toBeVisible();
    await expect(parking).toHaveCount(base); // it stands on the crossing: nothing of it is drawn
    await page.locator("#t-checks").click();
    await expect(checkRow(page)).toHaveClass("bad");

    // Moved 30 m out, it is drawn on the arm and clear.
    await page.goto(arm.street);
    await expect(page.locator("#plan svg")).toBeVisible();
    await chooseCell(page, cells.nth(0));
    await strip.focus();
    for (let i = 0; i < 3; i++) await page.keyboard.press("Shift+Alt+ArrowRight");
    await kept(page, 30);

    await page.goto("/" + arm.junction);
    await expect(page.locator("#drawing")).toBeVisible();
    await expect(parking).toHaveCount(base + 1);
    await page.locator("#t-checks").click();
    await expect(checkRow(page)).not.toHaveClass(/bad/);
    await page.locator("#wrap").focus();
    await page.keyboard.press("ArrowRight");
    await expect(live(page)).toContainText(/Parking .*30\.0 m from the centre/);
  });
});

// The drawing is pressed to select (#140): each part the keys step through has a shape that says what a
// press on it selects. A press goes where the pointer lands on screen, so the point is found by asking the page what
// is on top at points of the shape, and then pressed with the mouse.
async function pressOn(page: Page, selector: string) {
  // Some shapes of a kind are hidden or thin (a sidewalk far behind another): the first one with a visible point is pressed.
  const at = await page.locator(selector).evaluateAll((els) => {
    const steps = Array.from({ length: 17 }, (_, i) => (i + 0.5) / 17);
    for (const el of els) {
      el.scrollIntoView({ block: "center", inline: "center" });
      const box = el.getBoundingClientRect();
      for (const fx of steps) {
        for (const fy of steps) {
          const [x, y] = [box.left + box.width * fx, box.top + box.height * fy];
          if (document.elementFromPoint(x, y)?.closest("[data-role]") === el) return { x, y };
        }
      }
    }
    return null;
  });
  expect(at, `a point that lands on ${selector}`).not.toBeNull();
  await page.mouse.click(at!.x, at!.y);
}

test.describe("a part of the junction is pressed to select it", () => {
  test.beforeEach(async ({ page }) => {
    await openJunction(page);
    await expect(page.locator("#drawing .iso-junction")).toHaveCount(1);
  });

  test("a street, a lane, a crossing and a corner, each outlined once selected and named as the keys name them", async ({
    page,
  }) => {
    const outlined = page.locator("#drawing .iso-sel");
    await expect(outlined).toHaveCount(0);
    await expect(page.locator("#inspector .insp-empty")).toBeVisible();

    await pressOn(page, '#drawing [data-role="arm"]');
    await expect(live(page)).toHaveText(/^.+ \(.+\), \d+ degrees$/);
    await expect(outlined).toHaveCount(1);
    await expect(page.locator("#inspector .insp-empty")).toHaveCount(0);

    await pressOn(page, '#drawing .lane-hit[data-lane="0"]');
    await expect(live(page)).toHaveText(/^Lane 1 of \d+, /);
    await expect(outlined).toHaveCount(1);
    await expect(page.locator("#drawing .lane-hit.on")).toHaveCount(1);

    await pressOn(page, '#drawing [data-role="crossing"]');
    await expect(live(page)).toHaveText(/^(Crossing on|Continuous sidewalk across) /);
    await expect(outlined).toHaveCount(1);
    await expect(page.locator("#drawing .lane-hit.on")).toHaveCount(0);

    await pressOn(page, '#drawing [data-role="corner"]');
    await expect(live(page)).toHaveText(/^(Protected corner|Corner) after /);
    await expect(outlined).toHaveCount(1);

    // The outline is two tones, the casing under the line, and the pointer goes through it.
    const casing = page.locator("#drawing .iso-sel-casing");
    await expect(casing).toHaveCount(1);
    expect(await casing.evaluate((el) => getComputedStyle(el).pointerEvents)).toBe("none");

    // The keyboard goes on from what was pressed.
    const said = await live(page).innerText();
    await page.keyboard.press("ArrowRight");
    await expect(live(page)).not.toHaveText(said);
    await expect(outlined).toHaveCount(1);

    // A press on bare ground clears the selection.
    const drawing = (await page.locator("#drawing").boundingBox())!;
    await page.mouse.click(drawing.x + 3, drawing.y + 3);
    await expect(outlined).toHaveCount(0);
    await expect(page.locator("#inspector .insp-empty")).toBeVisible();
  });

  test("what is pressed asks for a tap, and what is only looked at lets the press through", async ({ page }) => {
    const style = (selector: string, property: "touchAction" | "pointerEvents" | "cursor") =>
      page
        .locator(selector)
        .first()
        .evaluate((el, p) => getComputedStyle(el)[p], property);
    expect(await style('#drawing [data-role="arm"]', "touchAction")).toBe("manipulation");
    expect(await style('#drawing [data-role="arm"]', "cursor")).toBe("pointer");
    for (const looked of ["#drawing .iso-zebra", "#drawing .iso-name", "#drawing .iso-post", "#drawing .hatch"])
      expect(await style(looked, "pointerEvents"), looked).toBe("none");
  });

  // The plan's grips turned a street, sized a corner and set a crossing back; the drawing has none, so each is a field of
  // the inspector with steppers, reached by pressing the part (#140).
  test("a street is turned, a corner sized and a crossing set back from the inspector", async ({ page }) => {
    const field = (id: string) => page.locator(`#inspector input[aria-labelledby="${id}"]`);
    const picture = () => page.locator("#drawing").innerHTML();
    const undo = page.locator("#undo");
    await expect(undo).toBeDisabled();

    // A street turns only where it keeps clear of its neighbours: one way or the other.
    await pressOn(page, '#drawing [data-role="arm"]');
    await page.locator("#jn-fold-position summary").click();
    const bearing = field("i-h-bearing");
    const was = await bearing.inputValue();
    const before = await picture();
    await page.getByRole("button", { name: /^Turn clockwise by/ }).click();
    if ((await bearing.inputValue()) === was)
      await page.getByRole("button", { name: /^Turn anticlockwise by/ }).click();
    await expect(bearing).not.toHaveValue(was);
    await expect.poll(picture).not.toBe(before);
    await expect(undo).toBeEnabled();

    // A corner's curb radius, by its stepper and by typing.
    await pressOn(page, '#drawing [data-role="corner"]');
    const radius = field("i-h-corner");
    const tight = await radius.inputValue();
    await page.getByRole("button", { name: /^Wider by/ }).click();
    await expect(radius).not.toHaveValue(tight);
    await radius.fill("5");
    await radius.press("Tab");
    await expect(radius).toHaveValue("5.0");
    await expect.poll(picture).not.toBe(before);

    // How far a crossing stands back, by its stepper and by typing.
    await pressOn(page, '#drawing [data-role="crossing"]');
    const setback = field("i-h-setback");
    const near = await setback.inputValue();
    const crossing = await picture();
    await page.getByRole("button", { name: /^Farther by/ }).click();
    await expect(setback).not.toHaveValue(near);
    await expect.poll(picture).not.toBe(crossing);
    await setback.fill("4");
    await setback.press("Tab");
    await expect(setback).toHaveValue("4.0");

    // Each of the edits is one step to undo.
    await page.keyboard.press("Control+z");
    await expect(setback).not.toHaveValue("4.0");
  });

  test("the lanes carry their arrows, the crossings their lengths, and the selected street shows its turns", async ({
    page,
  }) => {
    const iso = page.locator("#drawing .iso-junction");
    await expect(iso.locator("g.lane-arrow:not(.out)").first()).toBeVisible();
    await expect(iso.locator("g.lane-arrow.out").first()).toBeVisible();
    await expect(iso.locator("text.t-dim").first()).toBeVisible();
    // Every mark lies on a casing, and takes no press.
    await expect(iso.locator(".iso-casing").first()).toBeAttached();
    expect(
      await iso
        .locator("g.lane-arrow path")
        .first()
        .evaluate((el) => getComputedStyle(el).pointerEvents),
    ).toBe("none");

    await expect(iso.locator("path.mv")).toHaveCount(0);
    // A lane of a street that traffic enters by: the street's turns are drawn.
    await pressOn(page, '#drawing .lane-hit[data-lane="0"]');
    await expect(iso.locator("path.mv").first()).toBeVisible();
    // The turns it may not make are dashed and crossed out.
    const turns = await iso.locator("path.mv").count();
    const banned = await iso.locator("path.mv.no").count();
    expect(turns).toBeGreaterThanOrEqual(2);
    expect(banned).toBeLessThan(turns);
    await page.keyboard.press("Escape");
    await expect(iso.locator("path.mv")).toHaveCount(0);
  });

  test("a roundabout's ring has its arrows and its bus lane says so", async ({ page }) => {
    const before = await page.locator("#drawing .iso-junction g.lane-arrow").count();
    await page.locator("#inspector select").first().selectOption({ label: "Roundabout" });
    await page.getByLabel("Bus lane through the middle").selectOption({ index: 1 });
    await expect(page.locator("#drawing .iso-junction text", { hasText: "Bus only" })).toBeVisible();
    // The ring's arrows are added to the lanes'.
    expect(await page.locator("#drawing .iso-junction g.lane-arrow").count()).toBeGreaterThan(before - 1);
  });

  test("a roundabout's cycle track and bus lane are pressed too", async ({ page }) => {
    await page.locator("#inspector select").first().selectOption({ label: "Roundabout" });
    await page.getByRole("checkbox", { name: /Track around the outside/ }).click();
    await page.getByLabel("Bus lane through the middle").selectOption({ index: 1 });
    await expect(page.locator('#drawing [data-role="bus"]').first()).toBeAttached();
    const outlined = page.locator("#drawing .iso-sel");

    await pressOn(page, '#drawing [data-role="cycle"]');
    await expect(live(page)).toHaveText(/^Cycle track, /);
    await expect(outlined).toHaveCount(2);

    await pressOn(page, '#drawing [data-role="bus"]');
    await expect(live(page)).toHaveText("Bus lane across the middle");
    await expect(outlined).toHaveCount(1);
  });
});

test("a turbo roundabout's cycle track is pressed", async ({ page }) => {
  await basicTurbo(page);
  await page.getByRole("checkbox", { name: /Track around the outside/ }).click();
  await pressOn(page, '#drawing [data-role="cycle"]');
  await expect(live(page)).toHaveText(/^Cycle track, /);
  await expect(page.locator("#drawing .iso-sel")).toHaveCount(2);
});

// ---- the roundabout and the turbo layouts, checked in 2.5D (#140) -------------------------------------------------------
//
// The checks of them (the painted divider, the layouts, the cycle track) are made on the drawing's shapes:
// the divider is paint in quads (`.iso-paint.white`), the ring a travel surface, its arrows `g.lane-arrow`.

test.describe("the roundabout and the turbo layouts in 2.5D", () => {
  const paint = (page: Page) => page.locator("#drawing .iso-junction .iso-paint.white");
  const label = /Basic turbo roundabout, \w+ size\.$/;

  test.beforeEach(async ({ page }) => {
    await basicTurbo(page);
    await expect(page.locator("#drawing .iso-junction")).toHaveCount(1);
  });

  test("a turbo is drawn with its painted dividers and its name, and undo takes them away", async ({ page }) => {
    await expect(paint(page).first()).toBeAttached();
    // A double line: two lines of quads, so an even number.
    expect((await paint(page).count()) % 2).toBe(0);
    await expect(page.locator("#drawing")).toHaveAttribute("aria-label", label);
    await expect(page.getByRole("radio", { name: "Basic", exact: true })).toHaveAttribute("aria-checked", "true");
    // The ring is a travel surface with the island standing in it.
    await expect(page.locator("#drawing .iso-junction .iso-flat.k-travel").first()).toBeAttached();
    await expect(page.locator("#drawing .iso-junction .iso-top.k-median").first()).toBeAttached();
    // Its streets' lanes have arrows and so has the ring.
    await expect(page.locator("#drawing .iso-junction g.lane-arrow:not(.out)").first()).toBeAttached();
    await page.locator("#undo").click();
    await expect(paint(page)).toHaveCount(0);
    await expect(page.locator("#drawing")).not.toHaveAttribute("aria-label", label);
  });

  test("each layout the streets allow draws, is named in the label and changes the dividers", async ({ page }) => {
    const markups = new Set<string>();
    let drawn = 0;
    for (const [name, label] of [
      ["Basic", /Basic turbo roundabout/],
      ["Egg", /Egg turbo roundabout/],
      ["Knee", /Knee turbo roundabout/],
      ["Spiral", /Spiral turbo roundabout/],
      ["Rotor", /Rotor turbo roundabout/],
    ] as const) {
      const radio = page.getByRole("radio", { name, exact: true });
      if (!(await radio.isVisible()) || (await radio.getAttribute("aria-disabled")) === "true") continue;
      await radio.click();
      await expect(radio).toHaveAttribute("aria-checked", "true");
      await expect(page.locator("#drawing")).toHaveAttribute("aria-label", label);
      await expect(paint(page).first()).toBeAttached();
      const markup = await page.locator("#drawing").innerHTML();
      expect(markup).not.toMatch(/NaN|inf\b/);
      markups.add(markup);
      drawn++;
    }
    expect(drawn).toBeGreaterThanOrEqual(2);
    expect(markups.size, "each layout is a different picture").toBe(drawn);
  });

  test("the size of the turbo redraws the ring", async ({ page }) => {
    const before = await page.locator("#drawing").innerHTML();
    const larger = page.getByRole("button", { name: "Next larger size" });
    const smaller = page.getByRole("button", { name: "Next smaller size" });
    await ((await larger.isEnabled()) ? larger : smaller).click();
    await expect.poll(() => page.locator("#drawing").innerHTML()).not.toBe(before);
    await expect(paint(page).first()).toBeAttached();
  });

  test("the cycle track is a band round the ring that is drawn, widened and taken away", async ({ page }) => {
    const track = page.locator("#drawing .iso-junction .iso-flat.k-bike");
    const before = await track.count();
    await page.getByRole("checkbox", { name: /Track around the outside/ }).click();
    await expect(track).toHaveCount(before + 1);
    const picture = await page.locator("#drawing").innerHTML();
    const width = page.locator('#inspector input[aria-labelledby="i-h-cycle-width"]');
    await width.fill("3");
    await width.press("Tab");
    await expect(width).toHaveValue("3.0");
    await expect.poll(() => page.locator("#drawing").innerHTML()).not.toBe(picture);
    await page.getByRole("checkbox", { name: /Track around the outside/ }).click();
    await expect(track).toHaveCount(before);
  });
});

test.describe("the junction's transit (CLM-143)", () => {
  test.beforeEach(async ({ page }) => {
    await page.route("**/api/transit", (route) => route.fulfill({ json: EDITOR_TRANSIT_ANSWER }));
    await openPlaceAt(page, "junction", TRANSIT_PLACES.junction);
    await expect(page.locator("#drawing")).toBeVisible();
  });

  test("lists each turn of the route with its buses per hour", async ({ page }) => {
    const table = page.getByRole("table", { name: /^Buses per hour arriving by .*Saint-Laurent/ });
    await expect(table).toBeVisible();
    for (const turn of ["Straight on", "Right"]) {
      const row = table.getByRole("row", { name: new RegExp(`^24 .*${turn}`) });
      // the turn and the street left by are under the route; the cells are the six periods
      await expect(row.getByRole("cell").first()).toHaveText("20.0");
    }
    await expect(page.locator("#inspector")).toContainText("Test Transit, data fetched");
  });

  for (const width of [1440, 375]) {
    test(`shows the weekday morning figure without scrolling the table, ${width} px wide`, async ({ page }) => {
      await page.setViewportSize({ width, height: 900 });
      await expectFirstFiguresInView(page.locator(".transit-tables .data-table"));
    });
  }

  for (const scheme of ["light", "dark"] as const) {
    test(`its bus routes have no axe violations in ${scheme}`, async ({ page }) => {
      await page.emulateMedia({ colorScheme: scheme });
      await expect(page.locator(".insp-sec:has(#i-h-timetable)")).toBeVisible();
      const found = await new AxeBuilder({ page })
        .include(".insp-sec:has(#i-h-timetable)")
        .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"])
        .analyze();
      expect(found.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`)).toEqual([]);
    });
  }

  test("signal priority starts from the timetable's figure, and a button takes it back", async ({ page }) => {
    // the street the bus arrives by, from the list's own caption
    const caption = page.locator("table", { hasText: "Buses per hour arriving by" }).first();
    await expect(caption).toBeVisible();
    const uid = (await page.locator('[id^="jn-routes-arm-"]').first().getAttribute("id"))!.match(/\d+/)![0];
    await page.locator(`#jn-go-${uid}`).click();
    await page.locator("#jn-fold-transit summary").click();
    await page.getByRole("checkbox", { name: "Bus lane along the way in" }).click();
    await page.locator("#jn-path-up-0").click();
    await openPlan(page);
    await page.locator(`#transit-mode-${uid}-early-green`).check();

    const rate = page.locator(`#transit-rate-${uid}`);
    const note = page.locator(`#transit-timetable-${uid}`);
    const use = page.locator(`#transit-use-timetable-${uid}`);
    await expect(rate).toHaveValue("20");
    await expect(note).toContainText("This is the timetable’s figure");
    await expect(use).toHaveCount(0);

    await rate.fill("30");
    await rate.press("Enter");
    await expect(note).toContainText("The timetable says 20 buses an hour");
    await use.click();
    await expect(rate).toHaveValue("20");
    await expect(rate).toBeFocused();
    await expect(use).toHaveCount(0);
  });
});
