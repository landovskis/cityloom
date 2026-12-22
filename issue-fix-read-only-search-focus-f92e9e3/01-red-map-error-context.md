# Instructions

- Following Playwright test failed.
- Explain why, be concise, respect Playwright best practices.
- Provide a snippet of code with the fix, if possible.

# Test info

- Name: map.spec.ts >> the city map >> a level's row gives the focus to the path's current step, but not once the person has moved on to another control
- Location: tests/map.spec.ts:249:3

# Error details

```
Error: expect(locator).toBeFocused() failed

Locator:  locator('#search')
Expected: focused
Received: inactive
Timeout:  5000ms

Call log:
  - Expect "toBeFocused" locator('#search') with timeout 5000ms
  - waiting for locator('#search')
    14 × locator resolved to <input name="q" id="search" type="search" role="combobox" enterkeyhint="go" autocomplete="off" spellcheck="false" aria-expanded="false" aria-autocomplete="list" aria-label="Search places" placeholder="Search places" aria-controls="search-results"/>
       - unexpected value "inactive"

```

```yaml
- combobox "Search places"
```

# Test source

```ts
  162 |     await expect(page.locator("#map-open-place")).toHaveText("Open in the junction editor");
  163 |     await expect(page.locator("#map-path-city")).toBeVisible();
  164 |     expect(page.url()).toBe(here);
  165 |     await page.mouse.click(spot.x, spot.y);
  166 |     await expect(page).toHaveURL(new RegExp(`intersection\\.html\\?junction=${spot.hot.slice(2)}&project=first$`));
  167 |   });
  168 | 
  169 |   test("just past a junction's press target the pointer is on the street, so a short street between two can be reached", async ({
  170 |     page,
  171 |   }) => {
  172 |     await mapStill(page);
  173 |     // a spot on a street a few pixels past where its junction's target ends, within a pointer's reach of it
  174 |     const spot = await page.evaluate(() => {
  175 |       const map = (window as any).cityloomMap;
  176 |       const r = map.getCanvas().getBoundingClientRect();
  177 |       const at = (layer: string, x: number, y: number, reach = 0) =>
  178 |         map
  179 |           .queryRenderedFeatures(
  180 |             [
  181 |               [x - reach, y - reach],
  182 |               [x + reach, y + reach],
  183 |             ],
  184 |             { layers: [layer] },
  185 |           )
  186 |           .map((f: any) => f.properties.hot);
  187 |       // the junction is pressed on its target and on its ground where that is a shape
  188 |       const junction = (px: number, py: number) => [
  189 |         ...at("places-junction-hit", px, py),
  190 |         ...at("places-ground", px, py),
  191 |       ];
  192 |       for (const j of map.queryRenderedFeatures({ layers: ["places-junction-hit"] })) {
  193 |         const c = map.project(j.geometry.coordinates);
  194 |         for (const s of map.queryRenderedFeatures({ layers: ["places-street"] })) {
  195 |           if (s.geometry.type !== "LineString") continue;
  196 |           const cs = s.geometry.coordinates.map((q: number[]) => map.project(q));
  197 |           for (const [end, next] of [
  198 |             [cs[0], cs[1]],
  199 |             [cs[cs.length - 1], cs[cs.length - 2]],
  200 |           ]) {
  201 |             if (Math.hypot(end.x - c.x, end.y - c.y) > 1) continue;
  202 |             const len = Math.hypot(next.x - end.x, next.y - end.y);
  203 |             const [ux, uy] = [(next.x - end.x) / len, (next.y - end.y) / len];
  204 |             for (let d = 1; d < len - 4; d++) {
  205 |               const [x, y] = [end.x + ux * d, end.y + uy * d];
  206 |               if (junction(x, y).includes(j.properties.hot)) continue;
  207 |               const [px, py] = [x + ux * 2, y + uy * 2]; // past the target's edge
  208 |               const street = at("places-street", px, py);
  209 |               if (street.length !== 1 || street[0] !== s.properties.hot) break;
  210 |               if (junction(px, py).length) break;
  211 |               if (px < 8 || py < 8 || px > r.width - 8 || py > r.height - 8) break;
  212 |               if (document.elementFromPoint(r.left + px, r.top + py) !== map.getCanvas()) break;
  213 |               if (!at("places-junction-hit", px, py, 6).length) break; // the case a reach round the pointer took
  214 |               return { x: r.left + px, y: r.top + py, street: s.properties.hot, junction: j.properties.hot };
  215 |             }
  216 |           }
  217 |         }
  218 |       }
  219 |       return null;
  220 |     });
  221 |     expect(spot, "a street running on past a junction's target").not.toBeNull();
  222 |     await page.mouse.move(spot!.x, spot!.y);
  223 |     const hot = (id: string) =>
  224 |       page.evaluate((id) => (window as any).cityloomMap.getFeatureState({ source: "places", id }).hot === true, id);
  225 |     await expect.poll(() => hot(spot!.street)).toBe(true);
  226 |     expect(await hot(spot!.junction)).toBe(false);
  227 |   });
  228 | 
  229 |   test("a press on a place opens the details where they were closed, and says the place over the notes' own words", async ({
  230 |     page,
  231 |   }) => {
  232 |     await page.locator("#notes-toggle").click();
  233 |     await expect(page.locator("html")).toHaveAttribute("data-notes", "closed");
  234 |     await mapStill(page); // the map takes the room the details left
  235 |     // the map may still be fitting itself into that room: a press that finds nothing under it is taken again where
  236 |     // the junction now is (a press on nothing changes nothing here)
  237 |     await expect(async () => {
  238 |       const spot = await junctionSpot(page);
  239 |       await page.mouse.move(spot.x, spot.y);
  240 |       await page.mouse.click(spot.x, spot.y);
  241 |       await expect(page.locator("html")).toHaveAttribute("data-notes", "open", { timeout: 1500 });
  242 |     }).toPass({ timeout: 20_000 });
  243 |     await expect(page.locator("#notes-toggle")).toHaveAttribute("aria-expanded", "true");
  244 |     await expect(page.locator("#map-place")).toBeVisible();
  245 |     await expect(page.locator("#map-open-place")).toBeVisible();
  246 |     await expect(live(page)).toHaveText(/\. Press it again, or Open, to edit it\.$/);
  247 |   });
  248 | 
  249 |   test("a level's row gives the focus to the path's current step, but not once the person has moved on to another control", async ({
  250 |     page,
  251 |   }) => {
  252 |     if ((await page.locator("#notes-toggle").getAttribute("aria-expanded")) === "false") {
  253 |       await page.locator("#notes-toggle").click();
  254 |     }
  255 |     // the row is pressed and the search taken before the next frame, when the step would take the focus
  256 |     await page.evaluate(async () => {
  257 |       document.getElementById("map-go-areas")!.click();
  258 |       document.getElementById("search")!.focus();
  259 |       await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
  260 |     });
  261 |     await expect(page.locator("#map-areas")).toBeVisible();
> 262 |     await expect(page.locator("#search")).toBeFocused();
      |                                           ^ Error: expect(locator).toBeFocused() failed
  263 |     // left where the press put it, the focus goes to the step
  264 |     await page.locator("#map-path-city").click();
  265 |     await expect(page.locator("#map-path-current")).toBeFocused();
  266 |   });
  267 | 
  268 |   test("a street added to the selection from its details is listed by its name, with a small Remove beside it", async ({
  269 |     page,
  270 |   }) => {
  271 |     // a street the view holds shows its details, with Add to the selection
  272 |     const street = (await streetSpots(page)).find((s) => s.editable)!;
  273 |     await page.mouse.move(street.x, street.y);
  274 |     await page.mouse.click(street.x, street.y);
  275 |     await expect(page.locator("#map-place-select")).toBeVisible();
  276 |     await page.locator("#map-place-select").click();
  277 |     await expect(page.locator("#map-selection")).toBeVisible();
  278 |     const row = page.locator("#selection-list .selection-item").first();
  279 |     const [name, remove] = [(await row.locator("span").boundingBox())!, (await row.locator("button").boundingBox())!];
  280 |     expect(name.width, "the name takes the row").toBeGreaterThan(remove.width * 2);
  281 |     expect(remove.width, "Remove is a button, not the row").toBeLessThan(140);
  282 |     expect(remove.x, "beside the name").toBeGreaterThan(name.x + name.width - 1);
  283 |   });
  284 | 
  285 |   test("zooming in and out moves the view and the whole city button brings it back", async ({ page }) => {
  286 |     const fitted = await zoom(page);
  287 |     await page.locator("#zoom-in").click();
  288 |     await expect.poll(() => zoom(page)).toBeGreaterThan(fitted + 0.3);
  289 |     await page.locator("#zoom-out").click();
  290 |     await page.locator("#zoom-fit").click();
  291 |     await expect.poll(async () => Math.abs((await zoom(page)) - fitted)).toBeLessThan(0.05);
  292 |     expect(Math.abs((await zoom(page)) - fitted)).toBeLessThan(0.05);
  293 |   });
  294 | 
  295 |   test("the keys move the map when it has focus: zoom and the four directions", async ({ page }) => {
  296 |     const fitted = await zoom(page);
  297 |     const start = await centre(page);
  298 |     await page.locator("#map-canvas").focus();
  299 |     await page.keyboard.press("+");
  300 |     await expect.poll(() => zoom(page)).toBeGreaterThan(fitted + 0.3);
  301 |     await page.keyboard.press("0");
  302 |     await expect.poll(async () => Math.abs((await zoom(page)) - fitted)).toBeLessThan(0.05);
  303 |     // Each pan eases for a moment, and a key pressed before it has moved starts from where the map still is:
  304 |     // the test lets each one finish, as a person's presses do.
  305 |     const pan = async (key: string) => {
  306 |       await page.keyboard.press(key);
  307 |       await mapStill(page);
  308 |     };
  309 |     await pan("ArrowRight");
  310 |     const east = await centre(page);
  311 |     expect(east.lng).toBeGreaterThan(start.lng);
  312 |     await pan("ArrowUp");
  313 |     expect((await centre(page)).lat).toBeGreaterThan(start.lat);
  314 |     await pan("ArrowLeft");
  315 |     expect((await centre(page)).lng).toBeLessThan(east.lng);
  316 |     await pan("ArrowDown");
  317 |     await pan("ArrowDown");
  318 |     expect((await centre(page)).lat).toBeLessThan(start.lat);
  319 |   });
  320 | 
  321 |   test("with reduced motion the camera moves at once, without easing", async ({ page }) => {
  322 |     await page.emulateMedia({ reducedMotion: "reduce" });
  323 |     await page.reload();
  324 |     await mapReady(page);
  325 |     const fitted = await zoom(page);
  326 |     await page.locator("#map-canvas").focus();
  327 |     await page.keyboard.press("+");
  328 |     await expect.poll(() => zoom(page)).toBeGreaterThan(fitted + 0.3);
  329 |     expect(await page.evaluate(() => (window as any).cityloomMap.isMoving())).toBe(false);
  330 |   });
  331 | 
  332 |   test("the map is one stop for the keyboard: its canvas is not a second one", async ({ page }) => {
  333 |     await expect(page.locator("#map-canvas canvas")).toHaveAttribute("tabindex", "-1");
  334 |     await page.locator("#map-canvas").focus();
  335 |     await page.keyboard.press("Tab");
  336 |     const next = await page.evaluate(() => document.activeElement?.tagName);
  337 |     expect(next).not.toBe("CANVAS");
  338 |     // Shift+Tab from there comes back to the map itself
  339 |     await page.keyboard.press("Shift+Tab");
  340 |     await expect(page.locator("#map-canvas")).toBeFocused();
  341 |   });
  342 | 
  343 |   test("the units change the scale", async ({ page }) => {
  344 |     await expect(page.locator(".maplibregl-ctrl-scale")).toContainText(/\d\s*m$/);
  345 |     await page.locator("#account-btn").click();
  346 |     await page.locator('[data-unit="ft"]').click();
  347 |     await expect(page.locator(".maplibregl-ctrl-scale")).toContainText(/(ft|mi)$/);
  348 |   });
  349 | 
  350 |   test("the scale and the attribution stay clear of the panels, the status bar and the zoom buttons", async ({
  351 |     page,
  352 |   }) => {
  353 |     const box = async (selector: string) => (await page.locator(selector).boundingBox())!;
  354 |     await expect(page.locator(".maplibregl-ctrl-scale")).toBeVisible();
  355 |     // the attribution starts open, as a line of text
  356 |     await expect(page.locator(".maplibregl-ctrl-attrib")).toContainText("OpenStreetMap");
  357 |     const map = await box("#map-canvas");
  358 |     const scale = await box(".maplibregl-ctrl-scale");
  359 |     expect(scale.x - map.x).toBeLessThan(24);
  360 |     const attribution = await box(".maplibregl-ctrl-attrib");
  361 |     for (const covers of ["#notes", ".statusbar", "#map-tools-slot"]) {
  362 |       expect(overlaps(scale, await box(covers)), `the scale under ${covers}`).toBe(false);
```