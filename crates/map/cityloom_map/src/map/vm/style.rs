//! The layers the places are drawn with on the map. Widths are in metres on the ground, so the layers
//! depend on the latitude of the place; the colours are the page's own.

use serde_json::{Value, json};

use crate::map::vm::transit::LINES;
use crate::street::model::CalmingKind;
use cityloom_transitmodel::map::{Band, Line};

/// The name of the GeoJSON source the layers draw.
pub const SOURCE: &str = "places";

/// What the colours say: a place that works, one that has been changed, one that needs attention.
pub const OK: &str = "#4b6b8a";
pub const CHANGED: &str = "#2563eb";
pub const BAD: &str = "#dc2626";
/// The mark down a changed street, or in a junction that needs attention: dark, so that it is told from the
/// status colours by its lightness and its shape, not by a hue (WCAG 1.4.1).
const MARK: &str = "#111827";
/// The place the pointer or the focus is on.
const HOT: &str = "#f59e0b";
/// The line down a selected street: dark blue, on the street whatever its colour.
const SELECTED: &str = "#1d4ed8";
/// The edge of the place the pointer or the focus is on: dark where the road's own edge is white, so the highlight
/// is not carried by its hue alone.
const HOT_OUTLINE: &str = "#111827";
/// How opaque a place is drawn when it is not editable (not wholly in the open view): a disabled control is exempt
/// from the contrast rule, and the cue is not carried by this alone (the pointer is not a hand over it, and a press
/// says why it opens nothing).
const MUTED: f64 = 0.35;
/// How big a junction's marker is drawn, in pixels, at every zoom: the streets meeting there show its ground, the
/// marker only where to press. Its press target is the junction's ground, never less than 24 pixels across.
const JUNCTION_MARK_PX: f64 = 5.0;
/// How narrow a street's fill is ever drawn, in pixels, however far out the map is zoomed.
const STREET_MIN_PX: f64 = 2.5;
/// How much wider than its fill a street's white casing is drawn, in pixels, and so how narrow it ever is.
const CASING_PX: f64 = 3.0;
/// A street that has what the rule of an area it is inside does not allow. `web/app.css`'s `.dot-conflict`
/// repeats it.
pub const CONFLICT: &str = "#db2777";
/// The restrictions' source, and the outline being drawn's.
pub const AREAS: &str = "restrictions";
pub const DRAFT: &str = "draft";
/// The zone boundaries' source.
pub const ZONE_TICKS: &str = "zone-ticks";
/// The curbside uses' source, and the transit stops'.
pub const CURBSIDE: &str = "curbside";
pub const STOPS: &str = "stops";
/// The Transit layer's source.
pub const TRANSIT: &str = "transit";
/// The casing under a transit line on each theme: a border on both sides of it, which sets the line apart from the
/// ground, from the street's own white casing and from whatever else it crosses.
pub const TRANSIT_CASING_LIGHT: &str = "#ffffff";
pub const TRANSIT_CASING_DARK: &str = "#0f1317";
/// How wide that border is, in pixels, on each side of each of a street's two transit lines.
pub const TRANSIT_BORDER_PX: f64 = 1.5;
/// The dash and the gap of a line of unknown frequency, in line widths.
pub const TRANSIT_DASHES: [f64; 2] = [2.0, 1.5];
/// How wide `places-plan-edge` draws a street's status in colour, in pixels, on each side outside its casing.
const PLAN_EDGE_PX: f64 = 3.0;
/// A transit line's `band` in the data.
pub fn transit_band(line: Line) -> &'static str {
    match line {
        Line::Band(Band::Under5) => "under5",
        Line::Band(Band::From5) => "from5",
        Line::Band(Band::From10) => "from10",
        Line::Band(Band::From20) => "from20",
        Line::Unknown => "unknown",
    }
}

/// How wide each of a street's two transit lines is drawn, in pixels at every zoom: wider the more buses, so a band is not told by its
/// colour alone. A line of unknown frequency is told by its dashes.
pub fn transit_width(line: Line) -> f64 {
    match line {
        Line::Band(Band::Under5) => 2.0,
        Line::Band(Band::From5) => 3.5,
        Line::Band(Band::From10) => 5.0,
        Line::Band(Band::From20) => 7.0,
        Line::Unknown => 3.0,
    }
}

/// A transit line's colour on the light theme or the dark one: one hue, further from the ground the more buses, and a
/// grey where the frequency is unknown.
pub fn transit_colour(line: Line, on_dark: bool) -> &'static str {
    let (light, dark) = match line {
        Line::Band(Band::Under5) => ("#9333ea", "#a855f7"),
        Line::Band(Band::From5) => ("#7e22ce", "#c084fc"),
        Line::Band(Band::From10) => ("#6b21a8", "#d8b4fe"),
        Line::Band(Band::From20) => ("#3b0764", "#f3e8ff"),
        Line::Unknown => ("#4b5563", "#9ca3af"),
    };
    if on_dark { dark } else { light }
}
/// The streets' pieces' source, and the zoom they are drawn from.
pub const PIECES: &str = "pieces";
use cityloom_util_ports_model::ports::PIECES_MIN_ZOOM;
/// The line round every piece on each theme's ground: a fill alone may be too close to the ground, so this is what sets
/// a piece apart from it (3:1, WCAG 1.4.11).
pub const PIECE_EDGE_LIGHT: &str = "#4b5563";
pub const PIECE_EDGE_DARK: &str = "#9aa4b0";
/// Each kind of piece (`KINDS`): its colour in the street editor (`--k-<id>`), on the light theme and on the dark one.
const PIECE_FILLS: [(&str, &str, &str); 18] = [
    ("sidewalk", "#cfd7de", "#27303a"),
    ("planting", "#a5d696", "#3c6a39"),
    ("bike", "#7fd3c3", "#2f7468"),
    ("travel", "#c3cbd3", "#333c45"),
    ("bus", "#f2a99b", "#8a4b43"),
    ("parking", "#b4bdc7", "#3d4750"),
    ("median", "#93c98a", "#3f7438"),
    ("loading", "#f6d777", "#8a7a2b"),
    ("shoulder", "#cbd3db", "#232b33"),
    ("bikerack", "#cdd6e2", "#46525f"),
    ("bikeshare", "#b5c7e8", "#3f5a85"),
    ("pole", "#9aa4b0", "#75808c"),
    ("busshelter", "#f6c9bf", "#7a4039"),
    ("busstation", "#eeb8ab", "#6d3832"),
    ("bench", "#d8c8ad", "#6e5d48"),
    ("terrace", "#f1dca0", "#7d6a30"),
    ("streetlamp", "#d9dcc0", "#5d6148"),
    ("buffer", "#bdb8ae", "#4d4a45"),
];
/// The traffic calming's source, drawn from `PIECES_MIN_ZOOM`.
pub const CALMING: &str = "calming";
/// The edges of the calming marks, on each theme's ground: they lie over the pieces, so they stand out from those as
/// well as from the ground (3:1, WCAG 1.4.11).
pub const CALMING_INK_LIGHT: &str = "#111827";
pub const CALMING_INK_DARK: &str = "#f9fafb";
/// A raised table's ramp lines, on its slab.
pub const CALMING_RAMP_LIGHT: &str = "#111827";
pub const CALMING_RAMP_DARK: &str = "#111827";
/// A raised crossing's zebra bars, on its slab, and a modal filter's bollards, on its.
pub const CALMING_BAR_LIGHT: &str = "#ffffff";
pub const CALMING_BAR_DARK: &str = "#1e1b4b";
pub const CALMING_BOLLARD_LIGHT: &str = "#ffffff";
pub const CALMING_BOLLARD_DARK: &str = "#0f172a";

/// The slab of a calming element of `kind`, on the light theme or the dark one. Each kind has its own, but none is
/// told apart by its colour alone: `calming_layers` gives each a shape of its own too.
pub fn calming_fill(kind: CalmingKind, on_dark: bool) -> &'static str {
    let (light, dark) = match kind {
        CalmingKind::Table => ("#b45309", "#fbbf24"),
        CalmingKind::Crossing => ("#6d28d9", "#c4b5fd"),
        CalmingKind::Chicane => ("#15803d", "#86efac"),
        CalmingKind::ModalFilter => ("#334155", "#cbd5e1"),
    };
    if on_dark { dark } else { light }
}
/// The roads around the place, drawn as context under everything else.
pub const CONTEXT: &str = "context";
/// The context roads' colour on each theme's ground: seen, but quieter than a place.
pub const CONTEXT_LIGHT: &str = "#b4bcc5";
pub const CONTEXT_DARK: &str = "#3a434d";
/// The layers `web/mapcanvas.js` asks what the pointer is on: keep these names in step with it.
pub const AREAS_FILL: &str = "areas-fill";
pub const AREAS_VERTEX: &str = "areas-vertex";
pub const DRAFT_VERTEX: &str = "draft-vertex";
/// Each rule (by `Rule::id`): its colour, and how its outline is dashed (none: solid), so that a rule is not told
/// by its colour alone.
const RULES: [(&str, &str, Option<[f64; 4]>); 4] = [
    ("car_free", "#15803d", None),
    ("bus_and_bike_only", "#0e7490", Some([4.0, 2.0, 4.0, 2.0])),
    ("speed_limit", "#b45309", Some([1.0, 2.0, 1.0, 2.0])),
    ("no_parking_or_loading", "#6d28d9", Some([4.0, 2.0, 1.0, 2.0])),
];

/// MapLibre's zoom 0 shows the earth on one 512-pixel tile: this many pixels to a metre there, at this
/// latitude. A width in metres is that times two to the zoom.
fn pixels_per_metre_at_zoom_0(lat: f64) -> f64 {
    512.0 / (40_075_016.686 * lat.to_radians().cos())
}

/// A property in metres, drawn at least `min_px` wide (plus `extra_px`), growing with the zoom as the
/// ground does. MapLibre allows `zoom` only as the input of a top-level `interpolate`, so the metres to
/// pixels scale is taken at the two ends of the zoom range and the base-2 interpolation in between is exact
/// (apart from the floor, which the interpolation blends: at most `min_px` too wide at low zooms).
fn metres(property: &str, lat: f64, min_px: f64, extra_px: f64) -> Value {
    let k = pixels_per_metre_at_zoom_0(lat);
    let at = |scale: f64| json!(["+", ["max", min_px, ["*", ["get", property], k * scale]], extra_px]);
    json!(["interpolate", ["exponential", 2], ["zoom"], 0, at(1.0), 24, at(2f64.powi(24))])
}

