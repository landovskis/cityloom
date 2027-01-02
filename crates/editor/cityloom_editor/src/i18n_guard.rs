//! A migrated file says nothing in words of its own: every sentence comes from a message.
//!
//! The files are read with Rust's own lexer (`proc_macro2`), so char literals, raw and multi-line
//! strings and comments are what the compiler sees, and `view! { … }` is walked like any group.
//! A file is named by its path under its crate's `src/`, whichever editor crate holds it (`guard_sources`).

use std::str::FromStr;

use proc_macro2::{Delimiter, TokenStream, TokenTree};

use crate::guard_sources;

/// The `.rs` files of `account`, `archive`, `map`, `place`, `junction`, `city`, `restriction`, `sync`, `project`, `timeline`, `standards`, `share`, `presentation`, `transit` and `cycling` that are not in `MIGRATED`, and why. Every other
/// one is, and a test fails on a file of these slices that is in neither list, so a new file is scanned from
/// the day it is added.
const LEFT_OUT: &[(&str, &str)] = &[
    ("keys.rs", "storage keys more than one slice uses; it holds no wording (its keys are kebab-case, but not messages)"),
    ("city/store.rs", "storage keys and persistence; it holds no wording (its keys are kebab-case, but not messages)"),
    ("restriction/store.rs", "storage keys and persistence; it holds no wording (its keys are kebab-case, but not messages)"),
    ("map/vm/style.rs", "MapLibre style JSON (layer ids, paint property names): data for the map library, not text"),
    ("account/tests.rs", "test-only"),
    (
        "project/store.rs",
        "storage keys and persistence; its one word, the placeholder name the sync gives a project, is data replaced by the project's own record",
    ),
    ("project/tests.rs", "test-only"),
    ("share/store.rs", "storage keys and persistence of the links made on a device; it holds no wording (its keys are kebab-case, but not messages)"),
    ("share/tests.rs", "test-only"),
    ("project/copies.rs", "storage keys and persistence of the copies of shared designs; it holds no wording (its keys are kebab-case, but not messages)"),
    ("timeline/store.rs", "storage keys and persistence; it holds no wording (its keys are kebab-case, but not messages)"),
    ("timeline/tests.rs", "test-only"),
    ("presentation/store.rs", "storage keys and persistence; it holds no wording (its keys are kebab-case, but not messages)"),
    ("presentation_screen/offline.rs", "the paths of the files a presentation keeps to run offline (the font names are folders); it holds no wording"),
    ("presentation/tests.rs", "test-only"),
    ("presentation_screen/tests.rs", "test-only"),
    ("presentation/document.rs", "the port a project carries the presentation through; its one literal is the field of the archive and the share link"),
    ("reporting/tests.rs", "test-only"),
    ("transit/store.rs", "storage keys and persistence; it holds no wording"),
    ("transit/tests.rs", "test-only"),
    ("transit/model/tests.rs", "test-only"),
    ("standards/store.rs", "storage keys and persistence; it holds no wording (its keys are kebab-case, but not messages)"),
    ("standards/per_project.rs", "a project's profile document and its storage keys; it holds no wording (its keys are kebab-case, but not messages)"),
    ("standards/tests.rs", "test-only"),
    ("archive/tests.rs", "test-only"),
    ("sync/tests.rs", "test-only"),
    ("sync/testing.rs", "test-only"),
    ("map/view/tests.rs", "test-only"),
    ("junction/view/tests.rs", "test-only"),
    ("junction/model/fixtures.rs", "test-only"),
    ("city/model/fixtures.rs", "test-only"),
    ("restriction/fixtures.rs", "test-only"),
    (
        "atlas.rs",
        "the Atlas's English names and notes are source data; what a person reads goes through `name_key` / `note_key`, and a test holds the English .ftl names and notes equal to them",
    ),
];

const MIGRATED: &[&str] = &[
    // Files are added here as their task completes.
    "presentation/mod.rs",
    "reporting/mod.rs",
    "presentation_screen/figure_svg.rs",
    "presentation_screen/keys.rs",
    "presentation/model.rs",
    "presentation/merge.rs",
    "presentation_screen/offline_view.rs",
    "presentation_screen/offline_vm.rs",
    "presentation/photos.rs",
    "presentation_screen/present.rs",
    "presentation/step.rs",
    "presentation_junction/mod.rs",
    "presentation_street/mod.rs",
    "standard_qc_mtq/mod.rs",
    "standard_qc_mtl/mod.rs",
    "presentation/talk.rs",
    "presentation_screen/present_view.rs",
    "presentation/text.rs",
    "presentation/format.rs",
    "presentation_screen/mod.rs",
    "presentation_screen/format.rs",
    "presentation_screen/text.rs",
    "presentation/view.rs",
    "presentation/vm.rs",
    "archive/mod.rs",
    "archive/model.rs",
    "archive/text.rs",
    "archive/view.rs",
    "archive/vm.rs",
    "standards/mod.rs",
    "standards/model.rs",
    "standards/shipped.rs",
    "standards/text.rs",
    "standards/view.rs",
    "standards/vm.rs",
    "standards/words.rs",
    "street/words.rs",
    "junction/words.rs",
    "city/words.rs",
    "restriction/words.rs",
    "map/words.rs",
    "reporting/words.rs",
    "reporting/from_documents.rs",
    "junction/draw/mod.rs",
    "street/draw/mod.rs",
    "street/model/profile.rs",
    "account/mod.rs",
    "account/text.rs",
    "account/view.rs",
    "account/vm.rs",
    "restriction/draw.rs",
    "restriction/mod.rs",
    "restriction/model.rs",
    "restriction/on_street.rs",
    "street/model/claims.rs",
    "street/model/transit_claims.rs",
    "junction/model/claims.rs",
    "street/model/calming.rs",
    "street/model/curb.rs",
    "street/model/green.rs",
    "street/model/stop.rs",
    "street/model/stop_end.rs",
    "street/model/zones.rs",
    "street/model/pick.rs",
    "street/vm/text.rs",
    "sync/local.rs",
    "sync/repository.rs",
    "city/records.rs",
    "restriction/records.rs",
    "timeline/records.rs",
    "presentation/records.rs",
    "transit/mod.rs",
    "transit/model.rs",
    "transit/on_place.rs",
    "transit/vm.rs",
    "standards/records.rs",
    "project/records.rs",
    "sync/source.rs",
    "sync/hub.rs",
    "sync/mod.rs",
    "sync/text.rs",
    "sync/vm.rs",
    "sync/model.rs",
    "street/view/notes.rs",
    "street/view/notes_tray.rs",
    "street/view/osm_source.rs",
    "junction/view/notes_tray.rs",
    "junction/view/signal_folds.rs",
    "street/vm/impact.rs",
    "street/vm/compare.rs",
    "street/vm/claims.rs",
    "street/view/compare.rs",
    "street/model/walk.rs",
    "street/vm/eye.rs",
    "street/view/eye.rs",
    "eye_view.rs",
    "street/view/page.rs",
    "street/view/add_menu.rs",
    "street/view/transform.rs",
    "street/model/compare.rs",
    "street/model/geometry.rs",
    "junction/model/compare.rs",
    "junction/vm/compare.rs",
    "junction/vm/claims.rs",
    "junction/view/compare.rs",
    "junction/model/eye.rs",
    "junction/vm/eye.rs",
    "junction/vm/home.rs",
    "junction/view/eye.rs",
    "junction/draw/iso/eye.rs",
    "street/model/pieces.rs",
    "street/view/mod.rs",
    "street/model/measures.rs",
    "street/view/inspector.rs",
    "street/model/mod.rs",
    "said.rs",
    "time.rs",
    "sources_view.rs",
    "goals.rs",
    "goal_terms.rs",
    "goals_view.rs",
    "claims.rs",
    "claims_page.rs",
    "claims_view.rs",
    "scenarios.rs",
    "scenario_terms.rs",
    "scenarios_view.rs",
    "compare.rs",
    "compare_view.rs",
    "street/vm/mod.rs",
    "street/vm/keys.rs",
    "street/view/calming_strip.rs",
    "street/view/calming_tools.rs",
    "street/view/curb_strip.rs",
    "street/draw/figure.rs",
    "street/view/curb_tools.rs",
    "street/vm/row.rs",
    "street/vm/transform.rs",
    "street/view/stop_tools.rs",
    "street/view/transit_view.rs",
    "street/vm/transit.rs",
    "street/model/transit.rs",
    "street/view/green_strip.rs",
    "street/view/green_tools.rs",
    "street/view/speed_view.rs",
    "street/view/piece_list.rs",
    "street/view/panel_path.rs",
    "street/vm/add_menu.rs",
    "street/vm/level.rs",
    "street/vm/plan.rs",
    "city/mod.rs",
    "street/vm/watch.rs",
    "street/mod.rs",
    "street/vm/home.rs",
    "street/vm/areas.rs",
    "ends.rs",
    "iso/format.rs",
    "iso/shading.rs",
    "iso/paint.rs",
    "street/draw/iso/mod.rs",
    "street/draw/iso/green.rs",
    "street/draw/iso/markings.rs",
    "street/draw/iso/paint.rs",
    "street/draw/iso/symbols.rs",
    "street/draw/iso/projection.rs",
    "street/draw/iso/raised.rs",
    "street/draw/iso/sign.rs",
    "street/draw/iso/solids.rs",
    "street/draw/iso/surface.rs",
    "street/view/plan/mod.rs",
    "street/view/plan/scale.rs",
    "street/view/plan/component.rs",
    "street/view/plan/hit.rs",
    "street/view/scroll.rs",
    "shell/vm.rs",
    "shell/view.rs",
    "shell/share_view.rs",
    "shell/tray.rs",
    "shell/session.rs",
    "shell/session_view.rs",
    "shell/mod.rs",
    "shell/ports.rs",
    "shell/rail.rs",
    "project/in_shell.rs",
    "project/loading.rs",
    "map/vm/mod.rs",
    "map/vm/areas.rs",
    "map/vm/handover.rs",
    "map/view/areas_view.rs",
    "map/view/mod.rs",
    "map/vm/overlay.rs",
    "map/model/mod.rs",
    "map/model/editable.rs",
    "map/model/corridor.rs",
    "map/vm/selection.rs",
    "map/view/selection_view.rs",
    "map/model/network.rs",
    "network.rs",
    "transit_map.rs",
    "cycling_map.rs",
    "street_map.rs",
    "map/model/report_input.rs",
    "reporting/view.rs",
    "reporting/vm/mod.rs",
    "reporting/report.rs",
    "reporting/review.rs",
    "map/model/tools.rs",
    "map/view/network_view.rs",
    "map/view/details.rs",
    "map/view/goal_view.rs",
    "map/mod.rs",
    "map/vm/plan.rs",
    "map/vm/transit.rs",
    "map/view/home.rs",
    "map/view/svg.rs",
    "place/mod.rs",
    "area.rs",
    "place/gazetteer.rs",
    "place/loader.rs",
    "tiles.rs",
    "place/view.rs",
    "junction/model/mod.rs",
    "junction/model/read_model.rs",
    "junction/draw/phase_svg.rs",
    "junction/model/actuation.rs",
    "junction/model/bicycles.rs",
    "junction/model/calls.rs",
    "junction/model/control.rs",
    "junction/model/signal.rs",
    "junction/model/plans.rs",
    "junction/model/preemption.rs",
    "junction/model/transit.rs",
    "junction/model/transit_facts.rs",
    "junction/vm/transit_list.rs",
    "junction/view/transit_view.rs",
    "junction/draw/text.rs",
    "junction/view/turns.rs",
    "junction/model/turbo.rs",
    "junction/model/turbo_ring.rs",
    "junction/model/turbo_spiral.rs",
    "junction/vm/mod.rs",
    "junction/vm/watch.rs",
    "junction/vm/keys.rs",
    "junction/mod.rs",
    "cycling/mod.rs",
    "junction/view/mod.rs",
    "junction/view/page.rs",
    "junction/view/notes.rs",
    "junction/view/drawing.rs",
    "junction/draw/iso/mod.rs",
    "junction/draw/iso/build.rs",
    "junction/draw/iso/scene.rs",
    "junction/draw/iso_marks.rs",
    "junction/view/inspector.rs",
    "city/binding.rs",
    "city/ids.rs",
    "city/import.rs",
    "city/keys.rs",
    "city/merge.rs",
    "city/model.rs",
    "city/model/neighbours.rs",
    "city/model/network_read.rs",
    "city/edits.rs",
    "junction/model/beyond.rs",
    "junction/model/curbside.rs",
    "junction/draw/figure.rs",
    "junction/model/stops.rs",
    "junction/draw/frame.rs",
    "junction/model/geometry.rs",
    "junction/model/paths.rs",
    "map/vm/camera.rs",
    "project/context.rs",
    "project/getting.rs",
    "project/migrate.rs",
    "project/mod.rs",
    "project/model.rs",
    "project/text.rs",
    "project/view.rs",
    "project/vm.rs",
    "share/links.rs",
    "share/mod.rs",
    "share/model.rs",
    "share/text.rs",
    "share/view.rs",
    "share/vm.rs",
    "timeline/mod.rs",
    "timeline/model.rs",
    "timeline/text.rs",
    "timeline/view.rs",
    "timeline/vm.rs",
    "timeline/work.rs",
    "city/projection.rs",
    "city/scenario.rs",
];

