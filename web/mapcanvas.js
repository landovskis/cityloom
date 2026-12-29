// The map on the city map page: MapLibre drawing the places on a plain ground. What the page decides is decided in the
// WebAssembly module. This turns what MapLibre does into the JSON events the module listens for, and what the
// module asks into calls on MapLibre.

import { AttributionControl, Map as MapLibreMap, ScaleControl } from "./vendor/maplibre-gl.mjs";

// MapLibre needs absolute addresses for what a style names.
const here = (path) => new URL(path, document.baseURI).href;

// Someone who asks for less motion gets the camera there at once.
const still = matchMedia("(prefers-reduced-motion: reduce)");
const ms = (duration) => (still.matches ? 0 : duration);

const themeNow = () => {
  const set = document.documentElement.dataset.theme;
  if (set === "light" || set === "dark") return set;
  return matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
};

// The ground the places are drawn on, one plain colour per theme (web/app.css's surface tokens).
const GROUND = { light: "#e2e7ec", dark: "#0f1317" };

function styleFor(theme) {
  return {
    version: 8,
    name: `CityLoom ${theme}`,
    glyphs: here("glyphs/") + "{fontstack}/{range}.pbf",
    // the theme, for the layers drawn one way on each (the context roads)
    state: { theme: { default: theme } },
    sources: {},
    layers: [{ id: "ground", type: "background", paint: { "background-color": GROUND[theme] } }],
  };
}