/// The colour of a place: the highlight where the pointer is, else red where it needs attention, else the
/// conflict tint where it breaks an area's rule, else the one its status says.
fn colour() -> Value {
    json!([
        "case",
        ["boolean", ["feature-state", "hot"], false],
        HOT,
        ["==", ["get", "status"], "bad"],
        BAD,
        ["boolean", ["get", "conflict"], false],
        CONFLICT,
        ["match", ["get", "status"], "changed", CHANGED, OK]
    ])
}

/// `white`, or the dark outline where the place is the highlighted one.
fn edge() -> Value {
    json!(["case", ["boolean", ["feature-state", "hot"], false], HOT_OUTLINE, "#ffffff"])
}

/// `full` where the place is editable (also before the map has been told which are), else `MUTED`.
fn opacity(full: f64) -> Value {
    json!(["case", ["boolean", ["feature-state", "editable"], true], full, MUTED])
}

/// `full` where the place is editable (also before the map has been told which are), else nothing: for what would show
/// lighter where it overlaps a muted place's translucent lines.
fn only_editable(full: f64) -> Value {
    json!(["case", ["boolean", ["feature-state", "editable"], true], full, 0])
}

/// The layers, as JSON, for a place at this latitude.
pub fn layers(lat: f64) -> String {
    json!([
        {
            "id": "places-casing", "type": "line", "source": SOURCE,
            "filter": ["==", ["geometry-type"], "LineString"],
            "layout": { "line-cap": "butt", "line-join": "round" },
            "paint": { "line-color": edge(), "line-opacity": opacity(0.9), "line-width": metres("width_m", lat, CASING_PX, CASING_PX) }
        },
        // Where streets meet, rounded (`overlay::joints`): the casing's disc under every street's line, so streets meeting
        // share one outline round the ground they cover. A street's own disc lies under the lines and fills only the gap
        // their square ends leave, so it never paints over another street; a junction's is its ground, over the
        // streets' ends, lit and opened with the junction. Not drawn where muted: over translucent lines it would show
        // as a lighter disc.
        {
            "id": "places-joint-casing", "type": "circle", "source": SOURCE,
            "filter": ["has", "joint_m"],
            "paint": { "circle-color": edge(), "circle-opacity": only_editable(0.9), "circle-radius": metres("joint_m", lat, CASING_PX / 2.0, CASING_PX / 2.0) }
        },
        // Where three streets or more meet, the shape their ends make (`overlay::Join::Middle`): its outline under
        // every street's line, so only its outer half shows where the shape spans the gap between two streets, as
        // wide past its edge as a street's casing is.
        {
            "id": "places-middle-casing", "type": "line", "source": SOURCE,
            "filter": ["==", ["geometry-type"], "Polygon"],
            "layout": { "line-join": "round" },
            "paint": { "line-color": edge(), "line-opacity": only_editable(0.9), "line-width": CASING_PX }
        },
        {
            "id": "places-joint", "type": "circle", "source": SOURCE,
            "filter": ["all", ["has", "joint_m"], ["!", ["has", "ground"]]],
            "paint": { "circle-color": colour(), "circle-opacity": only_editable(1.0), "circle-radius": metres("joint_m", lat, STREET_MIN_PX / 2.0, 0.0) }
        },
        // Where three streets or more meet that are not a junction, the shape between their ends, under their lines:
        // its corners are theirs, so it fills only the gaps between them and each street keeps its own colour to its
        // end. Its own (`m-`), never lit, in the plain colour.
        {
            "id": "places-middle", "type": "fill", "source": SOURCE,
            "filter": ["all", ["==", ["geometry-type"], "Polygon"], ["!", ["has", "ground"]]],
            "paint": { "fill-color": colour(), "fill-opacity": only_editable(1.0) }
        },
        {
            "id": "places-street", "type": "line", "source": SOURCE,
            "filter": ["==", ["geometry-type"], "LineString"],
            "layout": { "line-cap": "butt", "line-join": "round" },
            "paint": { "line-color": colour(), "line-opacity": opacity(1.0), "line-width": metres("width_m", lat, STREET_MIN_PX, 0.0) }
        },
        // A junction's ground where three of its streets or more meet: the shape over their ends, lit and opened
        // with the junction (`web/mapcanvas.js`'s `hotAt` takes it at the pointer).
        {
            "id": "places-ground", "type": "fill", "source": SOURCE,
            "filter": ["all", ["==", ["geometry-type"], "Polygon"], ["has", "ground"]],
            "paint": { "fill-color": colour(), "fill-opacity": only_editable(1.0) }
        },
        {
            "id": "places-junction-ground", "type": "circle", "source": SOURCE,
            "filter": ["all", ["has", "joint_m"], ["has", "ground"]],
            "paint": { "circle-color": colour(), "circle-opacity": only_editable(1.0), "circle-radius": metres("joint_m", lat, STREET_MIN_PX / 2.0, 0.0) }
        },
        {
            "id": "places-pedestrian", "type": "line", "source": SOURCE,
            "filter": ["all", ["==", ["geometry-type"], "LineString"], ["==", ["get", "class"], "pedestrian"]],
            "layout": { "line-cap": "round", "line-join": "round" },
            "paint": { "line-color": "#ffffff", "line-opacity": opacity(1.0), "line-width": 2, "line-dasharray": [0.1, 2.5] }
        },
        {
            "id": "places-conflict", "type": "line", "source": SOURCE,
            "filter": ["all", ["==", ["geometry-type"], "LineString"], ["boolean", ["get", "conflict"], false]],
            "layout": { "line-cap": "butt", "line-join": "round" },
            "paint": { "line-color": "#ffffff", "line-opacity": opacity(1.0), "line-width": 2, "line-dasharray": [1, 2] }
        },
        {
            "id": "places-junction", "type": "circle", "source": SOURCE,
            "filter": ["has", "radius_m"],
            "paint": {
                "circle-color": colour(), "circle-opacity": opacity(1.0), "circle-radius": JUNCTION_MARK_PX,
                "circle-stroke-color": edge(), "circle-stroke-opacity": opacity(1.0), "circle-stroke-width": 1.5
            }
        },
        // Where a press opens the junction (`web/mapcanvas.js`'s `hotAt`): unseen, over its ground.
        {
            "id": "places-junction-hit", "type": "circle", "source": SOURCE,
            "filter": ["has", "radius_m"],
            "paint": { "circle-opacity": 0, "circle-radius": metres("radius_m", lat, 12.0, 0.0) }
        },
        // What is not told by the colour alone: a changed street has a thin dark line down it, one needing attention
        // dark dashes, a changed junction a light dot and one needing attention a dark one.
        {
            "id": "places-changed", "type": "line", "source": SOURCE,
            "filter": ["all", ["==", ["geometry-type"], "LineString"], ["==", ["get", "status"], "changed"]],
            "layout": { "line-cap": "butt", "line-join": "round" },
            "paint": { "line-color": MARK, "line-opacity": opacity(0.8), "line-width": 1.2 }
        },
        {
            "id": "places-bad", "type": "line", "source": SOURCE,
            "filter": ["all", ["==", ["geometry-type"], "LineString"], ["==", ["get", "status"], "bad"]],
            "layout": { "line-cap": "butt", "line-join": "round" },
            "paint": { "line-color": MARK, "line-opacity": opacity(0.9), "line-width": 1.6, "line-dasharray": [2, 1.5] }
        },
        {
            "id": "places-changed-dot", "type": "circle", "source": SOURCE,
            "filter": ["all", ["has", "radius_m"], ["==", ["get", "status"], "changed"]],
            "paint": { "circle-color": "#ffffff", "circle-opacity": opacity(1.0), "circle-radius": 2.2 }
        },
        {
            "id": "places-bad-dot", "type": "circle", "source": SOURCE,
            "filter": ["all", ["has", "radius_m"], ["==", ["get", "status"], "bad"]],
            "paint": { "circle-color": MARK, "circle-opacity": opacity(1.0), "circle-radius": 2.4 }
        },
        // A selected street: a dashed line down it, in a colour of its own (feature-state `selected`, set by the page).
        {
            "id": "places-selected", "type": "line", "source": SOURCE,
            "filter": ["==", ["geometry-type"], "LineString"],
            "layout": { "line-cap": "butt", "line-join": "round" },
            "paint": { "line-color": SELECTED, "line-opacity": ["case", ["boolean", ["feature-state", "selected"], false], opacity(1.0), 0], "line-width": 3, "line-dasharray": [1.5, 1] }
        }
    ])
    .to_string()
}

/// The colour of an area, by its rule.
fn rule_colour() -> Value {
    let mut m = vec![json!("match"), json!(["get", "rule"])];
    for (id, colour, _) in RULES {
        m.push(json!(id));
        m.push(json!(colour));
    }
    m.push(json!(OK));
    Value::Array(m)
}

/// The restrictions' layers: a fill tinted by rule (stronger where selected), an outline a rule with that rule's
/// dash, and the selected one's corners to drag.
pub fn area_layers() -> String {
    let selected = json!(["boolean", ["get", "selected"], false]);
    let mut layers = vec![json!({
        "id": AREAS_FILL, "type": "fill", "source": AREAS,
        "filter": ["==", ["geometry-type"], "Polygon"],
        "paint": { "fill-color": rule_colour(), "fill-opacity": ["case", selected, 0.3, 0.15] }
    })];
    for (id, colour, dash) in RULES {
        let mut paint = json!({ "line-color": colour, "line-width": ["case", selected, 3.5, 2] });
        if let Some(d) = dash {
            paint["line-dasharray"] = json!(d);
        }
        layers.push(json!({
            "id": format!("areas-line-{id}"), "type": "line", "source": AREAS,
            "filter": ["all", ["==", ["geometry-type"], "Polygon"], ["==", ["get", "rule"], id]],
            "paint": paint
        }));
    }
    layers.push(json!({
        "id": AREAS_VERTEX, "type": "circle", "source": AREAS,
        "filter": ["==", ["geometry-type"], "Point"],
        "paint": { "circle-radius": 6, "circle-color": "#ffffff", "circle-stroke-color": HOT_OUTLINE, "circle-stroke-width": 2 }
    }));
    Value::Array(layers).to_string()
}

/// The zone boundaries: a short dark bar across the street on a white casing, so that it reads on any ground (3:1
/// without hue; the canvas does not follow forced colours, so the zone count is also said in text).
pub fn zone_tick_layers() -> String {
    let line = |id: &str, colour: &str, width: f64, opacity: f64| {
        json!({
            "id": id, "type": "line", "source": ZONE_TICKS,
            "layout": { "line-cap": "butt" },
            "paint": { "line-color": colour, "line-width": width, "line-opacity": opacity }
        })
    };
    Value::Array(vec![line("zone-ticks-casing", "#ffffff", 5.0, 0.9), line(ZONE_TICKS, MARK, 2.5, 1.0)]).to_string()
}

