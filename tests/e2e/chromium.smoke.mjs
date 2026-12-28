// The pinned headless shell starts and draws with WebGL 2, which the map needs.
import assert from "node:assert/strict";
import { resolve } from "node:path";
import { test } from "node:test";

import { chromium } from "@playwright/test";

import { pinnedChromiumVersion } from "./chromium.pinned.mjs";

test("the pinned Chromium draws with WebGL 2", async () => {
  const browser = await chromium.launch({ executablePath: resolve(process.env.CHROMIUM) });
  try {
    // the archive holds what its name says
    assert.equal(browser.version(), pinnedChromiumVersion());
    const page = await browser.newPage();
    const pixel = await page.evaluate(() => {
      const gl = document.createElement("canvas").getContext("webgl2");
      if (!gl) return null;
      gl.clearColor(1, 0, 0, 1);
      gl.clear(gl.COLOR_BUFFER_BIT);
      const out = new Uint8Array(4);
      gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, out);
      return [...out];
    });
    assert.deepEqual(pixel, [255, 0, 0, 255]);
  } finally {
    await browser.close();
  }
});
