// What `//:site` holds, laid out as web/.
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";

const site = process.env.SITE;

test("the site holds the pages, both modules, MapLibre and the compressed copies", () => {
  for (const file of [
    "index.html",
    "pkg/cityloom_editor.js",
    "pkg/cityloom_editor_bg.wasm",
    "pkg/cityloom_editor_bg.wasm.br",
    "pkg/cityloom_editor_bg.wasm.gz",
    "pkg/cityloom_report_pdf.js",
    "pkg/cityloom_report_pdf_bg.wasm",
    "vendor/maplibre-gl.mjs",
    "vendor/maplibre-gl-shared.mjs",
    "vendor/maplibre-gl-worker.mjs",
    "vendor/maplibre-gl.css",
  ]) {
    assert.ok(existsSync(join(site, file)), `${file} is missing`);
  }
  assert.ok(!existsSync(join(site, "data")), "the site holds no data: the browser tests add their own");
});

test("the editor does not link the PDF writer", () => {
  assert.doesNotMatch(readFileSync(join(site, "pkg/cityloom_editor.js"), "utf8"), /report_pdf/);
});
