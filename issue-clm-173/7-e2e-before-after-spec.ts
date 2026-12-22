test.describe("Before and After on the map", () => {
  test("the switch shows from zoom 17, is worked by keyboard and changes the pieces and their list", async ({
    page,
  }) => {
    const hot = await pedestrianStreet(page);
    const after = await kindsOf(page, hot);
    const group = page.getByRole("radiogroup", { name: "Street design" });
    await expect(group).toHaveCount(0); // the whole city is farther out than the pieces
    await pressStreetAt(page, 18, hot);
    await expect(group).toBeVisible();
    const [before, afterRadio] = [
      group.getByRole("radio", { name: "Before" }),
      group.getByRole("radio", { name: "After" }),
    ];
    await expect(afterRadio).toBeChecked();
    await expect(before).not.toBeChecked();
    await expect(page.locator("#map-place-pieces")).toHaveText("Pieces, left to right");
    const listed = await page.locator("ul.map-place-pieces li").allTextContents();
    // by keyboard: the chosen one is the tab stop, an arrow moves the choice
    await afterRadio.focus();
    await page.keyboard.press("ArrowLeft");
    await expect(before).toBeChecked();
    await expect(before).toBeFocused();
    await expect.poll(() => kindsOf(page, hot)).not.toEqual(after);
    const imported = await kindsOf(page, hot);
    await expect(page.locator("#map-place-pieces")).toHaveText("Pieces before the change, left to right");
    await expect(page.locator("ul.map-place-pieces li")).toHaveCount(imported.length);
    expect(await page.locator("ul.map-place-pieces li").allTextContents()).not.toEqual(listed);
    await page.keyboard.press("ArrowRight");
    await expect(afterRadio).toBeChecked();
    await expect.poll(() => kindsOf(page, hot)).toEqual(after);
    await expect(page.locator("ul.map-place-pieces li")).toHaveText(listed);
    // the attribution stands clear of it
    const box = async (selector: string) => (await page.locator(selector).boundingBox())!;
    expect(overlaps(await box(".maplibregl-ctrl-attrib"), await box("#map-tools-slot"))).toBe(false);
    // the street's label for a screen reader, here its Remove in the selected streets, follows the switch
    await page.locator("#map-place-select").click();
    const remove = page.locator("#selection-list .selection-item button").first();
    await expect(remove).toHaveAttribute("aria-label", /Pieces, left to right: /);
    await before.click();
    await expect(remove).toHaveAttribute("aria-label", /Pieces before the change, left to right: /);
    await afterRadio.click();
    await expect(remove).toHaveAttribute("aria-label", /Pieces, left to right: /);
    // farther out it goes again
    await page.evaluate(() => (window as any).cityloomMap.jumpTo({ zoom: 16.5 }));
    await mapStill(page);
    await expect(group).toHaveCount(0);
  });

  test("it works read-only and in French", async ({ page }) => {
    const hot = await pedestrianStreet(page);
    const after = await kindsOf(page, hot);
    await page.evaluate(() => localStorage.setItem("cityloom-lang", "fr-CA"));
    await page.goto("/map.html?project=first&view=1");
    await mapReady(page);
    await pressStreetAt(page, 18, hot);
    const group = page.getByRole("radiogroup", { name: "Aménagement des rues" });
    await group.getByRole("radio", { name: "Avant" }).click();
    await expect(group.getByRole("radio", { name: "Avant" })).toBeChecked();
    await expect.poll(() => kindsOf(page, hot)).not.toEqual(after);
    await expect(page.locator("#map-place-pieces")).toHaveText("Éléments avant le changement, de gauche à droite");
    await group.getByRole("radio", { name: "Après" }).click();
    await expect.poll(() => kindsOf(page, hot)).toEqual(after);
    await expect(live(page)).not.toContainText("lecture seule");
  });
});

// ---- the curbside uses and the transit stops --------------------------------------------------------------------

/** The features of a source (`curbside` or `stops`) as the map was given them. The source's own data, not
 *  `querySourceFeatures`: that one reads the tiles in view, and the layers show nothing under their `minzoom`. */
