use crate::presentation::store::PresentationStore;
use crate::presentation_screen::offline::{PRESENT_ASSETS, Readiness, files_to_keep, holds, readiness};
use crate::presentation_screen::present::{STEP_MIN_ZOOM, StepDrawing, page_language};
use cityloom_util_ports_model::ports::{Kept, Storage, test_ports_full};
use cityloom_util_text_model::i18n::Locale;
use cityloom_util_text_model::word_testing::count;

#[test]
fn both_languages_have_the_same_messages() {
    let words = crate::presentation_screen::RESOURCES;
    assert_eq!(cityloom_util_text_model::word_testing::parity_problems(words.en, words.fr), Vec::<String>::new());
}

#[test]
fn only_a_page_of_the_site_other_than_the_share_page_can_be_gone_back_to() {
    let from = |referrer: &str| cityloom_util_ports_model::ports::came_from_a_page(referrer, "https://cityloom.example");
    assert!(from("https://cityloom.example/map.html?project=p1") && from("https://cityloom.example/"));
    assert!(!from("https://cityloom.example/share.html?present=1") && !from("https://cityloom.example/share.html#cut"));
    assert!(!from("") && !from("https://mail.example/inbox") && !from("https://cityloom.example.org/map.html"));
}

#[test]
fn a_word_of_a_figure_is_placed_by_its_middle_as_shares_of_the_figure() {
    use cityloom_report::{Figure, Item, Rgb};
    let word = |at, text: &str| Item::Text { at, size: 10.0, color: Rgb(0, 0, 0), text: text.into() };
    let figure = Figure { width: 200.0, height: 100.0, items: vec![word((90.0, 53.0), "ab"), word((-30.0, 500.0), "out")], omitted: 0 };
    let labels = crate::presentation_screen::figure_svg::labels(&figure);
    let middle = 90.0 + cityloom_util_draw_model::flat::text_width("ab", 10.0) / 2.0;
    assert!((labels[0].left - middle / 2.0).abs() < 1e-3 && (labels[0].top - 50.0).abs() < 1e-3, "{labels:?}");
    assert_eq!((labels[1].left, labels[1].top), (0.0, 100.0), "never outside");
}

#[test]
fn a_figure_is_written_without_its_words_and_its_label_escaped() {
    use cityloom_report::{Figure, Item, Rgb};
    let figure = Figure {
        width: 10.0,
        height: 5.0,
        items: vec![
            Item::Poly { pts: vec![(0.0, 0.0), (1.0, 0.0), (1.0, 1.0)], fill: Rgb(255, 0, 16), stroke: Some((Rgb(0, 0, 0), 0.5)) },
            Item::Line { pts: vec![(0.0, 0.0), (2.0, 3.0)], color: Rgb(1, 2, 3), width: 1.5 },
            Item::Text { at: (1.0, 2.0), size: 3.0, color: Rgb(0, 0, 0), text: "<script>\"&'".into() },
        ],
        omitted: 0,
    };
    assert_eq!(
        crate::presentation_screen::figure_svg::svg(&figure, "A \"<b>\" corner"),
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 10 5\" role=\"img\" aria-label=\"A &quot;&lt;b&gt;&quot; corner\">\
         <polygon points=\"0,0 1,0 1,1\" fill=\"#ff0010\" stroke=\"#000000\" stroke-width=\"0.5\"/>\
         <polyline points=\"0,0 2,3\" fill=\"none\" stroke=\"#010203\" stroke-width=\"1.5\"/></svg>",
        "no words: they would be a few pixels high on a stage"
    );
    let label = &crate::presentation_screen::figure_svg::labels(&figure)[0];
    assert_eq!(label.text, "<script>\"&'", "as it is: the view escapes it");
}

// ---- the present page (CLM-126, C3) ----