/// Attributes whose value is text a person reads (also as `attr:<name>`).
const TEXT_ATTRS: &[&str] = &["aria-label", "title", "placeholder", "alt"];

/// Literals that are keys, not words.
const ALLOWED: &[&str] = &[
    "Escape",
    "Enter",
    "ArrowDown",
    "ArrowUp",
    "ArrowLeft",
    "ArrowRight",
    "Home",
    "End",
    "Delete",
    "Backspace",
    "Tab",
    "Shift",
    "Control",
    "Meta",
    "PageUp",
    "PageDown",
];

/// Literals that look like words and are not, each with the reason. Empty unless needed.
const ALLOWED_LITERALS: &[(&str, &str)] = &[
    ("CC BY 4.0, non-commercial use only", "a licence as the feed list writes it, matched and never shown"),
    ("RTC’s own licence", "a licence as the feed list writes it, matched and never shown"),
    ("STL’s own terms", "a licence as the feed list writes it, matched and never shown"),
    ("STO’s own terms", "a licence as the feed list writes it, matched and never shown"),
    ("Transcollines’ own terms", "a licence as the feed list writes it, matched and never shown"),
    ("the sync document serialises", "a panic message about the code, never shown"),
    ("the sync is given the root storage, not a project's", "a debug assertion about the code, never shown"),
    ("left: min(%, calc(100% - px)); width: max(%, px); top: px", "the style of a cell of the Green row, CSS"),
    ("notice notice--error", "two CSS classes of the design archive's refusal, drawn as the shared notice"),
    ("an archive serialises", "a panic message about the code, never shown"),
    ("the inputs call the function they are given", "a panic message about the code, never shown"),
    ("lit warn", "two CSS classes of a movement in a phase drawing"),
    (
        "left: %; top: %; transform: translate(clamp(-cqw, -50%, cqw - 100%), clamp(-cqh, -50%, cqh - 100%))",
        "the style that places a street's name over a present-page figure, CSS",
    ),
    ("input, select, textarea, [contenteditable]", "a CSS selector: the fields that keep every key of the present page"),
    ("button, a[href], summary", "a CSS selector: what Enter and Space press on the present page"),
    ("(any-pointer: coarse)", "a CSS media query the street plan asks for its target size (street/view/plan/component.rs), not words"),
    (
        "Shift+ArrowLeft Shift+ArrowRight Shift+PageUp Shift+PageDown Shift+Home Shift+End Enter Escape Alt+ArrowLeft Alt+ArrowRight Shift+Alt+ArrowLeft Shift+Alt+ArrowRight",
        "the keys of the street plan's point as aria-keyshortcuts names them (street/view/plan/component.rs), not words",
    ),
    ("plan-thing plan-chosen", "two CSS classes of the chosen thing on the street's plan (street/view/plan/mod.rs)"),
    ("OpenStreetMap", "a provider's brand name, not translated"),
    ("Google", "a provider's brand name, not translated"),
    ("Microsoft", "a provider's brand name, not translated"),
    ("Apple", "a provider's brand name, not translated"),
    ("iso-flat k- mat-", "CSS classes of a shape of the junction's 2.5D, the kind's id or the material inside (junction/draw/iso/scene.rs)"),
    ("iso-table iso-flat k- mat-", "CSS classes of a shape of the junction's 2.5D, the kind's id or the material inside (junction/draw/iso/scene.rs)"),
    ("iso-ramp k-", "CSS classes of a shape of the junction's 2.5D, the kind's id or the material inside (junction/draw/iso/scene.rs)"),
    ("iso-side k-", "CSS classes of a shape of the junction's 2.5D, the kind's id or the material inside (junction/draw/iso/scene.rs)"),
    ("iso-top k- mat-", "CSS classes of a shape of the junction's 2.5D, the kind's id or the material inside (junction/draw/iso/scene.rs)"),
    ("iso-head ", "CSS classes of a shape of the junction's 2.5D, the kind's id or the material inside (junction/draw/iso/scene.rs)"),
    ("sel-box iso-sel", "CSS classes of a shape of the junction's 2.5D, the kind's id or the material inside (junction/draw/iso/scene.rs)"),
    ("iso-name t-mark t-halo", "CSS classes of a shape of the junction's 2.5D, the kind's id or the material inside (junction/draw/iso/scene.rs)"),
    ("lane-hit on", "the CSS classes of the selected lane's place to press in the junction's 2.5D"),
    ("eye-lens red", "CSS classes of the junction's eye-level drawing (junction/draw/iso/eye.rs)"),
    ("eye-lens amber", "CSS classes of the junction's eye-level drawing (junction/draw/iso/eye.rs)"),
    ("eye-lens green", "CSS classes of the junction's eye-level drawing (junction/draw/iso/eye.rs)"),
    (" eye-arrow", "CSS classes of the junction's eye-level drawing (junction/draw/iso/eye.rs)"),
    ("iso-casing warn", "the CSS classes of the dark casing under a warning mark of the junction's 2.5D"),
    ("t-mark t-halo", "CSS classes of a text of the junction's 2.5D"),
    ("t-dim t-halo", "CSS classes of a text of the junction's 2.5D"),
    ("t-note t-halo measure-tag", "CSS classes of a measure's Atlas code in the junction's 2.5D"),
    ("curb-line bad", "CSS classes of a failing corner's curb in the junction's 2.5D"),
    ("curb-use curb-use-bad", "CSS classes of a failing curbside use's outline in the junction's 2.5D"),
    ("dim dim-warn", "CSS classes of a long crossing's dimension line in the junction's 2.5D"),
    (" out", "a CSS class appended to a lane arrow's class list in the junction's 2.5D"),
    ("iso-paint white", "CSS classes of the 2.5D's pavement paint"),
    ("iso-paint yellow", "CSS classes of the 2.5D's pavement paint"),
    ("iso-section iso-across", "CSS classes of the 2.5D's section across a zone boundary"),
    ("Polygon", "a GeoJSON geometry type, data for MapLibre"),
    (" stop-bad", "a CSS class appended to a class list"),
    (" stop-bulb", "a CSS class appended to a class list"),
    (" stop-island", "a CSS class appended to a class list"),
    (" t-blue", "a CSS class appended to a class list"),
    ("(max-width: 1100px)", "a media query"),
    ("(max-width: 560px)", "a media query: the width below which the add menu's topics are a row of tabs"),
    ("(prefers-reduced-motion: reduce)", "a media query"),
    ("input, select, textarea", "a CSS selector"),
    ("the page has no #", "a panic message about the page's markup, for the developer"),
    (".notes [role=tab]", "a CSS selector"),
    (".top-end .menu-button", "a CSS selector"),
    ("#standards-manage > summary", "a CSS selector"),
    ("(prefers-color-scheme: dark)", "a media query"),
    ("(min-width: 1360px)", "a media query"),
    ("recipes use catalogue kinds", "a panic message about the code, never shown"),
    ("catalogue kind", "a panic message about the code, never shown"),
    ("the edits serialise", "a panic message about the code, never shown"),
    ("Feature", "a GeoJSON type name, data for MapLibre"),
    ("FeatureCollection", "a GeoJSON type name, data for MapLibre"),
    ("LineString", "a GeoJSON geometry type, data for MapLibre"),
    ("Point", "a GeoJSON geometry type, data for MapLibre"),
    ("Plateau Mont-Royal, Montréal", "the default area's own name: a place name is data, like the street names OpenStreetMap gives"),
    ("Kensington Market, Toronto", "the name of the place Toronto's projects open on: data, as the default area's is"),
    ("Mount Pleasant, Vancouver", "the name of the place Vancouver's projects open on: data, as the default area's is"),
    ("an arm carries the street it reads", "a panic message about the code, never shown"),
    ("a junction state is always drawable", "a panic message about the code, never shown"),
    (" on", "a CSS class appended to a class list"),
    (" bad", "a CSS class appended to a class list"),
    (" read-only", "a CSS class appended to a turn's class list on a page shown read-only"),
    (" t-warn", "a CSS class of the junction plan, appended to a class list"),
    (" no", "a CSS class of the junction plan, appended to a class list"),
    (" indirect", "a CSS class of the junction plan, appended to a class list"),
];

