import type { Page } from "@playwright/test";

import {
  addFromMenu,
  chooseCell,
  expect,
  openJunction,
  openStreet,
  placesOnMap,
  showStreetLevel,
  streetLength,
  test,
} from "./fixtures";

// Project-specific design standards (#79): a profile of local thresholds, kept in the browser, that the street's checks
// read in place of the built-in ones and name when they do.

const section = (page: Page) => page.locator(".standards");
const checkNamed = (page: Page, name: string) => page.locator("#checks li").filter({ hasText: name });

async function openProfiles(page: Page) {
  await openStreet(page);
  await expect(page.locator("#drawing")).toBeVisible();
  await showStreetLevel(page);
  await expect(section(page)).toBeVisible();
}

/** Opens "Manage profiles", where the profiles are kept (it opens by itself while one is being edited). */
async function manageProfiles(page: Page) {
  const manage = page.locator("#standards-manage");
  if (!(await manage.evaluate((d) => (d as HTMLDetailsElement).open))) await manage.locator("> summary").click();
}

async function createProfile(page: Page, name: string) {
  await manageProfiles(page);
  await page.locator("#standards-name").fill(name);
  await page.locator("#standards-create").click();
  await expect(page.locator("#standards-edit-form")).toBeVisible();
}

test.describe("standards profiles on the street page", () => {
  test.beforeEach(async ({ page }) => {
    await openProfiles(page);
  });

  test("with no profile the checks name no standard and the built-in standards are in force", async ({ page }) => {
    await expect(page.locator("#standards-active")).toHaveText("The checks use the built-in standards.");
    await expect(page.locator("#standards-in-force")).toHaveValue("");
    await page.locator("#t-checks").click();
    await page.locator("#checks-passing").click(); // a passing check is folded until asked for
    await expect(checkNamed(page, "Room for emergency vehicles")).toBeVisible();
    await expect(page.locator("#checks .check-standard")).toHaveCount(0);
    await expect(checkNamed(page, "Room for emergency vehicles").locator("details.src > summary")).toHaveText(
      "Source: named, figures not checked",
    );
    await expect(page.locator("#checks .src-figures")).toHaveCount(0);
  });

  test("a profile is created, edited, chosen, and the access check names it with both figures", async ({ page }) => {
    await createProfile(page, "City of X");
    await page.locator("#standards-access-lane").fill("3.5");
    await page.locator("#standards-save").click();
    await expect(page.locator("#standards-access-lane")).toHaveValue(/^3\.5/);
    await expect(page.locator("#standards-error")).toBeHidden();

    await page.locator("#standards-in-force").selectOption({ label: "City of X" });
    await expect(page.locator("#standards-active")).toHaveText('The checks use the standard "City of X".');
    await page.locator("#t-checks").click();
    const access = checkNamed(page, "Room for emergency vehicles");
    await expect(access.locator(".check-standard")).toHaveText("Standard City of X: 3.5 m (built-in 3.0 m)");
    await expect(access).toContainText("3.5 m or more");
    // The rule's figure is the profile's, not a document's, and its source note says so and names it.
    await expect(access.locator("details.src > summary")).toHaveText("Source: set by the standards profile");
    await access.locator("details.src > summary").click();
    await expect(access.locator(".src-figures li")).toHaveText([
      "Emergency access lane width: set by the profile in force",
    ]);

    // The choice is the browser's: it is still in force when the page is opened again.
    await page.reload();
    await showStreetLevel(page);
    await expect(page.locator("#standards-in-force")).toHaveValue(/.+/);
    await page.locator("#t-checks").click();
    await expect(checkNamed(page, "Room for emergency vehicles").locator(".check-standard")).toContainText("City of X");
  });

  test("the Québec profile that comes with CityLoom is chosen, names its Tome I widths, and is copied to change", async ({
    page,
  }) => {
    // CLM-112: listed apart from the browser's own profiles, and offered in the menu.
    await manageProfiles(page);
    await expect(page.locator("#standards-shipped li")).toHaveCount(1);
    await expect(page.locator("#standards-shipped li")).toContainText("Québec (MTQ)");
    await expect(page.locator("#standards-edit-qc-mtq")).toHaveCount(0);
    await page.locator("#standards-in-force").selectOption({ label: "Québec (MTQ)" });
    await expect(page.locator("#standards-active")).toHaveText('The checks use the standard "Québec (MTQ)".');

    // A driving lane's widths are Tome I's, and say where its narrowest was checked.
    await page.locator("#piece-list [role=option]").filter({ hasText: "Driving lane" }).first().click();
    await expect(page.locator("#i-width-range .check-standard")).toHaveText(
      "Standard Québec (MTQ): 3.0 m to 4.0 m (built-in 2.7 m to 4.0 m); narrowest from Conception routière, Tome I, " +
        "chapitre 5, Profils en travers (2019-06-15), § 5.4.3, checked on December 21, 2026",
    );

    // Copied, it becomes a profile of the browser's own, open to change; the shipped one stays as it was.
    await showStreetLevel(page);
    await manageProfiles(page);
    await page.locator("#standards-copy-qc-mtq").click();
    await expect(page.locator("#standards-edit-form")).toBeVisible();
    // The form the copy opened takes the focus, at its name.
    await expect(page.locator("#standards-rename")).toBeFocused();
    await expect(page.locator("#standards-list li")).toHaveText([/Québec \(MTQ\) \(copy\)/]);
    await expect(page.locator("#standards-widths li")).toHaveCount(3);
    await expect(page.locator("#standards-active")).toHaveText('The checks use the standard "Québec (MTQ)".');
  });

  test("an invalid figure is refused with its range and nothing is kept", async ({ page }) => {
    await createProfile(page, "Bad figures");
    await page.locator("#standards-access-lane").fill("0.5");
    await page.locator("#standards-save").click();
    await expect(page.locator("#standards-error")).toHaveText(
      "Emergency access lane width must be between 2.0 m and 6.0 m.",
    );
    await page.locator("#standards-access-lane").fill("far");
    await page.locator("#standards-save").click();
    await expect(page.locator("#standards-error")).toHaveText("That is not a number.");
    await page.locator("#standards-access-lane").fill("3");
    await page.locator("#standards-rename").fill("   ");
    await page.locator("#standards-save").click();
    await expect(page.locator("#standards-error")).toHaveText("Give the profile a name.");
  });

  test("a looser figure is allowed and shown as a warning", async ({ page }) => {
    await createProfile(page, "Loose");
    await page.locator("#standards-access-lane").fill("2.5");
    await page.locator("#standards-save").click();
    await expect(page.locator("#standards-warnings")).toContainText(
      "Emergency access lane width: 2.5 m is looser than the built-in 3.0 m.",
    );
  });

  test("a target speed adds a check for the street's class that names the standard", async ({ page }) => {
    await createProfile(page, "Calm streets");
    for (const cls of ["motorway", "arterial", "collector", "local", "pedestrian"]) {
      await page.locator(`#standards-target-${cls}`).fill("5");
    }
    await page.locator("#standards-save").click();
    await page.locator("#standards-in-force").selectOption({ label: "Calm streets" });
    await page.locator("#t-checks").click();
    const target = checkNamed(page, "Speed limit within the target for its class");
    await expect(target).toBeVisible();
    await expect(target.locator(".check-standard")).toContainText("Standard Calm streets: target 5 km/h");
  });

  test("a piece's width range names the standard that sets it", async ({ page }) => {
    await createProfile(page, "Widths");
    await page.locator("#standards-width-kind").selectOption("travel");
    await page.locator("#standards-width-min").fill("2.8");
    await page.locator("#standards-width-max").fill("3.4");
    await page.locator("#standards-width-set").click();
    await expect(page.locator("#standards-widths")).toContainText("2.8 m to 3.4 m");
    await page.locator("#standards-in-force").selectOption({ label: "Widths" });
    await page
      .locator("#piece-list .piece-cell")
      .filter({ hasText: /Driving lane/ })
      .first()
      .click();
    await expect(page.locator("#i-width-range")).toContainText("Standard Widths: 2.8 m to 3.4 m");
  });

  test("a profile is exported as a file, imported again, and removed after a question", async ({ page }) => {
    await createProfile(page, "City of X");
    await page.locator("#standards-access-lane").fill("3.5");
    await page.locator("#standards-save").click();
    await page.locator("#standards-close").click();
    await page.locator("[id^=standards-export-]").first().click();
    const file = await page.locator("#standards-exported").inputValue();
    expect(JSON.parse(file)).toMatchObject({ schema: "cityloom-standards", name: "City of X" });
    await expect(page.locator("#standards-download")).toHaveAttribute("download", "city-of-x.json");

    // The same name is refused, like creating it again.
    await manageProfiles(page);
    const importer = page.locator("#standards-import-open");
    if (!(await importer.evaluate((d) => (d as HTMLDetailsElement).open))) await importer.locator("> summary").click();
    await page.locator("#standards-import-text").fill(file);
    await page.locator("#standards-import").click();
    await expect(page.locator("#standards-error")).toHaveText("Another profile already has that name.");
    await page.locator("#standards-import-text").fill(file.replace("City of X", "City of Y"));
    await page.locator("#standards-import").click();
    await expect(page.locator("#standards-list li")).toHaveCount(2);
    await page.locator("#standards-import-text").fill(file.replace("City of X", "City of Z").replace("3500", "100"));
    await page.locator("#standards-import").click();
    await expect(page.locator("#standards-error")).toContainText("must be between 2.0 m and 6.0 m");

    // Removing asks first. The project keeps its copy of the profile it uses (CLM-113): removing it from the browser
    // leaves the project checked under it, offered to add back; choosing the built-in standards gives them back.
    await page.locator("#standards-in-force").selectOption({ label: "City of Y" });
    await page.locator("[id^=standards-remove-]").filter({ hasText: "Remove" }).last().click();
    await expect(page.locator("#standards-list .confirm")).toContainText('Remove the profile "City of Y"?');
    // Focus goes to the safe answer; Escape answers no, does nothing else on the page, and gives the focus back.
    await expect(page.locator("#standards-remove-no")).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(page.locator("#standards-list .confirm")).toHaveCount(0);
    await expect(page.locator("[id^=standards-remove-]").filter({ hasText: "Remove" }).last()).toBeFocused();
    await expect(page.locator("#standards-list li")).toHaveCount(2);
    await page.locator("[id^=standards-remove-]").filter({ hasText: "Remove" }).last().click();
    await page.locator("#standards-remove-no").click();
    await expect(page.locator("#standards-list li")).toHaveCount(2);
    await page.locator("[id^=standards-remove-]").filter({ hasText: "Remove" }).last().click();
    await page.locator("#standards-remove-yes").click();
    await expect(page.locator("#standards-list li")).toHaveCount(1);
    await expect(page.locator("#standards-manage > summary")).toBeFocused();
    await expect(page.locator("#standards-active")).toHaveText('The checks use the standard "City of Y".');
    await expect(page.locator("#standards-in-force option:checked")).toHaveText("City of Y (kept with this project)");
    await expect(page.locator("#standards-keep-foreign")).toBeVisible();
    await page.locator("#standards-in-force").selectOption({ label: "Built-in standards" });
    await expect(page.locator("#standards-active")).toHaveText("The checks use the built-in standards.");
    await expect(page.locator("#standards-keep-foreign")).toHaveCount(0);
    // the project's copy was added to the profiles before the choice replaced it
    await expect(page.locator("#standards-list li")).toHaveCount(2);
    await page.locator("#t-checks").click();
    await expect(page.locator("#checks .check-standard")).toHaveCount(0);
  });
});