/// The colour of a curbside use, by its id (`street::model::Use`): parking slate, loading amber, trees and planting
/// green, a patio violet, bike parking teal, a platform the ink.
fn use_colour() -> Value {
    json!([
        "match",
        ["get", "use"],
        "parking",
        "#64748b",
        "loading",
        "#d97706",
        ["tree", "planting", "rain_garden"],
        "#15803d",
        "patio",
        "#7c3aed",
        "bike_parking",
        "#0e7490",
        "platform",
        MARK,
        "#64748b"
    ])
}

/// The curbside uses: a fill by use on a white casing and a dark ring, so that it reads on any ground (3:1 without
/// hue; the canvas does not follow forced colours, so the count is also said in text). From zoom 16, muted where
/// the street is not editable.
pub fn curbside_layers() -> String {
    json!([
        {
            "id": "curbside-casing", "type": "line", "source": CURBSIDE, "minzoom": 16,
            "layout": { "line-join": "round" },
            "paint": { "line-color": "#ffffff", "line-width": 2.5, "line-opacity": opacity(0.9) }
        },
        {
            "id": "curbside-fill", "type": "fill", "source": CURBSIDE, "minzoom": 16,
            "paint": { "fill-color": use_colour(), "fill-opacity": opacity(0.8) }
        },
        {
            "id": "curbside-line", "type": "line", "source": CURBSIDE, "minzoom": 16,
            "layout": { "line-join": "round" },
            "paint": { "line-color": MARK, "line-width": 1, "line-opacity": opacity(1.0) }
        }
    ])
    .to_string()
}

/// The streets' pieces, from the zoom where their widths can be told: a fill by kind and an edge, one of each for each
/// theme, shown by the map's `theme` global state. They cover their street's line, so two layers of the places over them
/// say what it said. `places-plan-edge` says its colour (highlighted, changed, needing attention or breaking a rule)
/// around the street, in two lines outside its casing. `places-plan-core` is a thin line of that colour down a street
/// that has a mark (`places-pedestrian`, `-conflict`, `-changed`, `-bad`), which would not show on a piece's fill.
pub fn piece_layers(lat: f64) -> String {
    let visible = |on_dark: bool| {
        let (dark, light) = if on_dark { ("visible", "none") } else { ("none", "visible") };
        json!(["match", ["global-state", "theme"], "dark", dark, light])
    };
    let fill = |id: &str, on_dark: bool| {
        let mut colour = vec![json!("match"), json!(["get", "kind"])];
        for (kind, light, dark) in PIECE_FILLS {
            colour.extend([json!(kind), json!(if on_dark { dark } else { light })]);
        }
        colour.push(json!(if on_dark { PIECE_EDGE_DARK } else { PIECE_EDGE_LIGHT }));
        json!({
            "id": id, "type": "fill", "source": PIECES, "minzoom": PIECES_MIN_ZOOM,
            "layout": { "visibility": visible(on_dark) },
            "paint": { "fill-color": colour, "fill-opacity": opacity(1.0) }
        })
    };
    let edge = |id: &str, on_dark: bool| {
        json!({
            "id": id, "type": "line", "source": PIECES, "minzoom": PIECES_MIN_ZOOM,
            "layout": { "visibility": visible(on_dark), "line-join": "round" },
            "paint": { "line-color": if on_dark { PIECE_EDGE_DARK } else { PIECE_EDGE_LIGHT }, "line-width": 1, "line-opacity": opacity(1.0) }
        })
    };
    let told = json!([
        "any",
        ["boolean", ["feature-state", "hot"], false],
        ["in", ["get", "status"], ["literal", ["bad", "changed"]]],
        ["boolean", ["get", "conflict"], false]
    ]);
    json!([
        fill("pieces-fill-light", false),
        fill("pieces-fill-dark", true),
        edge("pieces-edge-light", false),
        edge("pieces-edge-dark", true),
        {
            "id": "places-plan-edge", "type": "line", "source": SOURCE, "minzoom": PIECES_MIN_ZOOM,
            "filter": ["==", ["geometry-type"], "LineString"],
            "layout": { "line-cap": "butt", "line-join": "round" },
            "paint": {
                "line-color": colour(), "line-opacity": ["case", told, opacity(1.0), 0], "line-width": PLAN_EDGE_PX,
                "line-gap-width": metres("width_m", lat, CASING_PX, CASING_PX)
            }
        },
        {
            "id": "places-plan-core", "type": "line", "source": SOURCE, "minzoom": PIECES_MIN_ZOOM,
            "filter": ["all", ["==", ["geometry-type"], "LineString"], [
                "any",
                ["==", ["get", "class"], "pedestrian"],
                ["boolean", ["get", "conflict"], false],
                ["==", ["get", "status"], "changed"],
                ["==", ["get", "status"], "bad"]
            ]],
            "layout": { "line-cap": "butt", "line-join": "round" },
            "paint": { "line-color": colour(), "line-opacity": opacity(1.0), "line-width": 5 }
        }
    ])
    .to_string()
}

/// The traffic calming (`overlay::calming`), from the zoom the pieces are drawn from, one layer of each part for each
/// theme, shown by the map's `theme` global state. Each kind's slab has its own colour and each is told apart by its
/// shape as well: a solid edge, but a dashed one round a chicane's build-outs; a raised table's ramp lines; a raised
/// crossing's zebra bars; a modal filter's row of bollards.
pub fn calming_layers() -> String {
    let visible = |on_dark: bool| {
        let (dark, light) = if on_dark { ("visible", "none") } else { ("none", "visible") };
        json!(["match", ["global-state", "theme"], "dark", dark, light])
    };
    let part = |name: &str| json!(["==", ["get", "part"], name]);
    let slab = |on_dark: bool| {
        let theme = if on_dark { "dark" } else { "light" };
        let mut colour = vec![json!("match"), json!(["get", "kind"])];
        for kind in CalmingKind::ALL {
            colour.extend([json!(kind.id()), json!(calming_fill(kind, on_dark))]);
        }
        colour.push(json!(if on_dark { CALMING_INK_DARK } else { CALMING_INK_LIGHT }));
        json!({
            "id": format!("calming-slab-{theme}"), "type": "fill", "source": CALMING, "minzoom": PIECES_MIN_ZOOM, "filter": part("slab"),
            "layout": { "visibility": visible(on_dark) },
            "paint": { "fill-color": colour, "fill-opacity": opacity(1.0) }
        })
    };
    let bar = |on_dark: bool| {
        json!({
            "id": format!("calming-bar-{}", if on_dark { "dark" } else { "light" }), "type": "fill", "source": CALMING, "minzoom": PIECES_MIN_ZOOM,
            "filter": part("bar"),
            "layout": { "visibility": visible(on_dark) },
            "paint": { "fill-color": if on_dark { CALMING_BAR_DARK } else { CALMING_BAR_LIGHT }, "fill-opacity": opacity(1.0) }
        })
    };
    let ink = |on_dark: bool| if on_dark { CALMING_INK_DARK } else { CALMING_INK_LIGHT };
    let edge = |name: &str, on_dark: bool, chicane: bool| {
        let mut paint = json!({ "line-color": ink(on_dark), "line-width": 1.5, "line-opacity": opacity(1.0) });
        if chicane {
            paint["line-dasharray"] = json!([2, 1]);
        }
        json!({
            "id": format!("calming-{name}-{}", if on_dark { "dark" } else { "light" }), "type": "line", "source": CALMING, "minzoom": PIECES_MIN_ZOOM,
            "filter": ["all", part("slab"), [if chicane { "==" } else { "!=" }, ["get", "kind"], "chicane"]],
            "layout": { "visibility": visible(on_dark), "line-join": "round" },
            "paint": paint
        })
    };
    let ramp = |on_dark: bool| {
        json!({
            "id": format!("calming-ramp-{}", if on_dark { "dark" } else { "light" }), "type": "line", "source": CALMING, "minzoom": PIECES_MIN_ZOOM,
            "filter": part("ramp"),
            "layout": { "visibility": visible(on_dark), "line-cap": "butt" },
            "paint": {
                "line-color": if on_dark { CALMING_RAMP_DARK } else { CALMING_RAMP_LIGHT },
                "line-width": 1.5, "line-opacity": opacity(1.0)
            }
        })
    };
    let bollards = |on_dark: bool| {
        json!({
            "id": format!("calming-bollards-{}", if on_dark { "dark" } else { "light" }), "type": "line", "source": CALMING, "minzoom": PIECES_MIN_ZOOM,
            "filter": part("bollards"),
            "layout": { "visibility": visible(on_dark), "line-cap": "round" },
            "paint": {
                "line-color": if on_dark { CALMING_BOLLARD_DARK } else { CALMING_BOLLARD_LIGHT },
                "line-width": 4, "line-dasharray": [0, 2], "line-opacity": opacity(1.0)
            }
        })
    };
    json!([
        slab(false),
        slab(true),
        bar(false),
        bar(true),
        edge("edge", false, false),
        edge("edge", true, false),
        edge("buildout-edge", false, true),
        edge("buildout-edge", true, true),
        ramp(false),
        ramp(true),
        bollards(false),
        bollards(true)
    ])
    .to_string()
}

/// The transit stops: the platform in the ink, a white dot with a dark ring in the middle of it from zoom 15, and
/// the stop's name (when it has one) from zoom 17.
pub fn stop_layers() -> String {
    json!([
        {
            "id": "stops-platform", "type": "fill", "source": STOPS, "minzoom": 15,
            "filter": ["==", ["get", "part"], "platform"],
            "paint": { "fill-color": MARK, "fill-opacity": opacity(0.9) }
        },
        {
            "id": "stops-dot", "type": "circle", "source": STOPS, "minzoom": 15,
            "filter": ["==", ["get", "part"], "dot"],
            "paint": {
                "circle-radius": 6, "circle-color": "#ffffff", "circle-opacity": opacity(1.0),
                "circle-stroke-color": MARK, "circle-stroke-width": 2, "circle-stroke-opacity": opacity(1.0)
            }
        },
        {
            "id": "stops-name", "type": "symbol", "source": STOPS, "minzoom": 17,
            "filter": ["all", ["==", ["get", "part"], "dot"], ["has", "name"]],
            "layout": {
                "text-field": ["get", "name"], "text-font": ["Noto Sans Regular"], "text-size": 11,
                "text-anchor": "top", "text-offset": [0, 0.9]
            },
            "paint": { "text-color": MARK, "text-halo-color": "#ffffff", "text-halo-width": 1.5, "text-opacity": opacity(1.0) }
        }
    ])
    .to_string()
}

