// The runner of the browser tests under `bazel test` (bazel-run.mjs), against a stub of Playwright.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { existsSync, lstatSync, mkdirSync, mkdtempSync, readFileSync, symlinkSync, utimesSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { test } from "node:test";
import { setTimeout as sleep } from "node:timers/promises";

import { stageSite } from "./bazel-run.mjs";

const RUNNER = resolve("tests/e2e/bazel-run.mjs");
const temp = () => mkdtempSync(join(process.env.TEST_TMPDIR ?? tmpdir(), "run-"));

test("the staged site is writable files, no compressed copy older than its original", () => {
  const dir = temp();
  const from = join(dir, "from");
  mkdirSync(join(from, "pkg"), { recursive: true });
  const old = new Date("2020-01-01");
  for (const name of ["a.wasm", "a.wasm.br", "a.wasm.gz"]) {
    writeFileSync(join(dir, name), name, { mode: 0o444 });
    // the copies older than the original, which the server would then drop
    if (name !== "a.wasm") utimesSync(join(dir, name), old, old);
    // as Bazel lays out a tree: a link to a file that cannot be written to
    symlinkSync(join(dir, name), join(from, "pkg", name));
  }

  const to = join(dir, "to");
  stageSite(from, to);

  const at = (name) => lstatSync(join(to, "pkg", name));
  for (const name of ["a.wasm", "a.wasm.br", "a.wasm.gz"]) {
    assert.ok(at(name).isFile(), `${name} is a regular file`);
    assert.ok(at(name).mode & 0o200, `${name} is writable`);
    assert.equal(readFileSync(join(to, "pkg", name), "utf8"), name);
  }
  assert.ok(at("a.wasm.br").mtimeMs >= at("a.wasm").mtimeMs);
  assert.ok(at("a.wasm.gz").mtimeMs >= at("a.wasm").mtimeMs);
});

/** A folder as the runner sees tests/e2e: the tiers, and a Playwright that lists `specs` and then only waits. */
function stub(specs) {
  const dir = temp();
  writeFileSync(join(dir, "tiers.json"), JSON.stringify({ ui: ["one", "two"], integration: ["three"], e2e: ["four"], archive_also: [] }));
  mkdirSync(join(dir, "site"));
  writeFileSync(
    join(dir, "cli.js"),
    `const { spawn } = require("node:child_process");
     const { writeFileSync } = require("node:fs");
     if (process.argv.includes("--list")) {
       for (const spec of ${JSON.stringify(specs)}) console.log("  [ui] › " + spec + ".spec.ts:1:1 › a test");
     } else {
       // as Playwright starts its web server: in a group of its own, stopped only by Playwright itself, on SIGINT
       const grandchild = spawn(process.execPath, ["-e", "setInterval(() => {}, 1000)"], { stdio: "ignore", detached: true });
       process.on("SIGINT", () => {
         process.kill(-grandchild.pid, "SIGKILL");
         process.exit(130);
       });
       writeFileSync(${JSON.stringify(join(dir, "pids"))}, JSON.stringify([process.pid, grandchild.pid]));
       setInterval(() => {}, 1000);
     }`,
  );
  const env = {
    ...process.env,
    CITYLOOM_E2E_DIR: dir,
    CITYLOOM_E2E_CLI: join(dir, "cli.js"),
    CITYLOOM_E2E_SITE: join(dir, "site"),
    TEST_TMPDIR: dir,
  };
  return { dir, env };
}

const alive = (pid) => {
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
};

const exited = (child) => new Promise((done) => child.on("exit", (code, signal) => done(code ?? signal)));

test("a stopped run leaves neither Playwright nor what it started alive", async () => {
  const { dir, env } = stub(["one", "two"]);
  const runner = spawn(process.execPath, [RUNNER, "ui"], { env, stdio: "inherit" });
  const end = exited(runner);
  const pids = join(dir, "pids");
  for (let i = 0; i < 200 && !existsSync(pids); i++) await sleep(50);
  const started = JSON.parse(readFileSync(pids, "utf8"));

  runner.kill("SIGTERM");
  await end;
  for (let i = 0; i < 100 && started.some(alive); i++) await sleep(50);

  assert.deepEqual(started.filter(alive), []);
});

