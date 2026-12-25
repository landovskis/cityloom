//! A migrated file says nothing in words of its own: every sentence comes from a message.
//!
//! The files are read with Rust's own lexer (`proc_macro2`), so char literals, raw and multi-line
//! strings and comments are what the compiler sees, and `view! { … }` is walked like any group.

use std::str::FromStr;

use proc_macro2::{Delimiter, TokenStream, TokenTree};

/// The `.rs` files of `account`, `archive`, `map`, `place`, `junction`, `city`, `restriction`, `sync`, `project`, `timeline`, `standards`, `share` and `presentation` that are not in `MIGRATED`, and why. Every other
/// one is, and a test fails on a file of these slices that is in neither list, so a new file is scanned from
/// the day it is added.
const LEFT_OUT: &[(&str, &str)] = &[
    ("src/shared/keys.rs", "storage keys more than one slice uses; it holds no wording (its keys are kebab-case, but not messages)"),
    ("src/city/store.rs", "storage keys and persistence; it holds no wording (its keys are kebab-case, but not messages)"),
    ("src/restriction/store.rs", "storage keys and persistence; it holds no wording (its keys are kebab-case, but not messages)"),
    ("src/map/vm/style.rs", "MapLibre style JSON (layer ids, paint property names): data for the map library, not text"),
    ("src/account/tests.rs", "test-only"),
    (
        "src/project/store.rs",
        "storage keys and persistence; its one word, the placeholder name the sync gives a project, is data replaced by the project's own record",
    ),
    ("src/project/tests.rs", "test-only"),
    ("src/share/store.rs", "storage keys and persistence of the links made on a device; it holds no wording (its keys are kebab-case, but not messages)"),
    ("src/share/tests.rs", "test-only"),
    ("src/project/copies.rs", "storage keys and persistence of the copies of shared designs; it holds no wording (its keys are kebab-case, but not messages)"),
    ("src/timeline/store.rs", "storage keys and persistence; it holds no wording (its keys are kebab-case, but not messages)"),
    ("src/timeline/tests.rs", "test-only"),
    ("src/presentation/store.rs", "storage keys and persistence; it holds no wording (its keys are kebab-case, but not messages)"),
    ("src/presentation/offline.rs", "the paths of the files a presentation keeps to run offline (the font names are folders); it holds no wording"),
    ("src/presentation/tests.rs", "test-only"),
    ("src/standards/store.rs", "storage keys and persistence; it holds no wording (its keys are kebab-case, but not messages)"),
    ("src/standards/per_project.rs", "a project's profile document and its storage keys; it holds no wording (its keys are kebab-case, but not messages)"),
    ("src/standards/tests.rs", "test-only"),
    ("src/archive/tests.rs", "test-only"),
    ("src/sync/tests.rs", "test-only"),
    ("src/map/view/tests.rs", "test-only"),
    ("src/junction/view/tests.rs", "test-only"),
    ("src/junction/model/fixtures.rs", "test-only"),
    (
        "src/shared/atlas.rs",
        "the Atlas's English names and notes are source data; what a person reads goes through `name_key` / `note_key`, and a test holds the English .ftl names and notes equal to them",
    ),
];