/// The gap between a street's two transit sides, `extra_px` over what the street takes: its drawn width, casing
/// included (`places-casing`'s, at this latitude), and from `PIECES_MIN_ZOOM` also `places-plan-edge` on both sides of
/// that. MapLibre samples a width by feature at whole zooms, so the gap opens over the zoom before.
fn street_gap(lat: f64, extra_px: f64) -> Value {
    let casing = metres("width_m", lat, CASING_PX, CASING_PX);
    let (first, last) = (&casing[4], &casing[6]);
    // what `places-casing` is drawn at, at `zoom`: its own interpolation between its two stops
    let at = |zoom: f64| {
        let t = (zoom.exp2() - 1.0) / (24f64.exp2() - 1.0);
        json!(["+", ["*", first, 1.0 - t], ["*", last, t]])
    };
    let over = |width: &Value, px: f64| json!(["+", width, px]);
    let pieces = f64::from(PIECES_MIN_ZOOM);
    let edged = extra_px + 2.0 * PLAN_EDGE_PX;
    json!([
        "interpolate",
        ["exponential", 2],
        ["zoom"],
        0,
        over(first, extra_px),
        pieces - 1.0,
        over(&at(pieces - 1.0), extra_px),
        pieces,
        over(&at(pieces), edged),
        24,
        over(last, edged)
    ])
}

/// The Transit layer (`overlay::transit`): a line along each side of each street, by its `band`, on a casing that
/// borders it on both sides; one layer of each part for each theme, shown by the map's `theme` global state. The casing
/// starts where the street ends (`street_gap`), so the street's colour and marks stay clear, and the line a border
/// further out. The casings are all under the lines, so where streets meet none crosses another's line.
pub fn transit_layers(lat: f64) -> String {
    let by_band = |of: &dyn Fn(Line) -> Value| {
        let mut m = vec![json!("match"), json!(["get", "band"])];
        for line in LINES {
            m.extend([json!(transit_band(line)), of(line)]);
        }
        m.push(of(Line::Unknown));
        Value::Array(m)
    };
    let layer = |part: &str, on_dark: bool, colour: Value, inset_px: f64, extra_px: f64| {
        let (theme, shown) = if on_dark { ("dark", ["visible", "none"]) } else { ("light", ["none", "visible"]) };
        json!({
            "id": format!("transit-{part}-{theme}"), "type": "line", "source": TRANSIT,
            "layout": { "visibility": ["match", ["global-state", "theme"], "dark", shown[0], shown[1]], "line-cap": "butt", "line-join": "round" },
            "paint": {
                "line-color": colour, "line-opacity": opacity(1.0),
                "line-gap-width": street_gap(lat, 2.0 * inset_px),
                "line-width": by_band(&|line| json!(transit_width(line) + extra_px))
            }
        })
    };
    let casing =
        |on_dark: bool| layer("casing", on_dark, json!(if on_dark { TRANSIT_CASING_DARK } else { TRANSIT_CASING_LIGHT }), 0.0, 2.0 * TRANSIT_BORDER_PX);
    let banded = |on_dark: bool| {
        let mut l = layer("line", on_dark, by_band(&|line| json!(transit_colour(line, on_dark))), TRANSIT_BORDER_PX, 0.0);
        l["filter"] = json!(["!=", ["get", "band"], transit_band(Line::Unknown)]);
        l
    };
    let unknown = |on_dark: bool| {
        let mut l = layer("unknown", on_dark, json!(transit_colour(Line::Unknown, on_dark)), TRANSIT_BORDER_PX, 0.0);
        l["filter"] = json!(["==", ["get", "band"], transit_band(Line::Unknown)]);
        l["paint"]["line-dasharray"] = json!(TRANSIT_DASHES);
        l
    };
    json!([casing(false), casing(true), banded(false), banded(true), unknown(false), unknown(true)]).to_string()
}

/// The roads around the place: a thin plain line, one layer for each theme, shown by the map's `theme` global state.
/// No casing, no status, no feature state: nothing in it is a place.
pub fn context_layers() -> String {
    let width = json!(["interpolate", ["linear"], ["zoom"], 12, 1, 18, 3]);
    let shown = |on: &str, off: &str| json!(["match", ["global-state", "theme"], "dark", on, off]);
    json!([
        {
            "id": "context-light", "type": "line", "source": CONTEXT,
            "layout": { "visibility": shown("none", "visible"), "line-join": "round", "line-cap": "round" },
            "paint": { "line-color": CONTEXT_LIGHT, "line-width": width }
        },
        {
            "id": "context-dark", "type": "line", "source": CONTEXT,
            "layout": { "visibility": shown("visible", "none"), "line-join": "round", "line-cap": "round" },
            "paint": { "line-color": CONTEXT_DARK, "line-width": width }
        }
    ])
    .to_string()
}

