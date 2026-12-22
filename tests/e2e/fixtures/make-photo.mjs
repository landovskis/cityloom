// Makes fixtures/photo.jpg, the picture the presentation spec chooses: our own drawing of a street, taken as a phone
// takes a portrait, so no third-party content. Its pixels lie on their side (1200 x 900) with EXIF Orientation 6
// ("turn 90 degrees clockwise to show it"); shown upright it is 900 x 1200, sky on top. From tests/e2e:
//
//   node fixtures/make-photo.mjs
//
// The bytes depend on the Chromium that draws them; the checked-in file is what the spec uses.
import { writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

import { chromium } from "@playwright/test";

const browser = await chromium.launch();
const page = await browser.newPage();
const jpeg = await page.evaluate(() => {
  const canvas = document.createElement("canvas");
  canvas.width = 1200;
  canvas.height = 900;
  const c = canvas.getContext("2d");
  // Draw upright, 900 x 1200, onto the sideways pixels: the upright point (u, v) is stored at (v, 900 - u).
  c.setTransform(0, -1, 1, 0, 0, 900);
  const box = (colour, x, y, w, h) => {
    c.fillStyle = colour;
    c.fillRect(x, y, w, h);
  };
  box("#6fb7e8", 0, 0, 900, 500); // sky
  for (let i = 0; i < 6; i++) box(i % 2 ? "#b5654a" : "#d8b48a", i * 150, 260 + (i % 3) * 40, 140, 240);
  box("#9a9a94", 0, 500, 900, 120); // sidewalk
  box("#3f4245", 0, 620, 900, 580); // roadway
  for (let x = 40; x < 900; x += 130) box("#f4f4f0", x, 720, 70, 320); // crosswalk
  // Grain, from a fixed seed, so that it weighs as a photo of a few tens of KB does.
  let seed = 1;
  const next = () => (seed = (seed * 48271) % 2147483647);
  for (let i = 0; i < 2000; i++) box("rgba(0, 0, 0, 0.25)", next() % 900, 260 + (next() % 940), 3, 3);
  return canvas.toDataURL("image/jpeg", 0.6).split(",")[1];
});
await browser.close();

// An APP1 segment holding one TIFF directory with one entry: Orientation (0x0112), a SHORT, 6.
const exif = Buffer.from([
  0xff, 0xe1, 0x00, 0x22, 0x45, 0x78, 0x69, 0x66, 0x00, 0x00, 0x4d, 0x4d, 0x00, 0x2a, 0x00, 0x00, 0x00, 0x08, 0x00,
  0x01, 0x01, 0x12, 0x00, 0x03, 0x00, 0x00, 0x00, 0x01, 0x00, 0x06, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
]);
const bytes = Buffer.from(jpeg, "base64");
// After the start-of-image marker.
const photo = Buffer.concat([bytes.subarray(0, 2), exif, bytes.subarray(2)]);
writeFileSync(fileURLToPath(new URL("photo.jpg", import.meta.url)), photo);
console.log(`photo.jpg: ${photo.length} bytes`);
