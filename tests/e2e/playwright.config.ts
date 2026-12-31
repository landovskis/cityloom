import { defineConfig, devices } from "@playwright/test";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

// The tests run under Bazel (`bazel test //tests/e2e:<tier>`, bazel/browser_test.bzl): bazel-run.mjs names what Bazel
// built, a free port and where results are written.
const given = (name: string) => {
  const value = process.env[name];
  if (!value) throw new Error(`${name} is not set: run the browser tests with \`bazel test //tests/e2e:<tier>\``);
  return value;
};
const port = given("E2E_PORT");
const server = given("CITYLOOM_E2E_SERVER");
const site = given("CITYLOOM_E2E_SITE");
const results = given("TEST_UNDECLARED_OUTPUTS_DIR");
// Not set for a run one watches (--headed, --ui, --debug): the installed browser.
const chromium = process.env.CITYLOOM_E2E_CHROMIUM;

// E2E_ARCHIVE=1 (the e2e tier): the server unpacks the built archive and serves the road data from it.
const fromArchive = !!process.env.E2E_ARCHIVE;

// The tiers (tiers.json is the one place a spec is given its tier): a Playwright project each, so `--project=ui`,
// `--project=integration` and `--project=e2e` run one alone (`just e2e-ui`, `just e2e-integration`, `just e2e-archive`).
// A spec in none or in two fails here, so a new one cannot be left out.
const tiers: Record<"ui" | "integration" | "e2e", string[]> & { archive_also: string[] } = JSON.parse(
  readFileSync(fileURLToPath(new URL("./tiers.json", import.meta.url)), "utf8"),
);
const names = ["ui", "integration", "e2e"] as const;
const specs = readdirSync(fileURLToPath(new URL("./tests/", import.meta.url)))
  .filter((f) => f.endsWith(".spec.ts"))
  .map((f) => f.slice(0, -".spec.ts".length));
const misplaced = specs.filter((s) => names.filter((n) => tiers[n].includes(s)).length !== 1);
const missing = names.flatMap((n) => tiers[n].filter((s) => !specs.includes(s)).map((s) => `${n}: ${s}`));
if (misplaced.length || missing.length) {
  throw new Error(
    `tests/e2e/tiers.json: every spec is in exactly one tier. In none or in two: ${misplaced.join(", ") || "-"}. Not a spec: ${missing.join(", ") || "-"}.`,
  );
}
const match = (names: string[]) => new RegExp(`/(${names.join("|")})\\.spec\\.ts$`);

const b64 = (byte: number, length: number) => Buffer.alloc(length, byte).toString("base64");

export default defineConfig({
  testDir: "./tests",
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 1 : 0,
  workers: process.env.CI ? 2 : undefined,
  outputDir: join(results, "test-results"),
  // CI keeps an HTML report (with traces) for the run to upload when a test fails.
  reporter: process.env.CI ? [["list"], ["html", { open: "never", outputFolder: join(results, "report") }]] : "list",
  use: {
    launchOptions: { executablePath: chromium },
    baseURL: `http://127.0.0.1:${port}`,
    locale: "en-CA",
    trace: "retain-on-failure",
    // The offline worker (CLM-127) claims a page, and what it fetches goes past `page.route`, so specs have none; one
    // that tests it asks with `test.use({ serviceWorkers: "allow" })`. Not by tier: the E2E tier runs UI specs too
    // (`archive_also`).
    serviceWorkers: "block",
  },
  // With E2E_ARCHIVE=1 only the E2E tier runs, and it also runs the UI specs of `archive_also` over the unpacked archive.
  projects: (fromArchive ? (["e2e"] as const) : names).map((name) => ({
    name,
    testMatch: match(name === "e2e" && fromArchive ? [...tiers.e2e, ...tiers.archive_also] : tiers[name]),
    use: { ...devices["Desktop Chrome"], viewport: { width: 1440, height: 900 } },
  })),
  webServer: {
    command: `"${server}"`,
    env: {
      WEB_ROOT: site,
      E2E_PORT: String(port),
      // The keys are fixed test values, not secrets. DATABASE_URL is not set here: the server takes it from the
      // caller's environment, and the account side stays off without it (only the integration tier fails).
      BASE_URL: `http://127.0.0.1:${port}`,
      COOKIE_KEY: b64(7, 64),
      DATA_KEYS: `1:${b64(1, 32)}`,
      DATA_KEY_CURRENT: "1",
      LOOKUP_KEY: b64(3, 32),
      FAKE_PROVIDER: "1",
      ...(fromArchive
        ? { CITYLOOM_AREAS: given("CITYLOOM_E2E_AREAS"), DATA_ROOT: given("CITYLOOM_E2E_DATA_ROOT") }
        : {}),
      // Many parallel specs sign in from one address: the production allowance (10 a minute) would answer 429.
      AUTH_RATE_BURST: "100000",
      AUTH_RATE_PERIOD_SECS: "1",
      // The sync specs poll /api/work from many parallel tests of one address: the default burst would answer 429.
      WORK_RATE_BURST: "100000",
      WORK_RATE_PERIOD_SECS: "1",
      // The share spec reads and makes links from parallel tests of one address too.
      SHARE_RATE_BURST: "100000",
      SHARE_RATE_PERIOD_SECS: "1",
      // As the others: /api/area's allowance is per address.
      AREA_RATE_BURST: "100000",
      AREA_RATE_PERIOD_SECS: "1",
      // As the others: /api/transit's too.
      TRANSIT_RATE_BURST: "100000",
      TRANSIT_RATE_PERIOD_SECS: "1",
      // The server's own tests' list of places and its one cut, the Plateau's fixture: the list and the streets the
      // integration tier gets from the real server. A spec of another tier stubs the list (`serveWorld`).
      CITYLOOM_PLACES: fileURLToPath(new URL("../../crates/server/cityloom_api/tests/data/places", import.meta.url)),
    },
    url: `http://127.0.0.1:${port}/map.html`,
    // The port is this run's own: whatever listens on it is not the server just built.
    reuseExistingServer: false,
  },
});
