// The Chromium that MODULE.bazel pins is the one the locked Playwright is made for: a Playwright update cannot leave an
// old browser behind.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { test } from "node:test";

import { pinnedChromiumVersion } from "./chromium.pinned.mjs";

/** playwright-core's folder: under pnpm, only reached through the packages that depend on it. */
function playwrightCore() {
  let require = createRequire(join(process.cwd(), "tests/e2e/package.json"));
  for (const name of ["@playwright/test", "playwright"])
    require = createRequire(require.resolve(`${name}/package.json`));
  return dirname(require.resolve("playwright-core/package.json"));
}

test("MODULE.bazel pins the Chromium of the locked Playwright", () => {
  const pinned = pinnedChromiumVersion();
  const { browsers } = JSON.parse(readFileSync(join(playwrightCore(), "browsers.json"), "utf8"));
  const expected = browsers.find((b) => b.name === "chromium-headless-shell").browserVersion;
  assert.equal(pinned, expected, `MODULE.bazel pins Chromium ${pinned}; playwright-core is made for ${expected}`);
});