fn is_path_data(s: &str) -> bool {
    s.chars().all(|c| "MmLlHhVvCcSsQqTtAaZz0123456789 .,-".contains(c))
}

fn looks_like_words(s: &str) -> bool {
    if ALLOWED.contains(&s) || ALLOWED_LITERALS.iter().any(|(l, _)| *l == s) || is_path_data(s) {
        return false;
    }
    let has_word = |t: &str| t.split(|c: char| !c.is_ascii_alphabetic()).any(|w| w.len() >= 2 && w.chars().all(|c| c.is_ascii_alphabetic()));
    let mut chars = s.chars();
    let capitalised = s.len() >= 2
        && chars.next().is_some_and(|c| c.is_ascii_uppercase())
        && chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_alphabetic());
    (s.contains(' ') && has_word(s)) || capitalised
}

/// The text of a string literal as written (escapes left alone), or `None` for any other literal.
fn string_text(lit: &str) -> Option<&str> {
    let raw = lit.strip_prefix('r').map(|r| r.trim_start_matches('#'));
    match raw {
        Some(r) => {
            let hashes = lit.len() - 1 - r.len();
            r.strip_suffix(&"#".repeat(hashes))?.strip_prefix('"')?.strip_suffix('"')
        }
        None => lit.strip_prefix('"')?.strip_suffix('"'),
    }
}

/// What a literal says in words: markup tags, `name="value"` attributes and `{…}` placeholders are not words, what lies between the tags is.
fn pieces(s: &str) -> Vec<String> {
    // A backslash at the end of a line joins it to the next, without that line's indent.
    let s = s.split("\\\n").enumerate().map(|(n, p)| if n == 0 { p } else { p.trim_start() }).collect::<String>().replace("\\\"", "\"");
    let mut no_tags = String::new();
    let mut in_tag = false;
    for c in s.chars() {
        match (c, in_tag) {
            ('<', false) if !s.contains("< ") => {
                in_tag = true;
                no_tags.push('\n');
            }
            ('>', true) => {
                in_tag = false;
                no_tags.push('\n');
            }
            (_, false) => no_tags.push(c),
            _ => {}
        }
    }
    let mut no_attrs = String::new();
    let mut rest = no_tags.as_str();
    while let Some(eq) = rest.find("=\"") {
        let head = &rest[..eq];
        let name = head.rfind(|c: char| !(c.is_ascii_alphanumeric() || "-_:".contains(c))).map_or(0, |k| k + 1);
        no_attrs.push_str(&head[..name]);
        let value = &rest[eq + 2..];
        rest = value.find('"').map_or("", |q| &value[q + 1..]);
    }
    no_attrs.push_str(rest);
    let mut bare = String::new();
    let mut depth = 0;
    for c in no_attrs.chars() {
        match c {
            '{' => depth += 1,
            '}' if depth > 0 => depth -= 1,
            _ if depth == 0 => bare.push(c),
            _ => {}
        }
    }
    bare.split('\n').filter(|p| !p.trim().is_empty()).map(str::to_string).collect()
}

pub(crate) fn is_cfg_test(attr: &TokenTree) -> bool {
    let TokenTree::Group(g) = attr else { return false };
    let t: Vec<TokenTree> = g.stream().into_iter().collect();
    matches!(t.as_slice(), [TokenTree::Ident(c), TokenTree::Group(a)]
        if c == "cfg" && a.stream().to_string() == "test")
}

pub(crate) fn is_punct(t: &TokenTree, c: char) -> bool {
    matches!(t, TokenTree::Punct(p) if p.as_char() == c)
}

/// Whether `a` ends where `b` starts, with nothing between.
fn touches(a: &TokenTree, b: &TokenTree) -> bool {
    a.span().end().line == b.span().start().line && a.span().end().column == b.span().start().column
}

/// Where the name of an attribute begins, for the `=` at `eq`: back over identifiers, `-` and `:`. `None` when there is no name.
fn name_start(t: &[TokenTree], eq: usize) -> Option<usize> {
    let mut s = eq;
    while s > 0 && (matches!(t[s - 1], TokenTree::Ident(_)) || is_punct(&t[s - 1], '-') || is_punct(&t[s - 1], ':')) && (s == eq || touches(&t[s - 1], &t[s])) {
        s -= 1;
    }
    (s < eq).then_some(s)
}

fn attribute_name(t: &[TokenTree], start: usize, eq: usize) -> String {
    t[start..eq].iter().map(|x| x.to_string()).collect()
}

/// Whether the value of an attribute is scanned: text a person reads, or code (an event handler, a property, a directive).
fn is_scanned_attr(name: &str) -> bool {
    TEXT_ATTRS.contains(&name.strip_prefix("attr:").unwrap_or(name))
        || ["on:", "prop:", "use:", "bind:", "let:"].iter().any(|p| name.starts_with(p))
        || name == "ref"
        || name == "node_ref"
}

/// Whether the `=` at `i` is an attribute's: it touches the value after it and the name before it.
fn attribute_at(t: &[TokenTree], i: usize) -> Option<String> {
    let value = t.get(i + 1)?;
    if !is_punct(&t[i], '=')
        || !touches(&t[i], value)
        || (i > 0 && matches!(&t[i - 1], TokenTree::Punct(_)) && !is_punct(&t[i - 1], '-') && !is_punct(&t[i - 1], ':'))
    {
        return None;
    }
    let start = name_start(t, i)?;
    touches(&t[i - 1], &t[i]).then(|| attribute_name(t, start, i))
}

/// Where the value of the non-text attribute whose `=` is at `eq` ends: one group or literal, else up to the next attribute or `>`.
fn value_end(t: &[TokenTree], eq: usize) -> usize {
    if matches!(t[eq + 1], TokenTree::Group(_) | TokenTree::Literal(_)) {
        return eq + 2;
    }
    let mut j = eq + 1;
    while j < t.len() {
        if attribute_at(t, j).is_some() {
            return name_start(t, j).unwrap_or(j);
        }
        if is_punct(&t[j], '>') && !is_punct(&t[j - 1], '=') && !is_punct(&t[j - 1], '-') {
            return j;
        }
        j += 1;
    }
    t.len()
}

/// Calls `visit(line, text)` for each string literal in code that is not a test or an attribute that is not text.
fn walk(stream: TokenStream, visit: &mut dyn FnMut(usize, &str)) {
    let t: Vec<TokenTree> = stream.into_iter().collect();
    let mut i = 0;
    while i < t.len() {
        // An attribute (and so a doc comment) is not text; `#[cfg(test)]` also takes the item after it.
        if is_punct(&t[i], '#') {
            let mut j = i + 1;
            if t.get(j).is_some_and(|x| is_punct(x, '!')) {
                j += 1;
            }
            if let Some(attr @ TokenTree::Group(_)) = t.get(j).filter(|x| matches!(x, TokenTree::Group(g) if g.delimiter() == Delimiter::Bracket)) {
                i = j + 1;
                if is_cfg_test(attr) {
                    while i < t.len() && !is_punct(&t[i], ';') && !matches!(&t[i], TokenTree::Group(b) if b.delimiter() == Delimiter::Brace) {
                        i += 1;
                    }
                    i += 1;
                }
                continue;
            }
        }
        if let Some(name) = attribute_at(&t, i)
            && !is_scanned_attr(&name)
        {
            i = value_end(&t, i);
            continue;
        }
        match &t[i] {
            TokenTree::Group(g) => walk(g.stream(), visit),
            TokenTree::Literal(l) => {
                let text = l.to_string();
                if let Some(s) = string_text(&text) {
                    visit(l.span().start().line, s);
                }
            }
            _ => {}
        }
        i += 1;
    }
}

/// The text still in `src` as `(line, literal)`.
fn offenders(src: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    match TokenStream::from_str(src) {
        Ok(stream) => walk(stream, &mut |line, s| out.extend(pieces(s).into_iter().filter(|p| looks_like_words(p)).map(|p| (line, p)))),
        Err(e) => out.push((0, format!("does not lex: {e}"))),
    }
    out
}