/** Opens the first street of the city that has a raised-tables strip (a street with a real end to measure from) and is
 *  at least `minM` metres long, as `calming.spec.ts` does. */
async function openCalmingStreet(page: Page, minM: number) {
  await page.goto("/map.html");
  for (const href of (await placesOnMap(page)).streets) {
    await page.goto("/" + href);
    await expect(page.locator("#plan svg")).toBeVisible();
    if ((await page.locator("#calming-strip").count()) === 0) continue;
    if ((await streetLength(page)) >= minM) return;
  }
  throw new Error(`no street of ${minM} m or more with a raised-tables strip`);
}

test.describe("the figures of the street checks, grouped as the checks are", () => {
  test("a calming figure set in its group changes the raised-element check, and the built-in standards give the result back", async ({
    page,
  }) => {
    await openCalmingStreet(page, 20);
    await chooseCell(page, page.locator("#calming-0"));
    await addFromMenu(page, "Raised table");
    await chooseCell(page, page.locator("#calming-0"));
    await page.locator("#calming-length").fill("7");
    await page.locator("#calming-length").press("Enter");
    await expect(page.locator("#calming-strip [role=option]").first()).toHaveAttribute(
      "aria-label",
      /Raised table.*7\.0 m long/,
    );

    await showStreetLevel(page);
    await createProfile(page, "Long tables");
    const calming = page
      .locator("fieldset.standards-group")
      .filter({ has: page.locator("legend", { hasText: "Traffic calming" }) });
    await calming.locator("#standards-table-min").fill("9");
    await page.locator("#standards-save").click();
    await expect(page.locator("#standards-error")).toBeHidden();
    await expect(page.locator("#standards-table-min")).toHaveValue(/^9\.0/);

    await page.locator("#standards-in-force").selectOption({ label: "Long tables" });
    await page.locator("#t-checks").click();
    const length = checkNamed(page, "Raised elements long enough, on a roadway");
    await expect(length).toHaveClass(/\bbad\b/);
    await expect(length.locator(".check-standard")).toHaveText("Standard Long tables: 9.0 m (built-in 6.0 m)");

    await showStreetLevel(page);
    await page.locator("#standards-in-force").selectOption({ value: "" });
    await expect(page.locator("#standards-active")).toHaveText("The checks use the built-in standards.");
    await page.locator("#t-checks").click();
    const passing = page.locator("#checks-passing");
    if ((await passing.getAttribute("aria-expanded")) === "false") await passing.click();
    await expect(length).toHaveClass(/\bok\b/);
    await expect(length.locator(".check-standard")).toHaveCount(0);
  });
});