const MIGRATED: &[(&str, &str)] = &[
    // Files are added here as their task completes.
    ("src/presentation/mod.rs", include_str!("presentation/mod.rs")),
    ("src/presentation/figure_svg.rs", include_str!("presentation/figure_svg.rs")),
    ("src/presentation/keys.rs", include_str!("presentation/keys.rs")),
    ("src/presentation/model.rs", include_str!("presentation/model.rs")),
    ("src/presentation/offline_view.rs", include_str!("presentation/offline_view.rs")),
    ("src/presentation/offline_vm.rs", include_str!("presentation/offline_vm.rs")),
    ("src/presentation/photos.rs", include_str!("presentation/photos.rs")),
    ("src/presentation/present.rs", include_str!("presentation/present.rs")),
    ("src/presentation/present_view.rs", include_str!("presentation/present_view.rs")),
    ("src/presentation/text.rs", include_str!("presentation/text.rs")),
    ("src/presentation/view.rs", include_str!("presentation/view.rs")),
    ("src/presentation/vm.rs", include_str!("presentation/vm.rs")),
    ("src/archive/mod.rs", include_str!("archive/mod.rs")),
    ("src/archive/model.rs", include_str!("archive/model.rs")),
    ("src/archive/text.rs", include_str!("archive/text.rs")),
    ("src/archive/view.rs", include_str!("archive/view.rs")),
    ("src/archive/vm.rs", include_str!("archive/vm.rs")),
    ("src/standards/mod.rs", include_str!("standards/mod.rs")),
    ("src/standards/model.rs", include_str!("standards/model.rs")),
    ("src/standards/shipped.rs", include_str!("standards/shipped.rs")),
    ("src/standards/text.rs", include_str!("standards/text.rs")),
    ("src/standards/view.rs", include_str!("standards/view.rs")),
    ("src/standards/vm.rs", include_str!("standards/vm.rs")),
    ("src/street/model/profile.rs", include_str!("street/model/profile.rs")),
    ("src/account/mod.rs", include_str!("account/mod.rs")),
    ("src/account/text.rs", include_str!("account/text.rs")),
    ("src/account/view.rs", include_str!("account/view.rs")),
    ("src/account/vm.rs", include_str!("account/vm.rs")),
    ("src/restriction/draw.rs", include_str!("restriction/draw.rs")),
    ("src/restriction/mod.rs", include_str!("restriction/mod.rs")),
    ("src/restriction/model.rs", include_str!("restriction/model.rs")),
    ("src/restriction/on_street.rs", include_str!("restriction/on_street.rs")),
    ("src/street/model/claims.rs", include_str!("street/model/claims.rs")),
    ("src/junction/model/claims.rs", include_str!("junction/model/claims.rs")),
    ("src/street/model/calming.rs", include_str!("street/model/calming.rs")),
    ("src/street/model/curb.rs", include_str!("street/model/curb.rs")),
    ("src/street/model/green.rs", include_str!("street/model/green.rs")),
    ("src/street/model/stop.rs", include_str!("street/model/stop.rs")),
    ("src/street/model/stop_end.rs", include_str!("street/model/stop_end.rs")),
    ("src/street/model/zones.rs", include_str!("street/model/zones.rs")),
    ("src/street/model/pick.rs", include_str!("street/model/pick.rs")),
    ("src/street/vm/text.rs", include_str!("street/vm/text.rs")),
    ("src/sync/local.rs", include_str!("sync/local.rs")),
    ("src/city/records.rs", include_str!("city/records.rs")),
    ("src/restriction/records.rs", include_str!("restriction/records.rs")),
    ("src/timeline/records.rs", include_str!("timeline/records.rs")),
    ("src/presentation/records.rs", include_str!("presentation/records.rs")),
    ("src/standards/records.rs", include_str!("standards/records.rs")),
    ("src/project/records.rs", include_str!("project/records.rs")),
    ("src/sync/source.rs", include_str!("sync/source.rs")),
    ("src/sync/hub.rs", include_str!("sync/hub.rs")),
    ("src/sync/mod.rs", include_str!("sync/mod.rs")),
    ("src/sync/text.rs", include_str!("sync/text.rs")),
    ("src/sync/vm.rs", include_str!("sync/vm.rs")),
    ("src/sync/model.rs", include_str!("sync/model.rs")),
    ("src/street/view/notes.rs", include_str!("street/view/notes.rs")),
    ("src/street/view/notes_tray.rs", include_str!("street/view/notes_tray.rs")),
    ("src/street/view/osm_source.rs", include_str!("street/view/osm_source.rs")),
    ("src/junction/view/notes_tray.rs", include_str!("junction/view/notes_tray.rs")),
    ("src/junction/view/signal_folds.rs", include_str!("junction/view/signal_folds.rs")),
    ("src/street/vm/impact.rs", include_str!("street/vm/impact.rs")),
    ("src/street/vm/compare.rs", include_str!("street/vm/compare.rs")),
    ("src/street/vm/claims.rs", include_str!("street/vm/claims.rs")),
    ("src/street/view/compare.rs", include_str!("street/view/compare.rs")),
    ("src/street/model/walk.rs", include_str!("street/model/walk.rs")),
    ("src/street/vm/eye.rs", include_str!("street/vm/eye.rs")),
    ("src/street/view/eye.rs", include_str!("street/view/eye.rs")),
    ("src/shared/eye_view.rs", include_str!("shared/eye_view.rs")),
    ("src/street/view/page.rs", include_str!("street/view/page.rs")),
    ("src/street/view/add_menu.rs", include_str!("street/view/add_menu.rs")),
    ("src/street/view/transform.rs", include_str!("street/view/transform.rs")),
    ("src/street/model/compare.rs", include_str!("street/model/compare.rs")),
    ("src/junction/model/compare.rs", include_str!("junction/model/compare.rs")),
    ("src/junction/vm/compare.rs", include_str!("junction/vm/compare.rs")),
    ("src/junction/vm/claims.rs", include_str!("junction/vm/claims.rs")),
    ("src/junction/view/compare.rs", include_str!("junction/view/compare.rs")),
    ("src/junction/model/eye.rs", include_str!("junction/model/eye.rs")),
    ("src/junction/vm/eye.rs", include_str!("junction/vm/eye.rs")),
    ("src/junction/vm/home.rs", include_str!("junction/vm/home.rs")),
    ("src/junction/view/eye.rs", include_str!("junction/view/eye.rs")),
    ("src/junction/view/iso/eye.rs", include_str!("junction/view/iso/eye.rs")),
    ("src/street/model/pieces.rs", include_str!("street/model/pieces.rs")),
    ("src/street/view/mod.rs", include_str!("street/view/mod.rs")),
    ("src/street/model/measures.rs", include_str!("street/model/measures.rs")),
    ("src/street/view/inspector.rs", include_str!("street/view/inspector.rs")),
    ("src/street/model/mod.rs", include_str!("street/model/mod.rs")),
    ("src/shared/said.rs", include_str!("shared/said.rs")),
    ("src/shared/time.rs", include_str!("shared/time.rs")),
    ("src/shared/sources_view.rs", include_str!("shared/sources_view.rs")),
    ("src/shared/goals.rs", include_str!("shared/goals.rs")),
    ("src/shared/goals_view.rs", include_str!("shared/goals_view.rs")),
    ("src/shared/claims.rs", include_str!("shared/claims.rs")),
    ("src/shared/claims_page.rs", include_str!("shared/claims_page.rs")),
    ("src/shared/claims_view.rs", include_str!("shared/claims_view.rs")),
    ("src/shared/scenarios.rs", include_str!("shared/scenarios.rs")),
    ("src/shared/scenarios_view.rs", include_str!("shared/scenarios_view.rs")),
    ("src/shared/compare.rs", include_str!("shared/compare.rs")),
    ("src/shared/compare_view.rs", include_str!("shared/compare_view.rs")),
    ("src/street/vm/mod.rs", include_str!("street/vm/mod.rs")),
    ("src/street/vm/keys.rs", include_str!("street/vm/keys.rs")),
    ("src/street/view/calming_strip.rs", include_str!("street/view/calming_strip.rs")),
    ("src/street/view/calming_tools.rs", include_str!("street/view/calming_tools.rs")),
    ("src/street/view/curb_strip.rs", include_str!("street/view/curb_strip.rs")),
    ("src/street/view/drawing.rs", include_str!("street/view/drawing.rs")),
    ("src/street/view/curb_tools.rs", include_str!("street/view/curb_tools.rs")),
    ("src/street/vm/row.rs", include_str!("street/vm/row.rs")),
    ("src/street/vm/transform.rs", include_str!("street/vm/transform.rs")),
    ("src/street/view/stop_tools.rs", include_str!("street/view/stop_tools.rs")),
    ("src/street/view/green_strip.rs", include_str!("street/view/green_strip.rs")),
    ("src/street/view/green_tools.rs", include_str!("street/view/green_tools.rs")),
    ("src/street/view/speed_view.rs", include_str!("street/view/speed_view.rs")),
    ("src/street/view/piece_list.rs", include_str!("street/view/piece_list.rs")),
    ("src/street/view/panel_path.rs", include_str!("street/view/panel_path.rs")),
    ("src/street/vm/add_menu.rs", include_str!("street/vm/add_menu.rs")),
    ("src/street/vm/level.rs", include_str!("street/vm/level.rs")),
    ("src/street/vm/plan.rs", include_str!("street/vm/plan.rs")),
    ("src/city/mod.rs", include_str!("city/mod.rs")),
    ("src/street/vm/watch.rs", include_str!("street/vm/watch.rs")),
    ("src/street/mod.rs", include_str!("street/mod.rs")),
    ("src/street/vm/home.rs", include_str!("street/vm/home.rs")),
    ("src/street/vm/areas.rs", include_str!("street/vm/areas.rs")),
    ("src/shared/ends.rs", include_str!("shared/ends.rs")),
    ("src/shared/iso/format.rs", include_str!("shared/iso/format.rs")),
    ("src/shared/iso/shading.rs", include_str!("shared/iso/shading.rs")),
    ("src/shared/iso/paint.rs", include_str!("shared/iso/paint.rs")),
    ("src/street/view/iso/mod.rs", include_str!("street/view/iso/mod.rs")),
    ("src/street/view/iso/green.rs", include_str!("street/view/iso/green.rs")),
    ("src/street/view/iso/markings.rs", include_str!("street/view/iso/markings.rs")),
    ("src/street/view/iso/paint.rs", include_str!("street/view/iso/paint.rs")),
    ("src/street/view/iso/symbols.rs", include_str!("street/view/iso/symbols.rs")),
    ("src/street/view/iso/projection.rs", include_str!("street/view/iso/projection.rs")),
    ("src/street/view/iso/raised.rs", include_str!("street/view/iso/raised.rs")),
    ("src/street/view/iso/sign.rs", include_str!("street/view/iso/sign.rs")),
    ("src/street/view/iso/solids.rs", include_str!("street/view/iso/solids.rs")),
    ("src/street/view/iso/surface.rs", include_str!("street/view/iso/surface.rs")),
    ("src/street/view/plan/mod.rs", include_str!("street/view/plan/mod.rs")),
    ("src/street/view/plan/scale.rs", include_str!("street/view/plan/scale.rs")),
    ("src/street/view/plan/component.rs", include_str!("street/view/plan/component.rs")),
    ("src/street/view/plan/hit.rs", include_str!("street/view/plan/hit.rs")),
    ("src/street/view/scroll.rs", include_str!("street/view/scroll.rs")),
    ("src/shell/vm.rs", include_str!("shell/vm.rs")),
    ("src/shell/view.rs", include_str!("shell/view.rs")),
    ("src/shell/share_view.rs", include_str!("shell/share_view.rs")),
    ("src/shell/tray.rs", include_str!("shell/tray.rs")),
    ("src/shell/session.rs", include_str!("shell/session.rs")),
    ("src/shell/session_view.rs", include_str!("shell/session_view.rs")),
    ("src/shell/mod.rs", include_str!("shell/mod.rs")),
    ("src/shell/ports.rs", include_str!("shell/ports.rs")),
    ("src/project/in_shell.rs", include_str!("project/in_shell.rs")),
    ("src/project/loading.rs", include_str!("project/loading.rs")),
    ("src/map/vm/mod.rs", include_str!("map/vm/mod.rs")),
    ("src/map/vm/areas.rs", include_str!("map/vm/areas.rs")),
    ("src/map/view/areas_view.rs", include_str!("map/view/areas_view.rs")),
    ("src/map/view/mod.rs", include_str!("map/view/mod.rs")),
    ("src/map/vm/overlay.rs", include_str!("map/vm/overlay.rs")),
    ("src/map/model/mod.rs", include_str!("map/model/mod.rs")),
    ("src/map/model/editable.rs", include_str!("map/model/editable.rs")),
    ("src/map/model/corridor.rs", include_str!("map/model/corridor.rs")),
    ("src/map/vm/selection.rs", include_str!("map/vm/selection.rs")),
    ("src/map/view/selection_view.rs", include_str!("map/view/selection_view.rs")),
    ("src/map/model/network.rs", include_str!("map/model/network.rs")),
    ("src/map/vm/report.rs", include_str!("map/vm/report.rs")),
    ("src/map/vm/report_review.rs", include_str!("map/vm/report_review.rs")),
    ("src/map/view/network_view.rs", include_str!("map/view/network_view.rs")),
    ("src/map/view/details.rs", include_str!("map/view/details.rs")),
    ("src/map/view/goal_view.rs", include_str!("map/view/goal_view.rs")),
    ("src/map/mod.rs", include_str!("map/mod.rs")),
    ("src/map/vm/plan.rs", include_str!("map/vm/plan.rs")),
    ("src/map/view/home.rs", include_str!("map/view/home.rs")),
    ("src/map/view/svg.rs", include_str!("map/view/svg.rs")),
    ("src/place/mod.rs", include_str!("place/mod.rs")),
    ("src/shared/area.rs", include_str!("shared/area.rs")),
    ("src/place/gazetteer.rs", include_str!("place/gazetteer.rs")),
    ("src/place/loader.rs", include_str!("place/loader.rs")),
    ("src/shared/tiles.rs", include_str!("shared/tiles.rs")),
    ("src/place/view.rs", include_str!("place/view.rs")),
    ("src/junction/model/mod.rs", include_str!("junction/model/mod.rs")),
    ("src/junction/model/read_model.rs", include_str!("junction/model/read_model.rs")),
    ("src/junction/view/phase_svg.rs", include_str!("junction/view/phase_svg.rs")),
    ("src/junction/model/actuation.rs", include_str!("junction/model/actuation.rs")),
    ("src/junction/model/bicycles.rs", include_str!("junction/model/bicycles.rs")),
    ("src/junction/model/calls.rs", include_str!("junction/model/calls.rs")),
    ("src/junction/model/control.rs", include_str!("junction/model/control.rs")),
    ("src/junction/model/signal.rs", include_str!("junction/model/signal.rs")),
    ("src/junction/model/plans.rs", include_str!("junction/model/plans.rs")),
    ("src/junction/model/preemption.rs", include_str!("junction/model/preemption.rs")),
    ("src/junction/model/transit.rs", include_str!("junction/model/transit.rs")),
    ("src/junction/vm/text.rs", include_str!("junction/vm/text.rs")),
    ("src/junction/view/turns.rs", include_str!("junction/view/turns.rs")),
    ("src/junction/model/turbo.rs", include_str!("junction/model/turbo.rs")),
    ("src/junction/model/turbo_ring.rs", include_str!("junction/model/turbo_ring.rs")),
    ("src/junction/model/turbo_spiral.rs", include_str!("junction/model/turbo_spiral.rs")),
    ("src/junction/vm/mod.rs", include_str!("junction/vm/mod.rs")),
    ("src/junction/vm/watch.rs", include_str!("junction/vm/watch.rs")),
    ("src/junction/vm/keys.rs", include_str!("junction/vm/keys.rs")),
    ("src/junction/mod.rs", include_str!("junction/mod.rs")),
    ("src/junction/view/mod.rs", include_str!("junction/view/mod.rs")),
    ("src/junction/view/page.rs", include_str!("junction/view/page.rs")),
    ("src/junction/view/notes.rs", include_str!("junction/view/notes.rs")),
    ("src/junction/view/drawing.rs", include_str!("junction/view/drawing.rs")),
    ("src/junction/view/iso/mod.rs", include_str!("junction/view/iso/mod.rs")),
    ("src/junction/view/iso/build.rs", include_str!("junction/view/iso/build.rs")),
    ("src/junction/view/iso/scene.rs", include_str!("junction/view/iso/scene.rs")),
    ("src/junction/view/iso_marks.rs", include_str!("junction/view/iso_marks.rs")),
    ("src/junction/view/inspector.rs", include_str!("junction/view/inspector.rs")),
    ("src/city/binding.rs", include_str!("city/binding.rs")),
    ("src/city/import.rs", include_str!("city/import.rs")),
    ("src/city/keys.rs", include_str!("city/keys.rs")),
    ("src/city/model.rs", include_str!("city/model.rs")),
    ("src/city/model/neighbours.rs", include_str!("city/model/neighbours.rs")),
    ("src/city/model/network_read.rs", include_str!("city/model/network_read.rs")),
    ("src/city/edits.rs", include_str!("city/edits.rs")),
    ("src/junction/model/beyond.rs", include_str!("junction/model/beyond.rs")),
    ("src/junction/model/curbside.rs", include_str!("junction/model/curbside.rs")),
    ("src/junction/view/figure.rs", include_str!("junction/view/figure.rs")),
    ("src/junction/model/stops.rs", include_str!("junction/model/stops.rs")),
    ("src/junction/view/frame.rs", include_str!("junction/view/frame.rs")),
    ("src/junction/model/geometry.rs", include_str!("junction/model/geometry.rs")),
    ("src/junction/model/paths.rs", include_str!("junction/model/paths.rs")),
    ("src/map/vm/camera.rs", include_str!("map/vm/camera.rs")),
    ("src/project/context.rs", include_str!("project/context.rs")),
    ("src/project/getting.rs", include_str!("project/getting.rs")),
    ("src/project/migrate.rs", include_str!("project/migrate.rs")),
    ("src/project/mod.rs", include_str!("project/mod.rs")),
    ("src/project/model.rs", include_str!("project/model.rs")),
    ("src/project/text.rs", include_str!("project/text.rs")),
    ("src/project/view.rs", include_str!("project/view.rs")),
    ("src/project/vm.rs", include_str!("project/vm.rs")),
    ("src/share/links.rs", include_str!("share/links.rs")),
    ("src/share/mod.rs", include_str!("share/mod.rs")),
    ("src/share/model.rs", include_str!("share/model.rs")),
    ("src/share/text.rs", include_str!("share/text.rs")),
    ("src/share/view.rs", include_str!("share/view.rs")),
    ("src/share/vm.rs", include_str!("share/vm.rs")),
    ("src/timeline/mod.rs", include_str!("timeline/mod.rs")),
    ("src/timeline/model.rs", include_str!("timeline/model.rs")),
    ("src/timeline/text.rs", include_str!("timeline/text.rs")),
    ("src/timeline/view.rs", include_str!("timeline/view.rs")),
    ("src/timeline/vm.rs", include_str!("timeline/vm.rs")),
    ("src/timeline/work.rs", include_str!("timeline/work.rs")),
    ("src/city/projection.rs", include_str!("city/projection.rs")),
    ("src/city/scenario.rs", include_str!("city/scenario.rs")),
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
    ("the sync document serialises", "a panic message about the code, never shown"),
    ("the sync is given the root storage, not a project's", "a debug assertion about the code, never shown"),
    ("left: min(%, calc(100% - px)); width: max(%, px); top: px", "the style of a cell of the Green row, CSS"),
    ("notice notice--error", "two CSS classes of the design archive's refusal, drawn as the shared notice"),
    ("an archive serialises", "a panic message about the code, never shown"),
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
    ("iso-flat k- mat-", "CSS classes of a shape of the junction's 2.5D, the kind's id or the material inside (junction/view/iso/scene.rs)"),
    ("iso-table iso-flat k- mat-", "CSS classes of a shape of the junction's 2.5D, the kind's id or the material inside (junction/view/iso/scene.rs)"),
    ("iso-ramp k-", "CSS classes of a shape of the junction's 2.5D, the kind's id or the material inside (junction/view/iso/scene.rs)"),
    ("iso-side k-", "CSS classes of a shape of the junction's 2.5D, the kind's id or the material inside (junction/view/iso/scene.rs)"),
    ("iso-top k- mat-", "CSS classes of a shape of the junction's 2.5D, the kind's id or the material inside (junction/view/iso/scene.rs)"),
    ("iso-head ", "CSS classes of a shape of the junction's 2.5D, the kind's id or the material inside (junction/view/iso/scene.rs)"),
    ("sel-box iso-sel", "CSS classes of a shape of the junction's 2.5D, the kind's id or the material inside (junction/view/iso/scene.rs)"),
    ("iso-name t-mark t-halo", "CSS classes of a shape of the junction's 2.5D, the kind's id or the material inside (junction/view/iso/scene.rs)"),
    ("lane-hit on", "the CSS classes of the selected lane's place to press in the junction's 2.5D"),
    ("eye-lens red", "CSS classes of the junction's eye-level drawing (junction/view/iso/eye.rs)"),
    ("eye-lens amber", "CSS classes of the junction's eye-level drawing (junction/view/iso/eye.rs)"),
    ("eye-lens green", "CSS classes of the junction's eye-level drawing (junction/view/iso/eye.rs)"),
    (" eye-arrow", "CSS classes of the junction's eye-level drawing (junction/view/iso/eye.rs)"),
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

#[test]
fn migrated_files_have_no_hardcoded_text() {
    let mut found = Vec::new();
    for (path, src) in MIGRATED {
        found.extend(offenders(src).into_iter().map(|(line, lit)| format!("{path}:{line}: {lit:?}")));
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
    ("access-lane", "the end of the id of a standards profile field's input, not a message"),
    ("crossing-clearance", "the end of the id of a standards profile field's input, not a message"),
    ("qc-mtq", "the id of the Québec profile that comes with CityLoom, kept as the profile in force; not a message"),
    ("mtq-t1-c5", "the id in shared::sources::SOURCES of Tome I, chapter 5, which the Québec profile's widths were checked against; not a message"),
    ("mtq-t1-c15", "the id in shared::sources::SOURCES of Tome I, chapter 15, which the Québec profile's bike lane was checked against; not a message"),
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
    ("compare-a", "the id of the menu of the design on side A of the comparison page (shared/compare_view.rs)"),
    ("compare-b", "the id of the menu of the design on side B of the comparison page (shared/compare_view.rs)"),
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
    ("iso-zebra", "the CSS class of a shape of the junction's 2.5D (junction/view/iso/scene.rs)"),
    ("iso-stopline", "the CSS class of a shape of the junction's 2.5D (junction/view/iso/scene.rs)"),
    ("iso-solid", "the CSS class of a shape of the junction's 2.5D (junction/view/iso/scene.rs)"),
    ("iso-post", "the CSS class of a shape of the junction's 2.5D (junction/view/iso/scene.rs)"),
    ("stop-post", "the CSS class of a shape of the junction's 2.5D (junction/view/iso/scene.rs)"),
    ("iso-sel-casing", "the CSS class of a shape of the junction's 2.5D (junction/view/iso/scene.rs)"),
    ("iso-hit", "the CSS class of a place to press in the junction's 2.5D (junction/view/iso/mod.rs)"),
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
    ("eye-post", "a class of the eye-level drawing (junction/view/iso/eye.rs)"),
    ("eye-sign-back", "a class of the eye-level drawing (junction/view/iso/eye.rs)"),
    ("eye-stop", "a class of the eye-level drawing (junction/view/iso/eye.rs)"),
    ("eye-yield", "a class of the eye-level drawing (junction/view/iso/eye.rs)"),
    ("eye-bus", "a class of the eye-level drawing (junction/view/iso/eye.rs)"),
    ("eye-signal", "a class of the eye-level drawing (junction/view/iso/eye.rs)"),
    ("iso-ramp", "a class of the drawing, looked for (junction/view/iso/eye.rs)"),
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
    ("h-drawing", "the id of the street drawing's heading"),
    ("iso-ground", "the CSS class of the 2.5D's ground polygon (street/view/iso/mod.rs)"),
    ("iso-section", "the CSS class of a section of the 2.5D (street/view/iso/mod.rs)"),
    ("iso-sign-panel", "the CSS class of a sign's panel in the 2.5D (street/view/iso/sign.rs)"),
    ("iso-shade-front", "the id of an SVG filter the 2.5D carries (street/view/iso/raised.rs)"),
    ("iso-shade-side", "the id of an SVG filter the 2.5D carries (street/view/iso/raised.rs)"),
    ("iso-m", "the prefix of the ids of the 2.5D drawings' ground patterns (street/view/iso/raised.rs, junction/view/iso/mod.rs)"),
    ("iso-shade-ramp", "the id of an SVG filter the junction's 2.5D carries (junction/view/iso/mod.rs)"),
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
fn unknown_ids(src: &str, i18n: &crate::shared::i18n::I18n, locale: crate::shared::i18n::Locale) -> Vec<(usize, String)> {
    message_ids(src).into_iter().filter(|(_, id)| !i18n.has_message(id, locale)).collect()
}

#[test]
fn every_message_id_used_in_a_migrated_file_exists_in_both_languages() {
    use crate::shared::i18n::Locale;
    let mut found = Vec::new();
    // The scan must be seeing the keys (a scan that finds none passes for nothing).
    let seen: usize = MIGRATED.iter().map(|(_, src)| message_ids(src).len()).sum();
    assert!(seen > 450, "only {seen} message ids seen in the migrated files");
    for locale in [Locale::En, Locale::FrCa] {
        let i18n = crate::i18n_for(locale);
        for (path, src) in MIGRATED {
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

fn migrated_sources() -> Vec<&'static str> {
    MIGRATED.iter().map(|(_, src)| *src).collect()
}

/// Every `.rs` file under `dir` (relative to the crate root), as `src/...` paths.
fn rust_files(dir: &std::path::Path, out: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            let rel = path.strip_prefix(env!("CARGO_MANIFEST_DIR")).unwrap();
            out.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
}

#[test]
fn every_file_of_the_translated_slices_is_scanned_or_left_out_with_a_reason() {
    let mut files = Vec::new();
    for slice in ["account", "archive", "map", "place", "junction", "city", "restriction", "sync", "project", "timeline", "standards", "share", "presentation"]
    {
        rust_files(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join(slice), &mut files);
    }
    let unlisted: Vec<_> = files.iter().filter(|f| !MIGRATED.iter().chain(LEFT_OUT).any(|(name, _)| name == f)).collect();
    assert!(unlisted.is_empty(), "add to MIGRATED, or to LEFT_OUT with a reason: {unlisted:?}");
    let gone: Vec<_> = LEFT_OUT.iter().filter(|(name, _)| !std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(name).exists()).collect();
    assert!(gone.is_empty(), "LEFT_OUT names files that do not exist: {gone:?}");
}

#[test]
fn no_allowed_literal_or_non_message_id_is_dead() {
    assert_eq!(dead_entries(ALLOWED_LITERALS, &migrated_sources()), Vec::<&str>::new(), "ALLOWED_LITERALS entries that no migrated file has");
    assert_eq!(dead_entries(NOT_MESSAGE_IDS, &migrated_sources()), Vec::<&str>::new(), "NOT_MESSAGE_IDS entries that no migrated file has");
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
        use crate::shared::i18n::{Locale, Resources};
        const R: Resources = Resources { en: "measure-refused = No.\nbadge-fail = Fail\n", fr: "measure-refused = Non.\nbadge-fail = Echec\n" };
        let i18n = crate::shared::i18n::I18n::new(Locale::En, &[R]);
        let src = "const KEYS: [&str; 2] = [\"badge-fail\", \"badge-fial\"];\nfn f(i: &I18n) { i.tr(\"measure-refused\", &a); i.tr(\"measure-refuse\", &a); say(w, \"measure-refsed\"); }";
        let bad: Vec<String> = unknown_ids(src, &i18n, Locale::En).into_iter().map(|(_, id)| id).collect();
        assert_eq!(bad, vec!["badge-fial", "measure-refuse", "measure-refsed"]);
        // A key missing from one language only is reported for that language.
        const ONLY_EN: Resources = Resources { en: "a-b = A\n", fr: "" };
        let i18n = crate::shared::i18n::I18n::new(Locale::FrCa, &[ONLY_EN]);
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
}