/// The files of `list`, each with its text in `sources`. One that no editor crate has is a panic.
fn listed_in<'a>(list: &[&'a str], sources: &guard_sources::Sources) -> Vec<(&'a str, String)> {
    let text = |file: &&'a str| (*file, sources.get(*file).unwrap_or_else(|| panic!("MIGRATED names {file}, which no editor crate has")).clone());
    list.iter().map(text).collect()
}

/// The files of `MIGRATED`, each with its text.
fn migrated() -> Vec<(&'static str, String)> {
    listed_in(MIGRATED, &guard_sources::sources())
}

#[test]
fn migrated_files_have_no_hardcoded_text() {
    let mut found = Vec::new();
    for (file, src) in migrated() {
        let path = guard_sources::path(file);
        found.extend(offenders(&src).into_iter().map(|(line, lit)| format!("{path}:{line}: {lit:?}")));
    }
    assert!(found.is_empty(), "text still in the code:\n{}", found.join("\n"));
}

// ---- the keys ----
//
// A mistyped message id does not fail: the key itself is shown. So every string literal in a migrated file
// that is shaped like a message id (kebab-case with at least one hyphen: `measure-refused`) must be a
// message in BOTH languages. The net is wide on purpose, any such literal and not only the argument of a
// call, because keys also sit in tables and consts and in `Said::new`/`Arg::Msg` and `plain(..)` calls; the
// price is the few literals of that shape that are not messages, each listed in `NOT_MESSAGE_IDS` with its
// reason. (A key built at run time, `format!("region-{}", id)`, is out of the net's sight; the tests of
// the slice that builds it cover it.)

/// Whether `s` is shaped like a message id: lower-case kebab-case with at least one hyphen.
fn is_message_id(s: &str) -> bool {
    let word = |w: &str| !w.is_empty() && w.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    let mut parts = s.split('-');
    let first = parts.next().unwrap_or("");
    let rest: Vec<&str> = parts.collect();
    word(first) && first.starts_with(|c: char| c.is_ascii_lowercase()) && !rest.is_empty() && rest.iter().all(|w| word(w))
}

