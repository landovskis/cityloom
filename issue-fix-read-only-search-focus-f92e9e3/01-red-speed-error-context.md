# Instructions

- Following Playwright test failed.
- Explain why, be concise, respect Playwright best practices.
- Provide a snippet of code with the fix, if possible.

# Test info

- Name: speed.spec.ts >> the details panel's path >> a step gives the focus to the level shown, but not once the person has moved on to another control
- Location: tests/speed.spec.ts:147:3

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
    14 × locator resolved to <div id="wrap" tabindex="0" role="group" aria-describedby="keys" class="wrap views iso-view" aria-label="Street editor, 2.5D view">…</div>
       - unexpected value "inactive"

```

```yaml
- group "Street editor, 2.5D view":
  - img "Avenue Laurier Ouest in 2.5D, along a 40 m stretch. 8 segments."
```

# Test source

```ts
  61  |     await openStreetWithSpeed(page, "40");
  62  |     await speed(page).selectOption("30");
  63  |     await expect(speed(page)).toHaveValue("30");
  64  |     await page.locator("#undo").click();
  65  |     await expect(speed(page)).toHaveValue("40");
  66  |     await page.locator("#redo").click();
  67  |     await expect(speed(page)).toHaveValue("30");
  68  |     await page.locator("#undo").click();
  69  |     await expect(speed(page)).toHaveValue("40");
  70  |     await page.locator("#redo").click();
  71  |     await expect(speed(page)).toHaveValue("30");
  72  |     await page.locator("#reset").click();
  73  |     await expect(speed(page)).toHaveValue("40");
  74  |   });
  75  | 
  76  |   test("a chosen speed is kept across a reload", async ({ page }) => {
  77  |     await openStreetWithSpeed(page, "40");
  78  |     await speed(page).selectOption("30");
  79  |     await expect(speed(page)).toHaveValue("30");
  80  |     await page.reload();
  81  |     // Nothing is chosen after a reload, so the panel shows the street again.
  82  |     await expect(speed(page)).toBeVisible();
  83  |     await expect(speed(page)).toHaveValue("30");
  84  |   });
  85  | 
  86  |   test("Not set is kept across a reload", async ({ page }) => {
  87  |     await openStreetWithSpeed(page, "30");
  88  |     await speed(page).selectOption("");
  89  |     await expect(speed(page)).toHaveValue("");
  90  |     await page.reload();
  91  |     await expect(speed(page)).toHaveValue("");
  92  |   });
  93  | 
  94  |   test("a street OpenStreetMap gives no speed shows Not set", async ({ page }) => {
  95  |     await openStreetWithSpeed(page, "");
  96  |     await expect(speed(page)).toHaveValue("");
  97  |     await expect(page.locator("#drawing .iso-top").first()).toBeVisible();
  98  |   });
  99  | 
  100 |   test("the control keeps the focus after a change", async ({ page }) => {
  101 |     await openStreetWithSpeed(page, "40");
  102 |     await expect(speed(page)).toBeVisible();
  103 |     await speed(page).focus();
  104 |     await speed(page).selectOption("20");
  105 |     await expect(speed(page)).toHaveValue("20");
  106 |     await expect(speed(page)).toBeFocused();
  107 |   });
  108 | });
  109 | 
  110 | test.describe("the details panel's path", () => {
  111 |   const path = (page: Page) => page.locator(".panel-path");
  112 |   const step = (page: Page, level: string) => path(page).locator(`.path-step[data-level="${level}"]`);
  113 |   const here = (page: Page) => path(page).locator('[aria-current="location"]');
  114 | 
  115 |   test("with nothing chosen it shows the street, which holds the speed limit", async ({ page }) => {
  116 |     await page.goto("/map.html");
  117 |     await page.goto("/" + (await placesOnMap(page)).streets[0]);
  118 |     await expect(here(page)).toHaveText("Street");
  119 |     await expect(path(page).locator("button")).toHaveCount(0);
  120 |     await expect(page.locator("#p-street")).toBeVisible();
  121 |     await expect(speed(page)).toBeVisible();
  122 |     await expect(page.locator("#p-piece")).toBeHidden();
  123 |   });
  124 | 
  125 |   test("a pressed piece shows under the street, and the path's step goes back up with the piece still chosen", async ({
  126 |     page,
  127 |   }) => {
  128 |     await page.goto("/map.html");
  129 |     await page.goto("/" + (await placesOnMap(page)).streets[0]);
  130 |     const first = page.locator("#piece-list [role=option]").first();
  131 |     await first.click();
  132 |     await expect(page.locator("#p-piece")).toBeVisible();
  133 |     await expect(page.locator("#p-street")).toBeHidden();
  134 |     await expect(path(page).locator("li")).toHaveCount(2);
  135 |     await expect(path(page).locator(".path-step")).toHaveCount(1);
  136 | 
  137 |     await step(page, "street").click();
  138 |     await expect(speed(page)).toBeVisible();
  139 |     await expect(here(page)).toHaveText("Street");
  140 |     await expect(here(page)).toBeFocused();
  141 |     await expect(first).toHaveAttribute("aria-selected", "true");
  142 | 
  143 |     await first.click();
  144 |     await expect(page.locator("#p-piece")).toBeVisible();
  145 |   });
  146 | 
  147 |   test("a step gives the focus to the level shown, but not once the person has moved on to another control", async ({
  148 |     page,
  149 |   }) => {
  150 |     await page.goto("/map.html");
  151 |     await page.goto("/" + (await placesOnMap(page)).streets[0]);
  152 |     await page.locator("#piece-list [role=option]").first().click();
  153 |     await expect(page.locator("#p-piece")).toBeVisible();
  154 |     // the street's step is pressed and the drawing taken before the next frame, when the step would take the focus
  155 |     await page.evaluate(async () => {
  156 |       document.querySelector<HTMLElement>('.panel-path .path-step[data-level="street"]')!.click();
  157 |       document.getElementById("wrap")!.focus();
  158 |       await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
  159 |     });
  160 |     await expect(here(page)).toHaveText("Street");
> 161 |     await expect(page.locator("#wrap")).toBeFocused();
      |                                         ^ Error: expect(locator).toBeFocused() failed
  162 |   });
  163 | 
  164 |   test("a stretch of the curbside shows along the street, not under a zone", async ({ page }) => {
  165 |     await page.goto("/map.html");
  166 |     for (const href of (await placesOnMap(page)).streets) {
  167 |       await page.goto("/" + href);
  168 |       await expect(page.locator("#plan svg")).toBeVisible();
  169 |       if ((await page.locator("#curb-strip-right").count()) > 0) break;
  170 |     }
  171 |     await chooseCell(page, page.locator("#curb-right-0"));
  172 |     await expect(page.locator("#p-curb")).toBeVisible();
  173 |     await expect(page.locator("#curb-use")).toBeVisible();
  174 |     await expect(path(page).locator("li")).toHaveCount(2);
  175 |     await expect(here(page)).toHaveText("Free stretch");
  176 |   });
  177 | });
  178 | 
  179 | // A stretch has a speed limit of its own (#148): the select at the Street level sets the picked stretch's, and a stretch
  180 | // may follow the street's again.
  181 | test.describe("a stretch's speed limit", () => {
  182 |   test.describe.configure({ timeout: 120_000 });
  183 | 
  184 |   test("is set for the picked stretch only, the rest follows the street, and Undo takes it back", async ({ page }) => {
  185 |     await openAnchoredStreet(page, 30);
  186 |     const half = Math.floor((await streetLength(page)) / 2);
  187 |     await pickToEnd(page, half);
  188 |     await showStreetLevel(page);
  189 |     // One run: the street's own speed limit is the one shown, and there is no street to follow.
  190 |     await expect(speed(page).locator("option").first()).toHaveText("Not set");
  191 |     const street = await speed(page).inputValue();
  192 | 
  193 |     // Give the picked stretch a speed the street does not have: it becomes a run of its own.
  194 |     const chosen = street === "20" ? "30" : "20";
  195 |     await speed(page).selectOption(chosen);
  196 |     await expect(speed(page)).toHaveValue(chosen);
  197 |     await expect(planBoundaries(page)).toHaveCount(1);
  198 |     const own = await speed(page).locator("option").first().textContent();
  199 |     expect(own).toMatch(/^Same as the street: (\d+ km\/h|not set)$/);
  200 |     await pickRunAt(page, 1);
  201 |     await expect(speed(page)).toHaveValue("street");
  202 |     await pickRunAt(page, half + 1);
  203 |     await expect(speed(page)).toHaveValue(chosen);
  204 | 
  205 |     // Following the street again, the stretch is the same as the rest and joins it.
  206 |     await showStreetLevel(page);
  207 |     await speed(page).selectOption("street");
  208 |     await expect(planBoundaries(page)).toHaveCount(0);
  209 |     // One run again: the street's own speed limit is shown.
  210 |     await expect(speed(page)).toHaveValue(street);
  211 |     await page.locator("#undo").click();
  212 |     await expect(planBoundaries(page)).toHaveCount(1);
  213 |     await pickRunAt(page, half + 1);
  214 |     await showStreetLevel(page);
  215 |     await expect(speed(page)).toHaveValue(chosen);
  216 |     await page.locator("#undo").click();
  217 |     await expect(planBoundaries(page)).toHaveCount(0);
  218 |   });
  219 | });
  220 | 
```