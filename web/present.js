// Starts the present page. The page is drawn and driven by the WebAssembly module (`mount_present`); this gets the
// city's roads and makes the two maps of a street step, which take no input (mapcanvas.js).

let wasm, canvas;
try {
  [wasm, canvas] = await Promise.all([import("./pkg/cityloom_editor.js"), import("./mapcanvas.js")]);
  await wasm.default();
} catch (error) {
  globalThis.cityloomBootFailed?.();
  throw error;
}
await wasm.prepare_present();

// Without the page's project the module has sent the page to the list.
const page = wasm.mount_present();
if (!page) await new Promise(() => {});
const [before, after] = await Promise.all(
  ["present-before", "present-after"].map((id) => canvas.createMapCanvas(id, { interactive: false })),
);
page.mount_canvases(before, after);