#[test]
fn a_long_street_is_framed_no_farther_than_its_pieces_show_and_a_short_one_as_it_is() {
    let frame = |bounds| StepDrawing { frame: bounds, alts: None };
    let size = [600.0, 400.0];
    let short = [-73.5980, 45.5260, -73.5975, 45.5262];
    assert_eq!(frame(short).framed(size), short);
    let [w, s, e, n] = frame([-73.62, 45.52, -73.58, 45.53]).framed(size);
    // the width 600 px show just above zoom 17
    let widest = 600.0 / (512.0 * 2f64.powf(STEP_MIN_ZOOM + 0.01)) * 360.0;
    assert!((e - w - widest).abs() < 1e-9, "{w} {e}");
    assert!((e + w) / 2.0 + 73.60 < 1e-9 && s > 45.52 && n < 45.53, "about its middle: {w} {s} {e} {n}");
}

#[test]
fn the_page_takes_the_presentation_s_language_else_the_person_s() {
    let t = test_ports_full();
    t.storage.remember(cityloom_util_text_model::i18n::LANG_KEY, "fr-CA");
    assert_eq!(page_language(&t.ports), Locale::FrCa);
    PresentationStore::new(t.ports.storage.clone()).change_in(Locale::En, |p| p.set_title("x")).unwrap();
    assert_eq!(page_language(&t.ports), Locale::En);
}

