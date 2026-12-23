// The offline worker (CLM-127): keeps the files a presentation needs and answers with them when the network fails.
// What to keep is decided in the WebAssembly module (presentation/offline.rs); this only fetches, stores and matches,
// as mapcanvas.js only draws. It is served unversioned at the site's root, so that the pages of every build register
// it there and its scope is the whole site.
//
// One cache per build, `cityloom-<build>`. A cache is complete once it holds the record of when its keep completed.
// Caches are written only when a page asks, so using the site online never changes them.
//
// A first keep that the browser kills leaves a partial cache with no record: it may still answer matches, and the
// next complete keep removes it. Paths under /v/ are unique to a build, so versions of the code cannot mix.

const PREFIX = "cityloom-";
// The record, an entry of the cache itself: `{"at": <ms since 1970>}`.
const RECORD = new URL("cityloom-kept", self.location.href).href;
const CHUNK = 20;

self.addEventListener("install", () => self.skipWaiting());
self.addEventListener("activate", (event) => event.waitUntil(self.clients.claim()));

// The build's caches that hold a record, each as `{build, cache, at}`.
async function complete() {
  const names = (await caches.keys()).filter((name) => name.startsWith(PREFIX));
  const found = await Promise.all(
    names.map(async (name) => {
      const cache = await caches.open(name);
      const record = await cache.match(RECORD);
      return record ? { build: name.slice(PREFIX.length), cache, at: (await record.json()).at } : null;
    }),
  );
  return found.filter(Boolean);
}

// What the newest complete cache holds, or null.
async function status() {
  const newest = (await complete()).sort((a, b) => b.at - a.at)[0];
  if (!newest) return null;
  const files = (await newest.cache.keys()).map((request) => request.url).filter((url) => url !== RECORD);
  return { build: newest.build, files, at: newest.at };
}

// Keeps run one after another. Side by side, one that failed would delete the cache another was still filling
// (neither had written the record), and that one would then delete the older build's complete cache.
// `inTurn` is the only caller of `keep`.
let queue = Promise.resolve();
function inTurn(message) {
  queue = queue.catch(() => {}).then(() => keep(message));
  return queue;
}

async function keep({ build, files }) {
  const name = PREFIX + build;
  // Only the server's current build can be kept: after a deploy the page would come from the new build and the
  // files under /v/<build>/ from the browser's own cache of the old one.
  const page = await fetch("present.html", { cache: "no-store" });
  if (!page.ok || !(await page.text()).includes(`v/${build}/`)) throw new Error("the site has a newer build");
  const cache = await caches.open(name);
  try {
    // The unversioned files are revalidated, or a tile index the HTTP cache still holds could be stored beside newer
    // tiles. An address under v/<build>/ never changes what it answers.
    const requests = files.map((file) => new Request(file, file.startsWith("v/") ? {} : { cache: "no-cache" }));
    for (let from = 0; from < requests.length; from += CHUNK) await cache.addAll(requests.slice(from, from + CHUNK));
    await cache.put(RECORD, new Response(JSON.stringify({ at: Date.now() })));
  } catch (error) {
    // A cache that was never complete is removed. One that was (of another project of this build) stands.
    if (!(await cache.match(RECORD))) await caches.delete(name);
    throw error;
  }
  // The other builds' caches go only now that this one is complete.
  const others = (await caches.keys()).filter((other) => other.startsWith(PREFIX) && other !== name);
  await Promise.all(others.map((other) => caches.delete(other)));
}

// Every message is answered, a failure too: a page waits for the reply.
async function answer(message) {
  if (message.type === "status") return status().catch(() => null);
  try {
    await inTurn(message);
    return { type: "kept", build: message.build, count: message.files.length };
  } catch (error) {
    return { type: "failed", build: message.build, error: String(error) };
  }
}

self.addEventListener("message", (event) => {
  const [port] = event.ports;
  event.waitUntil(answer(event.data).then((reply) => port.postMessage(reply)));
});

// The network first, so that the site online is as it was; what is kept only when the network fails.
self.addEventListener("fetch", (event) => {
  const { request } = event;
  if (request.method !== "GET" || new URL(request.url).origin !== self.location.origin) return;
  event.respondWith(
    fetch(request).catch(async (error) => {
      // The query is ignored: MapLibre asks for its worker with `?v=`, and the page is `present.html?project=…`.
      // That is safe because everything kept is a file of the site, and no query changes what the server answers
      // for a file. Nothing under /api is ever kept, so nothing there is matched.
      const kept = await caches.match(request, { ignoreSearch: true });
      if (kept) return kept;
      throw error;
    }),
  );
});