/// Literals shaped like a message id that are not one, each with the reason.
const NOT_MESSAGE_IDS: &[(&str, &str)] = &[
    ("st-transit-fwd", "an element id in the street's transit section, not a message"),
    ("st-transit-bwd", "an element id in the street's transit section, not a message"),
    ("st-transit-stops-fwd", "an element id in the street's transit section, not a message"),
    ("st-transit-stops-bwd", "an element id in the street's transit section, not a message"),
    ("jn-routes-unknown-arm", "an element id of the junction's bus routes, not a message"),
    ("street-transit-slot", "the element of web/street.html the transit section is mounted into, not a message"),
    ("cityloom-presentation", "the key a presentation is kept under, which the tests' fake document repeats; not a message"),
    ("report-slot", "the id of the element of a map page the report draws its notice into, not a message"),
    ("access-lane", "the end of the id of a standards profile field's input, not a message"),
    ("crossing-clearance", "the end of the id of a standards profile field's input, not a message"),
    ("mtl-ilot", "the id of a document in `cityloom_util_design_model::sources`, not a message"),
    ("mtl-voie-cyclable", "the id of a document in `cityloom_util_design_model::sources`, not a message"),
    ("mtl-voies", "the id of a document in `cityloom_util_design_model::sources`, not a message"),
    ("qc-mtl", "the id of the Montréal profile that comes with CityLoom, kept as the profile in force; not a message"),
    ("qc-mtq", "the id of the Québec profile that comes with CityLoom, kept as the profile in force; not a message"),
    (
        "mtq-t1-c5",
        "the id in cityloom_util_design_model::sources::SOURCES of Tome I, chapter 5, which the Québec profile's widths were checked against; not a message",
    ),
    (
        "mtq-t1-c15",
        "the id in cityloom_util_design_model::sources::SOURCES of Tome I, chapter 15, which the Québec profile's bike lane was checked against; not a message",
    ),
    ("door-buffer", "the end of the id of a standards profile field's input, not a message"),
    ("patio-walk", "the end of the id of a standards profile field's input, not a message"),
    ("stop-min", "the end of the id of a standards profile field's input, not a message"),
    ("speed-choices", "the end of the id of a standards profile field's input, not a message"),
    ("target-speed", "the end of the id of a standards profile field's input, not a message"),
    ("table-min", "the end of the id of a standards profile field's input, not a message"),
    ("plateau-min", "the end of the id of a standards profile field's input, not a message"),
    ("table-speed", "the end of the id of a standards profile field's input, not a message"),
    ("calming-stop-clear", "the end of the id of a standards profile field's input, not a message"),
    ("calming-junction-clear", "the end of the id of a standards profile field's input, not a message"),
    ("chicane-buildout", "the end of the id of a standards profile field's input, not a message"),
    ("chicane-gap", "the end of the id of a standards profile field's input, not a message"),
    ("chicane-speed", "the end of the id of a standards profile field's input, not a message"),
    ("filter-min", "the end of the id of a standards profile field's input, not a message"),
    ("clear-path", "the end of the id of a standards profile field's input, not a message"),
    ("bioswale-min", "the end of the id of a standards profile field's input, not a message"),
    ("tree-spacing-s", "the end of the id of a standards profile field's input, not a message"),
    ("tree-spacing-m", "the end of the id of a standards profile field's input, not a message"),
    ("tree-spacing-l", "the end of the id of a standards profile field's input, not a message"),
    ("tree-soil-s", "the end of the id of a standards profile field's input, not a message"),
    ("tree-soil-m", "the end of the id of a standards profile field's input, not a message"),
    ("tree-soil-l", "the end of the id of a standards profile field's input, not a message"),
    ("shelter-depth", "the end of the id of a standards profile field's input, not a message"),
    ("island-bike", "the end of the id of a standards profile field's input, not a message"),
    ("stop-junction-clear", "the end of the id of a standards profile field's input, not a message"),
    ("transition-speed", "the end of the id of a standards profile field's input, not a message"),
    ("crossing-stage", "the end of the id of a standards profile field's input, not a message"),
    ("refuge-island", "the end of the id of a standards profile field's input, not a message"),
    ("turn-speed", "the end of the id of a standards profile field's input, not a message"),
    ("raised-turn-speed", "the end of the id of a standards profile field's input, not a message"),
    ("corner-sidewalk", "the end of the id of a standards profile field's input, not a message"),
    ("walk-speed", "the end of the id of a standards profile field's input, not a message"),
    ("max-cycle", "the end of the id of a standards profile field's input, not a message"),
    ("signal-arms", "the end of the id of a standards profile field's input, not a message"),
    ("turbo-skew", "the end of the id of a standards profile field's input, not a message"),
    ("crossing-width", "the end of the id of a standards profile field's input, not a message"),
    ("block-length", "the end of the id of a standards profile field's input, not a message"),
    ("lane-step", "the end of the id of a standards profile field's input, not a message"),
    ("speed-target", "the id of a check, not a message"),
    ("plan-shown", "the id of the junction plan level's choice of time-of-day plan, which the focus goes back to (junction/view/inspector.rs), not a message"),
    ("city-loading", "the id of the element the loader is drawn in while the streets are got (place/view.rs)"),
    ("read-only-slot", "the CSS class of the element the shell puts the read-only tag in, in the top bar (shell/view.rs)"),
    ("projects-slot", "the id of the element the list of projects is drawn into (web/index.html)"),
    ("swap-on", "a CSS class: the label of the scenarios' Delete button that is shown (web/editor.css)"),
    ("swap-off", "a CSS class: the label of the scenarios' Delete button kept hidden for its width (web/editor.css)"),
    ("push-button", "the end of the id of a crossing's push-button detection radio, not a message (junction/view/inspector.rs)"),
    ("early-green", "the end of the id of a street's early-green transit priority radio, not a message (junction/view/inspector.rs)"),
    ("scenario-slot", "the id of the element a place's scenarios are drawn into (web/street.html, web/intersection.html)"),
    ("claims-slot", "the id of the element in the tray's Headline numbers tab a place's claims are drawn into (shell::tray::claims_page)"),
    ("compare-a", "the id of the menu of the design on side A of the comparison page (compare_view.rs)"),
    ("compare-b", "the id of the menu of the design on side B of the comparison page (compare_view.rs)"),
    ("projects-heading", "the id of the list of projects' heading, where focus goes"),
    ("project-name", "the id of the create form's name field, where focus goes"),
    ("project-rename-field", "the id of the rename form's name field, where focus goes"),
    ("project-delete-safe", "the id of the Cancel button of the question before deleting, where focus goes"),
    ("timeline-slot", "the id of the element the timeline is drawn into (web/timeline.html)"),
    ("sharing-slot", "the id of the element the share page is drawn into (web/share.html); not `share-slot`, which is the shell's share menu"),
    ("sharing-create", "the id of the share page's button that makes a link, where focus goes after a link is deleted"),
    ("sharing-delete-safe", "the id of the Cancel button of the question before deleting a share link, where focus goes"),
    ("sharing-open-copy", "the id of the link to an opened copy that lost photos, which takes the focus"),
    ("timeline-name", "the id of the save form's name field, where focus goes"),
    ("timeline-restore-question", "the id of the question asked before restoring, which names its group"),
    ("timeline-delete-question", "the id of the question asked before deleting a milestone, which names its group"),
    ("timeline-restore-safe", "the id of the Cancel button of the question before restoring, where focus goes"),
    ("timeline-delete-safe", "the id of the Cancel button of the question before deleting a milestone, where focus goes"),
    ("map-canvas", "the id of the element MapLibre draws the map into (web/map.html)"),
    ("iso-zebra", "the CSS class of a shape of the junction's 2.5D (junction/draw/iso/scene.rs)"),
    ("iso-stopline", "the CSS class of a shape of the junction's 2.5D (junction/draw/iso/scene.rs)"),
    ("iso-solid", "the CSS class of a shape of the junction's 2.5D (junction/draw/iso/scene.rs)"),
    ("iso-post", "the CSS class of a shape of the junction's 2.5D (junction/draw/iso/scene.rs)"),
    ("stop-post", "the CSS class of a shape of the junction's 2.5D (junction/draw/iso/scene.rs)"),
    ("iso-sel-casing", "the CSS class of a shape of the junction's 2.5D (junction/draw/iso/scene.rs)"),
    ("iso-hit", "the CSS class of a place to press in the junction's 2.5D (junction/draw/iso/mod.rs)"),
    ("iso-across", "the CSS class of the neighbour's section across a zone boundary in the street's 2.5D"),
    ("iso-casing", "the CSS class of the panel-coloured casing under a mark of the junction's 2.5D"),
    ("iso-queue", "the CSS class of a queue-jump lane's dashed outline in the junction's 2.5D"),
    ("stop-run", "the CSS class of a bus's run to the stop line, in the junction's 2.5D"),
    ("approach-mark", "the CSS class of the lines across an arm at its taper, in the junction's 2.5D"),
    ("measure-loop", "the CSS class of a virtual queue jump's loop, in the junction's 2.5D"),
    ("lane-hit", "the CSS class of a lane's place to press, in the plan and in the junction's 2.5D"),
    ("cityloom-design", "the `kind` of a design archive file, not a message"),
    ("cityloom-share", "the `kind` of every share document (share/model.rs `MAGIC`), a format tag, not a message"),
    ("archive-result", "the id of the design archive's result line, not a message"),
    ("archive-keep", "the id of the design archive's Keep mine button, not a message"),
    ("archive-slot", "the id of the page slot the design archive is mounted in, not a message"),
    ("sig-later-0", "the id of the first phase's Later button, not a message"),
    ("signal-plan-state", "the id of the plan's state paragraph, not a message"),
    ("transition-room", "the id of a check, not a message"),
    ("area-car-free", "the id of an area rule in the sources registry, not a message"),
    ("area-bus-and-bike", "the id of an area rule in the sources registry, not a message"),
    ("area-speed-limit", "the id of an area rule in the sources registry, not a message"),
    ("area-no-parking", "the id of an area rule in the sources registry, not a message"),
    ("atlas-junction", "the id of the junction's Atlas measures in the sources registry, not a message"),
    ("atlas-measure", "the id of the Atlas measures in the sources registry, not a message"),
    ("atlas-source", "the id of the street page slot the Atlas measures' source mounts into, not a message"),
    ("net-cycling", "the id of a network check in the sources registry, not a message"),
    ("net-access", "the id of a network check in the sources registry, not a message"),
    ("net-crossings", "the id of a network check in the sources registry, not a message"),
    ("net-transit", "the id of a network check in the sources registry, not a message"),
    ("net-routes", "the id of a network check in the sources registry, not a message"),
    ("route-stops", "a network check's id: its element ids and the tail of its message keys"),
    ("net-route-stops", "the id of a network check in the sources registry, not a message"),
    ("net-walking", "the id of a network check in the sources registry, not a message"),
    ("lane-drop", "the id of a check, not a message"),
    ("curb-length", "the id of a check, not a message"),
    ("curb-lane", "the id of a check, not a message"),
    ("curb-crossing", "the id of a check, not a message"),
    ("curb-bike", "the id of a check, not a message"),
    ("curb-sidewalk", "the id of a check, not a message"),
    ("stop-lane", "the id of a check, not a message"),
    ("stop-kind", "the id of a check, not a message"),
    ("stop-length", "the id of a check, not a message"),
    ("stop-width", "the id of a check, not a message"),
    ("stop-bike", "the id of a check, not a message"),
    ("stop-shelter", "the id of a check, not a message"),
    ("stop-junction", "the id of a check, not a message"),
    ("calming-length", "the id of a check, not a message"),
    ("calming-speed", "the id of a check, not a message"),
    ("calming-stop", "the id of a check, not a message"),
    ("calming-lane", "the id of a check, not a message"),
    ("calming-filter-bus", "the id of a check, not a message"),
    ("calming-passage", "the id of a check, not a message"),
    ("calming-junction", "the id of a check, not a message"),
    ("stop-clear", "the id of a check, not a message"),
    ("green-host", "the id of a check, not a message"),
    ("green-clear-path", "the id of a check, not a message"),
    ("green-spacing", "the id of a check, not a message"),
    ("green-soil", "the id of a check, not a message"),
    ("green-sightline", "the id of a check, not a message"),
    ("green-continuity", "the id of a check, not a message"),
    ("green-stop", "the id of a check, not a message"),
    ("curb-near", "the id of a check, not a message"),
    ("cityloom-sync", "the sync document's storage key, not a message"),
    ("cityloom-sync-damaged", "the copy of a damaged sync document, a storage key and not a message"),
    ("data-notes", "the name of a data- attribute on the document element"),
    ("data-inspector", "the name of a data- attribute on the document element"),
    ("data-welcome", "the name of a data- attribute on the document element"),
    ("data-role", "the name of a data- attribute of an SVG handle"),
    ("data-uid", "the name of a data- attribute of an SVG handle"),
    ("cityloom-welcome", "a storage key"),
    ("cityloom-edits", "a storage key: where the edits document is kept"),
    ("cityloom-edits-damaged", "a storage key: where a damaged edits document is copied"),
    ("pieces-slot", "the id of the element the piece list is mounted in"),
    ("zones-slot", "the id of the element the zone strip is mounted in"),
    ("speed-slot", "the id of the element the Speed limit control is mounted in"),
    ("panel-path-slot", "the id of the element the details panel's path is mounted in"),
    ("panel-path-current", "the id of the step of the details panel's path that is the level shown"),
    ("t-space", "the id of a tab of the street or junction page's notes, or of its panel (`street::view::notes_tray`, `junction::view::notes_tray`)"),
    ("t-changes", "the id of a tab of the street or junction page's notes, or of its panel (`street::view::notes_tray`, `junction::view::notes_tray`)"),
    ("t-claims", "the id of a tab of the street or junction page's notes, or of its panel (`shell::tray::claims_page`)"),
    ("notes-slot", "the id of the element the street or junction page's notes' tray is mounted in"),
    ("compare-slot", "the id of the element the comparison page's street or junction half is mounted in"),
    ("cityloom-goal", "a storage key: the planning goal chosen on the street and junction pages"),
    ("cityloom-getting", "a storage key: the projects of this device that wait for their streets"),
    ("through-traffic", "the id of a planning goal, kept in storage, not a message"),
    ("school-route", "the id of a planning goal, kept in storage, not a message"),
    ("bus-corridor", "the id of a change to the selected streets (`map::model::corridor::Op::id`), not a message"),
    ("goal-slot", "the id of the page slot the planning goal's picker mounts into, not a message"),
    ("space-bars", "the id of the page slot the width table's bars mount into, not a message"),
    ("cap-figure", "the id of the page slot the people-moved figure mounts into, not a message"),
    ("map-city", "the id of the map details' city level, which the path shows and hides"),
    ("map-place", "the id of the map details' place level, which the path shows and hides"),
    ("map-path-slot", "the id of the map page's slot the details' path mounts into, not a message"),
    ("map-check", "the id of the network check's level of the map's details"),
    ("map-check-slot", "the id of the slot of the map page the network check shown mounts into"),
    ("presentation-list-heading", "the id of the panel's list heading, which takes the focus when the last step goes"),
    ("step-title", "what names a step's title field among the step's elements"),
    ("step-line", "what names a step's line field among the step's elements"),
    ("photo-add", "what names a step's button that adds a photo among the step's elements"),
    ("photo-remove", "what names the button that removes a photo among the elements"),
    ("alt-question", "what names the heading of the question asked for a photo's description"),
    ("presentation-gone-notice", "the class of the notice for places no longer in the city"),
    ("presentation-lacking-notice", "the class of the notice for places without the scenario chosen"),
    ("map-presentation", "the id of the map page's presentation level"),
    ("map-presentation-row-slot", "the id of the map page's element the city's presentation row is mounted into"),
    ("map-transit-slot", "the id of the map page's element the line about timetables is mounted into"),
    ("presentation-slot", "the id of the map page's element the panel is mounted into"),
    ("present-before", "the id of the present page's Before canvas"),
    ("present-after", "the id of the present page's After canvas"),
    ("present-previous", "the id of the present page's Previous button"),
    ("present-next", "the id of the present page's Next button"),
    ("present-stage", "the id of the present page's stage, which takes a focus that would be lost"),
    ("map-go-presentation", "the id of the city's row to the presentation, which go_row is given"),
    ("map-go-areas", "the id of the city's row to the area rules, which go_row is given"),
    ("map-go-changes", "the id of the city's row to the changes, which go_row is given"),
    ("map-go-selection", "the id of the city's row to the selected streets, which go_row is given"),
    ("map-changes", "the id of the changes' level of the map's details"),
    ("map-changes-row-slot", "the id of the slot of the city's row to the changes"),
    ("map-selection", "the id of the selected streets' level of the map's details"),
    ("map-selection-row-slot", "the id of the slot of the city's row to the selected streets"),
    ("map-areas", "the id of the area rules' level of the map's details"),
    ("map-areas-row-slot", "the id of the slot of the city's row to the area rules"),
    ("map-place-slot", "the id of the map page's slot the place a press shows mounts into, not a message"),
    ("map-path-current", "the id of the map path's current step, which takes the focus"),
    ("map-path-city", "the id of the map path's City step"),
    ("map-place-ok", "a class of the place level's line that every check passes"),
    ("map-place-failing", "a class of the place level's list of failing checks"),
    ("i-h-signal", "the id of the Signal timing heading in the junction's details"),
    ("jn-fold-transit", "the id of a street's Transit priority fold in the junction's details"),
    ("jn-fold-plans", "the id of a fold of the junction's signal plan level (`junction::view::signal_folds`)"),
    ("jn-fold-calls", "the id of a fold of the junction's signal plan level (`junction::view::signal_folds`)"),
    ("jn-fold-actuation", "the id of a fold of the junction's signal plan level (`junction::view::signal_folds`)"),
    ("jn-fold-bikes", "the id of a fold of the junction's signal plan level (`junction::view::signal_folds`)"),
    ("jn-fold-priority", "the id of a fold of the junction's signal plan level (`junction::view::signal_folds`)"),
    ("jn-fold-preemption", "the id of a fold of the junction's signal plan level (`junction::view::signal_folds`)"),
    ("i-h-plans", "the id of a signal option's fold heading in the junction's details (`junction::view::signal_folds`), which its section is labelled by"),
    ("i-h-calls", "the id of a signal option's fold heading in the junction's details (`junction::view::signal_folds`), which its section is labelled by"),
    ("i-h-actuation", "the id of a signal option's fold heading in the junction's details (`junction::view::signal_folds`), which its section is labelled by"),
    ("i-h-bikes", "the id of a signal option's fold heading in the junction's details (`junction::view::signal_folds`), which its section is labelled by"),
    (
        "i-h-transit-priority",
        "the id of a signal option's fold heading in the junction's details (`junction::view::signal_folds`), which its section is labelled by",
    ),
    ("i-h-preemption", "the id of a signal option's fold heading in the junction's details (`junction::view::signal_folds`), which its section is labelled by"),
    ("i-h-transit", "the id of a street's fold heading in the junction's details"),
    ("i-h-position", "the id of a street's fold heading in the junction's details"),
    ("i-h-streets", "the id of the junction level's Streets heading"),
    ("jn-path-current", "the id of the junction path's current step, which takes the focus"),
    ("i-h-cross", "the id of a street's Crossing heading in the junction's details"),
    ("street-head-slot", "the id of the page slot the Street level's head mounts into, not a message"),
    ("checks-fold-slot", "the id of the page slot the button that folds the passing checks mounts into, not a message"),
    ("curb-slot", "the id of the element the curbside strips are mounted in"),
    ("curb-tools-slot", "the id of the element the curbside commands are mounted in"),
    ("curb-strip-left", "the id of the curbside strip of the left side, a listbox"),
    ("curb-strip-right", "the id of the curbside strip of the right side, a listbox"),
    ("calming-slot", "the id of the element the raised elements' strip is mounted in"),
    ("calming-tools-slot", "the id of the element the raised elements' commands are mounted in"),
    ("calming-strip", "the id of the raised elements' strip, a listbox"),
    ("stop-tools-slot", "the id of the element the stop commands are mounted in"),
    ("stop-strip-left", "the id of the stops row of the left side, a listbox"),
    ("stop-strip-right", "the id of the stops row of the right side, a listbox"),
    ("green-slot", "the id of the element the Green row is mounted in"),
    ("eye-slot", "the id of the element the eye-level view's button and dialog are mounted in"),
    ("eye-post", "a class of the eye-level drawing (junction/draw/iso/eye.rs)"),
    ("eye-sign-back", "a class of the eye-level drawing (junction/draw/iso/eye.rs)"),
    ("eye-stop", "a class of the eye-level drawing (junction/draw/iso/eye.rs)"),
    ("eye-yield", "a class of the eye-level drawing (junction/draw/iso/eye.rs)"),
    ("eye-bus", "a class of the eye-level drawing (junction/draw/iso/eye.rs)"),
    ("eye-signal", "a class of the eye-level drawing (junction/draw/iso/eye.rs)"),
    ("iso-ramp", "a class of the drawing, looked for (junction/draw/iso/eye.rs)"),
    ("green-tools-slot", "the id of the element the tree and planting commands are mounted in"),
    ("green-strip", "the id of the Green row, a listbox"),
    ("add-btn", "the id of the Add a piece button, where the focus goes when the Green row is gone"),
    ("green-at", "the id of a field of the tree and planting commands"),
    ("green-fine", "the id of a field of the tree and planting commands"),
    ("green-length", "the id of a field of the tree and planting commands"),
    ("green-width", "the id of a field of the tree and planting commands"),
    ("notes-toggle", "the id of an element of the page"),
    ("inspector-toggle", "the id of an element of the page"),
    ("t-checks", "the id of a tab of the page"),
    ("i-h-dir", "the id of an inspector heading"),
    ("i-h-curb", "the id of an inspector heading"),
    ("i-h-ring", "the id of a heading of the junction's inspector, which its field is labelled by"),
    ("i-h-cycle-width", "the id of a heading of the junction's inspector, which its field is labelled by"),
    ("i-h-bus", "the id of a heading of the junction's inspector, which its list is labelled by"),
    ("i-h-turbo", "the id of a heading of the junction's inspector, which its list is labelled by"),
    ("i-h-turbo-size", "the id of a heading of the junction's inspector, which its stepper is labelled by"),
    ("i-h-turbo-main", "the id of a heading of the junction's inspector"),
    ("i-h-green", "the id of a heading of the junction's inspector, which its field is labelled by"),
    ("i-h-yellow", "the id of a heading of the junction's inspector, which its field is labelled by"),
    ("i-h-all-red", "the id of a heading of the junction's inspector, which its field is labelled by"),
    ("i-h-lead", "the id of a heading of the junction's inspector, which its field is labelled by"),
    ("i-h-cycle", "the id of a heading of the junction's inspector"),
    ("i-h-raised", "the id of a heading of the junction's inspector"),
    ("i-h-lanes", "the id of a heading of the junction's inspector"),
    ("i-h-serves", "the id of a heading of the junction's inspector"),
    ("i-h-continuous", "the id of a heading of the junction's inspector"),
    ("i-h-bike-box", "the id of a heading of the junction's inspector"),
    ("i-h-protected", "the id of a heading of the junction's inspector"),
    ("i-h-control", "the id of a heading of the junction's inspector, which its list is labelled by"),
    ("i-h-corner", "the id of a heading of the junction's inspector, which its field is labelled by"),
    ("i-h-setback", "the id of a heading of the junction's inspector, which its field is labelled by"),
    ("i-h-cwidth", "the id of a heading of the junction's inspector, which its field is labelled by"),
    ("i-h-refuge", "the id of a heading of the junction's inspector"),
    ("i-h-bulb", "the id of a heading of the junction's inspector"),
    ("i-h-alen", "the id of a heading of the junction's inspector, which its field is labelled by"),
    ("i-h-bearing", "the id of a heading of the junction's inspector, which its field is labelled by"),
    ("i-h-offset", "the id of a heading of the junction's inspector, which its field is labelled by"),
    ("i-h-street", "the id of a heading of the junction's inspector"),
    ("title-block", "the id of an element of the street page"),
    ("fit-slot", "the id of an element of the street page"),
    ("fit-checks-slot", "the id of an element of the street page"),
    ("clock-slot", "the id of an element of the street page"),
    ("time-note", "the id of an element of the street page"),
    ("welcome-slot", "the id of an element of the street page"),
    ("focus-hint", "the id of the street page's hint under the drawing"),
    ("transform-slot", "the id of the element of the street page the Transform dialog mounts into"),
    ("transform-btn", "the id of the street page's Transform button, which the focus returns to when the dialog closes"),
    ("transform-choices", "the id of the Transform dialog's list of choices, which takes the focus when the dialog opens"),
    ("iso-ground", "the CSS class of the 2.5D's ground polygon (street/draw/iso/mod.rs)"),
    ("iso-section", "the CSS class of a section of the 2.5D (street/draw/iso/mod.rs)"),
    ("iso-sign-panel", "the CSS class of a sign's panel in the 2.5D (street/draw/iso/sign.rs)"),
    ("iso-shade-front", "the id of an SVG filter the 2.5D carries (street/draw/iso/raised.rs)"),
    ("iso-shade-side", "the id of an SVG filter the 2.5D carries (street/draw/iso/raised.rs)"),
    ("iso-m", "the prefix of the ids of the 2.5D drawings' ground patterns (street/draw/iso/raised.rs, junction/draw/iso/mod.rs)"),
    ("iso-shade-ramp", "the id of an SVG filter the junction's 2.5D carries (junction/draw/iso/mod.rs)"),
    ("signed-in", "an outcome the server puts in the address after #account="),
    ("already-linked", "an outcome the server puts in the address after #account="),
    ("fake-apple", "the slug of the server's test provider"),
    ("account-slot", "the id of an element of the Account page"),
    ("account-title", "the id of an element of the Account page"),
    ("h-storage", "the id of an element of the Account page"),
    ("h-linked", "the id of an element of the Account page"),
    ("delete-btn", "the id of an element of the Account page"),
    ("delete-no", "the id of an element of the Account page"),
    ("stop-no", "an element id of the Account page"),
    ("session-slot", "the id of an element every page shares"),
    ("fork-open", "the id of the link to a forked copy, which takes the focus once it is made (#223)"),
    ("share-slot", "the id of an element the editors share"),
    ("data-share", "the attribute of the share slot that picks the menu variant"),
    ("share-heading", "the id of an element the editors share"),
    ("share-export", "the id of the Share menu's Export design button"),
    ("signal-walk", "the id of a check of the junction sheet"),
    ("signal-cycle", "the id of a check of the junction sheet"),
    ("signal-phases", "the id of a check of the junction sheet"),
    ("signal-conflicts", "the id of a check of the junction sheet"),
    ("cityloom-theme", "a storage key"),
    ("cityloom-inspector", "a storage key"),
    ("cityloom-notes", "a storage key"),
    ("cityloom-notes-tab", "a storage key"),
    ("aria-label", "the name of an attribute"),
    ("data-menu", "the attribute that lets a menu of the header open (`shell::view::bind_menus`)"),
    ("aria-pressed", "the name of an attribute"),
    ("aria-expanded", "the name of an attribute"),
    ("data-i18n", "the name of an attribute"),
    ("data-lang", "the name of an attribute"),
    ("data-unit", "the name of an attribute"),
    ("data-theme-set", "the name of an attribute"),
    ("data-theme", "the name of an attribute"),
    ("data-covers", "the name of a data- attribute marking what floats over the map"),
    ("search-slot", "the id of an element of the map page"),
    ("map-tools-slot", "the id of an element of the map page"),
    ("map-slot", "the id of an element of the map page"),
    ("plan-key", "the id of an element of the map page"),
    ("checks-lead", "the id of an element of the map page"),
    ("checks-standard", "the id of the line above the checks, on the map and junction pages, that says which standard they use"),
    ("changes-lead", "the id of an element of the map page"),
    ("areas-slot", "the id of the element of the map page the area rules mount into"),
    ("h-selection", "the id of the heading of the map page's Selected streets panel"),
    ("corridor-result", "the id of the element of the Selected streets panel that holds a review or report and takes the focus"),
    ("selection-slot", "the id of the element of the map page the Selected streets panel mounts into"),
    ("network-lead", "the id of the element of the map page the Network checks lead mounts into"),
    ("network-slot", "the id of the element of the map page the Network checks mount into"),
    ("data-drawing", "the name of a data- attribute on the map while an outline is drawn"),
    ("declare-area", "the id of the area rules' Declare button, which the focus goes back to"),
    ("area-rule", "the id of the rule's control in the area rules, which the focus goes to when an outline closes"),
    ("area-undo", "the id of the area rules' Undo button, which the focus goes to when an area is deleted"),
    ("hero-map-slot", "the id of an element of the About page (web/about.html)"),
    ("hero-facts-slot", "the id of an element of the About page (web/about.html)"),
    ("m-walk", "a CSS class of the hero map's drawing"),
    ("m-shoulder", "a CSS class of the hero map's drawing"),
    ("queue-offset", "the id of a junction approach measure, data for the page"),
    ("queue-curb", "the id of a junction approach measure, data for the page"),
    ("queue-virtual", "the id of a junction approach measure, data for the page"),
    ("gate-signal", "the id of a junction approach measure, data for the page"),
    ("gate-yield", "the id of a junction approach measure, data for the page"),
    ("dead-end", "the id of a junction turn rule, data for the page"),
    ("lanes-cover", "the id of a junction check"),
    ("lanes-follow", "the id of a junction check"),
    ("turning-speed", "the id of a junction check"),
    ("corner-room", "the id of a junction check"),
    ("turbo-square", "the id of a junction check"),
    ("conflict-note", "the id of an element of the junction page"),
    ("data-lane", "the name of a data- attribute of a lane on the junction plan"),
    ("dead-cap", "a CSS class of the junction plan"),
    ("plan-boundary-casing", "a CSS class of the street's plan (street/view/plan/mod.rs)"),
    ("plan-boundary-line", "a CSS class of the street's plan (street/view/plan/mod.rs)"),
    ("plan-cut-casing", "a CSS class of the street's plan (street/view/plan/mod.rs)"),
    ("plan-cut-line", "a CSS class of the street's plan (street/view/plan/mod.rs)"),
    ("plan-thing-casing", "a CSS class of the street's plan (street/view/plan/mod.rs)"),
    ("plan-taper-casing", "a CSS class of the street's plan (street/view/plan/mod.rs)"),
    ("plan-taper", "a CSS class of the street's plan (street/view/plan/mod.rs)"),
    ("plan-thing-mark", "a CSS class of the street's plan (street/view/plan/mod.rs)"),
    ("plan-thing", "a CSS class of the street's plan (street/view/plan/mod.rs)"),
    ("claims-h", "the id of the claims heading, which takes the focus after an update (claims_view.rs)"),
];

