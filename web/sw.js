// The offline worker (CLM-127): answers from the offline copies when the network fails. The pages write those copies
// (crates/util/cityloom_util_browser/src/offline.rs, in the WebAssembly module); this only matches, as mapcanvas.js only draws. It is served
// unversioned at the site's root, so that the pages of every build register it there and its scope is the whole site.
//
// One cache per build, `cityloom-<build>`. A cache is complete once it holds the record of when its keep completed.
// A first keep that the browser kills leaves a partial cache with no record: it may still answer matches, and the next
// complete keep removes it. Paths under /v/ are unique to a build, so versions of the code cannot mix.

// What a copy may hold (crates/util/cityloom_util_browser/src/offline.rs has the same, and a test holds them equal). Every other address, the
// server's API and the other pages with it, is never answered by this worker.
const KEPT_FILES = new Set(["present.html", "boot.js"]);
const KEPT_FOLDERS = ["v/", "data/", "glyphs/"];
function keepable(path) {
  return KEPT_FILES.has(path) || KEPT_FOLDERS.some((folder) => path.startsWith(folder));
}

self.addEventListener("install", () => self.skipWaiting());
self.addEventListener("activate", (event) => event.waitUntil(self.clients.claim()));

// The query is ignored: MapLibre asks for its worker with `?v=`, and the page is `present.html?project=…`. That is
// safe because everything kept is a file of the site, and no query changes what the server answers for a file.
//
// The complete copy of the build this worker was registered for answers first: an older one may stay beside it (where
// another project's tiles could not be fetched), and its page must not stand in for the newer one. Any copy answers
// for what that one does not hold.
const PREFIX = "cityloom-";
const RECORD = "/cityloom-kept";
const BUILD = new URL(self.location.href).searchParams.get("build");
async function kept(request) {
  const own = PREFIX + BUILD;
  if (await caches.has(own)) {
    const cache = await caches.open(own);
    const copy = (await cache.match(RECORD)) && (await cache.match(request, { ignoreSearch: true }));
    if (copy) return copy;
  }
  return caches.match(request, { ignoreSearch: true });
}

// The network first, so that the site online is as it was; what is kept only when the network fails, a server's error
// (5xx) counting as a failure.
async function networkThenKept(request) {
  let answer;
  try {
    answer = await fetch(request);
  } catch (error) {
    const copy = await kept(request);
    if (copy) return copy;
    throw error;
  }
  if (answer.status < 500) return answer;
  return (await kept(request)) ?? answer;
}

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
  event.respondWith(networkThenKept(request));
});
