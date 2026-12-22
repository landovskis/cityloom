# Instructions

- Following Playwright test failed.
- Explain why, be concise, respect Playwright best practices.
- Provide a snippet of code with the fix, if possible.

# Test info

- Name: junction.spec.ts >> the junction editor on a junction of the city >> a level's button gives the focus to the path's current step, but not once the person has moved on to another control
- Location: tests/junction.spec.ts:42:3

# Error details

```
Error: expect(locator).toBeFocused() failed

Locator:  locator('#wrap')
Expected: focused
Received: inactive
Timeout:  5000ms

Call log:
  - Expect "toBeFocused" locator('#wrap') with timeout 5000ms
  - waiting for locator('#wrap')
    14 × locator resolved to <div id="wrap" class="wrap" tabindex="0" role="group" aria-describedby="keys" aria-label="Junction editor">…</div>
       - unexpected value "inactive"

```

```yaml
- group "Junction editor":
  - img "2.5D view of the junction. 4 streets.": Avenue Laurier Est Boulevard Saint-Laurent Avenue Laurier Ouest Boulevard Saint-Laurent 12.0 9.0 7.6 6.0
  - button "Previous part"
  - button "Next part"
```

# Test source

```ts
  1   | import {
  2   |   addFromMenu,
  3   |   chooseCell,
  4   |   expect,
  5   |   live,
  6   |   openJunction,
  7   |   openSignalFolds,
  8   |   openStreet,
  9   |   pickRunAt,
  10  |   pickToEnd,
  11  |   placesOnMap,
  12  |   planBoundaries,
  13  |   streetLength,
  14  |   test,
  15  |   tileFrom,
  16  |   transform,
  17  |   TURBO_TILE,
  18  | } from "./fixtures";
  19  | 
  20  | import type { Locator, Page } from "@playwright/test";
  21  | 
  22  | const turns = (page: Page) => page.locator("#turns button.turn");
  23  | 
  24  | // The editor is reached from the map: a junction of the Plateau, the first the map lists.
  25  | test.describe("the junction editor on a junction of the city", () => {
  26  |   test.beforeEach(async ({ page }) => {
  27  |     await openJunction(page);
  28  |     await expect(page.locator("#drawing")).toBeVisible();
  29  |   });
  30  | 
  31  |   test("is named for the junction, links back to the map, and has no streets to add or pages to go to", async ({
  32  |     page,
  33  |   }) => {
  34  |     const name = (await page.locator("#street-name").innerText()).trim();
  35  |     expect(name).not.toBe("");
  36  |     await expect(page.locator("a.back")).toHaveAttribute("href", "map.html?project=first");
  37  |     await expect(page).toHaveTitle(`${name} · CityLoom`);
  38  |     await expect(page.locator(".lower")).toHaveCount(0);
  39  |     await expect(page.locator('.site-nav a[href="street.html"]')).toHaveCount(0);
  40  |   });
  41  | 
  42  |   test("a level's button gives the focus to the path's current step, but not once the person has moved on to another control", async ({
  43  |     page,
  44  |   }) => {
  45  |     // the plan's button is pressed and the drawing taken before the next frame, when the step would take the focus
  46  |     await page.evaluate(async () => {
  47  |       document.getElementById("jn-go-plan")!.click();
  48  |       document.getElementById("wrap")!.focus();
  49  |       await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
  50  |     });
  51  |     await expect(page.locator("#signal-plan-state")).toBeVisible();
> 52  |     await expect(page.locator("#wrap")).toBeFocused();
      |                                         ^ Error: expect(locator).toBeFocused() failed
  53  |     // left where the press put it, the focus goes to the step
  54  |     await page.locator("#jn-path-up-0").click();
  55  |     await expect(page.locator("#jn-path-current")).toBeFocused();
  56  |   });
  57  | 
  58  |   test("a raised table is switched on from the details and drawn with its ramps", async ({ page }) => {
  59  |     await expect(page.locator("#drawing .iso-ramp")).toHaveCount(0);
  60  |     await page.getByRole("checkbox", { name: "Raise the whole junction to sidewalk height" }).check();
  61  |     await expect(page.locator("#drawing .iso-ramp.k-travel").first()).toBeVisible();
  62  |   });
  63  | 
  64  |   test("a street's crossing is made a continuous sidewalk from its details and drawn with ramps", async ({ page }) => {
  65  |     await page.locator("#wrap").focus();
  66  |     await page.keyboard.press("ArrowRight");
  67  |     await expect(page.locator("#drawing .iso-ramp.k-sidewalk")).toHaveCount(0);
  68  |     // the crossing is a step further in from the street's details
  69  |     await page.locator("#i-cross-go").click();
  70  |     await expect(page.locator("#jn-path-current")).toHaveText("Crossing");
  71  |     await page.getByRole("checkbox", { name: "Sidewalk runs on across the street" }).check();
  72  |     await expect(page.locator("#drawing .iso-ramp.k-sidewalk").first()).toBeVisible();
  73  |   });
  74  | 
  75  |   test("a street with a bike lane is given a bike box from its details and it is drawn", async ({ page }) => {
  76  |     await page.locator("#wrap").focus();
  77  |     // The box is a bike-coloured surface across the lanes, laid with the street's own pieces.
  78  |     const bikeSurfaces = page.locator("#drawing .iso-flat.k-bike");
  79  |     const before = await bikeSurfaces.count();
  80  |     const box = page
  81  |       .locator("#inspector")
  82  |       .getByRole("checkbox", { name: /^(Waiting box for cyclists ahead of the cars|Bike box \()/ });
  83  |     // Each street takes three presses (the street, its crossing, the corner): find the first with a bike lane to reach a box from.
  84  |     await page.keyboard.press("ArrowRight");
  85  |     for (let i = 0; i < 16 && !(await box.isEnabled({ timeout: 500 }).catch(() => false)); i++)
  86  |       await page.keyboard.press("ArrowRight");
  87  |     await box.check();
  88  |     await expect(bikeSurfaces).toHaveCount(before + 1);
  89  |   });
  90  | 
  91  |   test("a corner can be protected from its details, or says why it cannot", async ({ page }) => {
  92  |     await page.locator("#wrap").focus();
  93  |     const protect = page
  94  |       .locator("#inspector")
  95  |       .getByRole("checkbox", { name: /^(Bike track round a corner island|Protected corner \()/ });
  96  |     // The panel of a corner has the switch: arrow through the streets, crossings and corners until one shows.
  97  |     for (let i = 0; i < 16 && !(await protect.isVisible().catch(() => false)); i++)
  98  |       await page.keyboard.press("ArrowRight");
  99  |     await expect(protect).toBeVisible();
  100 |     if (await protect.isEnabled()) {
  101 |       await protect.check();
  102 |       // The bike track round the corner is laid on it, and its island stands, both pressed as the corner.
  103 |       await expect(page.locator('#drawing .iso-flat.k-bike[data-role="corner"]').first()).toBeAttached();
  104 |       await expect(page.locator('#drawing .iso-solid[data-role="corner"]')).not.toHaveCount(0);
  105 |     } else {
  106 |       await expect(protect).toHaveAccessibleName(/^Protected corner \(/);
  107 |     }
  108 |   });
  109 | 
  110 |   test("starts as the city lays it out and says how many streets meet and whether it works", async ({ page }) => {
  111 |     await expect(page.locator("#arm-count")).toHaveText(/^[3-5] streets$/);
  112 |     await expect(page.locator("#fit")).toContainText(/^[3-5] streets, /);
  113 |     await expect(page.locator("#drawing")).toHaveAttribute("aria-label", /^2\.5D view of the junction\. [3-5] streets/);
  114 |     await expect(page.locator("#undo")).toBeDisabled();
  115 |     await expect(page.locator("#redo")).toBeDisabled();
  116 |     await expect(page.locator("#reset")).toBeDisabled();
  117 |   });
  118 | 
  119 |   test("the control is changed from the details, announced, and can be undone and redone", async ({ page }) => {
  120 |     const before = await page.locator("#fit").innerText();
  121 |     await page.locator("#inspector select").first().selectOption({ label: "Roundabout" });
  122 |     await expect(page.locator("#fit")).toHaveText(/roundabout/i);
  123 |     await expect(live(page)).toContainText("roundabout");
  124 |     await expect(page.locator("#undo")).toBeEnabled();
  125 |     await expect(page.locator("#reset")).toBeEnabled();
  126 |     await page.locator("#undo").click();
  127 |     await expect(live(page)).toHaveText("Undone.");
  128 |     await expect(page.locator("#fit")).toHaveText(before);
  129 |     await expect(page.locator("#redo")).toBeEnabled();
  130 |     await page.locator("#redo").click();
  131 |     await expect(page.locator("#fit")).toHaveText(/roundabout/i);
  132 |   });
  133 | 
  134 |   test("start over puts the junction back as it is today and leaves nothing to undo", async ({ page }) => {
  135 |     const before = await page.locator("#fit").innerText();
  136 |     await page.locator("#inspector select").first().selectOption({ label: "Roundabout" });
  137 |     await page.locator("#reset").click();
  138 |     await expect(live(page)).toHaveText("Started over from the junction as it is today.");
  139 |     await expect(page.locator("#fit")).toHaveText(before);
  140 |     await expect(page.locator("#reset")).toBeDisabled();
  141 |     await expect(page.locator("#undo")).toBeDisabled();
  142 |   });
  143 | 
  144 |   test("a turn is banned and allowed again from the table, and Ctrl+Z undoes it", async ({ page }) => {
  145 |     await page.locator("#t-space").click();
  146 |     const turn = turns(page).first();
  147 |     await expect(turn).toHaveClass(/\bon\b/);
  148 |     await turn.click();
  149 |     await expect(turn).not.toHaveClass(/\bon\b/);
  150 |     await expect(live(page)).not.toBeEmpty();
  151 |     await page.keyboard.press("Control+z");
  152 |     await expect(turn).toHaveClass(/\bon\b/);
```