#[test]
fn the_present_page_s_markup() {
    let html = include_str!("../../../../../web/present.html");
    assert!(html.contains(r#"<html lang="en" data-brand="cityloom" data-theme="light">"#), "light whatever the app's theme");
    assert!(html.contains(r#"<main id="stage" class="present"></main>"#));
    assert!(html.contains(r#"<output id="live" class="sr-only" aria-live="polite"></output>"#));
    assert!(!html.contains("site-header") && !html.contains("site-foot") && !html.contains("cityloom-theme"));
    assert!(html.contains("vendor/maplibre-gl.css") && html.contains(r#"src="v/{{build}}/present.js""#));
    let script = include_str!("../../../../../web/present.js");
    assert_eq!(count(script, "{ interactive: false }"), 1, "both canvases are still");
}

#[test]
fn the_present_stylesheet_sizes_type_by_the_stage_and_animates_nothing() {
    let css = include_str!("../../../../../web/present.css");
    assert!(css.contains("width: min(100vw, 177.78vh);") && css.contains("--stage-h: min(56.25vw, 100vh);"));
    for share in ["0.055", "0.036", "0.026"] {
        assert!(css.contains(&format!("font-size: calc(var(--stage-h) * {share});")), "{share}");
    }
    for line in css.lines().map(str::trim) {
        assert!(!line.starts_with("@keyframes"), "{line}");
        if line.starts_with("transition") || line.starts_with("animation") {
            assert!(line.ends_with(": none !important;"), "{line}");
        }
    }
}

#[test]
fn the_map_adapter_keeps_a_still_canvas_still_and_attributed() {
    let js = include_str!("../../../../../web/mapcanvas.js");
    assert!(js.contains("export async function createMapCanvas(container, { interactive = true } = {})"));
    assert!(js.contains("      interactive,\n") && js.contains("compact: interactive,") && js.contains("duration: interactive ? ms(300) : 0"));
    assert!(js.contains("OpenStreetMap contributors"));
}

fn texts(list: &[&str]) -> Vec<String> {
    list.iter().map(ToString::to_string).collect()
}

#[test]
fn the_list_holds_the_page_its_code_glyphs_index_and_tiles() {
    let tiles = texts(&["data/metro-toronto/3_4.json", "data/metro-toronto/3_5.json"]);
    let list = files_to_keep("abc123", "data/metro-toronto", &tiles, &["0-255", "256-511"]);
    let mut wanted = texts(&["present.html", "boot.js"]);
    wanted.extend(PRESENT_ASSETS.iter().map(|asset| format!("v/abc123/{asset}")));
    wanted.extend(texts(&[
        "glyphs/Noto Sans Regular/0-255.pbf",
        "glyphs/Noto Sans Bold/0-255.pbf",
        "glyphs/Noto Sans Regular/256-511.pbf",
        "glyphs/Noto Sans Bold/256-511.pbf",
        "data/metro-toronto/index.json",
        "data/metro-toronto/3_4.json",
        "data/metro-toronto/3_5.json",
    ]));
    assert_eq!(list, wanted);
}

/// What follows each `opening` in `text`, up to `closing`.
fn quoted<'a>(text: &'a str, opening: &str, closing: char) -> impl Iterator<Item = &'a str> {
    text.split(opening).skip(1).filter_map(move |rest| rest.split_once(closing)).map(|(name, _)| name)
}

/// The relative imports of `script`: every literal that starts `./` in any kind of quotes, so a static import, a
/// side-effect one and a dynamic one. A computed path, or one that climbs (`../`), is not seen.
fn relative_imports(script: &str) -> impl Iterator<Item = &str> {
    ['"', '\'', '`'].into_iter().flat_map(move |quote| {
        // the quote and `./` before each literal
        let starts = script.match_indices("./").filter(move |(at, _)| script[..*at].ends_with(quote));
        starts.filter_map(move |(at, _)| script[at + 2..].split_once(quote)).map(|(name, _)| name)
    })
}

/// Every file `scripts` import, as paths from `web/`, and every file those import in turn: each `.js` outside `vendor/`
/// and `pkg/`, which are built, is read with `read`.
fn imported(scripts: Vec<String>, read: impl Fn(&str) -> String) -> std::collections::BTreeSet<String> {
    let mut found = std::collections::BTreeSet::new();
    let mut next = scripts;
    while let Some(script) = next.pop() {
        if !found.insert(script.clone()) || !script.ends_with(".js") || script.starts_with("vendor/") || script.starts_with("pkg/") {
            continue;
        }
        let folder = script.rsplit_once('/').map(|(folder, _)| format!("{folder}/")).unwrap_or_default();
        next.extend(relative_imports(&read(&script)).map(|name| format!("{folder}{name}")));
    }
    found
}

/// What the present page loads under `/v/<build>/`, as its sources name it:
/// - every `v/{{build}}/…"` of `present.html`;
/// - what each of those scripts imports, and so on (`imported`);
/// - every `url('./…')` of the listed stylesheets that are in the repository;
/// - every MapLibre file `//:site` puts under `vendor/` (`_MAPLIBRE` of `bazel/site.bzl`): MapLibre finds its worker beside itself, which
///   no source of ours names. (`vendor/` and `pkg/` are built, so their own contents are not read here.)
fn present_page_references() -> std::collections::BTreeSet<String> {
    let web = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../web");
    let read = |file: &str| std::fs::read_to_string(web.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
    let page = quoted(include_str!("../../../../../web/present.html"), "v/{{build}}/", '"').map(String::from).collect();
    let mut found = imported(page, read);
    for sheet in PRESENT_ASSETS.iter().filter(|asset| asset.ends_with(".css") && !asset.starts_with("vendor/")) {
        let folder = sheet.rsplit_once('/').map(|(folder, _)| format!("{folder}/")).unwrap_or_default();
        found.extend(quoted(&read(sheet), "url('./", '\'').map(|name| format!("{folder}{name}")));
    }
    let rule = include_str!("../../../../../bazel/site.bzl");
    let names = rule.lines().find_map(|line| line.strip_prefix("_MAPLIBRE = [")).expect("bazel/site.bzl lists MapLibre's files");
    found.extend(names.split('"').skip(1).step_by(2).map(|name| format!("vendor/{name}")));
    found
}

#[test]
fn a_module_only_another_module_imports_is_found() {
    let read = |file: &str| {
        match file {
            "present.js" => r#"const [a, b] = await Promise.all([import("./pkg/glue.js"), import("./mapcanvas.js")]);"#,
            "mapcanvas.js" => "import { x } from './lib/only.js';\nimport(`./late.js`);",
            "lib/only.js" => r#"import "./deeper.js";"#,
            "late.js" | "lib/deeper.js" => "",
            other => panic!("{other} is built or is no script: it is not read"),
        }
        .to_string()
    };
    let found = imported(vec!["present.js".to_string()], read);
    let wanted = ["late.js", "lib/deeper.js", "lib/only.js", "mapcanvas.js", "pkg/glue.js", "present.js"];
    assert_eq!(found.iter().map(String::as_str).collect::<Vec<_>>(), wanted);
}

#[test]
fn every_present_page_reference_is_listed() {
    let listed: std::collections::BTreeSet<String> = PRESENT_ASSETS.iter().map(|asset| asset.to_string()).collect();
    assert_eq!(listed, present_page_references());
    assert_eq!(listed.len(), PRESENT_ASSETS.len(), "each file is listed once");
}

/// A copy of `build` holding `files`, kept at 14:05 UTC on the first day of 1970.
fn copy(build: &str, files: &[String]) -> Kept {
    Kept { build: build.to_string(), files: files.to_vec(), at: 50_700_000 }
}

#[test]
fn ready_only_with_every_file_of_this_build() {
    let wanted = texts(&["present.html", "v/abc/present.js", "data/metro/index.json"]);
    let ready = |kept: &[Kept]| readiness("abc", kept, &wanted);
    let at = Readiness::Ready { at: "1970-01-01T14:05:00.000Z".to_string() };
    let mut more = wanted.clone();
    more.push("data/metro/1_1.json".to_string());
    assert_eq!(ready(&[copy("abc", &wanted)]), at);
    assert_eq!(ready(&[copy("abc", &more)]), at);
    assert_eq!(ready(&[copy("abc", &wanted[..2])]), Readiness::NotReady);
    assert_eq!(ready(&[copy("abc", &[])]), Readiness::NotReady);
    assert_eq!(ready(&[]), Readiness::NotReady);
    // an older copy that stayed beside this build's one does not change it
    assert_eq!(ready(&[copy("old", &wanted), copy("abc", &wanted)]), at);
}

#[test]
fn an_older_build_is_out_of_date() {
    let wanted = texts(&["present.html", "v/new/present.js"]);
    let kept = texts(&["present.html", "v/old/present.js"]);
    assert_eq!(readiness("new", &[copy("old", &kept)], &wanted), Readiness::NotReady, "it holds no road data of this area");
    let with_data = texts(&["present.html", "v/new/present.js", "data/metro/0_0.json"]);
    assert_eq!(readiness("new", &[copy("old", &kept)], &with_data), Readiness::NotReady);
    assert_eq!(readiness("new", &[copy("old", &texts(&["data/metro/0_0.json"]))], &with_data), Readiness::OutOfDate);
    // whatever it holds: an older build's page runs none of this build's files
    assert_eq!(readiness("new", &[copy("old", &with_data)], &with_data), Readiness::OutOfDate);
    // another project's copy of this build does not make this area's older one ready
    assert_eq!(readiness("new", &[copy("new", &kept), copy("old", &with_data)], &with_data), Readiness::OutOfDate);
}

#[test]
fn a_kept_address_is_compared_as_a_path_of_the_site() {
    let kept = texts(&["https://cityloom.example/glyphs/Noto%20Sans%20Regular/0-255.pbf"]);
    assert!(holds(&kept, &texts(&["glyphs/Noto Sans Regular/0-255.pbf"])));
}

#[test]
fn the_pages_with_the_offline_worker_name_their_build() {
    let meta = r#"<meta name="cityloom-build" content="{{build}}">"#;
    for (name, page) in [
        ("present", include_str!("../../../../../web/present.html")),
        ("map", include_str!("../../../../../web/map.html")),
        ("transit", include_str!("../../../../../web/transit.html")),
        ("cycling", include_str!("../../../../../web/cycling.html")),
    ] {
        assert!(page.contains(meta), "{name}");
    }
}