// CLM-171: the junction's own figures.
test("the Junctions group saves a figure, refuses one out of range, and the junction page checks by it", async ({
  page,
}) => {
  await openProfiles(page);
  await createProfile(page, "Short cycles");
  const junctions = page
    .locator("fieldset.standards-group")
    .filter({ has: page.locator("legend", { hasText: "Junctions" }) });
  await junctions.locator("#standards-max-cycle").fill("300");
  await page.locator("#standards-save").click();
  await expect(page.locator("#standards-error")).toHaveText("Longest signal cycle must be between 60 and 240 s.");
  await junctions.locator("#standards-max-cycle").fill("90");
  await junctions.locator("#standards-crossing-stage").fill("7.5");
  await page.locator("#standards-save").click();
  await expect(page.locator("#standards-error")).toBeHidden();
  await expect(page.locator("#standards-max-cycle")).toHaveValue("90");
  await page.locator("#standards-in-force").selectOption({ label: "Short cycles" });
  await expect(page.locator("#standards-active")).toHaveText('The checks use the standard "Short cycles".');

  await openJunction(page);
  await page.locator("#t-checks").click();
  const passing = page.locator("#checks-passing");
  if ((await passing.count()) > 0 && (await passing.getAttribute("aria-expanded")) === "false") await passing.click();
  await expect(checkNamed(page, "Crossing distance").locator("details.src > summary")).toHaveText(
    "Source: set by the standards profile",
  );
  await expect(checkNamed(page, "Slow turns at crossings").locator("details.src > summary")).not.toHaveText(
    "Source: set by the standards profile",
  );
});

