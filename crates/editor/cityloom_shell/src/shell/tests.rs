//! The shell's words and the markup that carries them.

use crate::shell::ports::{Export, Forked, OpenProject, ShareItem, ShellPorts, Stale, Unforked};
use crate::shell::view::i18n_keys;
use crate::shell::vm::{Panels, ShellVm};
use crate::shell::{Bare, RESOURCES};
use cityloom_util_ports_model::ports::PhotoStore;
use cityloom_util_text_model::i18n::{Args, Locale};
use cityloom_util_text_model::word_testing::parity_problems;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[test]
fn i18n_keys_reads_the_text_and_the_attributes_of_a_tag() {
    let html = r#"<p><button data-i18n="a" data-i18n-title="b" title="T">X</button></p><span data-i18n-aria-label="c" aria-label="L">Y</span>"#;
    assert_eq!(i18n_keys(html), vec![("a".to_string(), "X".to_string()), ("b".to_string(), "T".to_string()), ("c".to_string(), "L".to_string())]);
}

#[test]
fn every_data_i18n_key_in_street_html_exists_in_both_languages() {
    let html = include_str!("../../../../../web/street.html");
    let i = cityloom_util_text_model::word_testing::i18n_for(Locale::En);
    let f = cityloom_util_text_model::word_testing::i18n_for(Locale::FrCa);
    let keys = i18n_keys(html);
    // The notes' words are the tray's (`street::view::notes_tray`), not the page's.
    assert!(keys.len() > 30, "the page should have been converted: {}", keys.len());
    for (key, _) in keys {
        i.tr_now(&key, &Args::new());
        f.tr_now(&key, &Args::new());
    }
    assert!(i.missing().is_empty(), "missing in en: {:?}", i.missing());
    assert!(f.missing().is_empty(), "missing in fr: {:?}", f.missing());
}

#[test]
fn the_english_text_in_street_html_is_the_english_message() {
    let html = include_str!("../../../../../web/street.html");
    let i = cityloom_util_text_model::word_testing::i18n_for(Locale::En);
    for (key, fallback) in i18n_keys(html) {
        assert_eq!(fallback, i.tr_now(&key, &Args::new()), "{key}");
    }
}

#[test]
fn the_shell_ftl_files_have_the_same_messages_and_variables() {
    assert_eq!(parity_problems(RESOURCES.en, RESOURCES.fr), Vec::<String>::new());
}

