// The offline worker (CLM-127): answers from the offline copies when the network fails. The pages write those copies
// (shared/offline.rs, in the WebAssembly module); this only matches, as mapcanvas.js only draws. It is served
// unversioned at the site's root, so that the pages of every build register it there and its scope is the whole site.
//
// One cache per build, `cityloom-<build>`. A cache is complete once it holds the record of when its keep completed.
// A first keep that the browser kills leaves a partial cache with no record: it may still answer matches, and the next
// complete keep removes it. Paths under /v/ are unique to a build, so versions of the code cannot mix.

// What a copy may hold (shared/offline.rs has the same, and a test holds them equal). Every other address, the
// server's API and the other pages with it, is never answered by this worker.
const KEPT_FILES = ["present.html", "boot.js"];
const KEPT_FOLDERS = ["v/", "data/", "glyphs/"];
function keepable(path) {
  return KEPT_FILES.includes(path) || KEPT_FOLDERS.some((folder) => path.startsWith(folder));
}

self.addEventListener("install", () => self.skipWaiting());
self.addEventListener("activate", (event) => event.waitUntil(self.clients.claim()));

// The network first, so that the site online is as it was; what is kept only when the network fails.
self.addEventListener("fetch", (event) => {
  const { request } = event;
  const url = new URL(request.url);
  if (request.method !== "GET" || url.origin !== self.location.origin) return;
  if (!keepable(url.pathname.slice(1))) return;
  // A keep's own requests reach the network or fail: an older copy must not be kept as the new one. They are passed
  // on, not left alone: a browser test can then fail or hold one (a route sees a worker's requests only).
  if (request.headers.has("x-cityloom-keep")) {
    event.respondWith(fetch(request));
    return;
  }
  event.respondWith(
    fetch(request).catch(async (error) => {
      // The query is ignored: MapLibre asks for its worker with `?v=`, and the page is `present.html?project=…`.
      // That is safe because everything kept is a file of the site, and no query changes what the server answers
      // for a file.
      const kept = await caches.match(request, { ignoreSearch: true });
      if (kept) return kept;
      throw error;
    }),
  );
});