/// The message-id-shaped literals in `src` as `(line, literal)`.
fn message_ids(src: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    match TokenStream::from_str(src) {
        Ok(stream) => walk(stream, &mut |line, s| {
            if is_message_id(s) && !NOT_MESSAGE_IDS.iter().any(|(l, _)| *l == s) {
                out.push((line, s.to_string()));
            }
        }),
        Err(e) => out.push((0, format!("does not lex: {e}"))),
    }
    out
}

/// The ids in `src` that are not a message in `locale`.
fn unknown_ids(src: &str, i18n: &cityloom_util_text_model::i18n::I18n, locale: cityloom_util_text_model::i18n::Locale) -> Vec<(usize, String)> {
    message_ids(src).into_iter().filter(|(_, id)| !i18n.has_message(id, locale)).collect()
}

#[test]
fn every_message_id_used_in_a_migrated_file_exists_in_both_languages() {
    use cityloom_util_text_model::i18n::Locale;
    let mut found = Vec::new();
    // The scan must be seeing the keys (a scan that finds none passes for nothing).
    let migrated = migrated();
    let seen: usize = migrated.iter().map(|(_, src)| message_ids(src).len()).sum();
    assert!(seen > 450, "only {seen} message ids seen in the migrated files");
    for locale in [Locale::En, Locale::FrCa] {
        let i18n = crate::i18n_for(locale);
        for (file, src) in &migrated {
            let path = guard_sources::path(file);
            found.extend(unknown_ids(src, &i18n, locale).into_iter().map(|(line, id)| format!("{path}:{line}: {id:?} is not a message in {}", locale.tag())));
        }
    }
    assert!(found.is_empty(), "keys that are not messages:\n{}", found.join("\n"));
}