test("the Junctions group is worded in French", async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem("cityloom-lang", "fr-CA"));
  await openProfiles(page);
  await createProfile(page, "Ville de X");
  const junctions = page
    .locator("fieldset.standards-group")
    .filter({ has: page.locator("legend", { hasText: "Jonctions" }) });
  await expect(junctions.getByLabel("Cycle de feux le plus long (s)")).toHaveValue("120");
  await expect(junctions.getByLabel("Vitesse de marche pour traverser une rue (m/s)")).toHaveValue("1,00");
});

// CLM-172: the figures of the map's network checks.
test("the Network group saves a figure, refuses one out of range, and the map checks by it", async ({ page }) => {
  await openProfiles(page);
  await createProfile(page, "Short blocks");
  const network = page
    .locator("fieldset.standards-group")
    .filter({ has: page.locator("legend", { hasText: "Network" }) });
  await expect(network.locator("input")).toHaveCount(3);
  await network.locator("#standards-lane-step").fill("3");
  await page.locator("#standards-save").click();
  await expect(page.locator("#standards-error")).toHaveText(
    "Most lanes gained or lost from one street to the next must be between 1 and 2.",
  );
  await network.locator("#standards-lane-step").fill("1");
  await network.locator("#standards-block-length").fill("125");
  await page.locator("#standards-save").click();
  await expect(page.locator("#standards-error")).toBeHidden();
  await page.locator("#standards-in-force").selectOption({ label: "Short blocks" });
  await expect(page.locator("#standards-active")).toHaveText('The checks use the standard "Short blocks".');

  await page.goto("/map.html");
  await placesOnMap(page);
  const check = page.locator("#map-check");
  await page.locator("#net-go-walking").click();
  await expect(check.locator("details.src > summary")).toHaveText("Source: set by the standards profile");
  await expect(check.getByText("longer than the 125.0 m maximum for a block").first()).toBeVisible();
  await page.locator("#map-path-city").click();
  await page.locator("#net-go-lanes").click();
  await expect(check.locator("details.src > summary")).not.toHaveText("Source: set by the standards profile");
});

