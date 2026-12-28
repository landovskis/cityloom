// The action of `//:site` (site.bzl): copies the pages, the two modules and MapLibre into one folder laid out as web/,
// and compresses them as `just build` does (scripts/precompress.mjs).
//
//   node precompress_site.mjs <scripts/precompress.mjs> <manifest.json> <out>
//
// The manifest holds `quick` and `files`, each a `from` and the path `to` under <out>.
import { spawnSync } from "node:child_process";
import { chmodSync, copyFileSync, mkdirSync, readFileSync, readdirSync, statSync } from "node:fs";
import { dirname, join } from "node:path";

const [precompress, manifest, out] = process.argv.slice(2);
const { quick, files } = JSON.parse(readFileSync(manifest, "utf8"));

function copy(from, to) {
  if (statSync(from).isDirectory()) {
    // When a crate brings no JavaScript of its own, Bazel's folder holds only an empty `.empty`.
    for (const name of readdirSync(from).filter((n) => n !== ".empty")) copy(join(from, name), join(to, name));
    return;
  }
  mkdirSync(dirname(to), { recursive: true });
  copyFileSync(from, to);
  // Bazel's files cannot be written to, and a copy takes their mode.
  chmodSync(to, 0o644);
}

for (const { from, to } of files) copy(from, join(out, to));
const args = [precompress, ...(quick ? ["--quick"] : []), join(out, "pkg"), join(out, "vendor")];
const { status } = spawnSync(process.execPath, args, { stdio: ["ignore", "ignore", "inherit"] });
process.exit(status ?? 1);