/// The outline being drawn: its area once it can close, its dashed path, and its corners (the first larger).
pub fn draft_layers() -> String {
    json!([
        { "id": "draft-fill", "type": "fill", "source": DRAFT, "filter": ["==", ["get", "part"], "fill"], "paint": { "fill-color": HOT, "fill-opacity": 0.15 } },
        { "id": "draft-line", "type": "line", "source": DRAFT, "filter": ["==", ["get", "part"], "path"], "paint": { "line-color": HOT_OUTLINE, "line-width": 2, "line-dasharray": [2, 1] } },
        {
            "id": DRAFT_VERTEX, "type": "circle", "source": DRAFT, "filter": ["==", ["geometry-type"], "Point"],
            "paint": { "circle-radius": ["case", ["boolean", ["get", "first"], false], 8, 5], "circle-color": "#ffffff", "circle-stroke-color": HOT_OUTLINE, "circle-stroke-width": 2 }
        }
    ])
    .to_string()
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    fn layers(lat: f64) -> Vec<Value> {
        serde_json::from_str(&super::layers(lat)).unwrap()
    }

    /// The layer of the places with this id.
    fn layer(lat: f64, id: &str) -> Value {
        layers(lat).into_iter().find(|l| l["id"] == id).unwrap_or_else(|| panic!("no layer {id}"))
    }

    /// The places' layers that draw before the marks, in order: casings under fills, so streets and their joints merge.
    const DRAWN: [&str; 12] = [
        "places-casing",
        "places-joint-casing",
        "places-middle-casing",
        "places-joint",
        "places-middle",
        "places-street",
        "places-ground",
        "places-junction-ground",
        "places-pedestrian",
        "places-conflict",
        "places-junction",
        "places-junction-hit",
    ];

    #[test]
    fn a_selected_street_is_marked_by_a_dashed_line_that_only_it_shows() {
        let l = layers(45.5);
        let sel = l.iter().find(|l| l["id"] == "places-selected").expect("a layer for the selection");
        assert_eq!(sel["type"], "line");
        assert_eq!(sel["filter"], json!(["==", ["geometry-type"], "LineString"]));
        let o = sel["paint"]["line-opacity"].to_string();
        assert!(o.contains("\"selected\""), "drawn only where the feature is selected: {o}");
        assert!(sel["paint"]["line-dasharray"].is_array(), "a pattern says it where colour cannot");
    }

    #[test]
    fn the_places_are_drawn_in_layers_on_one_source() {
        let l = layers(45.5);
        let ids: Vec<&str> = l.iter().map(|l| l["id"].as_str().unwrap()).collect();
        assert_eq!(ids[..DRAWN.len()], DRAWN);
        assert!(l.iter().all(|l| l["source"] == SOURCE));
        assert_eq!(SOURCE, "places");
    }

    #[test]
    fn the_colour_follows_the_status_and_the_highlight() {
        let street = &layer(45.5, "places-street");
        let colour = street["paint"]["line-color"].to_string();
        assert!(colour.contains("feature-state") && colour.contains("\"status\""));
        for c in [OK, CHANGED, BAD] {
            assert!(colour.contains(c), "{c} in {colour}");
        }
    }

    #[test]
    fn the_highlighted_place_is_outlined_dark_so_it_is_not_told_by_its_colour_alone() {
        let l = layers(45.5);
        let by_id = |id: &str| l.iter().find(|l| l["id"] == id).unwrap();
        for (layer, property) in [(by_id("places-casing"), "line-color"), (by_id("places-junction"), "circle-stroke-color")] {
            let outline = layer["paint"][property].to_string();
            assert!(outline.contains("feature-state") && outline.contains(HOT_OUTLINE) && outline.contains("#ffffff"), "{outline}");
        }
    }

    #[test]
    fn a_width_in_metres_doubles_with_each_zoom_and_is_a_pixel_scale_at_the_latitude() {
        let street = &layer(0.0, "places-street");
        let width = &street["paint"]["line-width"];
        let text = width.to_string();
        assert!(text.contains("\"width_m\"") && text.contains("\"exponential\""), "{text}");
        // pull the two stops of the zoom interpolation out of the expression
        fn stops(v: &Value, out: &mut Vec<(f64, f64)>) {
            if let Some(a) = v.as_array() {
                if a.first().is_some_and(|f| f == "interpolate") {
                    let rest = &a[3..];
                    for pair in rest.chunks(2) {
                        // the output is ["+", ["max", min_px, ["*", ["get", prop], k]], extra_px]
                        out.push((pair[0].as_f64().unwrap(), pair[1][1][2][2].as_f64().unwrap()));
                    }
                }
                a.iter().for_each(|x| stops(x, out));
            }
        }
        let mut s = Vec::new();
        stops(width, &mut s);
        assert_eq!(s.len(), 2, "{text}");
        assert_eq!(s[0].0, 0.0);
        assert_eq!(s[1].0, 24.0);
        assert_eq!(s[1].1 / s[0].1, 2f64.powi(24), "doubling with each zoom");
        // at the equator, at zoom 17, a metre is about 1.675 pixels on 512-pixel tiles
        let at_17 = s[0].1 * 2f64.powi(17);
        assert!((at_17 - 1.675).abs() < 0.01, "{at_17}");
        // and fewer pixels to the metre away from the equator... no: more, because a degree is shorter
        assert!(layer(60.0, "places-street")["paint"]["line-width"].to_string() != text);
    }

    #[test]
    fn a_junction_is_a_small_marker_over_the_streets_that_meet_there() {
        let junction = layer(45.5, "places-junction");
        assert_eq!(junction["type"], "circle");
        assert_eq!(junction["filter"], json!(["has", "radius_m"]), "a junction, not a street's joint");
        assert_eq!(junction["paint"]["circle-radius"], JUNCTION_MARK_PX, "the same size at every zoom: the streets show the junction's ground");
        assert_eq!(junction["paint"]["circle-stroke-width"], 1.5);
        for dot in [layer(45.5, "places-changed-dot"), layer(45.5, "places-bad-dot")] {
            assert_eq!(dot["filter"][1], json!(["has", "radius_m"]), "{}", dot["id"]);
            assert!(dot["paint"]["circle-radius"].as_f64().unwrap() < JUNCTION_MARK_PX, "inside the marker: {}", dot["id"]);
        }
    }

    #[test]
    fn a_junction_is_pressed_over_its_ground_and_never_by_less_than_a_24_pixel_target() {
        let hit = layer(45.5, "places-junction-hit");
        assert_eq!(hit["type"], "circle");
        assert_eq!(hit["filter"], json!(["has", "radius_m"]));
        assert_eq!(hit["paint"]["circle-opacity"], 0, "it is not seen");
        assert!(hit["paint"]["circle-stroke-width"].is_null());
        assert_eq!(hit["paint"]["circle-radius"], metres("radius_m", 45.5, 12.0, 0.0), "the junction's ground, at least 12 px round (WCAG 2.5.8)");
    }

    #[test]
    fn a_joint_rounds_a_streets_end_under_the_lines_and_a_junctions_ground_over_them() {
        let (joint_casing, joint, ground) = (layer(45.5, "places-joint-casing"), layer(45.5, "places-joint"), layer(45.5, "places-junction-ground"));
        let (casing, street) = (layer(45.5, "places-casing"), layer(45.5, "places-street"));
        assert_eq!(joint_casing["filter"], json!(["has", "joint_m"]), "every joint shares the streets' one outline");
        // a street's joint, under the streets' lines, fills only the gap their square ends leave, so it never paints over
        // another street; a junction's is its ground, over the streets' ends, lit and opened with the junction
        assert_eq!(joint["filter"], json!(["all", ["has", "joint_m"], ["!", ["has", "ground"]]]));
        assert_eq!(ground["filter"], json!(["all", ["has", "joint_m"], ["has", "ground"]]), "a disc, not a circle on every corner of a shape");
        for l in [&joint_casing, &joint, &ground] {
            assert_eq!(l["type"], "circle");
            assert!(l["paint"]["circle-stroke-width"].is_null(), "an outline over the streets would cross them: {}", l["id"]);
        }
        // half as wide as the street's lines, in metres with half their floors
        assert_eq!(joint["paint"]["circle-radius"], metres("joint_m", 45.5, STREET_MIN_PX / 2.0, 0.0));
        assert_eq!(ground["paint"]["circle-radius"], joint["paint"]["circle-radius"]);
        assert_eq!(street["paint"]["line-width"], metres("width_m", 45.5, STREET_MIN_PX, 0.0));
        assert_eq!(joint_casing["paint"]["circle-radius"], metres("joint_m", 45.5, CASING_PX / 2.0, CASING_PX / 2.0));
        assert_eq!(casing["paint"]["line-width"], metres("width_m", 45.5, CASING_PX, CASING_PX));
        assert_eq!(joint_casing["paint"]["circle-color"], casing["paint"]["line-color"]);
        // in the colour of whose it is, as opaque as a street where it is editable; not drawn where it is muted, since a
        // translucent disc over the translucent lines would show lighter where they overlap
        for l in [&joint, &ground] {
            assert_eq!(l["paint"]["circle-color"], street["paint"]["line-color"]);
            assert_eq!(l["paint"]["circle-opacity"], json!(["case", ["boolean", ["feature-state", "editable"], true], 1.0, 0]));
        }
        assert_eq!(joint_casing["paint"]["circle-opacity"], json!(["case", ["boolean", ["feature-state", "editable"], true], 0.9, 0]));
        // the streets' ends are square: the joint alone rounds them, as far as the streets that meet there allow
        assert_eq!(street["layout"]["line-cap"], "butt");
        assert_eq!(casing["layout"]["line-cap"], "butt");
    }

    #[test]
    fn where_three_streets_or_more_meet_their_shape_fills_between_their_ends_and_a_junctions_lies_over_them() {
        let (outline, middle, ground) = (layer(45.5, "places-middle-casing"), layer(45.5, "places-middle"), layer(45.5, "places-ground"));
        let (casing, street) = (layer(45.5, "places-casing"), layer(45.5, "places-street"));
        let polygon = json!(["==", ["geometry-type"], "Polygon"]);
        assert_eq!(outline["filter"], polygon);
        // a meeting's shape is under the streets' lines: its corners are theirs, so it fills only between them and
        // every street keeps its own colour to its end; a junction's is its ground, over them, lit with the junction
        assert_eq!(middle["filter"], json!(["all", polygon, ["!", ["has", "ground"]]]));
        assert_eq!(ground["filter"], json!(["all", polygon, ["has", "ground"]]));
        for l in [&middle, &ground] {
            assert_eq!(l["type"], "fill");
            assert_eq!(l["paint"]["fill-color"], street["paint"]["line-color"]);
            assert_eq!(l["paint"]["fill-opacity"], json!(["case", ["boolean", ["feature-state", "editable"], true], 1.0, 0]), "not drawn where muted");
            assert!(l["paint"]["fill-outline-color"].is_null(), "a hairline over the streets would cross them");
        }
        // the outline is under every street's line, so only its outer half shows, as far past its edge as a street's
        // casing, and none of it across a street
        assert_eq!(outline["type"], "line");
        assert_eq!(outline["paint"]["line-color"], casing["paint"]["line-color"]);
        assert_eq!(outline["paint"]["line-width"], CASING_PX);
        assert_eq!(outline["layout"]["line-join"], "round");
        assert_eq!(outline["paint"]["line-opacity"], json!(["case", ["boolean", ["feature-state", "editable"], true], 0.9, 0]));
    }

    #[test]
    fn a_street_in_conflict_is_tinted_and_dashed_so_it_is_not_told_by_colour_alone() {
        assert!(layer(45.5, "places-street")["paint"]["line-color"].to_string().contains(CONFLICT));
        let conflict = layer(45.5, "places-conflict");
        assert_eq!(conflict["filter"].to_string(), r#"["all",["==",["geometry-type"],"LineString"],["boolean",["get","conflict"],false]]"#);
        assert!(conflict["paint"]["line-dasharray"].is_array());
    }

    #[test]
    fn a_pedestrian_street_has_a_dotted_white_line_over_its_status_colour() {
        let ped = &layer(45.5, "places-pedestrian");
        assert_eq!(ped["source"], SOURCE);
        assert_eq!(ped["filter"].to_string(), r#"["all",["==",["geometry-type"],"LineString"],["==",["get","class"],"pedestrian"]]"#);
        assert_eq!(ped["paint"]["line-color"], "#ffffff");
        assert!(ped["paint"]["line-dasharray"].is_array());
        assert_eq!(ped["layout"]["line-cap"], "round", "a dash of almost no length is a dot");
    }

    #[test]
    fn a_changed_place_and_one_needing_attention_each_carry_a_mark_that_is_not_their_hue() {
        let l = layers(45.5);
        let by_id = |id: &str| l.iter().find(|l| l["id"] == id).unwrap_or_else(|| panic!("{id}"));
        let status = |layer: &Value| layer["filter"].to_string();
        // A street: a thin dark line down a changed one, dark dashes down one needing attention.
        let (changed, bad) = (by_id("places-changed"), by_id("places-bad"));
        assert!(status(changed).contains("\"changed\"") && status(bad).contains("\"bad\""));
        assert!(changed["paint"]["line-dasharray"].is_null() && bad["paint"]["line-dasharray"].is_array());
        assert_eq!(changed["paint"]["line-color"], MARK);
        assert_eq!(bad["paint"]["line-color"], MARK);
        // A junction: a light dot in a changed one, a dark dot in one needing attention.
        let (changed, bad) = (by_id("places-changed-dot"), by_id("places-bad-dot"));
        assert_eq!((changed["type"].as_str(), bad["type"].as_str()), (Some("circle"), Some("circle")));
        assert_eq!((changed["paint"]["circle-color"].as_str(), bad["paint"]["circle-color"].as_str()), (Some("#ffffff"), Some(MARK)));
        // The ones the places already had keep their order and come first.
        let ids: Vec<&str> = l.iter().map(|l| l["id"].as_str().unwrap()).collect();
        assert_eq!(ids[..DRAWN.len()], DRAWN);
    }

    #[test]
    fn every_layer_of_the_places_is_muted_where_the_place_is_not_editable_and_not_before_it_is_told() {
        // the junction's press target is never seen, editable or not; a muted street's joint is not drawn (see
        // `a_joint_rounds_a_streets_end_under_the_lines_and_a_junctions_ground_over_them` and
        // `where_three_streets_or_more_meet_their_shape_fills_between_their_ends_and_a_junctions_lies_over_them`)
        let unseen =
            ["places-junction-hit", "places-joint-casing", "places-middle-casing", "places-joint", "places-middle", "places-ground", "places-junction-ground"];
        for layer in layers(45.5).into_iter().filter(|l| !unseen.contains(&l["id"].as_str().unwrap())) {
            let id = layer["id"].as_str().unwrap();
            let paint = layer["paint"].as_object().unwrap();
            let opacities: Vec<String> = paint.iter().filter(|(k, _)| k.ends_with("opacity")).map(|(_, v)| v.to_string()).collect();
            assert!(!opacities.is_empty(), "{id} has an opacity");
            for o in opacities {
                assert!(o.contains("\"editable\"") && o.contains(&MUTED.to_string()), "{id}: {o}");
                assert!(o.contains("true"), "{id}: a place not told about is editable: {o}");
            }
        }
    }

    fn area_layers() -> Vec<Value> {
        serde_json::from_str(&super::area_layers()).unwrap()
    }

    #[test]
    fn the_areas_are_filled_by_rule_outlined_with_a_dash_of_their_rule_and_the_selected_one_has_corners() {
        let l = area_layers();
        let ids: Vec<&str> = l.iter().map(|l| l["id"].as_str().unwrap()).collect();
        assert_eq!(ids[0], AREAS_FILL);
        assert_eq!(*ids.last().unwrap(), AREAS_VERTEX);
        assert_eq!(ids.len(), 1 + 4 + 1, "a fill, an outline a rule, the corners");
        assert!(l.iter().all(|l| l["source"] == AREAS));
        let dashed = l[1..5].iter().filter(|l| l["paint"]["line-dasharray"].is_array()).count();
        assert_eq!(dashed, 3, "car-free is solid; the other three each have a dash of their own");
        for id in crate::restriction::model::Rule::IDS {
            assert!(l[0]["paint"]["fill-color"].to_string().contains(id), "{id}");
        }
    }

    #[test]
    fn the_outline_being_drawn_has_its_corners_to_press() {
        let l: Vec<Value> = serde_json::from_str(&draft_layers()).unwrap();
        assert!(l.iter().all(|l| l["source"] == DRAFT));
        assert_eq!(l.last().unwrap()["id"], DRAFT_VERTEX);
        assert_eq!(
            (AREAS, DRAFT, AREAS_FILL, AREAS_VERTEX, DRAFT_VERTEX),
            ("restrictions", "draft", "areas-fill", "areas-vertex", "draft-vertex"),
            "the adapter's names"
        );
    }

    #[test]
    fn the_ticks_are_a_dark_line_on_a_white_casing_that_keep_3_to_1_without_hue() {
        let l: Vec<Value> = serde_json::from_str(&zone_tick_layers()).unwrap();
        let ids: Vec<&str> = l.iter().map(|l| l["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["zone-ticks-casing", "zone-ticks"]);
        assert!(l.iter().all(|l| l["source"] == ZONE_TICKS && l["type"] == "line" && l["layout"]["line-cap"] == "butt"));
        assert_eq!(ZONE_TICKS, "zone-ticks");
        assert_eq!(l[0]["paint"]["line-color"], "#ffffff");
        assert_eq!(l[1]["paint"]["line-color"], MARK);
        assert!(cityloom_util_draw_model::contrast::contrast(MARK, "#ffffff") >= 3.0);
    }

    fn curbside() -> Vec<Value> {
        serde_json::from_str(&curbside_layers()).unwrap()
    }

    fn stops() -> Vec<Value> {
        serde_json::from_str(&stop_layers()).unwrap()
    }

    #[test]
    fn the_curbside_layers_are_over_the_curbside_source_and_zoomed() {
        let l = curbside();
        let ids: Vec<&str> = l.iter().map(|l| l["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["curbside-casing", "curbside-fill", "curbside-line"]);
        assert!(l.iter().all(|l| l["source"] == CURBSIDE && l["minzoom"] == 16));
        assert_eq!((CURBSIDE, STOPS), ("curbside", "stops"), "the adapter's names");
        let colour = l[1]["paint"]["fill-color"].to_string();
        for c in ["platform", "#64748b", "#d97706", "#15803d", "#7c3aed", "#0e7490"] {
            assert!(colour.contains(c), "{c} in {colour}");
        }
    }

    #[test]
    fn every_use_has_its_own_colour_in_the_match() {
        use crate::street::model::Use;
        let expr = use_colour();
        let arms = expr.as_array().unwrap();
        // ["match", input, label, colour, label, colour, ..., fallback]
        let pairs = &arms[2..arms.len() - 1];
        let colour_of = |id: &str| {
            pairs.chunks(2).find_map(|p| {
                let hit = p[0] == json!(id) || p[0].as_array().is_some_and(|a| a.contains(&json!(id)));
                hit.then(|| p[1].as_str().unwrap().to_string())
            })
        };
        let mut colours = std::collections::BTreeSet::new();
        for u in Use::ALL {
            let id = serde_json::to_value(u).unwrap();
            let id = id.as_str().unwrap();
            colours.insert(colour_of(id).unwrap_or_else(|| panic!("{id} has no colour in the match, so it would fall back")));
        }
        assert_eq!(colours.len(), 6, "{colours:?}: the three planted uses share one, every other use has its own");
    }

    #[test]
    fn the_stop_layers_zoom_dot_before_name() {
        let l = stops();
        let by_id = |id: &str| l.iter().find(|l| l["id"] == id).unwrap_or_else(|| panic!("{id}"));
        assert!(l.iter().all(|l| l["source"] == STOPS));
        assert_eq!((by_id("stops-platform")["minzoom"].as_i64(), by_id("stops-dot")["minzoom"].as_i64()), (Some(15), Some(15)));
        let name = by_id("stops-name");
        assert_eq!((name["type"].as_str(), name["minzoom"].as_i64()), (Some("symbol"), Some(17)));
        assert_eq!(name["layout"]["text-field"].to_string(), r#"["get","name"]"#);
        assert_eq!(name["layout"]["text-font"].to_string(), r#"["Noto Sans Regular"]"#);
        assert!(name["paint"]["text-halo-width"].as_f64().unwrap() > 0.0);
        assert_eq!(by_id("stops-platform")["filter"].to_string(), r#"["==",["get","part"],"platform"]"#);
        assert!(by_id("stops-dot")["filter"].to_string().contains(r#"["==",["get","part"],"dot"]"#));
    }

    #[test]
    fn every_new_layer_is_muted_where_not_editable() {
        for layer in curbside().into_iter().chain(stops()) {
            let id = layer["id"].as_str().unwrap();
            let paint = layer["paint"].as_object().unwrap();
            let opacities: Vec<String> = paint.iter().filter(|(k, _)| k.ends_with("opacity")).map(|(_, v)| v.to_string()).collect();
            assert!(!opacities.is_empty(), "{id} has an opacity");
            for o in opacities {
                assert!(o.contains("\"editable\"") && o.contains(&MUTED.to_string()) && o.contains("true"), "{id}: {o}");
            }
        }
    }

    #[test]
    fn a_ring_and_casing_pass_three_to_one() {
        // the ring is the ink, the casing white; a local sRGB luminance, as the map is exempt from `crates/util/cityloom_util_draw_model/src/contrast.rs`
        let luminance = |hex: &str| {
            let channel = |i: usize| {
                let c = f64::from(u8::from_str_radix(&hex[1 + 2 * i..3 + 2 * i], 16).unwrap()) / 255.0;
                if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * channel(0) + 0.7152 * channel(1) + 0.0722 * channel(2)
        };
        let (casing, ring) =
            (curbside()[0]["paint"]["line-color"].as_str().unwrap().to_string(), curbside()[2]["paint"]["line-color"].as_str().unwrap().to_string());
        assert_eq!((casing.as_str(), ring.as_str()), ("#ffffff", MARK));
        assert!((luminance(&casing) + 0.05) / (luminance(&ring) + 0.05) >= 3.0);
        let dot = &stops()[1]["paint"];
        assert_eq!((dot["circle-color"].as_str(), dot["circle-stroke-color"].as_str()), (Some("#ffffff"), Some(MARK)));
    }

    /// What a layer's `visibility` comes to on the theme `theme`: a plain value, or a `match` on its input.
    fn visibility_on(visibility: &Value, theme: &str) -> String {
        match visibility {
            Value::String(v) => v.clone(),
            Value::Array(m) if m.first() == Some(&json!("match")) => {
                assert_eq!(m[1], json!(["global-state", "theme"]), "{visibility}");
                let (pairs, fallback) = m[2..].split_at(m.len() - 3);
                for pair in pairs.chunks(2) {
                    let hit = match &pair[0] {
                        Value::Array(labels) => labels.iter().any(|l| l == theme),
                        label => label == theme,
                    };
                    if hit {
                        return pair[1].as_str().unwrap().to_string();
                    }
                }
                fallback[0].as_str().unwrap().to_string()
            }
            other => panic!("a visibility that is neither a value nor a match: {other}"),
        }
    }

    #[test]
    fn the_context_is_a_plain_line_per_theme_on_its_own_source() {
        let l: Vec<Value> = serde_json::from_str(&context_layers()).unwrap();
        let ids: Vec<&str> = l.iter().map(|l| l["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["context-light", "context-dark"]);
        assert_eq!(CONTEXT, "context");
        for layer in &l {
            assert_eq!(layer["type"], "line", "{layer}");
            assert_eq!(layer["source"], CONTEXT, "{layer}");
            let text = layer.to_string();
            for word in ["feature-state", "\"hot\"", "\"editable\""] {
                assert!(!text.contains(word), "nothing of a place: {word} in {text}");
            }
            assert!(layer["layout"]["visibility"].to_string().contains(r#"["global-state","theme"]"#), "follows the theme: {layer}");
        }
        assert_eq!((l[0]["paint"]["line-color"].as_str(), l[1]["paint"]["line-color"].as_str()), (Some(CONTEXT_LIGHT), Some(CONTEXT_DARK)));
        for (theme, shown) in [("dark", "context-dark"), ("light", "context-light")] {
            let visible: Vec<&str> =
                l.iter().filter(|layer| visibility_on(&layer["layout"]["visibility"], theme) == "visible").map(|layer| layer["id"].as_str().unwrap()).collect();
            assert_eq!(visible, [shown], "exactly one shown on the {theme} theme");
        }
    }

    fn piece_plan(lat: f64) -> Vec<Value> {
        serde_json::from_str(&piece_layers(lat)).unwrap()
    }

    fn piece_layer(id: &str) -> Value {
        piece_plan(45.5).into_iter().find(|l| l["id"] == id).unwrap_or_else(|| panic!("no layer {id}"))
    }

    #[test]
    fn the_pieces_are_filled_then_edged_once_per_theme_from_zoom_17() {
        let l = piece_plan(45.5);
        let ids: Vec<&str> = l.iter().map(|l| l["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["pieces-fill-light", "pieces-fill-dark", "pieces-edge-light", "pieces-edge-dark", "places-plan-edge", "places-plan-core"]);
        assert_eq!((PIECES, PIECES_MIN_ZOOM), ("pieces", 17), "the adapter's name");
        for layer in &l {
            assert_eq!(layer["minzoom"], 17, "{layer}");
            assert_eq!(layer["source"], if layer["id"].as_str().unwrap().starts_with("places-") { SOURCE } else { PIECES }, "{layer}");
        }
        assert_eq!((l[0]["type"].as_str(), l[1]["type"].as_str()), (Some("fill"), Some("fill")));
        assert!(l[2..].iter().all(|l| l["type"] == "line"));
        assert_eq!((l[2]["paint"]["line-color"].as_str(), l[3]["paint"]["line-color"].as_str()), (Some(PIECE_EDGE_LIGHT), Some(PIECE_EDGE_DARK)));
        for theme in ["light", "dark"] {
            let shown: Vec<&str> =
                l[..4].iter().filter(|layer| visibility_on(&layer["layout"]["visibility"], theme) == "visible").map(|l| l["id"].as_str().unwrap()).collect();
            assert_eq!(shown, [format!("pieces-fill-{theme}"), format!("pieces-edge-{theme}")]);
        }
    }

    #[test]
    fn a_streets_marks_lie_on_its_status_colour_over_the_pieces() {
        let core = piece_layer("places-plan-core");
        let marks: Vec<Value> = ["places-pedestrian", "places-conflict", "places-changed", "places-bad"].map(|id| layer(45.5, id)).to_vec();
        // drawn for every street that has a mark, and for no other
        let filter = core["filter"].as_array().unwrap();
        assert_eq!(filter[..2], [json!("all"), json!(["==", ["geometry-type"], "LineString"])]);
        let any = filter[2].as_array().unwrap();
        assert_eq!(any[0], "any");
        assert_eq!(any[1..], marks.iter().map(|m| m["filter"][2].clone()).collect::<Vec<_>>()[..]);
        // in the colour the marks are drawn on farther out, and wide enough to hold them
        assert_eq!(core["paint"]["line-color"], colour());
        assert_eq!(core["paint"]["line-opacity"], opacity(1.0));
        assert!(marks.iter().all(|m| core["paint"]["line-width"].as_f64().unwrap() >= m["paint"]["line-width"].as_f64().unwrap() + 2.0));
        use cityloom_util_draw_model::contrast::contrast;
        for (mark, on) in [("#ffffff", OK), ("#ffffff", CONFLICT), (MARK, CHANGED), (MARK, BAD)] {
            assert!(contrast(mark, on) >= 3.0, "{mark} on {on}");
        }
    }

    #[test]
    fn a_pieces_edge_stands_out_from_the_ground_in_both_themes() {
        use cityloom_util_draw_model::contrast::{app_css, contrast, token};
        let (light, dark) = token(app_css(), "land");
        for (edge, land) in [(PIECE_EDGE_LIGHT, light.unwrap()), (PIECE_EDGE_DARK, dark.unwrap())] {
            let seen = contrast(edge, &land);
            assert!(seen >= 3.0, "WCAG 1.4.11: {edge} on {land}: {seen:.2}");
        }
    }

    #[test]
    fn every_kind_is_filled_with_the_street_editors_colour_in_both_themes() {
        use cityloom_util_draw_model::contrast::{app_css, editor_css, token};
        use cityloom_util_text_model::catalogue::KINDS;
        let (light, dark) = (piece_layer("pieces-fill-light"), piece_layer("pieces-fill-dark"));
        let filled = |layer: &Value, id: &str| {
            let arms = layer["paint"]["fill-color"].as_array().expect("a match").clone();
            assert_eq!(arms[..2], [json!("match"), json!(["get", "kind"])]);
            arms[2..arms.len() - 1].chunks(2).find(|p| p[0] == id).unwrap_or_else(|| panic!("{id} has no colour")).to_vec()[1].as_str().unwrap().to_string()
        };
        for kind in KINDS {
            let name = format!("k-{}", kind.id);
            // the editor's own value where it has one, over the brand's
            let css = if editor_css().contains(&format!("--{name}: ")) { editor_css() } else { app_css() };
            let (on_light, on_dark) = token(css, &name);
            assert_eq!((Some(filled(&light, kind.id)), Some(filled(&dark, kind.id))), (on_light, on_dark), "{}", kind.id);
        }
    }

    #[test]
    fn every_piece_layer_is_muted_where_not_editable() {
        for layer in piece_plan(45.5).iter().chain([&piece_layer("places-plan-edge")]) {
            let paint = layer["paint"].as_object().unwrap();
            let (_, shown) = paint.iter().find(|(k, _)| k.ends_with("-opacity")).unwrap_or_else(|| panic!("no opacity: {layer}"));
            assert!(shown.to_string().contains(&opacity(1.0).to_string()), "{layer}");
        }
    }

    #[test]
    fn a_hot_changed_bad_or_conflicting_street_is_edged_outside_its_casing_in_its_colour() {
        let l = piece_layer("places-plan-edge");
        assert_eq!(l["filter"], json!(["==", ["geometry-type"], "LineString"]), "streets only");
        assert_eq!(l["paint"]["line-color"], colour());
        assert_eq!(l["paint"]["line-gap-width"], layer(45.5, "places-casing")["paint"]["line-width"], "outside the casing");
        assert!(l["paint"]["line-width"].as_f64().unwrap() >= 2.0);
        let when = json!([
            "any",
            ["boolean", ["feature-state", "hot"], false],
            ["in", ["get", "status"], ["literal", ["bad", "changed"]]],
            ["boolean", ["get", "conflict"], false]
        ]);
        assert_eq!(l["paint"]["line-opacity"], json!(["case", when, opacity(1.0), 0]));
    }

    #[test]
    fn the_context_colours_are_none_of_the_places_and_quieter_than_a_place_on_each_ground() {
        use cityloom_util_draw_model::contrast::{contrast, token};
        let app = cityloom_util_draw_model::contrast::app_css();
        let (light, dark) = token(app, "land");
        let is_colour = |c: &str| c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|d| d.is_ascii_hexdigit());
        for (colour, land) in [(CONTEXT_LIGHT, light.unwrap()), (CONTEXT_DARK, dark.unwrap())] {
            assert!(is_colour(colour), "a colour, #rrggbb: {colour:?}");
            let colour = colour.to_ascii_lowercase();
            for place in [OK, CHANGED, BAD, CONFLICT, HOT, SELECTED] {
                assert_ne!(colour, place.to_ascii_lowercase(), "the context is no place's colour");
            }
            // seen on its ground, but quieter there than a place that works (WCAG 1.4.11 does not bind it: the context is
            // neither needed to understand the page nor operable)
            let (seen, place) = (contrast(&colour, &land), contrast(OK, &land));
            assert!(seen >= 1.3, "{colour} on {land}: {seen:.2}");
            assert!(seen < place, "{colour} on {land}: {seen:.2}, a place {place:.2}");
        }
    }

    fn calming_plan() -> Vec<Value> {
        serde_json::from_str(&calming_layers()).unwrap()
    }

    #[test]
    fn the_calming_marks_are_drawn_once_per_theme_from_the_pieces_zoom() {
        let l = calming_plan();
        let ids: Vec<&str> = l.iter().map(|l| l["id"].as_str().unwrap()).collect();
        let parts = ["slab", "bar", "edge", "buildout-edge", "ramp", "bollards"];
        let wanted: Vec<String> = parts.iter().flat_map(|part| ["light", "dark"].map(|theme| format!("calming-{part}-{theme}"))).collect();
        assert_eq!(ids, wanted);
        assert_eq!(CALMING, "calming", "the adapter's name");
        for layer in &l {
            assert_eq!((&layer["source"], &layer["minzoom"]), (&json!(CALMING), &json!(PIECES_MIN_ZOOM)), "{layer}");
            let paint = layer["paint"].as_object().unwrap();
            let (_, shown) = paint.iter().find(|(k, _)| k.ends_with("-opacity")).unwrap_or_else(|| panic!("no opacity: {layer}"));
            assert_eq!(*shown, opacity(1.0), "muted where not editable: {layer}");
        }
        for theme in ["light", "dark"] {
            let shown: Vec<&str> =
                l.iter().filter(|layer| visibility_on(&layer["layout"]["visibility"], theme) == "visible").map(|l| l["id"].as_str().unwrap()).collect();
            assert_eq!(shown, parts.map(|part| format!("calming-{part}-{theme}")));
        }
    }

    /// The layer `id`'s filter, as the parts and kinds it draws.
    fn drawn_by(id: &str) -> Value {
        calming_plan().into_iter().find(|l| l["id"] == id).unwrap_or_else(|| panic!("no layer {id}"))["filter"].clone()
    }

    #[test]
    fn each_kind_is_told_apart_by_its_shape_not_its_colour_alone() {
        // a slab of each, edged with a solid line, but a chicane's build-outs with a dashed one; on a table, its ramp
        // lines; on a crossing, its bars; on a filter, its bollards
        assert_eq!(drawn_by("calming-slab-light"), json!(["==", ["get", "part"], "slab"]));
        assert_eq!(drawn_by("calming-bar-light"), json!(["==", ["get", "part"], "bar"]));
        assert_eq!(drawn_by("calming-edge-light"), json!(["all", ["==", ["get", "part"], "slab"], ["!=", ["get", "kind"], "chicane"]]));
        assert_eq!(drawn_by("calming-buildout-edge-light"), json!(["all", ["==", ["get", "part"], "slab"], ["==", ["get", "kind"], "chicane"]]));
        assert_eq!(drawn_by("calming-ramp-light"), json!(["==", ["get", "part"], "ramp"]));
        assert_eq!(drawn_by("calming-bollards-light"), json!(["==", ["get", "part"], "bollards"]));
        let layer = |id: &str| calming_plan().into_iter().find(|l| l["id"] == id).unwrap();
        assert!(layer("calming-edge-light")["paint"].get("line-dasharray").is_none(), "solid");
        assert_eq!(layer("calming-buildout-edge-light")["paint"]["line-dasharray"], json!([2, 1]));
        let bollards = layer("calming-bollards-light");
        assert_eq!((&bollards["layout"]["line-cap"], &bollards["paint"]["line-dasharray"]), (&json!("round"), &json!([0, 2])), "a row of dots");
    }

    #[test]
    fn each_kind_has_a_colour_of_its_own_in_each_theme_that_stands_out_from_the_ground() {
        use crate::street::model::CalmingKind;
        use cityloom_util_draw_model::contrast::{app_css, contrast, token};
        let (light, dark) = token(app_css(), "land");
        let (light, dark) = (light.unwrap(), dark.unwrap());
        for (theme, land, on_dark) in [("light", &light, false), ("dark", &dark, true)] {
            let fill = &calming_plan().into_iter().find(|l| l["id"] == format!("calming-slab-{theme}")).unwrap()["paint"]["fill-color"];
            let arms = fill.as_array().unwrap();
            assert_eq!(arms[..2], [json!("match"), json!(["get", "kind"])]);
            let colours: Vec<&str> = CalmingKind::ALL
                .iter()
                .map(|kind| {
                    arms[2..arms.len() - 1].chunks(2).find(|p| p[0] == kind.id()).unwrap_or_else(|| panic!("{} has no colour", kind.id()))[1].as_str().unwrap()
                })
                .collect();
            for (kind, colour) in CalmingKind::ALL.iter().zip(&colours) {
                let seen = contrast(colour, land);
                assert!(seen >= 3.0, "WCAG 1.4.11: {} {colour} on {land} ({theme}): {seen:.2}", kind.id());
                assert_eq!(*colour, calming_fill(*kind, on_dark));
            }
            let mut distinct = colours.clone();
            distinct.sort_unstable();
            distinct.dedup();
            assert_eq!(distinct.len(), colours.len(), "{theme}: {colours:?}");
        }
    }

    #[test]
    fn the_lines_on_a_mark_stand_out_from_the_ground_the_pieces_and_the_slab_they_lie_on() {
        use crate::street::model::CalmingKind;
        use cityloom_util_draw_model::contrast::{app_css, contrast, token};
        use cityloom_util_text_model::catalogue::kind_index;
        let (light, dark) = token(app_css(), "land");
        for (on_dark, land) in [(false, light.unwrap()), (true, dark.unwrap())] {
            let ink = if on_dark { CALMING_INK_DARK } else { CALMING_INK_LIGHT };
            // the edges and ramp lines, on the ground and on every piece a mark lies over
            let mut grounds = vec![land.clone()];
            grounds.extend(
                PIECE_FILLS
                    .iter()
                    .filter(|(id, ..)| crate::street::model::calming_lifts(kind_index(id).unwrap()))
                    .map(|(_, l, d)| (if on_dark { *d } else { *l }).to_string()),
            );
            for ground in &grounds {
                assert!(contrast(ink, ground) >= 3.0, "{ink} on {ground}: {:.2}", contrast(ink, ground));
            }
            // the bars on a crossing's slab, the bollards on a filter's, the ramp lines on a table's
            let (bar, bollard) = if on_dark { (CALMING_BAR_DARK, CALMING_BOLLARD_DARK) } else { (CALMING_BAR_LIGHT, CALMING_BOLLARD_LIGHT) };
            let ramp = if on_dark { CALMING_RAMP_DARK } else { CALMING_RAMP_LIGHT };
            for (mark, slab) in [
                (bar, calming_fill(CalmingKind::Crossing, on_dark)),
                (bollard, calming_fill(CalmingKind::ModalFilter, on_dark)),
                (ramp, calming_fill(CalmingKind::Table, on_dark)),
            ] {
                assert!(contrast(mark, slab) >= 3.0, "{mark} on {slab}: {:.2}", contrast(mark, slab));
            }
        }
    }

    fn transit_plan() -> Vec<Value> {
        serde_json::from_str(&transit_layers(45.5)).unwrap()
    }

    fn transit_layer(id: &str) -> Value {
        transit_plan().into_iter().find(|l| l["id"] == id).unwrap_or_else(|| panic!("no layer {id}"))
    }

    /// What a `match` on a feature's `band` comes to for `band`, plus nothing: the value of its arm, else its fallback.
    fn of_band(expression: &Value, band: &str) -> f64 {
        let m = expression.as_array().expect("a match");
        assert_eq!(m[..2], [json!("match"), json!(["get", "band"])], "{expression}");
        m[2..m.len() - 1].chunks(2).find(|p| p[0] == band).map_or(&m[m.len() - 1], |p| &p[1]).as_f64().unwrap()
    }

    #[test]
    fn the_transit_lines_are_cased_then_drawn_once_per_theme_muted_where_not_editable() {
        let l = transit_plan();
        let ids: Vec<&str> = l.iter().map(|l| l["id"].as_str().unwrap()).collect();
        assert_eq!(
            ids,
            ["transit-casing-light", "transit-casing-dark", "transit-line-light", "transit-line-dark", "transit-unknown-light", "transit-unknown-dark"]
        );
        assert_eq!(TRANSIT, "transit", "the adapter's name");
        for layer in &l {
            assert_eq!((layer["type"].as_str(), layer["source"].as_str()), (Some("line"), Some(TRANSIT)), "{layer}");
            assert_eq!(layer["paint"]["line-opacity"], opacity(1.0), "{layer}");
        }
        for theme in ["light", "dark"] {
            let shown: Vec<&str> =
                l.iter().filter(|layer| visibility_on(&layer["layout"]["visibility"], theme) == "visible").map(|l| l["id"].as_str().unwrap()).collect();
            assert_eq!(shown, ["casing", "line", "unknown"].map(|part| format!("transit-{part}-{theme}")));
        }
    }

    /// What a paint expression comes to, in pixels, at `zoom` for a street `width_m` wide: the arithmetic the street's
    /// widths are written in, and the base-2 interpolation over the zoom.
    fn pixels(expression: &Value, zoom: f64, width_m: f64) -> f64 {
        if let Some(n) = expression.as_f64() {
            return n;
        }
        let e = expression.as_array().unwrap_or_else(|| panic!("{expression}"));
        let of = |v: &Value| pixels(v, zoom, width_m);
        match e[0].as_str().unwrap() {
            "get" => {
                assert_eq!(e[1], "width_m");
                width_m
            }
            "+" => e[1..].iter().map(of).sum(),
            "*" => e[1..].iter().map(of).product(),
            "max" => e[1..].iter().map(of).fold(f64::MIN, f64::max),
            "interpolate" => {
                assert_eq!((&e[1], &e[2]), (&json!(["exponential", 2]), &json!(["zoom"])), "{expression}");
                let stops: Vec<(f64, &Value)> = e[3..].chunks(2).map(|s| (s[0].as_f64().unwrap(), &s[1])).collect();
                let next = stops.iter().position(|s| s.0 >= zoom).unwrap_or(stops.len() - 1).max(1);
                let ((from, a), (to, b)) = (stops[next - 1], stops[next]);
                let t = ((zoom - from).exp2() - 1.0) / ((to - from).exp2() - 1.0);
                of(a) * (1.0 - t) + of(b) * t
            }
            other => panic!("{other} in {expression}"),
        }
    }

    #[test]
    fn the_transit_lines_run_beside_the_street_and_beside_its_edge_in_colour_from_the_pieces_zoom() {
        for lat in [0.0, 45.5, 60.0] {
            let street = layer(lat, "places-casing")["paint"]["line-width"].clone();
            let plan: Vec<Value> = serde_json::from_str(&piece_layers(lat)).unwrap();
            let edge = plan.iter().find(|l| l["id"] == "places-plan-edge").unwrap();
            let l: Vec<Value> = serde_json::from_str(&transit_layers(lat)).unwrap();
            assert_eq!(l.len(), 6);
            for transit in &l {
                assert!(transit["paint"].get("line-offset").is_none(), "one on each side: {transit}");
                // the coloured line starts inside its casing's border
                let border = if transit["id"].as_str().unwrap().starts_with("transit-casing") { 0.0 } else { 2.0 * TRANSIT_BORDER_PX };
                let gap = &transit["paint"]["line-gap-width"];
                for width_m in [1.0, 10.0, 40.0] {
                    for zoom in [0.0, 10.0, 14.0, 15.5, 16.0] {
                        // the gap is the street's drawn width, casing and all, so nothing is painted over the street
                        let want = pixels(&street, zoom, width_m) + border;
                        let got = pixels(gap, zoom, width_m);
                        assert!((got - want).abs() < 1e-6, "{} at {zoom}: {got} for {want}", transit["id"]);
                    }
                    for zoom in [17.0, 17.5, 19.0, 22.0] {
                        // and from the zoom the street's edge is coloured, past that edge on both sides
                        let past = pixels(&edge["paint"]["line-gap-width"], zoom, width_m) + 2.0 * edge["paint"]["line-width"].as_f64().unwrap();
                        let got = pixels(gap, zoom, width_m);
                        assert!((got - past - border).abs() < 1e-6, "{} at {zoom}: {got} past {past}", transit["id"]);
                    }
                }
            }
        }
    }

    #[test]
    fn each_band_is_wider_than_the_one_before_and_unknown_is_dashed() {
        let bands = ["under5", "from5", "from10", "from20"];
        let (line, casing) = (transit_layer("transit-line-light"), transit_layer("transit-casing-light"));
        for (part, light) in [("line", &line), ("casing", &casing)] {
            assert_eq!(transit_layer(&format!("transit-{part}-dark"))["paint"]["line-width"], light["paint"]["line-width"], "the same on both themes");
        }
        let widths: Vec<f64> = bands.iter().map(|b| of_band(&line["paint"]["line-width"], b)).collect();
        assert!(widths.windows(2).all(|w| w[0] < w[1]), "{widths:?}");
        for band in bands.into_iter().chain(["unknown"]) {
            let (inside, around) = (of_band(&line["paint"]["line-width"], band), of_band(&casing["paint"]["line-width"], band));
            // the casing starts a border nearer the street, so it shows on each side of the line
            assert_eq!(around, inside + 2.0 * TRANSIT_BORDER_PX, "{band}");
        }
        const { assert!(TRANSIT_BORDER_PX >= 1.0) };
        assert!(casing.get("filter").is_none(), "every line is cased");
        assert_eq!(line["filter"], json!(["!=", ["get", "band"], "unknown"]));
        assert!(line["paint"].get("line-dasharray").is_none(), "a known frequency is solid");
        let unknown = transit_layer("transit-unknown-light");
        assert_eq!(unknown["filter"], json!(["==", ["get", "band"], "unknown"]));
        assert!(unknown["paint"]["line-dasharray"].is_array());
        assert_eq!(unknown["paint"]["line-width"], line["paint"]["line-width"]);
    }

    #[test]
    fn the_transit_lines_keep_3_to_1_on_the_ground_in_both_themes() {
        use cityloom_util_draw_model::contrast::{app_css, contrast, token};
        let (light, dark) = token(app_css(), "land");
        for (theme, land) in [("light", light.unwrap()), ("dark", dark.unwrap())] {
            let casing = transit_layer(&format!("transit-casing-{theme}"))["paint"]["line-color"].as_str().unwrap().to_string();
            let banded = transit_layer(&format!("transit-line-{theme}"))["paint"]["line-color"].clone();
            let arms = banded.as_array().expect("a match");
            assert_eq!(arms[..2], [json!("match"), json!(["get", "band"])]);
            let mut colours: Vec<String> = ["under5", "from5", "from10", "from20"]
                .iter()
                .map(|band| arms[2..arms.len() - 1].chunks(2).find(|p| p[0] == *band).unwrap_or_else(|| panic!("{band}"))[1].as_str().unwrap().to_string())
                .collect();
            colours.push(transit_layer(&format!("transit-unknown-{theme}"))["paint"]["line-color"].as_str().unwrap().to_string());
            for colour in &colours {
                // on the ground, and against its own casing, which is what it lies on over a street
                for under in [&land, &casing] {
                    let seen = contrast(colour, under);
                    assert!(seen >= 3.0, "WCAG 1.4.11: {colour} on {under} ({theme}): {seen:.2}");
                }
            }
            // the busier the street, the further its colour is from the ground
            let from_ground: Vec<f64> = colours[..4].iter().map(|c| contrast(c, &land)).collect();
            assert!(from_ground.windows(2).all(|w| w[0] < w[1]), "{theme}: {from_ground:?}");
            colours.sort();
            colours.dedup();
            assert_eq!(colours.len(), 5, "{theme}: each its own colour");
        }
    }
}