test("the Network group is worded in French", async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem("cityloom-lang", "fr-CA"));
  await openProfiles(page);
  await createProfile(page, "Ville de X");
  const network = page
    .locator("fieldset.standards-group")
    .filter({ has: page.locator("legend", { hasText: "Réseau" }) });
  await expect(network.getByLabel("Longueur maximale d’un îlot (m)")).toHaveValue("250,00");
  await expect(network.getByLabel("Nombre maximal de voies gagnées ou perdues d’une rue à la suivante")).toHaveValue(
    "1",
  );
});

// CLM-110: the profile chosen on the street page is the one the junction page, the map and the report read.
test("the profile chosen on the street page is named on the map and on the junction page", async ({ page }) => {
  await openProfiles(page);
  await createProfile(page, "City of X");
  await page.locator("#standards-in-force").selectOption({ label: "City of X" });
  await expect(page.locator("#standards-active")).toHaveText('The checks use the standard "City of X".');

  await openJunction(page);
  await page.locator("#t-checks").click();
  await expect(page.locator("#checks-standard")).toHaveText('The checks use the standard "City of X".');
  await expect(checkNamed(page, "Curbside clear of crossings")).toHaveCount(1);

  await page.goto("/map.html");
  await placesOnMap(page);
  await expect(page.locator("#checks-standard")).toHaveText('The checks use the standard "City of X".');
});

// CLM-113: a project keeps the profile it is designed under; a new project in Quebec starts on Québec (MTQ).
test.describe("each project's profile", () => {
  /** The address of the project's first street, naming the project, so it opens there whichever project was opened
   *  last; with the street page open at its Street level. */
  async function openStreetIn(page: Page, project: string) {
    await page.goto(`/map.html?project=${project}`);
    const street = new URL("/" + (await placesOnMap(page)).streets[0], page.url());
    street.searchParams.set("project", project);
    const href = street.pathname + street.search + street.hash;
    await page.goto(href);
    await expect(page.locator("#drawing")).toBeVisible();
    await showStreetLevel(page);
    return href;
  }

  /** Makes a project from the home page and opens one of its streets; gives the street's address. */
  async function newProjectStreet(page: Page, name: string) {
    await page.goto("/");
    await page.getByLabel("Project name").fill(name);
    await page.getByRole("button", { name: "Create project" }).click();
    await page.getByRole("link", { name, exact: true }).click();
    return openStreetIn(page, new URL(page.url()).searchParams.get("project")!);
  }

  async function reopen(page: Page, href: string) {
    await page.goto(href);
    await showStreetLevel(page);
  }

  test("a new project starts on Québec (MTQ)", async ({ page }) => {
    await newProjectStreet(page, "Verdun");
    await expect(page.locator("#standards-active")).toHaveText('The checks use the standard "Québec (MTQ)".');
    await expect(page.locator("#standards-legacy")).toHaveCount(0);
  });

  test("each project keeps its own profile", async ({ page }) => {
    const verdun = await newProjectStreet(page, "Verdun");
    await page.locator("#standards-in-force").selectOption({ label: "Built-in standards" });
    await expect(page.locator("#standards-active")).toHaveText("The checks use the built-in standards.");

    // The first project, from before CLM-113, follows the browser's choice until a profile is chosen for it.
    const first = await openStreetIn(page, "first");
    await expect(page.locator("#standards-legacy")).toBeVisible();
    await page.locator("#standards-in-force").selectOption({ label: "Québec (MTQ)" });
    await expect(page.locator("#standards-active")).toHaveText('The checks use the standard "Québec (MTQ)".');
    await expect(page.locator("#standards-legacy")).toHaveCount(0);

    await reopen(page, verdun);
    await expect(page.locator("#standards-active")).toHaveText("The checks use the built-in standards.");
    await reopen(page, first);
    await expect(page.locator("#standards-active")).toHaveText('The checks use the standard "Québec (MTQ)".');
  });

  test("a project from before keeps the profile it shows", async ({ page }) => {
    const first = await openStreetIn(page, "first");
    await expect(page.locator("#standards-active")).toHaveText("The checks use the built-in standards.");
    await page.locator("#standards-keep-current").click();
    await expect(page.locator("#standards-legacy")).toHaveCount(0);
    await expect(page.locator("#standards-in-force")).toBeFocused();
    await reopen(page, first);
    await expect(page.locator("#standards-legacy")).toHaveCount(0);
    await expect(page.locator("#standards-active")).toHaveText("The checks use the built-in standards.");
  });
});