// Always an adapter: a map that cannot start (no WebGL) says `failed`, and the module shows why, rather than the page never mounting.
// `interactive` false is a canvas of the present page: it takes no input and its fits are at once.
export async function createMapCanvas(container, { interactive = true } = {}) {
  // The page's `#map-canvas` is the map's one stop for the keyboard, a group with the name its markup gives it.
  if (interactive) {
    const box = document.getElementById(container);
    box.tabIndex = 0;
    box.setAttribute("role", "group");
  }
  // What is said before the module listens waits for it.
  let listener = null;
  const queue = [];
  const emit = (event) => {
    const json = JSON.stringify(event);
    if (listener) listener(json);
    else queue.push(json);
  };
  const listen = (on) => {
    listener = on;
    queue.splice(0).forEach((json) => on(json));
  };

  let theme = themeNow();
  let map;
  try {
    map = new MapLibreMap({
      container,
      interactive,
      style: styleFor(theme),
      center: [0, 0],
      zoom: 1,
      maxZoom: 19,
      attributionControl: false,
      dragRotate: false,
      pitchWithRotate: false,
      touchPitch: false,
      keyboard: false, // the shortcuts are the page's
      boxZoom: false, // it takes every Shift-press, so no click would say one, and a Shift-press picks a street
    });
  } catch (error) {
    console.warn("The map could not start:", error);
    emit({ kind: "failed" });
    const nothing = () => {};
    return {
      setPlaces: nothing,
      setRestrictions: nothing,
      setDraft: nothing,
      setZoneTicks: nothing,
      setPieces: nothing,
      setCalming: nothing,
      setTransit: nothing,
      setContext: nothing,
      centre: () => new Float64Array([0, 0]),
      fit: nothing,
      setInsets: nothing,
      setEditable: nothing,
      setSelected: nothing,
      zoomBy: nothing,
      panBy: nothing,
      highlight: nothing,
      setImperial: nothing,
      listen,
    };
  }
  // The first style is ready as soon as it is loaded; the module has places to send from then on.
  map.once("style.load", () => emit({ kind: "ready" }));
  // MapLibre's canvas inside `#map-canvas` would be a second stop for the keyboard.
  map.getCanvas().setAttribute("tabindex", "-1");
  map.touchZoomRotate.disableRotation();
  map.addControl(
    new AttributionControl({
      // with nothing to press it open, the credit stays written out
      compact: interactive,
      customAttribution: '© <a href="https://www.openstreetmap.org/copyright">OpenStreetMap contributors</a>',
    }),
  );
  let scale = new ScaleControl({ unit: "metric" });
  map.addControl(scale, "bottom-left");
  window.cityloomMap = map;

  // The places: kept, so that a new style (a new theme) can have them put back.
  let places = null;
  let hot = null;
  let styled = false;
  // Which places can be edited, as the module last said; `null` until it has said, when every place is editable.
  // Kept, and put back whenever the places are drawn again: the module says it only when the set changes, and a
  // new style forgets feature-state.
  let editable = null;
  // The sources whose features carry a place's `hot` id (the places, and what is drawn beside them): each takes the
  // place's feature state.
  const idSources = ["places", "pieces", "calming", "transit", "curbside", "stops"];
  const idsOf = { places: [], pieces: [], calming: [], transit: [], curbside: [], stops: [] };
  const showEditable = () => {
    if (!styled || !editable) return;
    for (const name of idSources) {
      if (!map.getSource(name)) continue;
      for (const id of idsOf[name]) map.setFeatureState({ source: name, id }, { editable: editable.has(id) });
    }
  };
  // The streets selected, as the module last said, put back whenever the places are drawn again.
  let selected = new Set();
  const showSelected = () => {
    if (!styled || !map.getSource("places")) return;
    for (const id of selected) map.setFeatureState({ source: "places", id }, { selected: true });
  };
  const showHot = () => {
    if (!styled || !hot) return;
    for (const name of idSources)
      if (map.getSource(name)) map.setFeatureState({ source: name, id: hot }, { hot: true });
  };
  const showPlaces = () => {
    if (!styled || !places) return;
    const data = JSON.parse(places.data);
    idsOf.places = [...new Set(data.features.map((f) => f.properties.hot))]; // a street or a junction is also each of its joints
    const source = map.getSource("places");
    if (source) {
      source.setData(data);
    } else {
      map.addSource("places", { type: "geojson", data, promoteId: "hot" });
      for (const layer of JSON.parse(places.layers)) map.addLayer(layer);
      const drawn = () => emit({ kind: "drawn" });
      map.once("idle", drawn);
      // a draw that never ends (a worker or a glyph that never comes) must not leave the page's loader up
      setTimeout(drawn, 10_000);
    }
    if (!map.getSource("pieces")) showPieces();
    if (!map.getSource("calming")) showCalming();
    // what was shown before the places goes under their junction marks
    for (const [kept, name] of [
      [transit, "transit"],
      [curbside, "curbside"],
      [stops, "stops"],
    ])
      if (kept && map.getSource(name))
        for (const layer of JSON.parse(kept.layers)) map.moveLayer(layer.id, "places-junction");
    showHot();
    showEditable();
    showSelected();
  };
  // The restrictions and the outline being drawn: kept like the places, so a new style can have them put back.
  // The restrictions go under the places, the outline over everything.
  let restrictions = null;
  let draft = null;
  let zoneTicks = null;
  let pieces = null;
  let calming = null;
  let transit = null;
  let curbside = null;
  let stops = null;
  // The roads around the place: kept like the places, drawn right over the ground, under everything else. Not a
  // place: no `hot` id, so not among the sources a press or a hover asks.
  let context = null;
  // Draws what was kept, and gives back its features; `undefined` where there is nothing to draw it on yet.
  const show = (kept, name, before, promoteId) => {
    if (!styled || !kept) return undefined;
    const data = JSON.parse(kept.data);
    const source = map.getSource(name);
    if (source) {
      source.setData(data);
    } else {
      map.addSource(name, promoteId ? { type: "geojson", data, promoteId } : { type: "geojson", data });
      for (const layer of JSON.parse(kept.layers)) map.addLayer(layer, before);
    }
    return data.features;
  };
  // What is drawn of a street beside its line (its pieces, its traffic calming, its transit line, its curbside uses,
  // its stops) says its `hot` id, and takes its feature state.
  const showOfStreets = (kept, name, above) => {
    const features = show(kept, name, above, "hot");
    if (!features) return;
    idsOf[name] = [...new Set(features.map((f) => f.properties.hot))];
    showHot();
    showEditable();
    showSelected();
  };
  // The pieces lie over the streets, under the ground of the junctions (a press there opens the junction) and every
  // mark. Two of their layers draw the places' source, so they wait for it: `showPlaces` calls this again.
  const showPieces = () => {
    const above = map.getLayer("calming-slab-light") ? "calming-slab-light" : "places-ground";
    if (map.getSource("places")) showOfStreets(pieces, "pieces", above);
  };
  // The traffic calming lies on the pieces, under the ground of the junctions and every mark; it waits for the places
  // as the pieces do.
  const showCalming = () => {
    if (map.getSource("places")) showOfStreets(calming, "calming", "places-ground");
  };
  const showBesides = (kept, name, under = []) => {
    // over the streets, under the junction marks, the zone boundaries and the outline being drawn (a press on a use's
    // first metres, on the junction's ground, opens the junction, as one on the street's line there does)
    const above = [...under, "places-junction", "zone-ticks-casing", "draft-fill"].find((id) => map.getLayer(id));
    showOfStreets(kept, name, above);
  };
  // The Transit layer runs along both sides of the street, outside it, over its pieces and calming, and under the uses
  // and stops where those came first. A press on its lines goes to their street (`hotAt`, after all else).
  const showTransit = () => showBesides(transit, "transit", ["curbside-casing", "stops-platform"]);
  const showCurbside = () => showBesides(curbside, "curbside");
  const showStops = () => showBesides(stops, "stops");
  const showRestrictions = () =>
    show(restrictions, "restrictions", map.getLayer("places-casing") ? "places-casing" : undefined);
  const showZoneTicks = () => show(zoneTicks, "zone-ticks", map.getLayer("draft-fill") ? "draft-fill" : undefined);
  const showDraft = () => show(draft, "draft", undefined);
  const showContext = () => {
    if (!styled || !context) return;
    const order = map.getLayersOrder();
    show(context, "context", order[order.indexOf("ground") + 1]);
  };
  map.on("style.load", () => {
    styled = true;
    // a flip of the theme before the style had loaded
    map.setGlobalStateProperty("theme", theme);
    showContext();
    showRestrictions();
    showPlaces();
    showTransit();
    showCurbside();
    showStops();
    showZoneTicks();
    showDraft();
  });

  // A flip of the theme recolours the ground; what is drawn on it stays.
  const retheme = () => {
    const next = themeNow();
    if (next === theme) return;
    theme = next;
    map.setPaintProperty("ground", "background-color", GROUND[next]);
    if (styled) map.setGlobalStateProperty("theme", next);
  };
  new MutationObserver(retheme).observe(document.documentElement, {
    attributes: true,
    attributeFilter: ["data-theme"],
  });
  matchMedia("(prefers-color-scheme: dark)").addEventListener("change", retheme);

  // What is under the pointer: a junction before a street.
  const near = (point) => [
    [point.x - 6, point.y - 6],
    [point.x + 6, point.y + 6],
  ];
  const hotAt = (point) => {
    // A junction (anywhere on its ground, never less than its unseen 24-pixel target) before a street, a street
    // before what lies beside it, and last the Transit layer's lines, which can lie over a neighbouring street. The
    // junction is taken under the pointer alone: its target is already 24 pixels, and a reach round the pointer would
    // add to it and cover a short street between two junctions.
    const order = [
      "places-junction-hit",
      "places-ground",
      "places-street",
      "stops-dot",
      "stops-platform",
      "curbside-fill",
      "transit-line-light",
      "transit-line-dark",
      "transit-unknown-light",
      "transit-unknown-dark",
    ];
    const junction = new Set(["places-junction-hit", "places-ground"]);
    const layers = order.filter((id) => map.getLayer(id));
    if (!layers.length) return null;
    const targets = layers.filter((id) => junction.has(id));
    const rest = layers.filter((id) => !junction.has(id));
    const found = [
      ...(targets.length ? map.queryRenderedFeatures([point.x, point.y], { layers: targets }) : []),
      ...(rest.length ? map.queryRenderedFeatures(near(point), { layers: rest }) : []),
    ];
    for (const id of order) {
      const feature = found.find((f) => f.layer.id === id);
      if (feature) return feature.properties.hot;
    }
    return null;
  };
  // The part of the map the panels leave open, as the module last said what floats over it: top, right, bottom, left.
  let insets = [0, 0, 0, 0];
  const emitView = () => {
    emit({ kind: "zoom", zoom: map.getZoom() });
    const box = map.getContainer();
    const [w, h] = [box.clientWidth, box.clientHeight];
    if (!w || !h) return; // a map with no size has no view to hold anything
    let [top, right, bottom, left] = insets;
    if (left + right >= w || top + bottom >= h) [top, right, bottom, left] = [0, 0, 0, 0]; // the panels cover it all: the whole map is open
    const nw = map.unproject([left, top]);
    const se = map.unproject([w - right, h - bottom]);
    emit({ kind: "view", bounds: [nw.lng, se.lat, se.lng, nw.lat] });
  };
  map.on("moveend", emitView);
  map.on("resize", emitView);
  let over = null;
  const showCursor = () => {
    map.getCanvas().style.cursor = over && (!editable || editable.has(over)) ? "pointer" : "";
  };
  map.on("mousemove", (e) => {
    const now = hotAt(e.point);
    if (now === over) return;
    over = now;
    showCursor();
    emit({ kind: "hover", hot: now });
  });
  // Leaving the map puts out only what the map itself lit: a row of the list the pointer is on now has lit its
  // own place, and the browser says this after the row's pointerenter.
  map.getCanvas().addEventListener("mouseleave", () => {
    if (over === null) return;
    over = null;
    emit({ kind: "hover", hot: null });
  });
  // A property of the first feature of `layer` near the point, if the layer is there.
  const firstIn = (point, layer, property) => {
    if (!map.getLayer(layer)) return null;
    const feature = map.queryRenderedFeatures(near(point), { layers: [layer] })[0];
    return feature ? feature.properties[property] : null;
  };
  // The corner of the outline being drawn near the point: the first corner before a later one, so that a small
  // outline can still be closed on it.
  const draftCornerAt = (point) => {
    if (!map.getLayer("draft-vertex")) return null;
    const found = map.queryRenderedFeatures(near(point), { layers: ["draft-vertex"] });
    const feature = found.find((f) => f.properties.i === 0) ?? found[0];
    return feature ? feature.properties.i : null;
  };
  // Whether the last press of the left button on the map took a corner: the click that follows it is that drag's,
  // not a press. Every left press on the map sets it again, so it never holds back a later click.
  let pressedCorner = false;
  // A press says where it was and what is there; the module decides what it means.
  map.on("click", (e) => {
    if (pressedCorner) {
      pressedCorner = false;
      return;
    }
    // A press with Shift held picks a street for the selection instead of opening it.
    if (e.originalEvent?.shiftKey) {
      emit({ kind: "toggle", at: [e.lngLat.lng, e.lngLat.lat], hot: hotAt(e.point), vertex: draftCornerAt(e.point) });
      return;
    }
    emit({
      kind: "press",
      at: [e.lngLat.lng, e.lngLat.lat],
      hot: hotAt(e.point),
      area: firstIn(e.point, "areas-fill", "area"),
      vertex: draftCornerAt(e.point),
    });
  });
  // A corner of the selected restriction dragged: the map does not pan under it, and the module is told where it
  // is at each move and when it is let go. The window hears the drag, so a corner let go off the map still ends
  // it, as does a release the page never heard (the button is up at the next move) or the window losing focus;
  // those end it where it was last. A corner pressed and let go without a move stays where it is.
  let dragging = null;
  let last = null;
  let moved = false;
  const lngLatOf = (e) => {
    const box = map.getCanvas().getBoundingClientRect();
    const at = map.unproject([e.clientX - box.left, e.clientY - box.top]);
    return [at.lng, at.lat];
  };
  const dragEnd = (at) => {
    window.removeEventListener("mousemove", dragMove);
    window.removeEventListener("mouseup", dragUp);
    window.removeEventListener("blur", dragLost);
    const corner = dragging;
    dragging = null;
    emit({ kind: "vertex", ...corner, at, done: true });
  };
  const dragMove = (e) => {
    if ((e.buttons & 1) === 0) return dragEnd(last);
    last = lngLatOf(e);
    moved = true;
    emit({ kind: "vertex", ...dragging, at: last, done: false });
  };
  const dragUp = (e) => {
    if (e.button === 0) dragEnd(moved ? lngLatOf(e) : last);
  };
  const dragLost = () => dragEnd(last);
  map.on("mousedown", (e) => {
    if (dragging || e.originalEvent.button !== 0) return;
    pressedCorner = false;
    if (!map.getLayer("areas-vertex")) return;
    const feature = map.queryRenderedFeatures(near(e.point), { layers: ["areas-vertex"] })[0];
    if (!feature) return;
    e.preventDefault();
    pressedCorner = true;
    dragging = { area: feature.properties.area, index: feature.properties.i };
    last = feature.geometry.coordinates;
    moved = false;
    window.addEventListener("mousemove", dragMove);
    window.addEventListener("mouseup", dragUp);
    window.addEventListener("blur", dragLost);
  });
  // A move that came from the person's own pointer or wheel, not from the page.
  map.on("movestart", (e) => {
    if (e.originalEvent) emit({ kind: "moved" });
  });

  return {
    setPlaces(layers, data) {
      places = { layers, data };
      showPlaces();
    },
    setRestrictions(layers, data) {
      restrictions = { layers, data };
      showRestrictions();
    },
    setZoneTicks(layers, data) {
      zoneTicks = { layers, data };
      showZoneTicks();
    },
    setPieces(layers, data) {
      pieces = { layers, data };
      showPieces();
    },
    setCalming(layers, data) {
      calming = { layers, data };
      showCalming();
    },
    setTransit(layers, data) {
      transit = { layers, data };
      showTransit();
    },
    setCurbside(layers, data) {
      curbside = { layers, data };
      showCurbside();
    },
    setStops(layers, data) {
      stops = { layers, data };
      showStops();
    },
    setContext(layers, data) {
      context = { layers, data };
      showContext();
    },
    setDraft(layers, data) {
      draft = { layers, data };
      showDraft();
    },
    centre() {
      const c = map.getCenter();
      return new Float64Array([c.lng, c.lat]);
    },
    // `bounds` is west, south, east, north and `insets` top, right, bottom, left, as numbers.
    fit([west, south, east, north], [top, right, bottom, left]) {
      map.fitBounds(
        [
          [west, south],
          [east, north],
        ],
        { padding: { top, right, bottom, left }, duration: interactive ? ms(300) : 0 },
      );
    },
    setInsets(next) {
      insets = Array.from(next);
      emitView();
    },
    setEditable(hot) {
      editable = new Set(hot);
      showEditable();
      showCursor();
    },
    setSelected(hot) {
      const before = selected;
      selected = new Set(hot);
      if (!styled || !map.getSource("places")) return;
      for (const id of before)
        if (!selected.has(id)) map.setFeatureState({ source: "places", id }, { selected: false });
      for (const id of selected) if (!before.has(id)) map.setFeatureState({ source: "places", id }, { selected: true });
    },
    zoomBy(factor) {
      map.easeTo({ zoom: map.getZoom() + Math.log2(factor), duration: ms(200) });
    },
    // A positive dx moves the view east, a positive dy south.
    panBy(dx, dy) {
      map.panBy([dx, dy], { duration: ms(150) });
    },
    highlight(next) {
      if (styled && hot)
        for (const name of idSources)
          if (map.getSource(name)) map.setFeatureState({ source: name, id: hot }, { hot: false });
      hot = next;
      showHot();
    },
    setImperial(imperial) {
      map.removeControl(scale);
      scale = new ScaleControl({ unit: imperial ? "imperial" : "metric" });
      map.addControl(scale, "bottom-left");
    },
    listen,
  };
}