/// The entries of an allow-list that no string literal of the sources is any more (as a whole, or as one of the
/// pieces the guard judges: `"piece k-{}"` is the piece `"piece k-"`): they are dead, and a list that keeps them
/// hides what it really excuses. Comments and the text of other literals do not keep an entry alive.
fn dead_entries<'a>(entries: &'a [(&'a str, &'a str)], sources: &[&str]) -> Vec<&'a str> {
    let mut seen = std::collections::HashSet::new();
    for src in sources {
        if let Ok(stream) = TokenStream::from_str(src) {
            walk(stream, &mut |_, s| {
                seen.insert(s.to_string());
                seen.extend(pieces(s));
            });
        }
    }
    entries.iter().map(|(l, _)| *l).filter(|l| !seen.contains(*l)).collect()
}

/// The slices whose every file is in `MIGRATED` or `LEFT_OUT`.
const TRANSLATED: &[&str] = &[
    "account",
    "archive",
    "map",
    "place",
    "junction",
    "city",
    "restriction",
    "sync",
    "project",
    "timeline",
    "standards",
    "standard_qc_mtq",
    "standard_qc_mtl",
    "share",
    "presentation",
    "transit",
    "cycling",
    "reporting",
    "presentation_screen",
    "presentation_street",
    "presentation_junction",
];

/// The files of `slices` in `sources` that are in neither list. A slice that no editor crate has a file of is a panic.
fn unlisted<'a>(sources: &'a guard_sources::Sources, slices: &[&str], migrated: &[&str], left_out: &[(&str, &str)]) -> Vec<&'a str> {
    let listed = |file: &str| migrated.contains(&file) || left_out.iter().any(|(name, _)| *name == file);
    let mut out = Vec::new();
    for &slice in slices {
        let mut files = sources.keys().filter(|file| file.split_once('/').is_some_and(|(folder, _)| folder == slice)).peekable();
        assert!(files.peek().is_some(), "no editor crate has a file of {slice}/");
        out.extend(files.map(String::as_str).filter(|file| !listed(file)));
    }
    out
}

/// The files of `left_out` that no editor crate has.
fn gone<'a>(left_out: &[(&'a str, &str)], sources: &guard_sources::Sources) -> Vec<&'a str> {
    left_out.iter().map(|(name, _)| *name).filter(|name| !sources.contains_key(*name)).collect()
}

#[test]
fn every_file_of_the_translated_slices_is_scanned_or_left_out_with_a_reason() {
    let sources = guard_sources::sources();
    let unlisted: Vec<String> = unlisted(&sources, TRANSLATED, MIGRATED, LEFT_OUT).into_iter().map(guard_sources::path).collect();
    assert!(unlisted.is_empty(), "add to MIGRATED, or to LEFT_OUT with a reason: {unlisted:?}");
    let gone = gone(LEFT_OUT, &sources);
    assert!(gone.is_empty(), "LEFT_OUT names files that do not exist: {gone:?}");
}