#[test]
fn street_html_has_a_language_row_and_sets_the_language_in_the_head() {
    let html = include_str!("../../../../../web/street.html");
    assert!(html.contains(r#"data-lang="en" lang="en" aria-pressed="true">English<"#));
    assert!(html.contains(r#"data-lang="fr-CA" lang="fr" aria-pressed="false">Français<"#));
    assert_eq!(html.matches("<script>").count(), 1);
    assert!(html.contains(r#"localStorage.getItem("cityloom-lang")"#));
}

#[test]
fn the_region_list_is_made_of_the_options_it_is_given() {
    use crate::shell::view::region_options_html;
    use crate::shell::vm::RegionOption;
    let html =
        region_options_html(&[RegionOption { id: "canada", label: "Canada (droite)".into() }, RegionOption { id: "japan", label: "Japon (gauche)".into() }]);
    assert_eq!(html, "<option value=\"canada\">Canada (droite)</option><option value=\"japan\">Japon (gauche)</option>");
}

#[test]
fn the_version_label_says_the_version_it_is_given_in_both_languages() {
    assert_eq!(crate::shell::view::version_label(&cityloom_util_text_model::word_testing::i18n_for(Locale::En), "9.9.9"), "Version 9.9.9");
    assert_eq!(crate::shell::view::version_label(&cityloom_util_text_model::word_testing::i18n_for(Locale::FrCa), "9.9.9"), "Version 9.9.9");
}

#[test]
fn the_shell_shows_the_version_it_is_handed() {
    assert_eq!(vm_with(FakeProject::own(), Rc::default()).version(), "9.9.9");
}

#[test]
fn every_app_page_shows_the_version_in_its_footer() {
    for (name, html) in [
        ("index", include_str!("../../../../../web/index.html")),
        ("about", include_str!("../../../../../web/about.html")),
        ("map", include_str!("../../../../../web/map.html")),
        ("transit", include_str!("../../../../../web/transit.html")),
        ("cycling", include_str!("../../../../../web/cycling.html")),
        ("street", include_str!("../../../../../web/street.html")),
        ("intersection", include_str!("../../../../../web/intersection.html")),
    ] {
        assert_eq!(html.matches("data-version").count(), 1, "{name}.html");
        let footer = html.split("<footer").nth(1).unwrap_or_else(|| panic!("{name}.html has no footer")).split("</footer>").next().unwrap();
        assert!(footer.contains("data-version"), "{name}.html: the version is not in the footer");
    }
}

#[test]
fn the_share_menu_is_a_button_and_a_hidden_menu_holding_print_and_export_in_the_language_of_the_page() {
    use crate::shell::share_view::ShareMenu;
    use cityloom_util_view::testing::html;
    use leptos::prelude::*;

    for (locale, print, export) in [(Locale::En, "Print this sheet", "Export design"), (Locale::FrCa, "Imprimer cette fiche", "Exporter la conception")] {
        let i18n = cityloom_util_text_model::word_testing::i18n_for(locale);
        let page = html(move || view! { <ShareMenu i18n=i18n item=None/> }.into_any());
        assert!(page.contains(r#"id="share-btn""#) && page.contains(r#"aria-controls="share-menu""#), "{page}");
        assert!(page.contains(r#"id="share-btn-label""#) && page.contains(r#"id="share-heading""#), "{page}");
        let menu = &page[page.find(r#"id="share-menu""#).expect("the menu")..];
        assert!(menu[..menu.find('>').unwrap()].contains("hidden"), "the menu starts hidden: {page}");
        let print_at = menu.find(r#"id="print""#).expect("Print is in the menu");
        assert!(menu[print_at..].contains(print), "{locale:?} says {print}: {page}");
        let export_at = menu.find(r#"id="share-export""#).expect("Export design is in the menu");
        assert!(menu[export_at..].contains(export), "{locale:?} says {export}: {page}");
    }
}

#[test]
fn the_report_share_menu_has_the_download_item_and_no_print_item() {
    use crate::shell::share_view::ShareMenu;
    use cityloom_util_view::testing::html;
    use leptos::prelude::*;

    for (locale, said) in [(Locale::En, "Download report (PDF)"), (Locale::FrCa, "Télécharger le rapport (PDF)")] {
        let i18n = cityloom_util_text_model::word_testing::i18n_for(locale);
        let page = html(move || view! { <ShareMenu i18n=i18n item=Some(REPORT)/> }.into_any());
        assert!(page.contains(r#"id="share-btn""#) && page.contains(r#"id="share-menu""#), "{page}");
        assert!(!page.contains(r#"id="print""#), "no Print item: {page}");
        let at = page.find(r#"id="report""#).expect("the report item");
        assert!(page[at..].contains(said), "{locale:?} says {said}: {page}");
    }
}

#[test]
fn the_editors_share_menu_is_unchanged() {
    use crate::shell::share_view::ShareMenu;
    use cityloom_util_view::testing::html;
    use leptos::prelude::*;

    let i18n = cityloom_util_text_model::word_testing::i18n_for(Locale::En);
    let page = html(move || view! { <ShareMenu i18n=i18n item=None/> }.into_any());
    assert!(page.contains(r#"id="print""#) && !page.contains(r#"id="report""#), "{page}");
    // The items are Print and Export design (#74), after the heading; the report variant swaps only Print.
    assert!(page.contains(r#"id="share-export""#), "{page}");
    assert_eq!(page.matches(r#"type="button""#).count(), 3, "the Share button, Print and Export design: {page}");
}

#[test]
fn the_share_variant_follows_the_slots_data_share() {
    use crate::shell::share_view::share_has_output;
    assert!(share_has_output(Some("output")));
    assert!(!share_has_output(Some("print")));
    assert!(!share_has_output(Some("")));
    assert!(!share_has_output(None));
}

#[test]
fn every_app_page_has_one_slot_for_the_sign_in_menu() {
    for (name, html) in [
        ("index", include_str!("../../../../../web/index.html")),
        ("about", include_str!("../../../../../web/about.html")),
        ("map", include_str!("../../../../../web/map.html")),
        ("transit", include_str!("../../../../../web/transit.html")),
        ("cycling", include_str!("../../../../../web/cycling.html")),
        ("street", include_str!("../../../../../web/street.html")),
        ("intersection", include_str!("../../../../../web/intersection.html")),
    ] {
        assert_eq!(html.matches(r#"id="session-slot""#).count(), 1, "{name}.html");
    }
}

#[test]
fn the_sign_in_menu_is_drawn_for_each_state_in_each_language() {
    use crate::shell::session::SessionVm;
    use crate::shell::session_view::SessionMenu;
    use cityloom_util_ports_model::ports::{AccountError, AccountReply, LinkedIdentity, Me, ProviderInfo, test_ports_full};
    use cityloom_util_view::testing::html;
    use leptos::prelude::*;

    let render = |locale: Locale, reply: Vec<AccountReply>| {
        let t = test_ports_full();
        let vm = SessionVm::new(t.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(locale));
        vm.start();
        for r in reply {
            t.account.answer(r);
        }
        html(move || view! { <SessionMenu vm=vm/> }.into_any())
    };
    let providers = AccountReply::Providers(Ok(vec![
        ProviderInfo { slug: "google".into(), name: "Google".into() },
        ProviderInfo { slug: "osm".into(), name: "OpenStreetMap".into() },
    ]));
    let out = render(Locale::En, vec![AccountReply::Me(Err(AccountError::SignedOut)), providers]);
    assert!(out.contains(r#"id="session-btn""#) && out.contains(">Sign in<"), "{out}");
    assert!(
        out.contains(r#"data-provider="google""#) && out.contains(">Google<") && out.contains(r#"data-provider="osm""#) && out.contains(">OpenStreetMap<"),
        "{out}"
    );
    assert!(out.contains(">Sign in with<"), "{out}");
    let menu = &out[out.find(r#"id="session-menu""#).unwrap()..];
    assert!(menu[..menu.find('>').unwrap()].contains("hidden"), "the menu starts closed");

    let me = Me {
        id: "u".into(),
        display_name: "Ada <b>".into(),
        store_on_server: None,
        identities: vec![LinkedIdentity { id: "a".into(), provider: "google".into(), label: None, created_at: String::new() }],
    };
    let out = render(Locale::En, vec![AccountReply::Me(Ok(me))]);
    assert!(out.contains("Ada &lt;b&gt;") && !out.contains("Ada <b>"), "the name is escaped: {out}");
    assert!(out.contains(r#"href="account.html""#) && out.contains(">Account<") && out.contains(">Sign out<"), "{out}");
    assert!(!out.contains("data-provider"), "{out}");

    let out = render(Locale::En, vec![AccountReply::Me(Err(AccountError::Unavailable))]);
    assert!(out.contains("disabled") && out.contains("Sign-in is not available right now."), "{out}");

    let out = render(Locale::En, vec![]);
    let at = out.find("session-box").unwrap();
    let box_tag = &out[out[..at].rfind('<').unwrap()..];
    assert!(box_tag[..box_tag.find('>').unwrap()].contains("pending"), "keeps its place until known: {out}");
    assert!(!box_tag[..box_tag.find('>').unwrap()].contains("hidden"), "not display:none: {out}");

    let out = render(
        Locale::FrCa,
        vec![AccountReply::Me(Err(AccountError::SignedOut)), AccountReply::Providers(Ok(vec![ProviderInfo { slug: "google".into(), name: "Google".into() }]))],
    );
    assert!(out.contains(">Se connecter<") && out.contains(">Se connecter avec<"), "{out}");
}

#[test]
fn the_rail_links_each_category_by_name_and_marks_the_current_one_in_each_language() {
    use crate::shell::{CategoryRail, RailItem};
    use cityloom_plugin::Category;
    use cityloom_util_text_model::word_testing::count;
    use cityloom_util_view::testing::html;
    use leptos::prelude::*;

    let files = ["map.html", "transit.html", "cycling.html"];
    for (locale, label, names) in
        [(Locale::En, "Categories", ["Streets", "Transit", "Cycling"]), (Locale::FrCa, "Catégories", ["Rues", "Transport collectif", "Vélo"])]
    {
        let i18n = cityloom_util_text_model::word_testing::i18n_for(locale);
        let items: Vec<RailItem> =
            [Category::Streets, Category::Transit, Category::Cycling].into_iter().zip(files).map(|(category, file)| RailItem { category, file }).collect();
        let page = html(move || view! { <CategoryRail items=items current=Category::Transit i18n=i18n/> }.into_any());

        let nav = &page[page.find("<nav").expect("a nav")..];
        let nav = &nav[..nav.find('>').unwrap()];
        assert!(nav.contains(r#"class="category-rail""#) && nav.contains(r#"data-covers="""#), "{page}");
        assert!(nav.contains(&format!(r#"aria-label="{label}""#)), "{locale:?} labels it {label}: {page}");

        let links: Vec<&str> = page.split("<a ").skip(1).map(|link| link.split("</a>").next().unwrap()).collect();
        assert_eq!(links.len(), 3, "{page}");
        for ((link, file), (name, category)) in links.iter().zip(files).zip(names.iter().zip(["streets", "transit", "cycling"])) {
            let tag = &link[..link.find('>').unwrap()];
            assert!(tag.contains(&format!(r#"href="{file}""#)) && tag.contains(&format!(r#"data-category="{category}""#)), "{link}");
            assert!(link.contains(&format!("<span>{name}</span>")), "{locale:?} says {name}: {link}");
            assert!(link.contains("<svg") && link.contains(r#"aria-hidden="true""#), "the icon is hidden from a screen reader: {link}");
            assert_eq!(tag.contains(r#"aria-current="page""#), file == "transit.html", "{link}");
        }
        assert_eq!(count(&page, "aria-current"), 1, "{page}");
    }
}

#[test]
fn the_editors_open_with_a_skip_link_to_the_drawing_that_shows_on_focus() {
    for (page, html) in [("street", include_str!("../../../../../web/street.html")), ("intersection", include_str!("../../../../../web/intersection.html"))] {
        // the body's tag may carry a class (`tray-page`)
        let tag = html.find("<body").unwrap();
        let body = &html[tag + html[tag..].find('>').unwrap() + 1..];
        assert!(
            body.trim_start().starts_with(r##"<a class="skip-link" href="#wrap" data-i18n="ui-skip-drawing">Skip to the drawing</a>"##),
            "{page}: the first thing in the body"
        );
    }
    let css = cityloom_util_draw_model::contrast::app_css();
    assert!(
        css.contains(".skip-link {\n  position: fixed;") && css.contains(".skip-link:focus {\n  transform: none;\n}"),
        "off screen, then on screen when focused"
    );
    let (en, fr) = (cityloom_util_text_model::word_testing::i18n_for(Locale::En), cityloom_util_text_model::word_testing::i18n_for(Locale::FrCa));
    assert_eq!(en.tr_now("ui-skip-drawing", &Args::new()), "Skip to the drawing");
    assert_eq!(fr.tr_now("ui-skip-drawing", &Args::new()), "Passer au dessin");
}

#[test]
fn the_details_panel_of_each_editor_opens_with_a_heading_its_sections_sit_under() {
    // The inspector's sections are level 3; without a level 2 above them the outline skips a level.
    for (page, html, key) in [
        ("street", include_str!("../../../../../web/street.html"), "st-details"),
        ("intersection", include_str!("../../../../../web/intersection.html"), "jn-page-details-panel"),
    ] {
        let aside = &html[html.find("id=\"details-panel\"").unwrap()..];
        let first = aside[aside.find('>').unwrap() + 1..].trim_start();
        assert!(first.starts_with(&format!("<h2 class=\"sr-only\" data-i18n=\"{key}\">")), "{page}: {}", &first[..80]);
    }
}

#[test]
fn the_street_page_s_details_come_after_the_drawing_in_reading_and_focus_order() {
    // They are drawn on the right of the drawing: a keyboard or a screen reader meets them in the same order.
    let html = include_str!("../../../../../web/street.html");
    let at = |needle: &str| html.find(needle).unwrap_or_else(|| panic!("{needle}"));
    assert!(at("id=\"scroll\"") < at("id=\"inspector-toggle\""), "the details' toggle comes after the drawing");
    assert!(at("id=\"inspector-toggle\"") < at("id=\"details-panel\""), "the toggle comes just before the panel it opens");
    assert!(at("</main>") < at("id=\"details-panel\""), "the details panel comes after the drawing's column");
}

/// The pages that run the module say, in their own markup, that it could not start: the module holds every other
/// message, and it is what did not load. `web/boot.js` shows the block of the page's language.
#[test]
fn every_page_that_loads_the_module_has_its_start_failure_in_both_languages() {
    let pages = [
        ("index", include_str!("../../../../../web/index.html")),
        ("about", include_str!("../../../../../web/about.html")),
        ("map", include_str!("../../../../../web/map.html")),
        ("transit", include_str!("../../../../../web/transit.html")),
        ("cycling", include_str!("../../../../../web/cycling.html")),
        ("street", include_str!("../../../../../web/street.html")),
        ("intersection", include_str!("../../../../../web/intersection.html")),
        ("account", include_str!("../../../../../web/account.html")),
        ("compare", include_str!("../../../../../web/compare.html")),
        ("present", include_str!("../../../../../web/present.html")),
    ];
    let block_of = |html: &str| {
        let start = html.find(r#"<div id="boot-failed""#).expect("the page has a boot-failed block");
        html[start..start + html[start..].find("\n  </div>\n").expect("the block ends") + "\n  </div>\n".len()].to_string()
    };
    let first = block_of(pages[0].1);
    for (name, html) in pages {
        let block = block_of(html);
        assert_eq!(block, first, "{name}.html says it differently from the other pages");
        assert!(block.contains(r#"id="boot-failed" role="alert" hidden"#), "{name}.html: hidden until the script shows it, and then announced");
        for (lang, locale) in [("en", Locale::En), ("fr-CA", Locale::FrCa)] {
            let part = &block[block.find(&format!(r#"<div lang="{lang}" hidden>"#)).unwrap_or_else(|| panic!("{name}.html has no {lang} block"))..];
            let part = &part[..part.find("</div>").unwrap()];
            let i18n = cityloom_util_text_model::word_testing::i18n_for(locale);
            // `data-boot` is read as `data-i18n` is, but the shell does not fill it in: each block keeps its own language.
            let texts = i18n_keys(&part.replace("data-boot=", "data-i18n="));
            for (key, shown) in &texts {
                assert_eq!(shown, &i18n.tr_now(key, &Args::new()), "{name}.html, {lang}, {key}");
            }
            assert_eq!(texts.len(), 2, "{name}.html, {lang}: the sentence and the way to reload");
        }
        // The entry script is itself a versioned address, which a deploy can retire under an open page: its failure to
        // load is told by the one script that is not versioned, `boot.js`, loaded before it.
        let boot = html.find(r#"<script src="boot.js"></script>"#).unwrap_or_else(|| panic!("{name}.html loads boot.js"));
        let entry = html.find(r#"<script type="module" src="v/{{build}}/"#).unwrap_or_else(|| panic!("{name}.html has its entry script"));
        assert!(boot < entry, "{name}.html: boot.js is loaded before the entry script");
        assert!(
            html[entry..].lines().next().unwrap().contains(r#" onerror="window.cityloomBootFailed&&cityloomBootFailed()"></script>"#),
            "{name}.html: the entry script tells a failed load"
        );
        assert!(html.contains(r#"<link rel="modulepreload" href="v/{{build}}/pkg/cityloom_editor.js">"#), "{name}.html preloads the glue");
        assert!(
            html.contains(r#"<link rel="preload" as="fetch" crossorigin href="v/{{build}}/pkg/cityloom_editor_bg.wasm">"#),
            "{name}.html preloads the module"
        );
    }
}

/// The top bar of every page: the logo goes to the list of projects, and the bar's links are Projects and About, the
/// page's own marked as current. A map is opened from its project, never from the bar.
#[test]
fn every_page_s_bar_links_the_projects_and_about_and_never_a_map() {
    let pages = [
        ("index", include_str!("../../../../../web/index.html"), Some("index.html")),
        ("about", include_str!("../../../../../web/about.html"), Some("about.html")),
        ("map", include_str!("../../../../../web/map.html"), None),
        ("transit", include_str!("../../../../../web/transit.html"), None),
        ("cycling", include_str!("../../../../../web/cycling.html"), None),
        ("street", include_str!("../../../../../web/street.html"), None),
        ("intersection", include_str!("../../../../../web/intersection.html"), None),
        ("account", include_str!("../../../../../web/account.html"), None),
        ("credits", include_str!("../../../../../web/credits.html"), None),
        ("compare", include_str!("../../../../../web/compare.html"), None),
    ];
    let link = |href: &str, key: &str, text: &str, current: bool| {
        let current = if current { r#" aria-current="page""# } else { "" };
        format!(r#"<a href="{href}"{current} data-i18n="{key}">{text}</a>"#)
    };
    for (name, html, current) in pages {
        let bar = &html[html.find("<header class=\"site-header\"").unwrap_or_else(|| panic!("{name}.html has no bar"))..];
        let bar = &bar[..bar.find("</header>").unwrap()];
        let brand = &bar[bar.find(r#"<a class="brand""#).expect("the logo")..];
        assert!(brand.starts_with(r#"<a class="brand" href="index.html" "#), "{name}.html: the logo goes to the list of projects");
        let nav = &bar[bar.find("<nav class=\"site-nav\"").expect("the bar's links")..];
        let nav = &nav[..nav.find("</nav>").unwrap()];
        let (projects, about) = (current == Some("index.html"), current == Some("about.html"));
        if name == "credits" {
            // The credits page is in English only: the same links, without the shell's keys.
            assert!(nav.contains(r#"aria-label="Pages""#), "{name}.html: {nav}");
            assert!(nav.contains(r#"<a href="index.html">Projects</a>"#), "{name}.html: {nav}");
            assert!(nav.contains(r#"<a href="about.html">About</a>"#), "{name}.html: {nav}");
        } else {
            assert!(nav.contains(r#"data-i18n-aria-label="ui-nav" aria-label="Pages""#), "{name}.html: {nav}");
            assert!(nav.contains(&link("index.html", "ui-nav-projects", "Projects", projects)), "{name}.html: {nav}");
            assert!(nav.contains(&link("about.html", "ui-nav-about", "About", about)), "{name}.html: {nav}");
        }
        assert_eq!(nav.matches("<a ").count(), 2, "{name}.html: Projects and About, nothing else: {nav}");
        assert_eq!(nav.matches("aria-current").count(), usize::from(current.is_some()), "{name}.html: {nav}");
        assert!(!bar.contains("map.html"), "{name}.html: no way to a map from the bar");
    }
    let (en, fr) = (cityloom_util_text_model::word_testing::i18n_for(Locale::En), cityloom_util_text_model::word_testing::i18n_for(Locale::FrCa));
    let words = |i18n: &cityloom_util_text_model::i18n::I18n| ["ui-nav", "ui-nav-projects", "ui-nav-about"].map(|k| i18n.tr_now(k, &Args::new()));
    assert_eq!(words(&en), ["Pages", "Projects", "About"]);
    assert_eq!(words(&fr), ["Pages", "Projets", "À propos"]);
}

/// The comparison page (`web/compare.html`): the skip link first in the body, to the comparison's heading, the slot both
/// halves mount into, the live region, the stylesheets in the order that lets `compare.css` win, and every word of the
/// markup in both languages.
#[test]
fn the_comparison_page_has_its_skip_link_slot_live_region_and_words_in_both_languages() {
    let html = include_str!("../../../../../web/compare.html");
    let body = &html[html.find("<body").unwrap()..];
    let body = &body[body.find('>').unwrap() + 1..];
    let skip = r##"<a class="skip-link" href="#compare-h" data-i18n="cmp-skip">Skip to the comparison</a>"##;
    assert!(body.contains(skip), "the skip link goes to the comparison's heading");
    assert!(body.find(skip).unwrap() < body.find("<header").unwrap(), "the skip link comes before the bar");
    assert!(html.contains(r#"<main class="compare-page">"#) && html.contains(r#"<div id="compare-slot"></div>"#));
    assert!(html.contains(r#"<output id="live" class="sr-only" aria-live="polite"></output>"#));
    assert!(html.contains("<title>CityLoom comparison</title>"));
    let at = |sheet: &str| html.find(&format!(r#"href="v/{{{{build}}}}/{sheet}""#)).unwrap_or_else(|| panic!("{sheet}"));
    assert!(at("app.css") < at("editor.css") && at("editor.css") < at("compare.css"), "app, then the drawing's, then the page's own");
    assert!(html.contains(r#"src="v/{{build}}/compare.js""#));
    assert!(html.contains(r#"<svg id="defs""#), "the hatches the drawings are filled with are defined in the page");
    let (en, fr) = (cityloom_util_text_model::word_testing::i18n_for(Locale::En), cityloom_util_text_model::word_testing::i18n_for(Locale::FrCa));
    for (key, shown) in i18n_keys(html) {
        let (e, f) = (en.tr_now(&key, &Args::new()), fr.tr_now(&key, &Args::new()));
        assert!(e != key && f != key, "{key} is a message in both languages");
        if key == "cmp-skip" {
            assert_eq!((shown.as_str(), e.as_str(), f.as_str()), ("Skip to the comparison", "Skip to the comparison", "Passer à la comparaison"));
        }
    }
}

#[test]
fn the_pages_that_read_the_city_preload_the_tile_index() {
    for (name, html) in [
        ("about", include_str!("../../../../../web/about.html")),
        ("map", include_str!("../../../../../web/map.html")),
        ("transit", include_str!("../../../../../web/transit.html")),
        ("cycling", include_str!("../../../../../web/cycling.html")),
        ("street", include_str!("../../../../../web/street.html")),
        ("intersection", include_str!("../../../../../web/intersection.html")),
        ("compare", include_str!("../../../../../web/compare.html")),
        ("present", include_str!("../../../../../web/present.html")),
    ] {
        assert!(html.contains(r#"<link rel="preload" as="fetch" crossorigin href="data/metro/index.json">"#), "{name}.html");
    }
}

// ---- the notes' tray (`shell::tray`) ----------------------------------------------------------

fn tray_html(locale: Locale) -> String {
    use crate::shell::tray::TrayPage;
    use cityloom_ui::tray::Tray;
    use design_system_cityloom::{StatusTone, TabItem};
    use leptos::prelude::*;
    let i18n = cityloom_util_text_model::word_testing::i18n_for(locale);
    cityloom_util_view::testing::html(move || {
        let w = StoredValue::new_local(i18n.clone());
        let tr = move |key: &'static str| Signal::derive(move || w.with_value(|i| i.tr(key, &cityloom_util_text_model::i18n::Args::new())));
        let pages = vec![
            TrayPage::new(TabItem::new("t-one", tr("ui-tab-checks")).with_count("2", "2 fail", StatusTone::Warning), view! { <p>"one"</p> }),
            TrayPage::new(TabItem::new("t-two", tr("ui-tab-changes")), view! { <p>"two"</p> }),
        ];
        view! {
            <Tray
                label=tr("ui-notes")
                toggle_title=tr("ui-notes-toggle-title")
                sections_label=tr("ui-notes-sections")
                pages=pages
                status=vec!["first-slot", "second-slot"]
                chosen=RwSignal::new("t-one".to_string())
            >
                <div id="after-panels"></div>
            </Tray>
        }
        .into_any()
    })
}

/// The opening tag of the element with `id` in `html`.
fn tag_of(html: &str, id: &str) -> String {
    let at = html.find(&format!("id=\"{id}\"")).unwrap_or_else(|| panic!("no #{id}: {html}"));
    let start = html[..at].rfind('<').unwrap();
    let end = html[at..].find('>').unwrap() + at;
    html[start..=end].to_string()
}

fn has_all(tag: &str, attrs: &[&str]) {
    for a in attrs {
        assert!(tag.contains(a), "{a}: {tag}");
    }
}

#[test]
fn the_tray_is_the_notes_with_a_handle_of_status_tabs_and_toggle_over_a_body_of_panels() {
    let h = tray_html(Locale::En);
    assert!(h.starts_with("<aside "), "{h}");
    has_all(&tag_of(&h, "notes"), &[r#"class="notes tray""#, r#"aria-label="Notes""#]);
    // the handle: the page's status slots, then the tabs, then the toggle
    let handle = &h[h.find(r#"class="tray-handle""#).expect("a handle")..h.find(r#"id="notes-body""#).expect("a body")];
    let (first, second, tabs, toggle) = (
        handle.find(r#"id="first-slot""#).expect("first status slot"),
        handle.find(r#"id="second-slot""#).expect("second status slot"),
        handle.find(r#"role="tablist""#).expect("tabs"),
        handle.find(r#"id="notes-toggle""#).expect("toggle"),
    );
    assert!(first < second && second < tabs && tabs < toggle, "{handle}");
    for slot in ["first-slot", "second-slot"] {
        has_all(&tag_of(&h, slot), &["display: contents"]);
    }
    assert!(handle.contains(r#"aria-label="Notes sections""#), "{handle}");
    let one = cityloom_util_text_model::word_testing::button_tag(&h, "t-one");
    has_all(&one, &[r#"role="tab""#, r#"class="tab-list__tab""#, r#"aria-controls="t-one-panel""#, r#"aria-selected="true""#]);
    assert!(one.contains(r#"tabindex="0""#), "the chosen tab is in the tab order: {one}");
    let two = cityloom_util_text_model::word_testing::button_tag(&h, "t-two");
    has_all(&two, &[r#"aria-controls="t-two-panel""#, r#"aria-selected="false""#, r#"tabindex="-1""#]);
    let count = &h[h.find("<span>Checks</span>").expect(&h)..h.find("<span>Changes</span>").expect(&h)];
    assert!(count.contains("tab-list__count") && count.contains(">2</span>") && count.contains("2 fail"), "a count after the label: {count}");
    assert!(h.contains("<span>Changes</span>"), "{h}");
    assert_eq!(h.matches("tab-list__count").count(), 1, "a count only where the tab has one");
    has_all(
        &cityloom_util_text_model::word_testing::button_tag(&h, "notes-toggle"),
        &[
            r#"class="tray-toggle""#,
            r#"aria-controls="notes-body""#,
            r#"aria-expanded="true""#,
            r#"aria-keyshortcuts="]""#,
            r#"title="Show or hide the notes ( ] )""#,
        ],
    );
    assert!(handle.contains("<span>Notes</span>"), "{handle}");
    // the body: each tab's panel, drawn from the same page as its tab (so their ids agree), the first shown, then what
    // else the page gives
    has_all(&tag_of(&h, "notes-body"), &[r#"class="tray-body""#]);
    let body = &h[h.find(r#"id="notes-body""#).unwrap()..];
    has_all(&tag_of(body, "t-one-panel"), &[r#"role="tabpanel""#, r#"aria-labelledby="t-one""#]);
    assert!(!tag_of(body, "t-one-panel").contains("hidden") && tag_of(body, "t-two-panel").contains("hidden"), "{body}");
    let (at, after) = (body.find("<p>two</p>").expect(body), body.find(r#"<div id="after-panels">"#).expect(body));
    assert!(at < after, "the page's other content follows the panels: {body}");
}

#[test]
fn the_tray_is_worded_in_french() {
    let h = tray_html(Locale::FrCa);
    assert!(h.contains(r#"aria-label="Notes""#) && h.contains("Sections des notes"), "{h}");
    assert!(h.contains("<span>Vérifications</span>") && h.contains("<span>Modifications</span>"), "{h}");
}

/// Every page wears the CityLoom brand of the design system: `data-brand` on `<html>`, which scopes its tokens, and its
/// stylesheet before the page's own (`app.css` and the rest read its tokens).
#[test]
fn every_page_loads_the_design_systems_brand_before_its_own_stylesheets() {
    let pages = [
        ("about", include_str!("../../../../../web/about.html")),
        ("account", include_str!("../../../../../web/account.html")),
        ("compare", include_str!("../../../../../web/compare.html")),
        ("credits", include_str!("../../../../../web/credits.html")),
        ("index", include_str!("../../../../../web/index.html")),
        ("intersection", include_str!("../../../../../web/intersection.html")),
        ("map", include_str!("../../../../../web/map.html")),
        ("transit", include_str!("../../../../../web/transit.html")),
        ("cycling", include_str!("../../../../../web/cycling.html")),
        ("present", include_str!("../../../../../web/present.html")),
        ("share", include_str!("../../../../../web/share.html")),
        ("street", include_str!("../../../../../web/street.html")),
        ("timeline", include_str!("../../../../../web/timeline.html")),
    ];
    let brand = r#"href="v/{{build}}/design-system/cityloom.css""#;
    for (name, html) in pages {
        // the present page also fixes its theme there
        assert!(html.contains(r#"<html lang="en" data-brand="cityloom""#), "{name}.html sets data-brand");
        assert_eq!(html.matches(brand).count(), 1, "{name}.html loads the brand once");
        let own = html.find(r#"href="v/{{build}}/app.css""#).unwrap_or_else(|| panic!("{name}.html loads app.css"));
        let at = |sheet: &str| {
            html.find(&format!(r#"rel="stylesheet" href="v/{{{{build}}}}/design-system/{sheet}""#)).unwrap_or_else(|| panic!("{name}.html loads {sheet}"))
        };
        let brand = at("cityloom.css");
        assert!(brand < own, "{name}.html: the brand comes before app.css");
        assert!(
            at("fonts/cityloom.css") < at("forge.css") && at("forge.css") < brand,
            "{name}.html: the fonts, the shared stylesheet, then the brand's tokens over it"
        );
    }
    // The editors' tokens override a few of the map's, so only the pages that load editor.css load them, between app.css and editor.css, where editor.css's own `:root` used to be.
    let editor = r#"href="v/{{build}}/design-system/cityloom-editor.css""#;
    for (name, html) in pages {
        let uses_editor_css = html.contains(r#"href="v/{{build}}/editor.css""#);
        assert_eq!(html.contains(editor), uses_editor_css, "{name}.html loads the editors' tokens exactly when it loads editor.css");
        if uses_editor_css {
            assert!(
                html.find(r#"href="v/{{build}}/app.css""#).unwrap() < html.find(editor).unwrap(),
                "{name}.html: after app.css, whose overrides the editors' own win over"
            );
            assert!(html.find(editor).unwrap() < html.find(r#"href="v/{{build}}/editor.css""#).unwrap(), "{name}.html: before editor.css");
        }
    }
    let on_disk = std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../web")).unwrap();
    let count = on_disk.filter_map(Result::ok).filter(|e| e.path().extension().is_some_and(|x| x == "html")).count();
    assert_eq!(count, pages.len(), "a page of web/ that is not in this list");
}

// ---- the ports the shell is handed ------------------------------------------------------------

/// The projects as a test says they are.
struct FakeProject {
    copy: bool,
    refusing: Option<Unforked>,
}

impl FakeProject {
    fn copy() -> FakeProject {
        FakeProject { copy: true, refusing: None }
    }

    fn own() -> FakeProject {
        FakeProject { copy: false, refusing: None }
    }

    fn refusing(refused: Unforked) -> FakeProject {
        FakeProject { copy: true, refusing: Some(refused) }
    }
}

impl OpenProject for FakeProject {
    fn read_only(&self, _: Option<&str>, _: &str) -> bool {
        self.copy
    }

    fn is_copy(&self, _: &str) -> bool {
        self.copy
    }

    fn fork(&self, _: &Rc<dyn PhotoStore>, copy: &str, done: Box<dyn FnOnce(Result<Forked, Unforked>)>) {
        done(match self.refusing {
            Some(refused) => Err(refused),
            None => Ok(Forked { id: format!("{copy}-fork"), name: "Shared".into(), photos_lost: 0, meanwhile: None }),
        });
    }
}

/// Stale edits and an archive that record what they are asked.
#[derive(Default)]
struct Asked {
    stale: usize,
    discarded: RefCell<Vec<String>>,
    exports: Cell<usize>,
}

impl Stale for Asked {
    fn discard(&self, project: &str) -> usize {
        self.discarded.borrow_mut().push(project.to_string());
        self.stale
    }
}

impl Export for Asked {
    fn export(self: Rc<Self>) {
        self.exports.set(self.exports.get() + 1);
    }
}

const REPORT: ShareItem = ShareItem { id: "report", label: "report-menu", icon: "M8 2.5v7M5 6.5l3 3 3-3M3.5 11.5v2h9v-2" };

fn fakes(project: FakeProject, asked: Rc<Asked>) -> ShellPorts {
    ShellPorts {
        share_item: REPORT,
        version: "9.9.9",
        project: Rc::new(project),
        stale: asked.clone(),
        export: asked,
        records: Rc::new(crate::sync::testing::untouched_sources()),
    }
}

/// What a test whose page is in a project of the person's own, with nothing stale, hands the shell.
pub(super) fn no_features() -> ShellPorts {
    fakes(FakeProject::own(), Rc::default())
}

fn vm_with(project: FakeProject, asked: Rc<Asked>) -> Rc<ShellVm> {
    crate::sync::hub::reset();
    let (ports, ..) = cityloom_util_ports_model::ports::test_ports_with_page();
    let target = Rc::new(Bare::in_project(Some("p1".into())));
    ShellVm::new_with(
        fakes(project, asked),
        ports,
        cityloom_util_text_model::word_testing::i18n_for(Locale::En),
        target,
        Panels { details_word: "details-details", tabs: vec![], notes_default_open: true },
        false,
    )
}

fn vm_over(project: FakeProject) -> Rc<ShellVm> {
    vm_with(project, Rc::default())
}

#[test]
fn a_copy_is_read_only_and_offers_a_fork_and_ones_own_project_neither() {
    assert!(vm_over(FakeProject::copy()).read_only());
    assert!(vm_over(FakeProject::copy()).can_fork());
    assert!(!vm_over(FakeProject::own()).read_only());
    assert!(!vm_over(FakeProject::own()).can_fork());
}

#[test]
fn a_fork_offers_the_page_of_the_project_made() {
    let vm = vm_over(FakeProject::copy());
    vm.fork();
    assert_eq!(vm.forked().as_deref(), Some("map.html?project=p1-fork"));
    assert_eq!(vm.fork_error(), None);
}

#[test]
fn each_refusal_of_a_fork_has_its_message() {
    let en = |key| cityloom_util_text_model::word_testing::i18n_for(Locale::En).tr_now(key, &Args::new());
    for (refused, key) in [(Unforked::Gone, "shell-fork-gone"), (Unforked::NotKept, "shell-fork-failed"), (Unforked::Newer, "shell-fork-newer")] {
        let vm = vm_over(FakeProject::refusing(refused));
        vm.fork();
        assert_eq!(vm.fork_error(), Some(en(key)));
    }
}

#[test]
fn the_shell_has_the_page_s_project_s_stale_edits_discarded_unless_the_page_is_read_only() {
    let asked = Rc::new(Asked { stale: 2, ..Asked::default() });
    assert!(vm_with(FakeProject::own(), asked.clone()).edits_cleared());
    assert_eq!(*asked.discarded.borrow(), ["p1"]);
    let asked = Rc::new(Asked { stale: 2, ..Asked::default() });
    assert!(!vm_with(FakeProject::copy(), asked.clone()).edits_cleared());
    assert!(asked.discarded.borrow().is_empty());
}

#[test]
fn export_is_passed_on_to_the_archive() {
    let asked = Rc::new(Asked::default());
    let vm = vm_with(FakeProject::own(), asked.clone());
    assert_eq!(asked.exports.get(), 0);
    vm.export();
    assert_eq!(asked.exports.get(), 1);
}
