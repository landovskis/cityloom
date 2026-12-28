// One tier of the browser tests under `bazel test` (bazel/browser_test.bzl): a writable copy of the site, a free port, and
// Playwright in a process group of its own.
//
//   node bazel-run.mjs <tier> [arguments of `playwright test`]
//
// The environment names what Bazel built, each a path under the runfiles: CITYLOOM_E2E_SITE, CITYLOOM_E2E_SERVER,
// CITYLOOM_E2E_CHROMIUM.
import { spawn } from "node:child_process";
import { chmodSync, copyFileSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, statSync } from "node:fs";
import { tmpdir } from "node:os";
import { createRequire } from "node:module";
import { createServer } from "node:net";
import { basename, dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const COMPRESSED = /\.(br|gz)$/;

function* files(dir, under = "") {
  for (const name of readdirSync(join(dir, under))) {
    const path = join(under, name);
    // `statSync` follows the links a Bazel folder may hold
    if (statSync(join(dir, path)).isDirectory()) yield* files(dir, path);
    else yield path;
  }
}

/**
 * Copies the site into `to` as regular files that can be written to (offline.spec.ts changes its copy). The compressed
 * copies go last: the server drops one that is older than its file (static_files.rs).
 */
export function stageSite(from, to) {
  const all = [...files(from)];
  for (const path of [...all.filter((p) => !COMPRESSED.test(p)), ...all.filter((p) => COMPRESSED.test(p))]) {
    const target = join(to, path);
    mkdirSync(dirname(target), { recursive: true });
    copyFileSync(join(from, path), target);
    chmodSync(target, 0o644);
  }
}

/** A port nothing listens on. */
export function freePort() {
  return new Promise((done, failed) => {
    const server = createServer().on("error", failed);
    server.listen(0, "127.0.0.1", () => {
      const { port } = server.address();
      server.close(() => done(port));
    });
  });
}

// Playwright runs in a group of its own, so that stopping the test stops the browsers and the server it started.
let group;
function stop(signal) {
  if (group === undefined) process.exit(1);
  try {
    process.kill(-group, signal);
    setTimeout(() => process.kill(-group, "SIGKILL"), 5000).unref();
  } catch {
    // the group is gone already
  }
}

function playwright(cli, args, options) {
  const child = spawn(process.execPath, [cli, "test", ...args], { ...options, detached: true });
  group = child.pid;
  return new Promise((done) => child.on("close", (code) => done(code ?? 1)));
}

/** Whether the arguments pick tests of their own, so that not every spec of the tier is to run. */
const narrowed = (args) => args.some((a) => /\.spec\.ts|^(--grep|--grep-invert|--shard|-g)(=|$)/.test(a) || !a.startsWith("-"));

async function main([tier, ...args]) {
  for (const signal of ["SIGINT", "SIGTERM"]) process.on(signal, () => stop(signal));
  const dir = process.env.CITYLOOM_E2E_DIR ?? dirname(fileURLToPath(import.meta.url));
  const cli =
    process.env.CITYLOOM_E2E_CLI ?? join(dirname(createRequire(join(dir, "package.json")).resolve("@playwright/test/package.json")), "cli.js");
  if (tier === "integration" && !process.env.DATABASE_URL) {
    console.error("DATABASE_URL is not set: the integration tier needs a Postgres (run `just db` and export the URL it prints)");
    return 1;
  }
  // `bazel run`, to watch a run, has no folder of a test
  const temp = process.env.TEST_TMPDIR ?? mkdtempSync(join(tmpdir(), "cityloom-e2e-"));

  const site = join(temp, "site");
  stageSite(resolve(process.env.CITYLOOM_E2E_SITE), site);
  const env = {
    ...process.env,
    CITYLOOM_E2E_SITE: site,
    E2E_PORT: process.env.E2E_PORT ?? String(await freePort()),
    // where the config writes its results and report
    TEST_UNDECLARED_OUTPUTS_DIR: process.env.TEST_UNDECLARED_OUTPUTS_DIR ?? temp,
  };
  if (env.E2E_ARCHIVE) {
    // the server unpacks the archives of one folder into another: copies, so that it follows no link into Bazel's outputs
    env.CITYLOOM_E2E_AREAS = join(temp, "areas");
    env.CITYLOOM_E2E_DATA_ROOT = join(temp, "data");
    mkdirSync(env.CITYLOOM_E2E_AREAS, { recursive: true });
    mkdirSync(env.CITYLOOM_E2E_DATA_ROOT, { recursive: true });
    const archive = resolve(env.CITYLOOM_E2E_ARCHIVE);
    copyFileSync(archive, join(env.CITYLOOM_E2E_AREAS, basename(archive)));
  }
  // A browser one watches is the installed one, found under the home folder: the pinned one has no window. A test has a
  // home of its own, so that it reads nothing of the person's.
  if (args.some((a) => /^--(headed|ui|debug)(=|$)/.test(a))) delete env.CITYLOOM_E2E_CHROMIUM;
  else env.HOME = temp;
  for (const name of ["CITYLOOM_E2E_SERVER", "CITYLOOM_E2E_CHROMIUM"]) if (env[name]) env[name] = resolve(env[name]);
  const options = { cwd: dir, env };

  if (!narrowed(args)) {
    let listed = "";
    const listing = spawn(process.execPath, [cli, "test", "--list", `--project=${tier}`], { ...options, stdio: ["ignore", "pipe", "inherit"] });
    listing.stdout.on("data", (chunk) => (listed += chunk));
    const code = await new Promise((done) => listing.on("close", done));
    if (code !== 0) return code;
    const found = new Set([...listed.matchAll(/› (?:.*\/)?([\w.-]+)\.spec\.ts:/g)].map((m) => m[1]));
    const tiers = JSON.parse(readFileSync(join(dir, "tiers.json"), "utf8"));
    const expected = [...tiers[tier], ...(tier === "e2e" && env.E2E_ARCHIVE ? tiers.archive_also : [])];
    const missing = expected.filter((spec) => !found.has(spec));
    if (missing.length) {
      console.error(`Playwright does not find these specs of the ${tier} tier (tiers.json): ${missing.join(", ")}`);
      return 1;
    }
  }
  return playwright(cli, [`--project=${tier}`, ...args], { ...options, stdio: "inherit" });
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  process.exit(await main(process.argv.slice(2)));
}