#[test]
fn no_allowed_literal_or_non_message_id_is_dead() {
    let migrated = migrated();
    let sources: Vec<&str> = migrated.iter().map(|(_, src)| src.as_str()).collect();
    assert_eq!(dead_entries(ALLOWED_LITERALS, &sources), Vec::<&str>::new(), "ALLOWED_LITERALS entries that no migrated file has");
    assert_eq!(dead_entries(NOT_MESSAGE_IDS, &sources), Vec::<&str>::new(), "NOT_MESSAGE_IDS entries that no migrated file has");
    for (l, reason) in ALLOWED_LITERALS.iter().chain(NOT_MESSAGE_IDS) {
        assert!(!reason.trim().is_empty(), "{l:?} has no reason");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(src: &str) -> Vec<String> {
        offenders(src).into_iter().map(|(_, l)| l).collect()
    }

    #[test]
    fn a_dead_allow_list_entry_is_found_by_the_literals_not_by_the_text() {
        let entries: &[(&str, &str)] = &[(" on", "r"), ("Point", "r"), ("piece k-", "r"), ("gone", "r")];
        let src = "// a Point in a comment, and gone too\nfn f() { let a = \"x on\"; let b = \"Point\"; let c = format!(\"piece k-{}\", 1); }";
        // " on" is only inside another literal, "gone" only in a comment.
        assert_eq!(dead_entries(entries, &[src]), vec![" on", "gone"]);
        assert_eq!(dead_entries(entries, &["fn f() { let a = \" on\"; }"]), vec!["Point", "piece k-", "gone"]);
    }

    #[test]
    fn it_finds_words_in_text_nodes_format_strings_and_calls() {
        assert_eq!(words("view! { <th scope=\"col\">\"Use\"</th> }"), vec!["Use"]);
        assert_eq!(words("let a = \"Every metre\";"), vec!["Every metre"]);
        assert_eq!(words("let a = format!(\"{} left to use\", n);"), vec![" left to use"]);
        assert_eq!(words("let a = format!(\"{n} checks fail\");"), vec![" checks fail"]);
        assert_eq!(words("let a = \"Arrange\"; let b = \"Add\"; let c = \"Bus\"; let d = \"Max\"; let e = \"Set\";").len(), 5);
        assert_eq!(words("x.set_attribute(\"title\", \"Some text\");"), vec!["Some text"]);
        assert_eq!(words("let b = \"btn quiet\";"), vec!["btn quiet"]);
        assert_eq!(words("<i aria-label=\"Close it\">"), vec!["Close it"]);
        assert_eq!(words("<i attr:title=\"Close it\">"), vec!["Close it"]);
    }

    #[test]
    fn it_scans_event_handlers_which_are_code() {
        assert_eq!(words("view! { <button on:click=move |_| announce(\"Saved\")>\"Go\"</button> }"), vec!["Saved", "Go"]);
        assert_eq!(words("view! { <i on:keydown=move |e| { if e.key() == \"Escape\" { say(\"Closed now\") } }></i> }"), vec!["Closed now"]);
        assert_eq!(words("view! { <i prop:value=move || \"Some text\" use:thing=\"Other text\" bind:x=\"More text\"></i> }").len(), 3);
        let quiet = [
            "view! { <i class=move || if on() { \"btn on\" } else { \"btn\" }></i> }",
            "view! { <i id=\"t-checks\"></i> }",
            "view! { <i on:click=move |_| set_open.set(true)></i> }",
        ];
        for src in quiet {
            assert_eq!(words(src), Vec::<String>::new(), "{src}");
        }
    }

    #[test]
    fn it_reads_char_raw_and_multi_line_literals_as_the_compiler_does() {
        assert_eq!(words("s.replace('\"', \"Close\");"), vec!["Close"]);
        assert_eq!(words("let a = r#\"Say \"hi\" now\"#;"), vec!["Say \"hi\" now"]);
        assert_eq!(words("let a = \"first line \\\n        second line\";").len(), 1);
    }

    #[test]
    fn it_skips_test_items_at_any_depth_and_only_those() {
        assert_eq!(words("#[cfg(test)]\nfn helper() {}\nfn f() { let a = \"After it\"; }"), vec!["After it"]);
        assert_eq!(words("#[cfg(test)]\nmod fixtures;\nfn f() { let a = \"After it\"; }"), vec!["After it"]);
        assert_eq!(words("impl A {\n    #[cfg(test)]\n    fn t() { let a = \"In a test\"; }\n    fn f() { let a = \"In code\"; }\n}"), vec!["In code"]);
        assert_eq!(words("#[cfg(test)]\nmod tests { fn t() { let a = \"In a test\"; } }"), Vec::<String>::new());
        assert_eq!(words("#[cfg(not(test))]\nfn f() { let a = \"Kept here\"; }"), vec!["Kept here"]);
    }

    #[test]
    fn it_leaves_ids_classes_paths_keys_and_comments_alone() {
        let quiet = [
            "<i class=\"btn quiet\">",
            "<i id=\"t-checks\">",
            "let p = \"M3 3l10 10M13 3 3 13\";",
            "x.add_event_listener(\"click\");",
            "let k = \"cityloom-welcome\";",
            "let s = format!(\"left:{}px;top:{}px\", a, b);",
            "let k = \"ArrowDown\";",
            "let c = '\"';",
            "// \"A comment about things\"\n/// \"Docs about things\"\nlet a = 1; // \"Trailing comment\"",
            "view! { <i class=(\"btn on\", move || on)>\"\"</i> }",
            "view! { <i class=move || if on { \"btn on\" } else { \"btn off\" } id=\"x\"></i> }",
            "#[wasm_bindgen(js_name = \"Some name\")]\nfn f() {}",
        ];
        for src in quiet {
            assert_eq!(words(src), Vec::<String>::new(), "{src}");
        }
    }

    #[test]
    fn it_flags_the_text_nodes_of_the_notes_table_and_reports_their_lines() {
        let src = "view! {\n    <caption class=\"sr-only\">{format!(\"Width by use, in {}\", u)}</caption>\n    <tr><th scope=\"col\">\"Use\"</th><th scope=\"col\">\"Today\"</th><th scope=\"col\">\"Your design\"</th><th scope=\"col\">\"Change\"</th></tr>\n}";
        let found = offenders(src);
        for w in ["Use", "Today", "Your design", "Change", "Width by use, in "] {
            assert!(found.iter().any(|(_, l)| l == w), "{w}: {found:?}");
        }
        assert_eq!(found.iter().find(|(_, l)| l == "Use").map(|(n, _)| *n), Some(3));
    }

    #[test]
    fn it_reports_a_mistyped_key_in_a_call_a_table_and_a_const() {
        use cityloom_util_text_model::i18n::{Locale, Resources};
        const R: Resources = Resources { en: "measure-refused = No.\nbadge-fail = Fail\n", fr: "measure-refused = Non.\nbadge-fail = Echec\n" };
        let i18n = cityloom_util_text_model::i18n::I18n::new(Locale::En, &[R]);
        let src = "const KEYS: [&str; 2] = [\"badge-fail\", \"badge-fial\"];\nfn f(i: &I18n) { i.tr(\"measure-refused\", &a); i.tr(\"measure-refuse\", &a); say(w, \"measure-refsed\"); }";
        let bad: Vec<String> = unknown_ids(src, &i18n, Locale::En).into_iter().map(|(_, id)| id).collect();
        assert_eq!(bad, vec!["badge-fial", "measure-refuse", "measure-refsed"]);
        // A key missing from one language only is reported for that language.
        const ONLY_EN: Resources = Resources { en: "a-b = A\n", fr: "" };
        let i18n = cityloom_util_text_model::i18n::I18n::new(Locale::FrCa, &[ONLY_EN]);
        assert_eq!(unknown_ids("let k = \"a-b\";", &i18n, Locale::FrCa).len(), 1);
        assert_eq!(unknown_ids("let k = \"a-b\";", &i18n, Locale::En).len(), 0);
    }

    #[test]
    fn a_message_id_is_kebab_case_with_a_hyphen() {
        for yes in ["a-b", "measure-refused", "ui-key-ctrl", "mode-3d-view", "a-1"] {
            assert!(is_message_id(yes), "{yes}");
        }
        for no in ["", "word", "Word-x", "a-", "-a", "a--b", "a_b", "a-B", "t-checks ", "left:{}px", "1-a", "M3-3"] {
            assert!(!is_message_id(no), "{no}");
        }
    }

    #[test]
    fn it_leaves_test_items_alone_when_collecting_keys() {
        assert_eq!(message_ids("#[cfg(test)]\nmod t { fn f() { let a = \"made-up\"; } }").len(), 0);
    }

    /// Two crates of fixtures: a slice split between `upper` and `lower`, as a feature crate would hold one.
    fn two_crates(test: &str) -> crate::guard_sources::Sources {
        let dir = crate::guard_sources::tests::crates_with(
            test,
            &[
                ("upper/src/lib.rs", ""),
                ("upper/src/map/mod.rs", "upper"),
                ("lower/src/lib.rs", ""),
                ("lower/src/map/model.rs", "lower"),
                ("lower/src/map/fresh.rs", ""),
            ],
        );
        let sources = crate::guard_sources::read(&dir, &["upper", "lower"]);
        std::fs::remove_dir_all(dir).unwrap();
        sources
    }

    #[test]
    fn a_listed_file_is_found_in_whichever_crate_holds_it() {
        let found = listed_in(&["map/mod.rs", "map/model.rs"], &two_crates("i18n-listed"));
        assert_eq!(found, [("map/mod.rs", "upper".to_string()), ("map/model.rs", "lower".to_string())]);
    }

    #[test]
    fn a_new_file_of_a_translated_slice_in_a_second_crate_is_in_neither_list() {
        let sources = two_crates("i18n-unlisted");
        assert_eq!(unlisted(&sources, &["map"], &["map/mod.rs"], &[("map/model.rs", "reason")]), ["map/fresh.rs"]);
    }

    #[test]
    #[should_panic(expected = "no editor crate has a file of sync/")]
    fn a_translated_slice_no_crate_has_fails() {
        unlisted(&two_crates("i18n-slice"), &["sync"], &[], &[]);
    }

    #[test]
    #[should_panic(expected = "MIGRATED names map/gone.rs, which no editor crate has")]
    fn a_listed_file_no_crate_has_fails() {
        listed_in(&["map/mod.rs", "map/gone.rs"], &two_crates("i18n-gone"));
    }

    #[test]
    fn a_left_out_file_no_crate_has_is_found() {
        let sources = two_crates("i18n-left-out");
        assert_eq!(gone(&[("map/model.rs", "r"), ("map/gone.rs", "r")], &sources), ["map/gone.rs"]);
    }

    #[test]
    fn the_guard_scans_as_many_files_as_before() {
        let files: std::collections::BTreeSet<&str> = migrated().into_iter().map(|(file, _)| file).collect();
        assert!(files.len() >= 242, "only {} files are scanned for wording", files.len());
    }
}