for (const narrowing of [[], ["--shard=1/2"], ["--grep=@smoke"], ["tests/one.spec.ts"]]) {
  test(`a spec that Playwright does not find fails the run by name (arguments: ${narrowing.join(" ") || "none"})`, async () => {
    const { env } = stub(["one"]);
    const runner = spawn(process.execPath, [RUNNER, "ui", ...narrowing], {
      env,
      stdio: ["ignore", "ignore", "pipe"],
      // without the check the stub waits for ever; SIGTERM stops it and what it started
      timeout: 20_000,
    });
    let said = "";
    runner.stderr.on("data", (chunk) => (said += chunk));
    assert.notEqual(await exited(runner), 0);
    assert.match(said, /two/);
  });
}

/** A Playwright that lists `specs` and, run, only says what environment it got. */
const tellsItsEnvironment = (dir, specs) =>
  writeFileSync(
    join(dir, "cli.js"),
    `if (process.argv.includes("--list")) {
       for (const spec of ${JSON.stringify(specs)}) console.log("  [ui] › " + spec + ".spec.ts:1:1 › a test");
     } else require("node:fs").writeFileSync(${JSON.stringify(join(dir, "env"))}, JSON.stringify(process.env));`,
  );

test("a listing that is killed fails the run", async () => {
  const { dir, env } = stub([]);
  writeFileSync(join(dir, "cli.js"), `process.kill(process.pid, "SIGKILL");`);
  const runner = spawn(process.execPath, [RUNNER, "ui"], { env, stdio: "ignore" });
  assert.notEqual(await exited(runner), 0);
});

test("a watched run keeps the home folder and takes the installed browser, outside a test too", async () => {
  const { dir, env } = stub([]);
  tellsItsEnvironment(dir, ["one", "two"]);
  // as `bazel run`, which sets no TEST_TMPDIR
  delete env.TEST_TMPDIR;
  const runner = spawn(process.execPath, [RUNNER, "ui", "--headed", "tests/one.spec.ts"], { env: { ...env, CITYLOOM_E2E_CHROMIUM: "chromium" }, stdio: "inherit" });
  assert.equal(await exited(runner), 0);

  const seen = JSON.parse(readFileSync(join(dir, "env"), "utf8"));
  assert.equal(seen.HOME, process.env.HOME);
  assert.equal(seen.CITYLOOM_E2E_CHROMIUM, undefined);
  assert.ok(existsSync(seen.TEST_UNDECLARED_OUTPUTS_DIR), "the config writes its report there");
});

test("the integration tier without a database fails, naming DATABASE_URL", async () => {
  const { env } = stub(["three"]);
  delete env.DATABASE_URL;
  const runner = spawn(process.execPath, [RUNNER, "integration", "tests/three.spec.ts"], {
    env,
    stdio: ["ignore", "ignore", "pipe"],
    // without the check the stub waits for ever; SIGTERM stops it and what it started
    timeout: 20_000,
  });
  let said = "";
  runner.stderr.on("data", (chunk) => (said += chunk));
  assert.notEqual(await exited(runner), 0);
  assert.match(said, /DATABASE_URL/);
});

test("over the archive, the server gets a folder of areas and one for its data", async () => {
  const { dir, env } = stub([]);
  tellsItsEnvironment(dir, ["four"]);
  writeFileSync(join(dir, "plateau.citymodel"), "packed", { mode: 0o444 });
  symlinkSync(join(dir, "plateau.citymodel"), join(dir, "linked.citymodel"));
  const archive = { E2E_ARCHIVE: "1", CITYLOOM_E2E_ARCHIVE: join(dir, "linked.citymodel") };
  const runner = spawn(process.execPath, [RUNNER, "e2e", "tests/four.spec.ts"], { env: { ...env, ...archive }, stdio: "inherit" });
  assert.equal(await exited(runner), 0);

  const seen = JSON.parse(readFileSync(join(dir, "env"), "utf8"));
  const area = join(seen.CITYLOOM_E2E_AREAS, "linked.citymodel");
  assert.ok(lstatSync(area).isFile(), "a file, not a link into what Bazel built");
  assert.equal(readFileSync(area, "utf8"), "packed");
  assert.ok(seen.CITYLOOM_E2E_DATA_ROOT.startsWith(dir), "the server unpacks into the test's own folder");
});
