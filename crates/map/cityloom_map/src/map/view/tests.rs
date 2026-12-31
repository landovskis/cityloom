//! The map page drawn to HTML on the host.

use std::rc::Rc;

use leptos::prelude::*;

use crate::map::vm::style;
use cityloom_transitmodel::map::{Band, Line, MapRoute, MapStreet};
use cityloom_util_text_model::word_testing::count;
use cityloom_util_view::testing::html;
// ---- the city map ---------------------------------------------------------------------------

use crate::city::store::CityStore;
use crate::map::view as map_ui;
use crate::map::vm::MapVm;
use cityloom_util_ports_model::ports::{MemoryStorage, test_ports};
use cityloom_util_text_model::i18n::{Args, I18n, Locale};

fn map_vm() -> (Rc<MapVm>, Rc<MemoryStorage>) {
    map_vm_in(Locale::En)
}

fn map_vm_in(locale: Locale) -> (Rc<MapVm>, Rc<MemoryStorage>) {
    let (ports, _, storage) = test_ports();
    (MapVm::on_sample(ports, cityloom_util_text_model::word_testing::i18n_for(locale)), storage)
}

fn map_html<V: IntoView + 'static>(f: impl FnOnce() -> V) -> String {
    html(|| f().into_any())
}

/// Another page changes a street and the map reads the city again.
fn change_a_street(vm: &MapVm, storage: &Rc<MemoryStorage>, by_mm: i32) {
    let street = vm.view().edges.iter().find(|e| !e.freeway).unwrap().uid;
    let store = CityStore::sample(storage.clone());
    let mut e = store.open().street_editor(street, 0).unwrap();
    let u = e.view().segments[0].uid;
    e.set_width(u, e.view().segments[0].width_mm + by_mm);
    assert!(store.write_street(street, e.snapshot()));
    vm.reload();
}

#[test]
fn the_map_tools_zoom_in_out_and_to_the_whole_city() {
    let (vm, _) = map_vm();
    let h = map_html(|| view! { <map_ui::MapTools vm=vm.clone()/> });
    for id in ["zoom-out", "zoom-in", "zoom-fit"] {
        assert!(h.contains(&format!("id=\"{id}\"")), "{id}");
    }
    assert!(h.contains("aria-label=\"Zoom out\"") && h.contains("Whole city") && h.contains("title=\"Whole city\""));
}

/// The sample city on a map that has said its zoom is `zoom`, in `locale`.
fn zoomed_map_vm(locale: Locale, zoom: f64) -> Rc<MapVm> {
    let (ports, ..) = test_ports();
    let mapper = Rc::new(cityloom_util_ports_model::ports::FakeMapper::default());
    let vm =
        MapVm::on_sample(cityloom_util_ports_model::ports::Ports { mapper: mapper.clone(), ..ports }, cityloom_util_text_model::word_testing::i18n_for(locale));
    vm.attach();
    mapper.say(cityloom_util_ports_model::ports::MapEvent::Zoom { zoom });
    vm
}

#[test]
fn the_design_switch_is_a_named_radio_group_of_before_and_after_from_zoom_17() {
    let vm = zoomed_map_vm(Locale::En, 17.0);
    let h = map_html(|| view! { <map_ui::DesignSwitch vm=vm.clone()/> });
    assert!(h.contains("role=\"radiogroup\"") && h.contains("aria-label=\"Street design\"") && h.contains("id=\"map-design\""), "{h}");
    assert_eq!(count(&h, "role=\"radio\""), 2, "{h}");
    let before = cityloom_util_text_model::word_testing::button_tag(&h, "map-design-before");
    let after = cityloom_util_text_model::word_testing::button_tag(&h, "map-design-after");
    assert!(before.contains("aria-checked=\"false\"") && before.contains("tabindex=\"-1\""), "{before}");
    assert!(after.contains("aria-checked=\"true\"") && after.contains("tabindex=\"0\""), "{after}");
    assert!(h.contains(">Before<") && h.contains(">After<"), "{h}");
    vm.choose_design(crate::map::vm::Design::Before);
    let h = map_html(|| view! { <map_ui::DesignSwitch vm=vm.clone()/> });
    assert!(cityloom_util_text_model::word_testing::button_tag(&h, "map-design-before").contains("aria-checked=\"true\""), "{h}");
    assert!(cityloom_util_text_model::word_testing::button_tag(&h, "map-design-after").contains("aria-checked=\"false\""), "{h}");
}

#[test]
fn the_design_switch_is_not_drawn_below_zoom_17_nor_before_the_map_says_its_zoom() {
    let vm = zoomed_map_vm(Locale::En, 16.5);
    assert!(!map_html(|| view! { <map_ui::DesignSwitch vm=vm.clone()/> }).contains("radiogroup"));
    let (vm, _) = map_vm();
    assert!(!map_html(|| view! { <map_ui::DesignSwitch vm=vm.clone()/> }).contains("radiogroup"));
}

#[test]
fn the_design_switch_speaks_french() {
    let vm = zoomed_map_vm(Locale::FrCa, 18.0);
    let h = map_html(|| view! { <map_ui::DesignSwitch vm=vm.clone()/> });
    assert!(h.contains("aria-label=\"Aménagement des rues\"") && h.contains(">Avant<") && h.contains(">Après<"), "{h}");
    assert!(!h.contains("Before") && !h.contains("After") && !h.contains("Street design"), "{h}");
}

#[test]
fn the_details_of_a_street_name_the_design_its_pieces_are_in() {
    let vm = zoomed_map_vm(Locale::En, 18.0);
    vm.pick(Some("s-1"));
    let pane = || map_html(|| view! { <map_ui::details::PlacePane vm=vm.clone()/> });
    assert!(pane().contains("Pieces, left to right"), "{}", pane());
    vm.choose_design(crate::map::vm::Design::Before);
    assert!(pane().contains("Pieces before the change, left to right"), "{}", pane());
}

#[test]
fn the_selected_streets_panel_names_the_streets_in_the_design_shown() {
    let vm = zoomed_map_vm(Locale::En, 18.0);
    vm.toggle_selected(Some("s-1"));
    let panel = || map_html(|| view! { <crate::map::view::selection_view::SelectedStreets vm=vm.clone()/> });
    vm.choose_design(crate::map::vm::Design::Before);
    let h = panel();
    assert!(vm.street_label(1).contains("before the change") && h.contains(&format!(">{}</span>", vm.street_label(1))), "{h}");
    vm.choose_design(crate::map::vm::Design::After);
    let h = panel();
    assert!(h.contains(&format!(">{}</span>", vm.street_label(1))) && !h.contains("before the change"), "{h}");
}

#[test]
fn a_map_page_with_nothing_to_show_says_why() {
    let (ports, ..) = test_ports();
    let vm = MapVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En)); // the default area, whose roads are not kept: so no map
    let h = map_html(|| view! { <map_ui::MapView vm=vm.clone()/> });
    assert!(h.contains("role=\"status\"") && h.contains("The roads of this place could not be loaded"), "{h}");
    assert!(!h.contains("hidden"), "{h}");
}

#[test]
fn the_note_of_a_map_with_a_known_reason_shows_it_and_is_not_announced_again() {
    let (ports, ..) = test_ports();
    let vm = MapVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En));
    vm.set_why_no_roads(Some(cityloom_util_text_model::said::Said::new("place-area-busy")));
    let h = map_html(|| view! { <map_ui::MapView vm=vm.clone()/> });
    assert!(h.contains("Many towns are being fetched right now.") && !h.contains("could not be loaded"), "{h}");
    assert!(!h.contains("role=\"status\"") && !h.contains("hidden"), "{h}");
}

#[test]
fn a_map_page_whose_area_s_roads_were_not_had_names_the_area() {
    let (ports, _, _) = test_ports(); // the default area, whose roads are not kept
    let vm = MapVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En));
    let area = cityloom_util_place_model::area::default_area().name;
    let h = map_html(|| view! { <map_ui::Status vm=vm.clone()/> });
    assert!(h.contains("class=\"fit bad\"") && h.contains("No roads to show.") && !h.contains("tick"), "{h}");
    let h = map_html(|| view! { <map_ui::TitleBlock vm=vm.clone()/> });
    assert!(h.contains(&format!("id=\"tb-street\">{area}<")) && h.contains("id=\"tb-places\" class=\"fig\">0<"), "{h}");
    assert_eq!(count(&map_html(|| view! { <map_ui::Checks vm=vm.clone()/> }), "<li"), 0);
    assert_eq!(count(&map_html(|| view! { <map_ui::Changes vm=vm.clone()/> }), "<li"), 0);
    let h = map_html(|| view! { <map_ui::MapView vm=vm.clone()/> });
    assert!(h.contains("The roads of this place could not be loaded"), "{h}");
}

#[test]
fn the_map_opens_the_area_of_its_project_and_offers_no_way_to_change_it() {
    use crate::project::ProjectStore;
    use cityloom_util_place_model::area::Area;
    use cityloom_util_ports_model::ports::Storage;
    let (ports, page, storage) = cityloom_util_ports_model::ports::test_ports_with_page();
    let p = ProjectStore::new(ports.storage.clone()).create("Here").unwrap();
    let area = Area::from_query(&p.area).expect("a project names its area");
    *page.path.borrow_mut() = format!("/map.html?project={}", p.id);
    let before: Vec<(String, Option<String>)> = storage.keys().into_iter().map(|k| (k.clone(), storage.recall(&k))).collect();
    let ports = crate::project::context::peek(ports).expect("the page's project");
    assert_eq!(CityStore::current_area(&*ports.storage, crate::project::context::area_of(&*ports.storage)), area);
    let vm = MapVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En));
    assert_eq!(vm.title(), area.name);
    let h = map_html(|| view! { <map_ui::TitleBlock vm=vm.clone()/><map_ui::SearchBox vm=vm.clone()/><map_ui::MapTools vm=vm.clone()/> });
    assert!(h.contains(&format!("id=\"tb-street\">{}<", area.name)), "{h}");
    // nothing on the page finds or chooses another area, and opening it keeps no area
    assert!(!h.contains("area-results") && !h.contains("Find a place"), "{h}");
    let after: Vec<(String, Option<String>)> = storage.keys().into_iter().map(|k| (k.clone(), storage.recall(&k))).collect();
    assert_eq!(after, before);
}

#[test]
fn the_key_says_what_the_colours_of_the_places_mean() {
    let (vm, _) = map_vm();
    let h = map_html(|| view! { <map_ui::Legend vm=vm.clone()/> });
    assert_eq!(count(&h, "<li>"), 4);
    for words in ["Works", "Changed", "Needs attention", "Conflicts with an area rule"] {
        assert!(h.contains(words), "{words}");
    }
    assert!(h.contains("dot-bad") && h.contains("dot-ok") && h.contains("dot-changed") && h.contains("dot-conflict"));
}

#[test]
fn the_map_s_status_line_says_whether_every_place_works() {
    let (vm, storage) = map_vm();
    let h = map_html(|| view! { <map_ui::Status vm=vm.clone()/> });
    assert!(h.contains("class=\"fit\"") && h.contains("32 places. Every check passes.") && h.contains("tick"));
    change_a_street(&vm, &storage, 1_000);
    let h = map_html(|| view! { <map_ui::Status vm=vm.clone()/> });
    assert!(h.contains("class=\"fit bad\"") && h.contains("1 place needs attention: ") && !h.contains("tick"));
}

#[test]
fn the_checks_lead_and_list_say_what_needs_attention() {
    let (vm, storage) = map_vm();
    assert!(map_html(|| view! { <map_ui::ChecksLead vm=vm.clone()/> }).contains("Every check passes in all 32 places."));
    assert_eq!(count(&map_html(|| view! { <map_ui::Checks vm=vm.clone()/> }), "<li"), 0);
    change_a_street(&vm, &storage, 1_000);
    assert!(map_html(|| view! { <map_ui::ChecksLead vm=vm.clone()/> }).contains("1 place needs attention. Open one to see what is wrong and fix it."));
    let h = map_html(|| view! { <map_ui::Checks vm=vm.clone()/> });
    assert_eq!(count(&h, "<li class=\"bad\">"), 1);
    assert!(h.contains("href=\"street.html?street=") && h.contains("Fits the street width"));
}

#[test]
fn the_changes_lead_and_list_say_what_was_changed_and_whether_it_still_works() {
    let (vm, storage) = map_vm();
    assert!(map_html(|| view! { <map_ui::ChangesLead vm=vm.clone()/> }).contains("Nothing changed yet."));
    change_a_street(&vm, &storage, -100);
    assert!(map_html(|| view! { <map_ui::ChangesLead vm=vm.clone()/> }).contains("1 place changed from the city as first laid out."));
    let h = map_html(|| view! { <map_ui::Changes vm=vm.clone()/> });
    assert_eq!(count(&h, "<li class=\"\">"), 1);
    assert!(h.contains("Still works"));
}

#[test]
fn the_map_s_title_block_gives_the_city_its_places_and_what_changed() {
    let (vm, storage) = map_vm();
    change_a_street(&vm, &storage, -100);
    let h = map_html(|| view! { <map_ui::TitleBlock vm=vm.clone()/> });
    assert!(
        h.contains("id=\"tb-street\">Sample city<") && h.contains("id=\"tb-places\" class=\"fig\">32<") && h.contains("id=\"tb-changes\" class=\"fig\">1<")
    );
}

#[test]
fn the_search_box_is_a_labelled_combobox_that_starts_closed() {
    let (vm, _) = map_vm();
    let h = map_html(|| view! { <map_ui::SearchBox vm=vm.clone()/> });
    assert!(h.contains("role=\"search\"") && h.contains("id=\"search\"") && h.contains("aria-label=\"Search places\""));
    assert!(h.contains("role=\"combobox\"") && h.contains("aria-expanded=\"false\"") && h.contains("placeholder=\"Search places\""));
    assert_eq!(count(&h, "role=\"option\""), 0);
    assert!(h.contains("type=\"submit\"") && h.contains(">Search<"), "a button as well as Enter, for those who look for one");
}

#[test]
fn a_search_lists_the_places_found_as_options_with_what_is_wrong_and_says_how_many() {
    let (vm, storage) = map_vm();
    change_a_street(&vm, &storage, 1_000);
    vm.set_search("avenue");
    let h = map_html(|| view! { <map_ui::SearchBox vm=vm.clone()/> });
    assert!(h.contains("aria-expanded=\"true\""));
    let shown = vm.results().len().min(crate::map::vm::MapVm::SHOWN);
    assert_eq!(count(&h, "role=\"option\""), shown);
    assert!(h.contains("Sample Avenue") && h.contains("href=\"street.html?street="));
    assert!(h.contains("Needs attention"), "a place that does not work says so in the results");
    assert!(h.contains("place") && h.contains("match"));
}

#[test]
fn the_option_the_arrow_keys_are_on_is_selected_and_named_by_the_box() {
    let (vm, _) = map_vm();
    vm.set_search("junction");
    vm.move_active(1);
    vm.move_active(1);
    let h = map_html(|| view! { <map_ui::SearchBox vm=vm.clone()/> });
    assert!(h.contains("aria-activedescendant=\"sr-1\""));
    assert_eq!(count(&h, "aria-selected=\"true\""), 1);
}

#[test]
fn a_search_that_finds_nothing_says_so_and_how_to_get_the_places_back() {
    let (vm, _) = map_vm();
    vm.set_search("zzz");
    let h = map_html(|| view! { <map_ui::SearchBox vm=vm.clone()/> });
    assert_eq!(count(&h, "role=\"option\""), 0);
    assert!(h.contains("No places match") && h.contains("Clear the search to see all 32."));
}

use crate::map::view::home;

#[test]
fn the_hero_map_draws_every_junction_but_cannot_be_reached_or_read_out() {
    let (vm, _) = map_vm();
    let h = map_html(|| view! { <home::HeroMap vm=vm.clone()/> });
    assert_eq!(count(&h, "class=\"m-jc\""), 9);
    assert!(h.contains("aria-hidden=\"true\"") && h.contains("inert"));
}

#[test]
fn the_hero_facts_name_the_city_and_say_whether_it_works() {
    let (vm, storage) = map_vm();
    let h = map_html(|| view! { <home::HeroFacts vm=vm.clone()/> });
    assert!(h.contains("class=\"hero-facts\"") && h.contains("Sample city: 9 junctions, 23 streets.") && h.contains("Every check passes."));
    assert!(h.contains("tick"));
    change_a_street(&vm, &storage, 1_000);
    let h = map_html(|| view! { <home::HeroFacts vm=vm.clone()/> });
    assert!(h.contains("class=\"hero-facts bad\"") && h.contains("needs attention") && !h.contains("tick"));
}

#[test]
fn the_hero_speaks_french_with_no_english_left() {
    let (vm, storage) = map_vm_in(Locale::FrCa);
    let h = map_html(|| view! { <home::HeroFacts vm=vm.clone()/> });
    assert!(h.contains("Sample city\u{a0}: 9 jonctions, 23 rues."), "the city's name is data, the rest French: {h}");
    assert!(h.contains("Toutes les vérifications réussissent."), "{h}");
    change_a_street(&vm, &storage, 1_000);
    let map = map_html(|| view! { <home::HeroMap vm=vm.clone()/> });
    assert!(map.contains(" \u{b7} modifié<") || map.contains(">modifié<"), "a changed place is tagged in French: {map}");
    for english in ["changed", "Changed", "junctions", "streets", "Every check", "Opens the", " wide.", "Traffic signal", "traffic signal", "stop"] {
        assert!(!map.contains(english), "{english:?} in the hero map");
    }
    for english in ["junctions", "streets", "Every check"] {
        assert!(!h.contains(english), "{english:?} in the hero facts");
    }
}

// ---- in French ------------------------------------------------------------------------------

/// Every view of the map page, drawn to HTML, with a street changed so it fails and the search open.
fn every_view(vm: &Rc<MapVm>) -> String {
    let mut h = String::new();
    h += &map_html(|| view! { <map_ui::MapTools vm=vm.clone()/> });
    h += &map_html(|| view! { <map_ui::MapView vm=vm.clone()/> });
    h += &map_html(|| view! { <map_ui::Legend vm=vm.clone()/> });
    h += &map_html(|| view! { <map_ui::Status vm=vm.clone()/> });
    h += &map_html(|| view! { <map_ui::ChecksLead vm=vm.clone()/> });
    h += &map_html(|| view! { <map_ui::Checks vm=vm.clone()/> });
    h += &map_html(|| view! { <map_ui::ChangesLead vm=vm.clone()/> });
    h += &map_html(|| view! { <map_ui::Changes vm=vm.clone()/> });
    h += &map_html(|| view! { <map_ui::TitleBlock vm=vm.clone()/> });
    h += &map_html(|| view! { <map_ui::SearchBox vm=vm.clone()/> });
    h
}

/// English words the map page says, none of which a French page may show.
const ENGLISH: [&str; 23] = [
    "Does it work",
    "Key to the map",
    "Opens the",
    "Needs attention",
    "City map",
    "Start over",
    "Zoom out",
    "Zoom in",
    "Whole city",
    "Search places",
    "Places found",
    "Press a junction",
    "Junctions",
    "Streets",
    "Places",
    "Changed",
    "Still works",
    "Works",
    "place needs",
    "places match",
    "place matches",
    "Every check",
    " junction",
];

#[test]
fn every_view_of_the_map_page_speaks_french_with_no_english_left() {
    let (vm, storage) = map_vm_in(Locale::FrCa);
    change_a_street(&vm, &storage, 1_000);
    vm.set_search("rue");
    let h = every_view(&vm);
    for english in ENGLISH {
        assert!(!h.contains(english), "{english:?} in {h}");
    }
    for french in ["Lieux", "À corriger", "Toute la ville", "Rechercher des lieux"] {
        assert!(h.contains(french), "{french:?} in {h}");
    }
    assert!(h.contains("1 lieu à corriger\u{a0}: "), "the status line, with a no-break space before the colon: {h}");
    assert_eq!(vm.i18n().missing(), Vec::<String>::new());
}

#[test]
fn a_french_map_page_with_nothing_to_show_says_why_in_french() {
    let (ports, ..) = test_ports();
    let vm = MapVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(Locale::FrCa));
    let h = map_html(|| view! { <map_ui::MapView vm=vm.clone()/> });
    assert!(h.contains("Les rues de ce lieu n’ont pas pu être chargées"), "{h}");
    let h = map_html(|| view! { <map_ui::Status vm=vm.clone()/> });
    assert!(h.contains("Aucune rue à afficher."), "{h}");
}

#[test]
fn the_places_list_and_the_status_follow_a_switch_of_language_without_a_new_view_model() {
    let (vm, storage) = map_vm();
    change_a_street(&vm, &storage, 1_000);
    let owner = Owner::new();
    owner.set();
    let v = StoredValue::new_local(vm.clone());
    let status = Memo::new(move |_| v.with_value(|vm| vm.status().text));
    let first_row = Memo::new(move |_| v.with_value(|vm| vm.junction_label(vm.view().nodes.iter().find(|n| n.junction).unwrap().uid)));
    assert!(status.get().starts_with("1 place needs attention: "));
    assert!(first_row.get().ends_with("Opens the junction plan."));
    vm.i18n().set(Locale::FrCa);
    assert!(status.get().starts_with("1 lieu à corriger"), "{}", status.get());
    assert!(first_row.get().ends_with("Ouvre le plan de la jonction."), "{}", first_row.get());
}

// ---- the messages ---------------------------------------------------------------------------

#[test]
fn the_map_ftl_files_have_the_same_messages_and_variables() {
    use cityloom_util_text_model::word_testing::parity_problems;
    assert_eq!(parity_problems(crate::map::RESOURCES.en, crate::map::RESOURCES.fr), Vec::<String>::new());
}

/// A plural message said for 0, 1 and 2 in one language.
fn counted(i18n: &I18n, key: &str, extra: fn(Args) -> Args) -> [String; 3] {
    [0, 1, 2].map(|n| i18n.tr_now(key, &extra(Args::new().num("n", n))))
}

#[test]
fn zero_and_one_are_singular_in_french_and_zero_is_plural_in_english_in_every_count() {
    let (en, fr) = (cityloom_util_text_model::word_testing::i18n_for(Locale::En), cityloom_util_text_model::word_testing::i18n_for(Locale::FrCa));
    let none = |a: Args| a;
    let names = |a: Args| a.str("names", "X");
    let shown = |a: Args| a.num("shown", 8);
    let cases: [(&str, fn(Args) -> Args, [&str; 3], [&str; 3]); 8] = [
        ("map-streets", none, ["0 streets", "1 street", "2 streets"], ["0 rue", "1 rue", "2 rues"]),
        ("map-junction-count", none, ["0 junctions", "1 junction", "2 junctions"], ["0 jonction", "1 jonction", "2 jonctions"]),
        (
            "map-search-found",
            none,
            ["0 places match", "1 place matches", "2 places match"],
            ["0 lieu correspond", "1 lieu correspond", "2 lieux correspondent"],
        ),
        (
            "map-search-found-more",
            shown,
            ["0 places match · showing the first 8", "1 place matches · showing the first 8", "2 places match · showing the first 8"],
            ["0 lieu correspond · 8 premiers affichés", "1 lieu correspond · 8 premiers affichés", "2 lieux correspondent · 8 premiers affichés"],
        ),
        (
            "map-checks-failing",
            none,
            [
                "0 places need attention. Open one to see what is wrong and fix it.",
                "1 place needs attention. Open one to see what is wrong and fix it.",
                "2 places need attention. Open one to see what is wrong and fix it.",
            ],
            [
                "0 lieu est à corriger. Ouvrez-le pour voir ce qui ne va pas et le corriger.",
                "1 lieu est à corriger. Ouvrez-le pour voir ce qui ne va pas et le corriger.",
                "2 lieux sont à corriger. Ouvrez-en un pour voir ce qui ne va pas et le corriger.",
            ],
        ),
        (
            "map-changes-some",
            none,
            [
                "0 places changed from the city as first laid out.",
                "1 place changed from the city as first laid out.",
                "2 places changed from the city as first laid out.",
            ],
            [
                "0 lieu modifié par rapport à la ville telle que tracée au départ.",
                "1 lieu modifié par rapport à la ville telle que tracée au départ.",
                "2 lieux modifiés par rapport à la ville telle que tracée au départ.",
            ],
        ),
        (
            "map-status-ok",
            none,
            ["0 places. Every check passes.", "1 place. Every check passes.", "2 places. Every check passes."],
            [
                "0 lieu. Toutes les vérifications réussissent.",
                "1 lieu. Toutes les vérifications réussissent.",
                "2 lieux. Toutes les vérifications réussissent.",
            ],
        ),
        (
            "map-status-bad",
            names,
            ["0 places need attention: X.", "1 place needs attention: X.", "2 places need attention: X."],
            ["0 lieu à corriger\u{a0}: X.", "1 lieu à corriger\u{a0}: X.", "2 lieux à corriger\u{a0}: X."],
        ),
    ];
    for (key, extra, english, french) in cases {
        assert_eq!(counted(&en, key, extra), english.map(String::from), "{key} in English");
        assert_eq!(counted(&fr, key, extra), french.map(String::from), "{key} in French");
    }
    // `map-checks-pass` is never said of 0 places (a city with none says `map-checks-no-places`), so only 1 and 2.
    let pass = counted(&fr, "map-checks-pass", none);
    assert_eq!(pass[1..], ["Toutes les vérifications réussissent dans l’unique lieu.", "Toutes les vérifications réussissent dans les 2 lieux."]);
    let pass_en = counted(&en, "map-checks-pass", none);
    assert_eq!(pass_en[1..], ["Every check passes in the one place.", "Every check passes in all 2 places."]);
    // `map-search-none` counts the places under `places`, not `n`.
    let none_found = |i18n: &I18n, places: i64| i18n.tr_now("map-search-none", &Args::new().str("query", "zz").num("places", places));
    assert_eq!(none_found(&en, 1), "No places match “zz”. Clear the search to see the one place.");
    assert_eq!(none_found(&en, 2), "No places match “zz”. Clear the search to see all 2.");
    assert_eq!(none_found(&fr, 1), "Aucun lieu ne correspond à «\u{a0}zz\u{a0}». Effacez la recherche pour revoir l’unique lieu.");
    assert_eq!(none_found(&fr, 2), "Aucun lieu ne correspond à «\u{a0}zz\u{a0}». Effacez la recherche pour revoir les 2 lieux.");
    let more = |a: Args| a.str("names", "X");
    assert_eq!(counted(&fr, "map-status-bad-more", more)[1], "1 lieu à corriger\u{a0}: X et d’autres.");
    assert_eq!(counted(&en, "map-status-bad-more", more)[2], "2 places need attention: X and more.");
}

// ---- the page's markup ----------------------------------------------------------------------

const MAP_HTML: &str = include_str!("../../../../../../web/map.html");

#[test]
fn every_data_i18n_key_in_map_html_exists_in_both_languages() {
    use crate::shell::view::i18n_keys;
    let (en, fr) = (cityloom_util_text_model::word_testing::i18n_for(Locale::En), cityloom_util_text_model::word_testing::i18n_for(Locale::FrCa));
    let keys = i18n_keys(MAP_HTML);
    assert!(keys.len() > 32, "the page should have been converted: {}", keys.len());
    for (key, _) in keys {
        en.tr_now(&key, &Args::new());
        fr.tr_now(&key, &Args::new());
    }
    assert_eq!(en.missing(), Vec::<String>::new(), "missing in en");
    assert_eq!(fr.missing(), Vec::<String>::new(), "missing in fr");
}

#[test]
fn the_english_text_in_map_html_is_the_english_message() {
    let en = cityloom_util_text_model::word_testing::i18n_for(Locale::En);
    for (key, fallback) in crate::shell::view::i18n_keys(MAP_HTML) {
        assert_eq!(fallback, en.tr_now(&key, &Args::new()), "{key}");
    }
}

#[test]
fn map_html_has_a_language_row_and_sets_the_language_in_the_head() {
    assert!(MAP_HTML.contains(r#"data-lang="en" lang="en" aria-pressed="true">English<"#));
    assert!(MAP_HTML.contains(r#"data-lang="fr-CA" lang="fr" aria-pressed="false">Français<"#));
    assert_eq!(MAP_HTML.matches("<script>").count(), 1);
    assert!(MAP_HTML.contains(r#"localStorage.getItem("cityloom-lang")"#));
}

#[test]
fn the_window_title_of_the_map_page_is_its_header_s_message_in_english() {
    // The header sets the title in the language of the page; the markup's own is the English message.
    let en = cityloom_util_text_model::word_testing::i18n_for(Locale::En);
    assert!(MAP_HTML.contains(&format!("<title>{}</title>", en.tr_now("map-page-title", &Args::new()))));
    assert!(!MAP_HTML.contains("<title data-i18n"), "the shell does not write the title");
}

// ---- the About page's markup ----------------------------------------------------------------

const ABOUT_HTML: &str = include_str!("../../../../../../web/about.html");

#[test]
fn every_data_i18n_key_in_about_html_exists_in_both_languages() {
    use crate::shell::view::i18n_keys;
    let (en, fr) = (cityloom_util_text_model::word_testing::i18n_for(Locale::En), cityloom_util_text_model::word_testing::i18n_for(Locale::FrCa));
    let keys = i18n_keys(ABOUT_HTML);
    assert!(keys.len() >= 17, "the page should have been converted: {}", keys.len());
    for (key, _) in keys {
        en.tr_now(&key, &Args::new());
        fr.tr_now(&key, &Args::new());
    }
    assert_eq!(en.missing(), Vec::<String>::new(), "missing in en");
    assert_eq!(fr.missing(), Vec::<String>::new(), "missing in fr");
}

#[test]
fn the_english_text_in_about_html_is_the_english_message() {
    let en = cityloom_util_text_model::word_testing::i18n_for(Locale::En);
    for (key, fallback) in crate::shell::view::i18n_keys(ABOUT_HTML) {
        assert_eq!(fallback, en.tr_now(&key, &Args::new()), "{key}");
    }
}

#[test]
fn about_html_has_a_language_row_and_sets_the_language_in_the_head() {
    assert!(ABOUT_HTML.contains(r#"data-lang="en" lang="en" aria-pressed="true">English<"#));
    assert!(ABOUT_HTML.contains(r#"data-lang="fr-CA" lang="fr" aria-pressed="false">Français<"#));
    assert_eq!(ABOUT_HTML.matches("<script>").count(), 1);
    assert!(ABOUT_HTML.contains(r#"localStorage.getItem("cityloom-lang")"#));
}

#[test]
fn the_window_title_of_the_about_page_is_its_heading_in_english() {
    // mount_about sets the title in the language of the page; the markup's own is the English message.
    let en = cityloom_util_text_model::word_testing::i18n_for(Locale::En);
    assert!(ABOUT_HTML.contains(&format!("<title>{}</title>", en.tr_now("map-about-heading", &Args::new()))));
    assert!(!ABOUT_HTML.contains("<title data-i18n"), "the shell does not write the title");
}

#[test]
fn the_about_page_has_one_h1_a_skip_link_to_it_and_the_introduction_under_it() {
    assert_eq!(ABOUT_HTML.matches("<h1").count(), 1);
    let h1 = ABOUT_HTML
        .find(r#"<h1 id="about-heading" class="about-heading" tabindex="-1" data-i18n="map-about-heading">About CityLoom</h1>"#)
        .expect("the heading");
    let skip = ABOUT_HTML.find(r##"<a class="skip-link" href="#about-heading" data-i18n="map-about-skip">"##).expect("a skip link to the heading");
    assert!(skip < ABOUT_HTML.find("<header").unwrap(), "the skip link is the first stop, before the bar");
    assert!(h1 < ABOUT_HTML.find(r#"data-i18n="map-home-heading""#).unwrap(), "the introduction is under the heading");
    assert!(ABOUT_HTML.contains(r#"<main class="hero" aria-labelledby="about-heading">"#));
}

#[test]
fn the_about_page_sends_to_the_projects_and_never_to_a_map_it_has_no_project_for() {
    assert!(ABOUT_HTML.contains(r#"<a class="btn btn--outline" href="index.html" data-i18n="map-about-open-projects">Open your projects</a>"#));
    assert!(!ABOUT_HTML.contains(r#"href="map.html"#), "no project is open on this page, so no map");
    let (en, fr) = (cityloom_util_text_model::word_testing::i18n_for(Locale::En), cityloom_util_text_model::word_testing::i18n_for(Locale::FrCa));
    assert_eq!(fr.tr_now("map-about-open-projects", &Args::new()), "Ouvrir vos projets");
    assert_eq!(fr.tr_now("map-about-heading", &Args::new()), "À propos de CityLoom");
    assert_eq!(en.tr_now("map-about-skip", &Args::new()), "Skip to the introduction");
    assert_eq!(fr.tr_now("map-about-skip", &Args::new()), "Aller à la présentation");
}

#[test]
fn the_openstreetmap_credit_stays_a_link_and_reads_naturally_in_both_languages() {
    assert!(ABOUT_HTML.contains(r#"<a href="https://www.openstreetmap.org/copyright" data-i18n="map-home-osm-contributors">"#));
    let credit = |i18n: &I18n| ["map-home-streets-by", "map-home-osm-contributors"].map(|k| i18n.tr_now(k, &Args::new())).join(" ");
    assert_eq!(credit(&cityloom_util_text_model::word_testing::i18n_for(Locale::En)), "Streets © OpenStreetMap contributors");
    assert_eq!(credit(&cityloom_util_text_model::word_testing::i18n_for(Locale::FrCa)), "Rues © les contributeurs d’OpenStreetMap");
}

#[test]
fn the_map_details_have_no_tabs_their_levels_are_reached_from_the_city() {
    assert!(!MAP_HTML.contains(r#"role="tab""#) && !MAP_HTML.contains(r#"role="tablist""#), "levels, not tabs");
    for gone in ["t-checks", "t-changes", "t-checks-panel", "t-changes-panel"] {
        assert!(!MAP_HTML.contains(&format!(r#"id="{gone}""#)), "{gone}");
    }
    for gone in ["provenance", "source-slot", "source-lead", "h-source", "prov-"] {
        assert!(!MAP_HTML.contains(gone), "{gone} is still on the map page");
    }
}

#[test]
fn map_html_has_one_h1_the_city_map() {
    let html = include_str!("../../../../../../web/map.html");
    assert_eq!(html.matches("<h1").count(), 1);
    assert!(html.contains(r#"<h1 id="h-drawing" class="sr-only" data-i18n="map-city-map">City map</h1>"#));
}

// ---- the area rules ------------------------------------------------------------------------

use crate::map::view::areas_view::Areas;
use crate::restriction::fixtures::{bent_midpoint, bent_store, square};
use crate::restriction::model::Rule;
use crate::restriction::store::RestrictionStore;
use cityloom_util_ports_model::ports::{FakeMapper, MapEvent, Ports};
use cityloom_util_text_model::word_testing::button_tag;

/// Bendville's map, its tiles answered, with the areas kept in storage first, round its street's midpoint.
fn ready_areas_vm(locale: Locale, areas: &[(&str, Rule)]) -> Rc<MapVm> {
    ready_areas_vm_off(locale, areas, 0.0)
}

/// The same, the areas `east` degrees east of the street's midpoint.
fn ready_areas_vm_off(locale: Locale, areas: &[(&str, Rule)], east: f64) -> Rc<MapVm> {
    let (ports, _, storage) = test_ports();
    let store = bent_store(storage.clone());
    let (_, mid) = bent_midpoint(&store);
    for (name, rule) in areas {
        RestrictionStore::new(storage.clone()).add(name, *rule, square([mid[0] + east, mid[1]], 0.0005)).unwrap();
    }
    let mapper = Rc::new(FakeMapper::default());
    let vm = MapVm::new(Ports { mapper: mapper.clone(), ..ports }, cityloom_util_text_model::word_testing::i18n_for(locale));
    vm.attach();
    mapper.say(MapEvent::Ready);
    vm
}

fn areas_html(vm: &Rc<MapVm>) -> String {
    map_html(|| view! { <Areas vm=vm.clone()/> })
}

/// Bendville's map of project `p1`, its tiles answered, with one area kept first round its street's midpoint, on a page
/// that shows the project read-only.
fn read_only_areas_vm() -> Rc<MapVm> {
    use cityloom_util_ports_model::ports::Storage;
    let (ports, _, storage) = test_ports();
    let own: Rc<dyn Storage> = Rc::new(cityloom_util_ports_model::scoped::ScopedStorage::new(storage.clone(), "p1"));
    let store = bent_store(own.clone());
    let (_, mid) = bent_midpoint(&store);
    RestrictionStore::new(own).add("Car zone", Rule::CarFree, square([mid[0], mid[1]], 0.0005)).unwrap();
    let view: Rc<dyn Storage> = Rc::new(cityloom_util_ports_model::scoped::ScopedStorage::new(storage, "p1").only_to_read());
    let mapper = Rc::new(FakeMapper::default());
    let vm = MapVm::new(Ports { storage: view, mapper: mapper.clone(), ..ports }, cityloom_util_text_model::word_testing::i18n_for(Locale::En));
    vm.attach();
    mapper.say(MapEvent::Ready);
    vm
}

#[test]
fn shown_read_only_no_area_can_be_declared_and_the_selected_one_s_form_is_disabled_and_its_streets_still_open() {
    let vm = read_only_areas_vm();
    let h = areas_html(&vm);
    assert!(!h.contains("declare-area"), "{h}");
    assert!(h.contains("Car zone"), "the areas are listed: {h}");
    vm.areas().select(Some("r1"));
    let h = areas_html(&vm);
    assert!(h.contains("<fieldset disabled class=\"read-only-controls\""), "{h}");
    let form = &h[h.find("read-only-controls").unwrap()..h.find("</fieldset>").unwrap()];
    for id in ["area-name", "area-rule", "area-redraw", "area-delete"] {
        assert!(form.contains(&format!("id=\"{id}\"")), "{id} is in the disabled form: {form}");
    }
    assert!(h.contains("href=\"street.html?street=1&amp;project=p1&amp;view=1\"") || h.contains("href=\"street.html?street=1&project=p1&view=1\""), "{h}");
}

/// Draws a triangle and closes it: the outline then waits for its rule and name.
fn close_a_triangle(vm: &MapVm) {
    assert!(vm.areas().start());
    for p in [[-73.6, 45.5], [-73.59, 45.5], [-73.59, 45.51]] {
        assert!(vm.areas().add_at(p));
    }
    assert!(vm.areas().close());
}

#[test]
fn the_tab_with_no_area_says_how_to_begin_and_offers_to_declare_one() {
    let vm = ready_areas_vm(Locale::En, &[]);
    let h = areas_html(&vm);
    assert!(h.contains("No area rules yet. Declare one to check the streets inside it."), "{h}");
    assert!(h.contains("id=\"declare-area\"") && h.contains("Declare an area"), "{h}");
    assert!(!button_tag(&h, "declare-area").contains("disabled"));
    assert_eq!(count(&h, "<li"), 0);
}

#[test]
fn declaring_is_disabled_until_there_is_a_map() {
    let (vm, _) = map_vm(); // the sample city: its tiles never answer here
    assert!(button_tag(&areas_html(&vm), "declare-area").contains("disabled"));
}

#[test]
fn each_area_is_a_row_with_its_rule_and_streets_and_the_selected_one_opens_its_details() {
    let vm = ready_areas_vm(Locale::En, &[("Car zone", Rule::CarFree)]);
    let h = areas_html(&vm);
    assert!(h.contains("Car zone") && h.contains("Car-free · One street inside; one conflicts with the rule."), "{h}");
    assert!(h.contains("aria-expanded=\"false\"") && !h.contains("aria-controls") && !h.contains("id=\"area-delete\""), "{h}");
    vm.areas().select(Some("r1"));
    let h = areas_html(&vm);
    assert!(h.contains("aria-expanded=\"true\"") && h.contains("aria-controls=\"area-details-r1\"") && h.contains("id=\"area-details-r1\""), "{h}");
    assert!(!h.contains("aria-pressed"), "{h}");
    for id in ["area-name", "area-rule", "area-redraw", "area-delete"] {
        assert!(h.contains(&format!("id=\"{id}\"")), "{id}");
    }
    assert!(h.contains("Streets inside") && h.contains("href=\"street.html?street=1\"") && h.contains("It has 2 driving lanes."), "{h}");
    assert!(!h.contains("id=\"area-speed\""), "no speed for a car-free area");
    assert!(vm.areas().set_rule("r1", Rule::SpeedLimit { kmh: 30 }));
    assert!(areas_html(&vm).contains("id=\"area-speed\""));
}

#[test]
fn while_drawing_the_tab_says_how_and_counts_the_corners_and_finish_needs_three() {
    let vm = ready_areas_vm(Locale::En, &[]);
    vm.areas().start();
    vm.areas().add_at([-73.6, 45.5]);
    let h = areas_html(&vm);
    assert!(h.contains("Click the map to place each corner") && h.contains("1 corner"), "{h}");
    assert!(button_tag(&h, "area-finish").contains("disabled"));
    vm.areas().add_at([-73.59, 45.5]);
    vm.areas().add_at([-73.59, 45.51]);
    assert!(!button_tag(&areas_html(&vm), "area-finish").contains("disabled"));
}

#[test]
fn a_closed_outline_asks_for_its_rule_and_name() {
    let vm = ready_areas_vm(Locale::En, &[]);
    close_a_triangle(&vm);
    let h = areas_html(&vm);
    assert!(
        h.contains("id=\"area-rule\"") && h.contains("id=\"area-name\"") && h.contains("id=\"area-save\"") && h.contains("placeholder=\"Car-free\""),
        "{h}"
    );
    assert_eq!(count(&h, "<option"), 4, "the four rules");
}

#[test]
fn a_closed_outline_promises_no_key_on_the_map_only_its_cancel_button() {
    // The map gives a closed outline no key (its rule and name are typed in the form), so Escape cannot cancel it.
    for locale in [Locale::En, Locale::FrCa] {
        let vm = ready_areas_vm(locale, &[]);
        close_a_triangle(&vm);
        let h = areas_html(&vm);
        for key in ["Escape", "Échap", "Enter", "Entrée"] {
            assert!(!h.contains(key), "{key} in {h}");
        }
        assert!(h.contains("id=\"area-cancel\""), "{h}");
    }
}

#[test]
fn while_an_area_is_redrawn_it_cannot_be_deleted() {
    let vm = ready_areas_vm(Locale::En, &[("Car zone", Rule::CarFree)]);
    vm.areas().select(Some("r1"));
    assert!(vm.areas().start_redraw("r1"));
    let h = areas_html(&vm);
    assert!(!h.contains("id=\"area-delete\"") && !h.contains("id=\"declare-area\""), "{h}");
    assert!(h.contains("id=\"area-finish\"") && h.contains("id=\"area-cancel\""), "{h}");
}

#[test]
fn a_deleted_area_offers_undo() {
    let vm = ready_areas_vm(Locale::En, &[("Car zone", Rule::CarFree)]);
    vm.areas().delete("r1");
    let h = areas_html(&vm);
    assert!(h.contains("“Car zone” deleted.") && h.contains("id=\"area-undo\""), "{h}");
}

#[test]
fn the_tab_speaks_french_with_no_english_left() {
    let vm = ready_areas_vm(Locale::FrCa, &[("Zone A", Rule::CarFree)]);
    vm.areas().select(Some("r1"));
    let h = areas_html(&vm);
    assert!(
        h.contains("Zone sans voitures") && h.contains("Supprimer") && h.contains("Rues à l’intérieur") && h.contains("Elle a 2 voies de circulation."),
        "{h}"
    );
    for english in ["Delete", "Redraw", "Streets inside", "Car-free", "driving lanes", "Declare an area"] {
        assert!(!h.contains(english), "{english} in {h}");
    }
}

#[test]
fn the_drawing_and_the_naming_speak_french_with_no_english_left() {
    let vm = ready_areas_vm(Locale::FrCa, &[]);
    vm.areas().start();
    vm.areas().add_at([-73.6, 45.5]);
    let h = areas_html(&vm);
    assert!(h.contains("Cliquez sur la carte") && h.contains("1 coin") && h.contains("Terminer") && h.contains("Annuler"), "{h}");
    vm.areas().add_at([-73.59, 45.5]);
    vm.areas().add_at([-73.59, 45.51]);
    vm.areas().close();
    let h = areas_html(&vm);
    assert!(h.contains("Choisissez la règle") && h.contains("Enregistrer") && h.contains("placeholder=\"Zone sans voitures\""), "{h}");
    for english in ["Click", "Finish", "Cancel", "Save", "Name", "Rule", "Car-free", "Speed limit"] {
        assert!(!h.contains(&format!(">{english}")) && !h.contains(&format!("\"{english}")), "{english} in {h}");
    }
}

#[test]
fn the_area_rules_are_a_level_of_the_details_and_the_map_has_no_left_panel() {
    assert!(!MAP_HTML.contains("id=\"t-areas\"") && !MAP_HTML.contains("id=\"p-areas\""));
    for gone in ["areas-panel", "inspector-toggle", "panel left", "cityloom-inspector", "edge-tab left"] {
        assert!(!MAP_HTML.contains(gone), "{gone}");
    }
    assert!(MAP_HTML.contains(r#"<body class="map-page">"#), "the map's stylesheet gives no room to a left panel");
    let notes = &MAP_HTML[MAP_HTML.find(r#"id="notes""#).unwrap()..];
    let notes = &notes[..notes.find("</aside>").unwrap()];
    let level = &notes[notes.find(r#"id="map-areas""#).expect("the area rules' level")..];
    assert!(level[..level.find('>').unwrap()].contains("hidden"), "shown only when chosen");
    assert!(level.find(r#"id="h-areas""#).unwrap() < level.find(r#"id="areas-slot""#).unwrap());
    let city = &notes[notes.find(r#"id="map-city""#).unwrap()..];
    assert!(city.contains(r#"id="map-areas-row-slot""#), "the city leads to them");
}

#[test]
fn the_keyboard_help_lists_the_key_for_the_notes_and_none_for_a_left_panel() {
    // The map takes no Tab or Enter for the places (Tab leaves it): they are opened from the search, which is what
    // the help says.
    assert!(!MAP_HTML.contains("map-key-next") && !MAP_HTML.contains("next place"));
    assert!(MAP_HTML.contains(r#"<kbd>↓</kbd> <kbd data-i18n="ui-key-enter">Enter</kbd> <span data-i18n="map-key-open">open a place found</span>"#));
    assert!(!MAP_HTML.contains("<kbd>[</kbd>") && !MAP_HTML.contains("map-key-areas"), "no left panel to open");
    assert!(MAP_HTML.contains(r#"<kbd>]</kbd> <span data-i18n="map-key-panels">notes</span>"#));
}

#[test]
fn an_area_with_no_street_inside_shows_no_streets_heading() {
    let vm = ready_areas_vm_off(Locale::En, &[("Far", Rule::CarFree)], 0.05);
    vm.areas().select(Some("r1"));
    let h = areas_html(&vm);
    assert!(h.contains("No loaded street is inside.") && h.contains("id=\"area-delete\""), "{h}");
    assert!(!h.contains("Streets inside") && count(&h, "<ul") == 2, "the areas, and the rule's sources: {h}");
}

#[test]
fn the_details_and_the_naming_form_ask_for_the_rule_then_the_name() {
    let vm = ready_areas_vm(Locale::En, &[("Car zone", Rule::CarFree)]);
    vm.areas().select(Some("r1"));
    let h = areas_html(&vm);
    assert!(h.find("id=\"area-rule\"").unwrap() < h.find("id=\"area-name\"").unwrap(), "details: {h}");
    vm.areas().select(None);
    close_a_triangle(&vm);
    let h = areas_html(&vm);
    assert!(h.find("id=\"area-rule\"").unwrap() < h.find("id=\"area-name\"").unwrap(), "naming: {h}");
}

#[test]
fn a_name_that_looks_like_markup_is_shown_as_text() {
    let name = r#"<img src=x onerror=alert(1)> & "Zone""#;
    let vm = ready_areas_vm(Locale::En, &[(name, Rule::CarFree)]);
    vm.areas().select(Some("r1"));
    let h = areas_html(&vm);
    assert!(!h.contains("<img"), "{h}");
    assert!(h.contains("&lt;img src=x onerror=alert(1)&gt; &amp; "), "the row: {h}");
}

#[test]
fn the_details_are_opened_through_the_shell_s_own_toggle_only_where_they_are_closed() {
    use crate::map::view::details::reveal_clicks;
    assert_eq!(reveal_clicks(Some("true")), Vec::<&str>::new());
    assert_eq!(reveal_clicks(Some("false")), ["notes-toggle"]);
    assert_eq!(reveal_clicks(None), Vec::<&str>::new(), "no toggle on the page: nothing to press");
}

/// The About page is built before the area's roads are read, so that its words do not wait for them.
#[test]
fn a_city_whose_roads_arrive_after_the_page_was_made_is_drawn_and_fitted_on_reopening() {
    use cityloom_streetsmodel::{
        Control, Direction, Edge, Junction, Lane, LaneKind, Network, NodeId, NodeRef, Point, Provenance, Road, RoadId, RoadType, WayRef, Zone,
    };
    let (ports, _, storage) = cityloom_util_ports_model::ports::test_ports();
    let vm = MapVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En));
    assert!(vm.view().edges.is_empty(), "no roads are kept yet");
    let node = |id, x_m| Junction {
        id: NodeId(id),
        provenance: Provenance::of_nodes([NodeRef::new(id as i64)]),
        position: Point::new(x_m, 0.0),
        junction: false,
        control: Control::None,
    };
    let lane = |way| Lane {
        tracks: Vec::new(),
        ways: Vec::new(),
        kind: LaneKind::Driving,
        direction: way,
        width_m: 3.0,
        buffer_type: None,
        windows: vec![],
        shape: vec![],
    };
    let network = Network {
        ways: Vec::new(),
        left_hand: false,
        corridors: vec![],
        junctions: vec![node(1, 0.0), node(2, 100.0)],
        roads: vec![Road {
            edge: Edge { id: RoadId(1), from: NodeId(1), to: NodeId(2) },
            provenance: Provenance::of_ways([WayRef::new(7)]),
            against: Vec::new(),
            name: "Only Street".into(),
            road_type: RoadType::Local,
            zones: vec![Zone::whole(vec![lane(Direction::Forward), lane(Direction::Backward)])],
            points: vec![Point::new(0.0, 0.0), Point::new(100.0, 0.0)],
        }],
    };
    assert!(CityStore::current(storage.clone(), crate::project::context::area_of(&*storage)).keep_network_from(&network, None));
    vm.zoom_in();
    vm.reopen();
    assert_eq!(vm.view().edges.len(), 1);
    let camera = vm.camera();
    assert!(!camera.moved, "the page shows the whole city");
    assert_eq!(camera.k, camera.fit_k);
    assert!(camera.world.x1 - camera.world.x0 > 100.0, "the world is the city's, not the empty one: {:?}", camera.world);
}

// ---- the network checks ---------------------------------------------------------------------

use crate::map::view::network_view;

/// Another page takes a crossing off one arm of a junction of the city, and the map reads the city again.
fn take_a_crossing_away(vm: &MapVm, storage: &Rc<MemoryStorage>) {
    let store = CityStore::sample(storage.clone());
    let mut j = store.open().junction_editor(2, 0).unwrap();
    let arm = j.snapshot().arms.iter().find(|a| a.crossing.is_some()).map(|a| a.uid).unwrap();
    assert!(j.set_crossing(arm, false));
    assert!(store.write_junction(2, j.snapshot()));
    vm.reload();
}

/// The level of the network check `id`, as the details show it.
fn check_pane(vm: &Rc<MapVm>, id: &str) -> String {
    vm.show_check(id);
    map_html(|| view! { <network_view::NetworkCheckPane vm=vm.clone()/> })
}

/// Transit facts that are one route along street 10, with a timetable stop on it.
struct OneRoute;

impl crate::map::vm::MapTransit for OneRoute {
    fn notice(&self) -> Option<String> {
        None
    }

    fn routes(&self) -> Rc<Vec<cityloom_transitmodel::routes::RouteRead>> {
        use cityloom_transitmodel::routes::{RouteRead, RouteRun, RouteStop};
        let stop = RouteStop { street: 10, forward: true, at_mm: 1_000, name: "Main / First".into() };
        Rc::new(vec![RouteRead {
            name: "12".into(),
            agency: "STM".into(),
            runs: vec![RouteRun { street: 10, forward: true }],
            stops: vec![stop],
            turns: Vec::new(),
        }])
    }

    fn timetable(&self) -> bool {
        true
    }

    fn street(&self, _: u32) -> Option<MapStreet> {
        None
    }
}

#[test]
fn each_route_s_stops_are_folded_under_its_line() {
    let (vm, _) = map_vm();
    vm.set_transit(Rc::new(OneRoute));
    let h = check_pane(&vm, "route-stops");
    let fold = h.find("<details class=\"fold\"").expect("a fold");
    let summary = fold + h[fold..].find("</summary>").expect("a summary");
    assert!(h[fold..summary].contains("Route 12 (STM): 1 stop"), "{h}");
    assert!(h[summary..].contains("Main / First: no CityLoom stop"), "{h}");
}

#[test]
fn the_buses_goal_marks_the_two_route_checks_where_there_are_routes() {
    let (vm, _) = map_vm();
    vm.set_transit(Rc::new(OneRoute));
    vm.goal().set(Some(cityloom_util_design_model::goal_terms::Goal::Buses));
    let h = map_html(|| view! { <network_view::NetworkChecks vm=vm.clone()/> });
    assert_eq!(count(&h, "goal-mark"), 3, "{h}");
}

#[test]
fn every_network_check_says_it_is_a_placeholder_and_the_name_of_its_summary_is_its_check() {
    let (vm, _) = map_vm();
    let rows = map_html(|| view! { <network_view::NetworkChecks vm=vm.clone()/> });
    assert!(!rows.contains("<details"), "the sources are at each check's own level: {rows}");
    for id in ["cycling", "access", "crossings", "lanes", "transit", "walking"] {
        let h = check_pane(&vm, id);
        assert_eq!(count(&h, "<details class=\"src placeholder\""), 1, "{id}: {h}");
    }
    assert!(check_pane(&vm, "crossings").contains("aria-label=\"Source: placeholder, no source (Crossings)\""));
}

#[test]
fn the_network_checks_are_a_row_each_with_its_count_that_leads_to_the_check() {
    let (vm, _) = map_vm();
    let h = map_html(|| view! { <network_view::NetworkChecks vm=vm.clone()/> });
    assert_eq!(count(&h, "<section"), 0, "a check is not a landmark: {h}");
    assert_eq!(count(&h, "<h3"), 0, "a row, not a heading: {h}");
    assert_eq!(count(&h, "<button"), 6, "{h}");
    assert!(h.contains("<b>Crossings</b><small data-count=\"0\" class=\"fig net-count\">no findings</small>"), "{h}");
    assert!(!h.contains("These look across"), "what the checks are is said at a check's own level: {h}");
    for (id, label) in [
        ("cycling", "Cycling links"),
        ("access", "Pedestrian street access"),
        ("crossings", "Crossings"),
        ("lanes", "Lane counts"),
        ("transit", "Transit corridors"),
        ("walking", "Walking routes"),
    ] {
        assert!(h.contains(&format!("id=\"net-go-{id}\"")) && h.contains(&format!("data-rule=\"{id}\"")) && h.contains(label), "{id}: {h}");
        let pane = check_pane(&vm, id);
        assert!(pane.contains(&format!("<h2 id=\"net-h-{id}\" class=\"insp-name\">{label}</h2>")), "{id}: {pane}");
        assert!(pane.contains("no findings") && pane.contains("These look across the whole network"), "{pane}");
        assert_eq!(count(&pane, "<li"), 0, "{pane}");
    }
    assert_eq!(count(&h, "no findings"), 6);
    let lead = map_html(|| view! { <network_view::NetworkLead vm=vm.clone()/> });
    assert!(lead.contains("found nothing"), "{lead}");
}

#[test]
fn a_finding_says_why_and_links_the_street_and_the_junction() {
    let (vm, storage) = map_vm();
    take_a_crossing_away(&vm, &storage);
    let rows = map_html(|| view! { <network_view::NetworkChecks vm=vm.clone()/> });
    assert!(rows.contains("data-count=\"1\" class=\"fig net-count\">1 finding</small>") && !rows.contains("has no pedestrian crossing"), "{rows}");
    let h = check_pane(&vm, "crossings");
    assert_eq!(count(&h, "<li data-severity"), 1, "{h}");
    assert!(h.contains("1 finding") && h.contains("has no pedestrian crossing") && h.contains("Problem"), "{h}");
    // a place it names is shown in the details, as a press on the map shows it
    assert!(h.contains("data-hot=\"s-") && h.contains("data-hot=\"j-2\"") && !h.contains("href="), "{h}");
    assert_eq!(count(&h, "<button type=\"button\" data-hot="), 2, "the places are buttons: {h}");
    assert!(h.contains("data-severity=\"problem\"") && h.contains("class=\"bad\"") && h.contains("data-rule=\"crossings\""), "{h}");
    // the places are a list of their own, so a screen reader says how many there are
    assert!(h.contains("<ul class=\"net-links\"") && count(&h, "<ul class=\"net-links\"") == 1, "{h}");
    assert_eq!(count(&h, "class=\"net-link\""), 2, "{h}");
    let lead = map_html(|| view! { <network_view::NetworkLead vm=vm.clone()/> });
    assert!(lead.contains("found 1 finding"), "{lead}");
}

#[test]
fn the_network_checks_are_worded_in_french() {
    let (vm, storage) = map_vm_in(Locale::FrCa);
    take_a_crossing_away(&vm, &storage);
    let h = check_pane(&vm, "crossings");
    assert!(h.contains("Passages pour piétons") && h.contains("1 constat") && h.contains("passage pour piétons") && h.contains("Problème"), "{h}");
}

mod selection {
    use super::*;
    #[test]
    fn the_selected_streets_panel_says_none_are_selected_and_how_to_select() {
        let (vm, _) = map_vm();
        let h = map_html(|| view! { <crate::map::view::selection_view::SelectedStreets vm=vm.clone()/> });
        assert!(h.contains("No streets selected. Shift-click a street on the map, or press Shift+Enter on a search result."), "{h}");
        assert!(!h.contains("<button"), "nothing to remove or clear: {h}");
    }

    #[test]
    fn the_selected_streets_panel_lists_each_street_with_a_button_to_remove_it_and_one_to_clear() {
        let (vm, _) = map_vm();
        vm.toggle_selected(Some("s-1"));
        vm.toggle_selected(Some("s-2"));
        let h = map_html(|| view! { <crate::map::view::selection_view::SelectedStreets vm=vm.clone()/> });
        assert!(h.contains("2 streets selected."), "{h}");
        assert_eq!(count(&h, "<li"), 2, "{h}");
        assert!(h.contains(&format!("aria-label=\"Remove {}\"", vm.street_label(1))), "{h}");
        assert!(h.contains(&format!(">{}</span>", vm.street_label(2))), "{h}");
        assert!(h.contains("Clear the selection"), "{h}");
        vm.deselect(1);
        let h = map_html(|| view! { <crate::map::view::selection_view::SelectedStreets vm=vm.clone()/> });
        assert!(h.contains("1 street selected.") && count(&h, "<li") == 1, "{h}");
    }

    #[test]
    fn shown_read_only_the_selected_streets_can_be_listed_and_cleared_but_no_change_is_offered() {
        use cityloom_util_ports_model::ports::Storage;
        let (ports, _, storage) = test_ports();
        let view: Rc<dyn Storage> = Rc::new(cityloom_util_ports_model::scoped::ScopedStorage::new(storage, "p1").only_to_read());
        let vm =
            MapVm::on_sample(cityloom_util_ports_model::ports::Ports { storage: view, ..ports }, cityloom_util_text_model::word_testing::i18n_for(Locale::En));
        vm.toggle_selected(Some("s-1"));
        let h = map_html(|| view! { <crate::map::view::selection_view::SelectedStreets vm=vm.clone()/> });
        assert!(h.contains("1 street selected.") && h.contains("Clear the selection"), "{h}");
        assert!(!h.contains("corridor-op") && !h.contains("corridor-review"), "{h}");
        let (vm, _) = map_vm();
        vm.toggle_selected(Some("s-1"));
        let h = map_html(|| view! { <crate::map::view::selection_view::SelectedStreets vm=vm.clone()/> });
        assert!(h.contains("corridor-review"), "a map that can be changed offers the change: {h}");
    }

    #[test]
    fn the_selected_streets_panel_follows_the_language() {
        let (vm, _) = map_vm_in(Locale::FrCa);
        vm.toggle_selected(Some("s-1"));
        let h = map_html(|| view! { <crate::map::view::selection_view::SelectedStreets vm=vm.clone()/> });
        assert!(h.contains("1 rue sélectionnée.") && h.contains("Effacer la sélection") && h.contains("aria-label=\"Retirer "), "{h}");
    }

    fn panel(vm: &Rc<MapVm>) -> String {
        map_html(|| view! { <crate::map::view::selection_view::SelectedStreets vm=vm.clone()/> })
    }

    #[test]
    fn the_change_group_is_offered_only_when_streets_are_selected_and_lists_the_operations() {
        let (vm, _) = map_vm();
        assert!(!panel(&vm).contains("corridor-op"), "no selection, no change to ask for");
        vm.toggle_selected(Some("s-1"));
        let h = panel(&vm);
        assert!(h.contains("Change the selected streets") && h.contains("id=\"corridor-op\""), "{h}");
        assert!(h.contains(">Neighbourhood greenway<") && h.contains(">Make pedestrian<") && h.contains(">Bus corridor<"), "{h}");
        assert!(h.contains("Review the change") && !h.contains("Cancel"), "{h}");
    }

    #[test]
    fn a_review_lists_each_street_with_what_it_can_take_and_offers_to_make_the_change_on_those_that_can() {
        let (vm, _) = map_vm();
        vm.toggle_selected(Some("s-1"));
        vm.toggle_selected(Some("s-23"));
        vm.set_corridor_op("greenway");
        vm.review_corridor();
        let h = panel(&vm);
        assert!(h.contains("aria-label=\"Review of the change, street by street\""), "{h}");
        assert_eq!(count(&h, "corridor-row"), count(&h, "class=\"corridor-row"), "{h}");
        assert!(h.contains("Can be changed.") && h.contains("freeway"), "{h}");
        assert!(h.contains("Change 1 street") && h.contains("Cancel"), "{h}");
        assert!(!h.contains("Review the change"), "{h}");
    }

    #[test]
    fn nothing_can_be_made_when_no_street_can_take_the_change_and_a_report_follows_the_change() {
        let (vm, _) = map_vm();
        vm.toggle_selected(Some("s-23"));
        vm.set_corridor_op("greenway");
        vm.review_corridor();
        let h = panel(&vm);
        assert!(h.contains("Change 0 streets") && h.contains("disabled"), "{h}");
        vm.cancel_corridor();
        vm.toggle_selected(Some("s-23"));
        vm.toggle_selected(Some("s-1"));
        vm.set_corridor_op("pedestrian");
        vm.review_corridor();
        vm.apply_corridor();
        let h = panel(&vm);
        assert!(h.contains("aria-label=\"What was changed, street by street\"") && h.contains("Changed.") && h.contains(">Close<"), "{h}");
    }

    #[test]
    fn the_change_group_speaks_french() {
        let (vm, _) = map_vm_in(Locale::FrCa);
        vm.toggle_selected(Some("s-1"));
        vm.review_corridor();
        let h = panel(&vm);
        assert!(h.contains("Modifier les rues sélectionnées") && h.contains("Changement à apporter"), "{h}");
        assert!(h.contains(">Voie verte de quartier<") && h.contains(">Rendre piétonne<"), "{h}");
        assert!(h.contains("Annuler"), "{h}");
    }
}

mod corridor_undo {
    use super::*;

    fn panel(vm: &Rc<MapVm>) -> String {
        map_html(|| view! { <crate::map::view::selection_view::SelectedStreets vm=vm.clone()/> })
    }

    #[test]
    fn the_undo_button_is_there_only_after_a_change_and_stays_when_the_selection_is_cleared() {
        let (vm, _) = map_vm();
        vm.toggle_selected(Some("s-1"));
        assert!(!panel(&vm).contains("corridor-undo"));
        vm.set_corridor_op("pedestrian");
        vm.review_corridor();
        vm.apply_corridor();
        assert!(panel(&vm).contains("id=\"corridor-undo\"") && panel(&vm).contains("Undo: Make pedestrian on 1 street"), "{}", panel(&vm));
        vm.clear_selection();
        assert!(panel(&vm).contains("Undo: Make pedestrian on 1 street"), "{}", panel(&vm));
        vm.undo_corridor();
        assert!(!panel(&vm).contains("corridor-undo"));
    }

    #[test]
    fn the_undo_button_speaks_french() {
        let (vm, _) = map_vm_in(Locale::FrCa);
        vm.toggle_selected(Some("s-1"));
        vm.set_corridor_op("pedestrian");
        vm.review_corridor();
        vm.apply_corridor();
        assert!(panel(&vm).contains("Annuler\u{a0}: Rendre piétonne sur 1 rue"), "{}", panel(&vm));
    }
}

mod corridor_words {
    use super::*;

    /// French counts 0 as one, so a message must say the number, not a literal "1".
    #[test]
    fn the_french_review_and_apply_say_zero_when_nothing_can_be_changed() {
        let (vm, _) = map_vm_in(Locale::FrCa);
        vm.toggle_selected(Some("s-23"));
        vm.set_corridor_op("greenway");
        vm.review_corridor();
        let h = map_html(|| view! { <crate::map::view::selection_view::SelectedStreets vm=vm.clone()/> });
        assert!(h.contains("Modifier 0 rue"), "{h}");
        let said = vm.i18n().tr_now("corridor-review", &Args::new().str("name", "X").num("ready", 0).num("refused", 1));
        assert!(said.contains("0 rue peut être modifiée"), "{said}");
    }
}

mod goals {
    use super::*;
    use crate::map::model::corridor::Op;
    use cityloom_util_design_model::goal_terms::Goal;

    fn guide(vm: &Rc<MapVm>) -> String {
        map_html(|| view! { <crate::map::view::goal_view::GoalGuide vm=vm.clone()/> })
    }

    #[test]
    fn every_network_check_a_goal_names_is_one_of_the_maps_and_every_change_is_one_the_panel_offers() {
        let rules: Vec<_> = cityloom_map_plugin::network::Check::ALL.iter().map(|c| c.id()).collect();
        for g in Goal::ALL {
            for r in g.networks() {
                assert!(rules.contains(r), "{r} of {} is not a network check", g.id());
            }
            for p in g.picks_at(cityloom_util_design_model::goal_terms::Place::Map) {
                assert!(Op::from_id(p.code).is_some(), "{} is not a change of the corridor panel", p.code);
            }
        }
    }

    #[test]
    fn the_guide_offers_the_change_that_fits_only_where_streets_are_selected() {
        let (vm, _) = map_vm();
        vm.goal().set(Some(Goal::SchoolRoute));
        let h = guide(&vm);
        assert!(h.contains("School street") && h.contains("Select streets on the map to review this change"), "{h}");
        assert!(!h.contains("goal-use"));
        vm.toggle_selected(Some("s-1"));
        let h = guide(&vm);
        assert!(h.contains("Review School street") && h.contains("data-op=\"school\""), "{h}");
    }

    #[test]
    fn a_goal_marks_the_network_checks_that_bear_on_it_and_changes_nothing() {
        let (vm, _) = map_vm();
        vm.toggle_selected(Some("s-1"));
        let before = (vm.corridor_op(), matches!(vm.corridor_stage(), crate::map::vm::Stage::Idle), vm.selection().streets());
        let plain = map_html(|| view! { <network_view::NetworkChecks vm=vm.clone()/> });
        assert!(!plain.contains("goal-mark"));
        vm.goal().set(Some(Goal::Buses));
        let h = map_html(|| view! { <network_view::NetworkChecks vm=vm.clone()/> });
        assert_eq!(count(&h, "goal-mark"), 1, "with no route known, only the transit check bears on buses: {h}");
        assert!(h.contains("Bears on your goal"), "{h}");
        vm.goal().set(None);
        let after = (vm.corridor_op(), matches!(vm.corridor_stage(), crate::map::vm::Stage::Idle), vm.selection().streets());
        assert_eq!(before, after, "a goal is a preference: no change picked, reviewed or made");
        assert!(vm.corridor_undo_label().is_none());
    }

    #[test]
    fn a_goal_the_page_does_not_offer_marks_nothing_and_explains_nothing() {
        let (vm, _) = map_vm();
        vm.goal().set(Some(Goal::Buses));
        vm.set_tools(crate::map::model::tools::Tools::without(&["buses"], &[]));
        let rows = map_html(|| view! { <network_view::NetworkChecks vm=vm.clone()/> });
        assert!(!rows.contains("goal-mark"), "{rows}");
        let h = guide(&vm);
        assert!(!h.contains(r#"value="buses""#) && !h.contains("goal-picks"), "{h}");
        assert!(h.contains(r#"<option value="" selected>"#), "{h}");
    }

    #[test]
    fn picking_the_offered_change_only_chooses_it_for_review() {
        let (vm, _) = map_vm();
        vm.toggle_selected(Some("s-1"));
        vm.goal().set(Some(Goal::Buses));
        vm.set_corridor_op("bus-corridor");
        assert_eq!(vm.corridor_op().id(), "bus-corridor");
        assert!(matches!(vm.corridor_stage(), crate::map::vm::Stage::Idle), "nothing is reviewed until the person asks");
        assert!(vm.corridor_undo_label().is_none(), "and nothing is made");
    }

    #[test]
    fn the_guide_speaks_french() {
        let (vm, _) = map_vm_in(Locale::FrCa);
        vm.goal().set(Some(Goal::Buses));
        vm.toggle_selected(Some("s-1"));
        let h = guide(&vm);
        assert!(h.contains("Prioriser les autobus") && h.contains("Examiner"), "{h}");
    }
}

// ---- the details one level at a time: the city, a place pressed ------------------------

#[test]
fn the_details_are_under_a_path_from_the_city_to_the_place_pressed() {
    let (vm, _) = map_vm();
    let h = map_html(|| view! { <crate::map::view::details::MapPath vm=vm.clone()/> });
    assert!(h.contains(r#"<nav aria-label="What the details are of""#), "{h}");
    assert!(h.contains(r#"aria-current="location""#) && h.contains(">City<") && !h.contains("<button"), "the city alone: {h}");
    let row = vm.street_rows().into_iter().next().unwrap();
    vm.pick(Some(&row.hot));
    let h = map_html(|| view! { <crate::map::view::details::MapPath vm=vm.clone()/> });
    assert!(h.contains(r#"id="map-path-city""#) && h.contains(">City</button>"), "the city is a step back: {h}");
    assert!(h.contains(&format!(">{}</span>", vm.say(&row.name))), "{h}");
    // the current step is drawn as the street and junction pages draw theirs
    assert!(h.contains(r#"class="path-here""#), "{h}");
}

#[test]
fn a_street_pressed_shows_its_name_what_it_is_its_checks_and_how_to_open_or_select_it() {
    let (vm, _) = map_vm();
    let row = vm.street_rows().into_iter().next().unwrap();
    vm.pick(Some(&row.hot));
    let h = map_html(|| view! { <crate::map::view::details::PlacePane vm=vm.clone()/> });
    assert!(h.contains(&format!(r#"<h2 class="insp-name">{}</h2>"#, vm.say(&row.name))), "{h}");
    assert!(h.contains(&vm.say(&row.sub)), "{h}");
    assert!(h.contains(&format!(r#"href="{}""#, row.href)) && h.contains(">Open in the street editor<"), "{h}");
    assert!(h.contains(r#"id="map-place-select""#) && h.contains(">Add to the selection<"), "{h}");
    assert!(h.contains("Every check passes.") || h.contains("Checks that fail"), "{h}");
    let junction = vm.junction_rows().into_iter().next().unwrap();
    vm.pick(Some(&junction.hot));
    let h = map_html(|| view! { <crate::map::view::details::PlacePane vm=vm.clone()/> });
    assert!(h.contains(">Open in the junction editor<") && !h.contains("map-place-select"), "a junction is not selected: {h}");
}

#[test]
fn the_place_level_lists_a_streets_pieces_and_widths_and_a_junction_has_none() {
    let (vm, storage) = map_vm();
    let row = vm.street_rows().into_iter().next().unwrap();
    vm.pick(Some(&row.hot));
    let h = map_html(|| view! { <crate::map::view::details::PlacePane vm=vm.clone()/> });
    assert!(h.contains(r#"<h3 id="map-place-pieces" class="note-h">Pieces, left to right</h3>"#), "{h}");
    let lists = vm.picked_pieces();
    assert_eq!((lists.len(), count(&h, r#"<ul class="map-place-pieces">"#)), (1, 1), "{h}");
    assert!(!lists[0].items.is_empty() && !h.contains("<h4"), "one stretch has no heading: {h}");
    let items: String = lists[0].items.iter().map(|i| format!("<li>{i}</li>")).collect();
    assert!(h.contains(&items), "{items}: {h}");
    let at = |needle: &str| h.find(needle).unwrap_or_else(|| panic!("{needle}: {h}"));
    assert!(at("Every check passes.") < at("map-place-pieces") && at("map-place-pieces") < at("map-place-actions"), "{h}");

    // several stretches: each its own heading over its own list
    let store = CityStore::sample(storage.clone());
    let city = store.open();
    let uid: u32 = row.hot[2..].parse().unwrap();
    let length = city.view(0).edges.iter().find(|e| e.uid == uid).unwrap().length_mm;
    assert!(store.write_street(uid, crate::street::model::zoned(city.street_editor(uid, 0).unwrap().snapshot(), &[0, length / 2], length)));
    vm.reload();
    let h = map_html(|| view! { <crate::map::view::details::PlacePane vm=vm.clone()/> });
    let lists = vm.picked_pieces();
    assert_eq!((lists.len(), count(&h, "<h4"), count(&h, r#"<ul class="map-place-pieces">"#)), (2, 2, 2), "{h}");
    for list in &lists {
        assert!(h.contains(&format!(">{}</h4>", list.heading.as_deref().unwrap())), "{h}");
    }

    let junction = vm.junction_rows().into_iter().next().unwrap();
    vm.pick(Some(&junction.hot));
    let h = map_html(|| view! { <crate::map::view::details::PlacePane vm=vm.clone()/> });
    assert!(!h.contains("map-place-pieces") && !h.contains("Pieces"), "{h}");
}

#[test]
fn the_place_level_lists_a_streets_calming_after_its_pieces_and_a_street_without_any_has_no_list() {
    use crate::street::model::CalmingKind;
    let (vm, storage) = map_vm();
    let row = vm.street_rows().into_iter().next().unwrap();
    vm.pick(Some(&row.hot));
    let h = map_html(|| view! { <crate::map::view::details::PlacePane vm=vm.clone()/> });
    assert!(!h.contains("map-place-calming") && !h.contains("Traffic calming"), "none yet: {h}");

    // a street that takes a raised table and a chicane
    let store = CityStore::sample(storage.clone());
    let city = store.open();
    let uid = city
        .view(0)
        .edges
        .iter()
        .map(|e| e.uid)
        .find(|&uid| {
            let mut editor = city.street_editor(uid, 0).unwrap();
            editor.add_calming(CalmingKind::Table, 5_000, 7_000).is_ok()
                && editor.add_calming(CalmingKind::Chicane, 15_000, 24_000).is_ok()
                && store.write_street(uid, editor.snapshot())
        })
        .expect("a street that takes a table and a chicane");
    vm.reload();
    vm.pick(Some(&format!("s-{uid}")));
    let h = map_html(|| view! { <crate::map::view::details::PlacePane vm=vm.clone()/> });
    assert!(h.contains(r#"<h3 id="map-place-calming" class="note-h">Traffic calming</h3>"#), "{h}");
    let items: String = vm.picked_calming().iter().map(|i| format!("<li>{i}</li>")).collect();
    assert_eq!(vm.picked_calming().len(), 2);
    assert!(h.contains(&format!(r#"<ul class="map-place-calming">{items}</ul>"#)), "{items}: {h}");
    let at = |needle: &str| h.find(needle).unwrap_or_else(|| panic!("{needle}: {h}"));
    assert!(at("map-place-pieces") < at("map-place-calming") && at("map-place-calming") < at("map-place-actions"), "{h}");
}

#[test]
fn a_street_pressed_that_fails_a_check_lists_each_check_it_fails() {
    let (vm, storage) = map_vm();
    change_a_street(&vm, &storage, 8_000);
    assert!(vm.view().failing > 0, "the edit must break a check");
    let (uid, failing) = vm.view().edges.iter().find(|e| !e.failing.is_empty()).map(|e| (e.uid, e.failing.clone())).expect("a street that fails a check");
    vm.pick(Some(&format!("s-{uid}")));
    let h = map_html(|| view! { <crate::map::view::details::PlacePane vm=vm.clone()/> });
    assert!(h.contains(r#"<h3 class="note-h">Checks that fail</h3>"#), "{h}");
    assert!(h.contains(r#"<ul class="map-place-failing">"#), "{h}");
    let list = h.split_once(r#"<ul class="map-place-failing">"#).and_then(|(_, rest)| rest.split_once("</ul>")).unwrap().0;
    assert_eq!(count(list, "<li"), failing.len(), "one item per check it fails: {h}");
    for s in &failing {
        // the text as server rendering escapes it
        let said = vm.say(s).replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        assert!(h.contains(&format!("<li>{said}</li>")), "{said}: {h}");
    }
    assert!(!h.contains("Every check passes.") && !h.contains("map-place-ok"), "{h}");
}

#[test]
fn a_failing_street_pressed_says_its_failed_checks_in_french() {
    let (vm, storage) = map_vm_in(Locale::FrCa);
    change_a_street(&vm, &storage, 8_000);
    let (uid, failing) = vm.view().edges.iter().find(|e| !e.failing.is_empty()).map(|e| (e.uid, e.failing.clone())).expect("a street that fails a check");
    vm.pick(Some(&format!("s-{uid}")));
    let h = map_html(|| view! { <crate::map::view::details::PlacePane vm=vm.clone()/> });
    assert!(h.contains(r#"<h3 class="note-h">Vérifications en échec</h3>"#), "{h}");
    for s in &failing {
        let said = vm.say(s).replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        assert!(h.contains(&format!("<li>{said}</li>")), "{said}: {h}");
    }
    assert!(!h.contains("Toutes les vérifications réussissent."), "{h}");
}

#[test]
fn the_map_page_has_a_city_level_and_a_place_level_shown_one_at_a_time() {
    let page = include_str!("../../../../../../web/map.html");
    for id in ["map-path-slot", "map-city", "map-place", "map-place-slot"] {
        assert!(page.contains(&format!(r#"id="{id}""#)), "{id}");
    }
    let place = &page[page.find(r#"id="map-place""#).unwrap()..];
    assert!(place[..place.find('>').unwrap()].contains("hidden"), "the place's level is hidden until a place is pressed");
    let city = &page[page.find(r#"id="map-city""#).unwrap()..];
    assert!(city.find(r#"id="checks-lead""#).unwrap() < city.find("</aside>").unwrap(), "the city's status is the city's");
}

#[test]
fn the_area_rules_level_is_under_the_city_and_an_outline_being_drawn_keeps_the_path_there() {
    let vm = ready_areas_vm(Locale::En, &[("Car zone", Rule::CarFree)]);
    vm.show_areas();
    let h = map_html(|| view! { <crate::map::view::details::MapPath vm=vm.clone()/> });
    assert!(h.contains(r#"id="map-path-city""#) && h.contains(">City</button>"), "{h}");
    assert!(h.contains(r#"class="path-here""#) && h.contains(">Area rules</span>"), "{h}");
    vm.areas().start();
    let h = map_html(|| view! { <crate::map::view::details::MapPath vm=vm.clone()/> });
    assert!(!h.contains("<button") && h.contains(">City<") && h.contains(">Area rules</span>"), "Finish or Cancel first: {h}");
    assert!(h.contains(r#"<span class="path-still">City</span>"#), "drawn as no link: {h}");
}

#[test]
fn the_city_has_a_row_to_the_area_rules_that_counts_them_and_the_streets_breaking_them() {
    let vm = ready_areas_vm(Locale::En, &[]);
    let h = map_html(|| view! { <crate::map::view::details::AreasRow vm=vm.clone()/> });
    assert!(h.contains(r#"id="map-go-areas""#) && h.contains(">Area rules<") && h.contains(">None yet<"), "{h}");
    let vm = ready_areas_vm(Locale::En, &[("Car zone", Rule::CarFree)]);
    let breaking = vm.findings().iter().filter(|s| !s.conflicts.is_empty()).count();
    let h = map_html(|| view! { <crate::map::view::details::AreasRow vm=vm.clone()/> });
    let streets = match breaking {
        0 => "every street keeps to its rule".to_string(),
        1 => "one street breaks its rule".to_string(),
        n => format!("{n} streets break their rule"),
    };
    assert!(h.contains(&format!(">One area · {streets}<")), "{h}");
    let vm = ready_areas_vm(Locale::FrCa, &[("Zone", Rule::CarFree)]);
    let h = map_html(|| view! { <crate::map::view::details::AreasRow vm=vm.clone()/> });
    assert!(h.contains(">Règles de zone<") && h.contains(">Une zone · "), "{h}");
}

#[test]
fn a_network_check_is_a_level_under_the_city_named_by_the_path() {
    let (vm, _) = map_vm();
    vm.show_check("walking");
    let h = map_html(|| view! { <crate::map::view::details::MapPath vm=vm.clone()/> });
    assert!(h.contains(r#"id="map-path-city""#) && h.contains(">Walking routes</span>"), "{h}");
    let notes = &MAP_HTML[MAP_HTML.find(r#"id="notes""#).unwrap()..];
    let level = &notes[notes.find(r#"id="map-check""#).expect("the check's level")..];
    assert!(level[..level.find('>').unwrap()].contains("hidden") && level.contains(r#"id="map-check-slot""#));
    let city = &notes[notes.find(r#"id="map-city""#).unwrap()..];
    assert!(city.contains(r#"id="network-slot""#) && !city.contains("net-note"), "the rows are the city's, the note the check's");
}

#[test]
fn the_selected_streets_are_a_level_the_city_leads_to_and_the_path_names() {
    let (vm, _) = map_vm();
    let row = map_html(|| view! { <crate::map::view::details::SelectionRow vm=vm.clone()/> });
    assert!(row.contains(r#"id="map-go-selection""#) && row.contains(">Selected streets<") && row.contains(">None yet<"), "{row}");
    vm.toggle_selected(Some("s-1"));
    let row = map_html(|| view! { <crate::map::view::details::SelectionRow vm=vm.clone()/> });
    assert!(row.contains(">One street<"), "{row}");
    let h = map_html(|| view! { <crate::map::view::details::MapPath vm=vm.clone()/> });
    assert!(h.contains(r#"id="map-path-city""#) && h.contains(">Selected streets</span>"), "{h}");
    let notes = &MAP_HTML[MAP_HTML.find(r#"id="notes""#).unwrap()..];
    let level = &notes[notes.find(r#"id="map-selection""#).expect("the selection's level")..];
    assert!(level[..level.find('>').unwrap()].contains("hidden"));
    assert!(level.find(r#"id="h-selection""#).unwrap() < level.find(r#"id="selection-slot""#).unwrap());
    let city = &notes[notes.find(r#"id="map-city""#).unwrap()..];
    assert!(!city.contains("h-selection") && city.contains(r#"id="map-selection-row-slot""#), "the city has a row to it");
}

#[test]
fn the_city_says_which_standard_its_checks_use() {
    let _restore = crate::standards::model::Restore;
    let (vm, storage) = map_vm();
    let line = || map_html(|| view! { <crate::map::view::ChecksStandard vm=vm.clone()/> });
    assert!(line().contains("The checks use the built-in standards."), "{}", line());
    let profiles = crate::standards::store::StandardsStore::new(storage);
    let id = profiles.create("Plateau").unwrap();
    assert!(profiles.select(Some(&id)).is_ok());
    vm.reload();
    assert!(line().contains("The checks use the standard \"Plateau\"."), "{}", line());
}

#[test]
fn the_city_reads_its_status_its_goal_its_network_then_its_rows_and_what_a_press_does() {
    let notes = &MAP_HTML[MAP_HTML.find(r#"id="notes""#).unwrap()..];
    let city = &notes[notes.find(r#"id="map-city""#).unwrap()..];
    let city = &city[..city.find(r#"id="title-block""#).unwrap()];
    let at = |id: &str| city.find(&format!(r#"id="{id}""#)).unwrap_or_else(|| panic!("{id} in the city's level"));
    let order = [
        "checks-lead",
        "checks-standard",
        "goal-slot",
        "network-slot",
        "map-areas-row-slot",
        "map-selection-row-slot",
        "map-changes-row-slot",
        "map-city-hint",
        "plan-key",
    ];
    for pair in order.windows(2) {
        assert!(at(pair[0]) < at(pair[1]), "{} before {}", pair[0], pair[1]);
    }
    assert!(city.contains(r#"data-i18n="map-city-hint""#));
    // the three rows are a section of their own, named, apart from the network checks
    let work = &city[city.find(r#"aria-labelledby="h-work""#).expect("the rows' section")..];
    let work = &work[..work.find("</section>").unwrap()];
    assert!(work.contains(r#"<h2 id="h-work" class="note-h" data-i18n="map-work-heading">"#), "{work}");
    for slot in ["map-areas-row-slot", "map-selection-row-slot", "map-changes-row-slot"] {
        assert!(work.contains(&format!(r#"id="{slot}""#)), "{slot} in the rows' section");
    }
    let network = &city[city.find(r#"id="network-panel""#).unwrap()..];
    assert!(!network[..network.find("</section>").unwrap()].contains("row-slot"), "not in the network checks");
    assert!(!city.contains(r#"id="changes""#), "the changes are a level of their own");
}

#[test]
fn the_changes_are_a_level_the_city_leads_to_and_the_path_names() {
    let (vm, _) = map_vm();
    let row = map_html(|| view! { <crate::map::view::details::ChangesRow vm=vm.clone()/> });
    assert!(row.contains(r#"id="map-go-changes""#) && row.contains(">Changes<") && row.contains(">None yet<"), "{row}");
    // in French, the changes are « modifications »: their empty row agrees with them
    let (fr, _) = map_vm_in(Locale::FrCa);
    let row = map_html(|| view! { <crate::map::view::details::ChangesRow vm=fr.clone()/> });
    assert!(row.contains(">Modifications<") && row.contains(">Aucune pour l’instant<"), "{row}");
    // what a press does is said for a touch screen too: Add to the selection, not only Shift
    let en = cityloom_util_text_model::word_testing::i18n_for(Locale::En);
    assert!(en.tr_now("map-city-hint", &Args::new()).contains("Add to the selection"));
    let fr_i18n = cityloom_util_text_model::word_testing::i18n_for(Locale::FrCa);
    assert!(fr_i18n.tr_now("map-city-hint", &Args::new()).contains(&fr_i18n.tr_now("map-add-selection", &Args::new())));
    vm.show_changes();
    let h = map_html(|| view! { <crate::map::view::details::MapPath vm=vm.clone()/> });
    assert!(h.contains(r#"id="map-path-city""#) && h.contains(">Changes</span>"), "{h}");
    let notes = &MAP_HTML[MAP_HTML.find(r#"id="notes""#).unwrap()..];
    let level = &notes[notes.find(r#"id="map-changes""#).expect("the changes' level")..];
    assert!(level[..level.find('>').unwrap()].contains("hidden"));
    assert!(level.find(r#"id="h-changes""#).unwrap() < level.find(r#"id="changes""#).unwrap());
}

/// What the map asks of the presentation, as it was asked.
#[derive(Default)]
struct RecordingPanel {
    asked: std::cell::RefCell<Vec<Option<Option<String>>>>,
}

impl crate::map::vm::PresentationPanel for RecordingPanel {
    fn shown(&self) {
        self.asked.borrow_mut().push(None);
    }
    fn add(&self, key: Option<&str>) {
        self.asked.borrow_mut().push(Some(key.map(str::to_string)));
    }
    fn summary(&self) -> String {
        "Two places".to_string()
    }
}

#[test]
fn a_place_level_offers_add_to_presentation() {
    let (vm, storage) = map_vm();
    let panel = Rc::new(RecordingPanel::default());
    vm.set_presentation(panel.clone());
    let key = CityStore::sample(storage).open().street_key(1).unwrap();
    let junction = format!("j-{}", vm.view().nodes.iter().find(|n| n.junction).unwrap().uid);
    for hot in ["s-1", junction.as_str()] {
        vm.pick(Some(hot));
        let h = map_html(|| view! { <map_ui::details::PlacePane vm=vm.clone()/> });
        assert!(h.contains(r#"id="map-add-to-presentation""#) && h.contains(">Add to presentation</button>"), "{hot}: {h}");
    }
    vm.pick(Some("s-1"));
    assert_eq!(vm.picked_key(), Some(key.clone()));
    vm.add_to_presentation();
    assert_eq!(vm.level(), crate::map::vm::MapLevel::Presentation);
    assert_eq!(*panel.asked.borrow(), [Some(Some(key))]);
}

#[test]
fn shown_read_only_a_place_does_not_offer_to_be_added_to_the_presentation() {
    let vm = read_only_areas_vm();
    assert!(vm.read_only());
    vm.pick(Some("s-1"));
    let h = map_html(|| view! { <map_ui::details::PlacePane vm=vm.clone()/> });
    assert!(h.contains(r#"id="map-open-place""#), "the place is still shown: {h}");
    assert!(!h.contains("map-add-to-presentation"), "{h}");
}

#[test]
fn the_presentation_is_a_level_the_city_leads_to_and_the_path_names() {
    let (vm, _) = map_vm();
    let panel = Rc::new(RecordingPanel::default());
    let row = map_html(|| view! { <crate::map::view::details::PresentationRow vm=vm.clone()/> });
    assert!(row.contains(r#"id="map-go-presentation""#) && row.contains(">Presentation<"), "{row}");
    vm.set_presentation(panel.clone());
    let row = map_html(|| view! { <crate::map::view::details::PresentationRow vm=vm.clone()/> });
    assert!(row.contains(">Two places<"), "{row}");
    vm.show_presentation();
    assert_eq!(*panel.asked.borrow(), [None]);
    let h = map_html(|| view! { <crate::map::view::details::MapPath vm=vm.clone()/> });
    assert!(h.contains(r#"id="map-path-city""#) && h.contains(">Presentation</span>"), "{h}");
    let notes = &MAP_HTML[MAP_HTML.find(r#"id="notes""#).unwrap()..];
    let level = &notes[notes.find(r#"id="map-presentation""#).expect("the presentation's level")..];
    assert!(level[..level.find('>').unwrap()].contains("hidden") && level.contains(r#"id="presentation-slot""#));
    let city = &notes[notes.find(r#"id="map-city""#).unwrap()..];
    assert!(city.contains(r#"id="map-presentation-row-slot""#));
}

// ---- the transit notice ---------------------------------------------------------------------

/// The transit facts as the map asks them: whether there is a timetable, said in the page's words.
struct Timetable {
    i18n: Rc<I18n>,
    none: bool,
}

impl crate::map::vm::MapTransit for Timetable {
    fn notice(&self) -> Option<String> {
        self.none.then(|| self.i18n.tr("transit-none", &Args::new()))
    }

    fn routes(&self) -> std::rc::Rc<Vec<cityloom_transitmodel::routes::RouteRead>> {
        Default::default()
    }

    fn timetable(&self) -> bool {
        !self.none
    }

    fn street(&self, _: u32) -> Option<MapStreet> {
        None
    }
}

fn transit_line(vm: &Rc<MapVm>) -> String {
    let vm = vm.clone();
    map_html(move || view! { <map_ui::details::TransitLine vm=vm.clone()/> })
}

#[test]
fn the_city_level_says_no_timetable_is_available() {
    for (locale, said) in [(Locale::En, "No timetable is available."), (Locale::FrCa, "Aucun horaire n’est disponible.")] {
        let (vm, _) = map_vm_in(locale);
        let before = transit_line(&vm);
        assert!(before.contains(r#"role="status""#) && !before.contains("<p"), "the live region is there before its text: {before}");
        vm.set_transit(Rc::new(Timetable { i18n: vm.i18n().clone(), none: true }));
        let h = transit_line(&vm);
        assert!(h.contains(r#"role="status""#) && h.contains(&format!(">{said}</p>")), "{h}");
    }
    let notes = &MAP_HTML[MAP_HTML.find(r#"id="notes""#).unwrap()..];
    let city = &notes[notes.find(r#"id="map-city""#).unwrap()..];
    // low in the level, so a late answer moves no control: under the key, just above the fine print
    let at = |part: &str| city.find(part).unwrap_or_else(|| panic!("the city level has no {part}"));
    let slot = at(r#"id="map-transit-slot""#);
    assert!(at(r#"id="plan-key""#) < slot && slot < at(r#"data-i18n="map-fine-print""#));
    assert!(!city[slot..at(r#"data-i18n="map-fine-print""#)].contains("<section"));
}

#[test]
fn with_facts_it_says_nothing() {
    for locale in [Locale::En, Locale::FrCa] {
        let (vm, _) = map_vm_in(locale);
        vm.set_transit(Rc::new(Timetable { i18n: vm.i18n().clone(), none: false }));
        let h = transit_line(&vm);
        assert!(!h.contains("<p"), "{h}");
    }
}

// ---- the Transit layer ----------------------------------------------------------------------

/// Transit facts for the layer's views: whether there is a timetable, and the streets with routes.
struct Buses {
    i18n: Rc<I18n>,
    timetable: bool,
    streets: Vec<(u32, MapStreet)>,
}

impl crate::map::vm::MapTransit for Buses {
    fn notice(&self) -> Option<String> {
        (!self.timetable).then(|| self.i18n.tr("transit-none", &Args::new()))
    }

    fn routes(&self) -> std::rc::Rc<Vec<cityloom_transitmodel::routes::RouteRead>> {
        Default::default()
    }

    fn timetable(&self) -> bool {
        self.timetable
    }

    fn street(&self, uid: u32) -> Option<MapStreet> {
        self.streets.iter().find(|(u, _)| *u == uid).map(|(_, s)| s.clone())
    }
}

/// A feed's route, running `first` buses an hour in the first period and none in the others.
fn feed_route(reference: &str, first: f64) -> MapRoute {
    MapRoute {
        id: reference.into(),
        reference: reference.into(),
        agency: "STM".into(),
        fetched: Some("2026-12-01".into()),
        buses_per_hour: Some([first, 0.0, 0.0, 0.0, 0.0, 0.0]),
    }
}

/// A route only OpenStreetMap knows.
fn mapped_route(reference: &str, operator: &str) -> MapRoute {
    MapRoute { id: reference.into(), reference: reference.into(), agency: operator.into(), fetched: None, buses_per_hour: None }
}

fn timetabled(first: f64) -> MapStreet {
    MapStreet { routes: vec![feed_route("24", first)], openstreetmap: false }
}

fn uids(vm: &MapVm) -> Vec<u32> {
    vm.view().edges.iter().map(|e| e.uid).collect()
}

fn hand_buses(vm: &MapVm, timetable: bool, streets: Vec<(u32, MapStreet)>) {
    vm.set_transit(Rc::new(Buses { i18n: vm.i18n().clone(), timetable, streets }));
}

fn transit_layer(vm: &Rc<MapVm>) -> String {
    let vm = vm.clone();
    map_html(move || view! { <map_ui::details::TransitLayer vm=vm.clone()/> })
}

fn place_pane(vm: &Rc<MapVm>) -> String {
    let vm = vm.clone();
    map_html(move || view! { <map_ui::details::PlacePane vm=vm.clone()/> })
}

/// The whole start tag of the element with `id`.
fn tag_of(html: &str, id: &str) -> String {
    let at = html.find(&format!("id=\"{id}\"")).unwrap_or_else(|| panic!("no #{id}: {html}"));
    let start = html[..at].rfind('<').unwrap();
    let end = html[at..].find('>').unwrap() + at;
    html[start..=end].to_string()
}

#[test]
fn nothing_of_transit_is_drawn_before_facts() {
    for locale in [Locale::En, Locale::FrCa] {
        let (vm, _) = map_vm_in(locale);
        let street = uids(&vm)[0];
        vm.pick(Some(&format!("s-{street}")));
        vm.set_transit_on(true);
        // no port yet, then a port with no answer: no timetable and nothing to say
        for handed in [false, true] {
            if handed {
                vm.set_transit(Rc::new(Timetable { i18n: vm.i18n().clone(), none: true }));
                vm.set_transit(Rc::new(Unanswered));
            }
            let h = transit_layer(&vm);
            assert!(!h.contains("map-transit") && !h.contains("<section") && !h.contains("<input"), "{h}");
            assert!(!place_pane(&vm).contains("map-place-transit"));
        }
    }
}

/// Facts asked for and not answered.
struct Unanswered;

impl crate::map::vm::MapTransit for Unanswered {
    fn notice(&self) -> Option<String> {
        None
    }

    fn routes(&self) -> std::rc::Rc<Vec<cityloom_transitmodel::routes::RouteRead>> {
        Default::default()
    }

    fn timetable(&self) -> bool {
        false
    }

    fn street(&self, _: u32) -> Option<MapStreet> {
        None
    }
}

#[test]
fn without_a_timetable_the_switch_is_disabled_and_says_why() {
    for (locale, label, why) in [
        (Locale::En, "Show buses on the map", "No timetable is available."),
        (Locale::FrCa, "Afficher les autobus sur la carte", "Aucun horaire n’est disponible."),
    ] {
        let (vm, _) = map_vm_in(locale);
        vm.set_transit_on(true);
        hand_buses(&vm, false, Vec::new());
        let h = transit_layer(&vm);
        let switch = tag_of(&h, "map-transit-on");
        assert!(switch.contains("type=\"checkbox\"") && switch.contains("disabled") && !switch.contains("checked"), "{switch}");
        assert!(switch.contains("aria-describedby=\"map-transit\""), "tied to the line that says why: {switch}");
        assert!(tag_of(&h, "map-transit-period").contains("disabled"), "{h}");
        assert!(h.contains(label), "{h}");
        assert!(!h.contains("map-transit-legend") && !h.contains("map-transit-list"), "{h}");
        let line = transit_line(&vm);
        assert!(line.contains("id=\"map-transit\"") && line.contains(&format!(">{why}</p>")), "the line it points to: {line}");
    }
}

#[test]
fn with_a_timetable_the_switch_and_the_six_periods_are_offered_and_show_the_choice() {
    for (locale, period, first, last) in [
        (Locale::En, "Time period", "Weekdays, 6 a.m. to 9 a.m.", "Sundays, 7 a.m. to 10 p.m."),
        (Locale::FrCa, "Plage horaire", "En semaine, de 6\u{a0}h à 9\u{a0}h", "Le dimanche, de 7\u{a0}h à 22\u{a0}h"),
    ] {
        let (vm, _) = map_vm_in(locale);
        hand_buses(&vm, true, Vec::new());
        let h = transit_layer(&vm);
        let switch = tag_of(&h, "map-transit-on");
        assert!(!switch.contains("disabled") && !switch.contains("checked") && !switch.contains("aria-describedby"), "off at first: {switch}");
        assert!(!tag_of(&h, "map-transit-period").contains("disabled"), "{h}");
        assert!(h.contains(period) && h.contains(first) && h.contains(last), "{h}");
        assert_eq!(count(&h, "<option"), 6, "{h}");
        assert!(!h.contains("map-transit-legend") && !h.contains("map-transit-list"), "nothing of the layer while it is off: {h}");

        vm.set_transit_on(true);
        vm.set_transit_period(5);
        let h = transit_layer(&vm);
        assert!(tag_of(&h, "map-transit-on").contains("checked"), "{h}");
        let chosen = h.split("<option").find(|o| o.contains("selected")).expect("a chosen period");
        assert!(chosen.contains(last), "{chosen}");
    }
}

/// The legend's entry for `band`.
fn key_of<'a>(html: &'a str, band: &str) -> &'a str {
    let at = html.find(&format!("data-band=\"{band}\"")).unwrap_or_else(|| panic!("no {band} in {html}"));
    &html[at..at + html[at..].find("</li>").unwrap()]
}

#[test]
fn the_legend_names_all_four_bands_and_unknown() {
    let names = [
        (Locale::En, "Buses per hour", ["Under 5", "5 to under 10", "10 to under 20", "20 and over", "Frequency unknown"]),
        (Locale::FrCa, "Autobus par heure", ["Moins de 5", "De 5 à moins de 10", "De 10 à moins de 20", "20 et plus", "Fréquence inconnue"]),
    ];
    let lines = [Line::Band(Band::Under5), Line::Band(Band::From5), Line::Band(Band::From10), Line::Band(Band::From20), Line::Unknown];
    for (locale, heading, words) in names {
        let (vm, _) = map_vm_in(locale);
        hand_buses(&vm, true, Vec::new());
        vm.set_transit_on(true);
        let h = transit_layer(&vm);
        let legend = &h[h.find("id=\"map-transit-legend\"").expect("a legend")..];
        assert!(legend.contains(heading), "{legend}");
        assert_eq!(count(legend, "data-band="), 5, "{legend}");
        for (line, word) in lines.into_iter().zip(words) {
            let key = key_of(legend, style::transit_band(line));
            assert!(key.contains(word), "{word}: {key}");
            assert!(key.contains("aria-hidden=\"true\""), "the drawing says nothing: {key}");
            // the map's own colours and widths, a line along each side of the street, in both themes
            let width = style::transit_width(line);
            let colours = format!("--light:{};--dark:{}", style::transit_colour(line, false), style::transit_colour(line, true));
            let casing = format!("--light:{};--dark:{}", style::TRANSIT_CASING_LIGHT, style::TRANSIT_CASING_DARK);
            assert_eq!(count(key, &colours), 2, "{key}");
            assert_eq!(count(key, &casing), 2, "{key}");
            assert_eq!(count(key, &format!("stroke-width=\"{width}\"")), 2, "{key}");
            assert_eq!(count(key, &format!("stroke-width=\"{}\"", width + 3.0)), 2, "the border on each side: {key}");
            assert_eq!(count(key, "stroke-dasharray"), if line == Line::Unknown { 2 } else { 0 }, "{key}");
        }
    }
}

#[test]
fn the_list_names_each_street_under_its_band() {
    for (locale, heading, busy, slow, more) in [
        (Locale::En, "Streets by buses per hour", "20 and over", "Under 5", "and 2 more places"),
        (Locale::FrCa, "Rues selon le nombre d’autobus par heure", "20 et plus", "Moins de 5", "et 2 autres lieux"),
    ] {
        let (vm, _) = map_vm_in(locale);
        let u = uids(&vm);
        let n = crate::map::vm::NETWORK_PLACES;
        // ten streets under 5 an hour, one with 20 or more
        let mut streets: Vec<(u32, MapStreet)> = u[..n + 2].iter().map(|&uid| (uid, timetabled(1.0))).collect();
        streets.push((u[n + 2], timetabled(25.0)));
        hand_buses(&vm, true, streets);
        vm.set_transit_on(true);
        let h = transit_layer(&vm);
        let list = &h[h.find("id=\"map-transit-list\"").expect("a list")..];
        assert!(list.contains(heading), "{list}");
        let (first, rest) = (list.find(busy).expect("the busiest band"), list.find(slow).expect("the other band"));
        assert!(first < rest, "busiest first: {list}");
        let name_of = |uid: u32| {
            let view = vm.view();
            let edge = view.edges.iter().find(|e| e.uid == uid).unwrap();
            vm.say(&edge.name())
        };
        let button = |uid: u32| format!("data-hot=\"s-{uid}\" class=\"net-link\">{}</button>", name_of(uid));
        assert!(list[first..rest].contains(&button(u[n + 2])), "{list}");
        for &uid in &u[..n] {
            assert!(list[rest..].contains(&button(uid)), "{uid}: {list}");
        }
        for &uid in &u[n..n + 2] {
            assert!(!list.contains(&format!("data-hot=\"s-{uid}\"")), "counted, not listed: {list}");
        }
        assert_eq!(count(list, "class=\"net-link\""), n + 1, "{list}");
        assert_eq!(count(list, more), 1, "{list}");
        assert!(!list.contains("data-band=\"from5\""), "no band with no street: {list}");
    }
}

#[test]
fn a_street_s_details_say_its_routes_agency_and_date() {
    for (locale, heading, period, figure, none, stm) in [
        (Locale::En, "Bus routes", "Weekdays, 6 a.m. to 9 a.m.", "6.3 buses per hour", "No bus in this period", "STM, data fetched on December 1, 2026"),
        (
            Locale::FrCa,
            "Lignes d’autobus",
            "En semaine, de 6\u{a0}h à 9\u{a0}h",
            "6,3 autobus par heure",
            "Aucun autobus pendant cette plage horaire",
            "STM, données obtenues le 1er décembre 2026",
        ),
    ] {
        let (vm, _) = map_vm_in(locale);
        let street = uids(&vm)[0];
        vm.pick(Some(&format!("s-{street}")));
        let routes = vec![feed_route("24", 19.0 / 3.0), feed_route("129", 0.0)];
        // the layer is off: the details say it all the same
        hand_buses(&vm, true, vec![(street, MapStreet { routes, openstreetmap: false })]);
        let h = place_pane(&vm);
        let section = &h[h.find("id=\"map-place-transit\"").expect("a section")..];
        assert!(section.contains(heading) && section.contains(period), "{section}");
        let items: Vec<&str> = section.split("<li").skip(1).take(2).collect();
        assert!(items[0].contains("24") && items[0].contains(figure) && items[0].contains(stm), "{section}");
        assert!(items[1].contains("129") && items[1].contains(none) && items[1].contains(stm), "{section}");

        vm.set_transit_period(1);
        let h = place_pane(&vm);
        let rows = &h[h.find("<ul class=\"map-place-transit\"").expect("the routes")..];
        assert_eq!(count(rows, none), 2, "the figures are the chosen period's: {h}");
    }
}

/// The street's total in the details, where one is said.
fn total_of(html: &str) -> Option<&str> {
    let at = html.find("class=\"map-place-transit-total\"")?;
    Some(&html[at..at + html[at..].find("</p>").unwrap()])
}

#[test]
fn a_street_s_details_say_its_total_before_its_routes() {
    for (locale, label, weekday, midday, none) in [
        (Locale::En, "All routes", "20.0 buses per hour", "3.5 buses per hour", "No bus in this period"),
        (Locale::FrCa, "Toutes les lignes", "20,0 autobus par heure", "3,5 autobus par heure", "Aucun autobus pendant cette plage horaire"),
    ] {
        let (vm, _) = map_vm_in(locale);
        let street = uids(&vm)[0];
        vm.pick(Some(&format!("s-{street}")));
        // the sum that sets the band: six departures of thirds, just under 20 as floats
        let mut routes: Vec<MapRoute> = [19, 17, 17, 7].iter().enumerate().map(|(i, &d)| feed_route(&i.to_string(), f64::from(d) / 3.0)).collect();
        routes[0].buses_per_hour = Some([19.0 / 3.0, 3.5, 0.0, 0.0, 0.0, 0.0]);
        hand_buses(&vm, true, vec![(street, MapStreet { routes, openstreetmap: false })]);
        let h = place_pane(&vm);
        let total = total_of(&h).unwrap_or_else(|| panic!("no total: {h}"));
        assert!(total.contains(&format!("<b>{label}</b> <span>{weekday}</span>")), "{total}");
        assert!(h.find("map-place-transit-total").unwrap() < h.find("<ul class=\"map-place-transit\"").unwrap(), "read before the routes: {h}");

        vm.set_transit_period(1);
        let h = place_pane(&vm);
        assert!(total_of(&h).is_some_and(|t| t.contains(midday)), "the chosen period's: {h}");

        vm.set_transit_period(2);
        let h = place_pane(&vm);
        assert!(total_of(&h).is_some_and(|t| t.contains(&format!("<span>{none}</span>"))), "{h}");
    }
}

#[test]
fn no_total_is_said_where_it_would_say_more_than_the_routes_do() {
    for locale in [Locale::En, Locale::FrCa] {
        let (vm, _) = map_vm_in(locale);
        let street = uids(&vm)[0];
        vm.pick(Some(&format!("s-{street}")));
        // only OpenStreetMap's routes
        hand_buses(&vm, true, vec![(street, MapStreet { routes: vec![mapped_route("2", "Operator")], openstreetmap: true })]);
        assert_eq!(total_of(&place_pane(&vm)), None);

        // no bus among the routes with a timetable, and one whose frequency is unknown
        let routes = vec![feed_route("24", 0.0), mapped_route("2", "Operator")];
        hand_buses(&vm, true, vec![(street, MapStreet { routes, openstreetmap: false })]);
        let h = place_pane(&vm);
        assert!(h.contains("map-place-transit"), "{h}");
        assert_eq!(total_of(&h), None, "{h}");

        // with buses, it is the sum that sets the band
        let routes = vec![feed_route("24", 6.0), mapped_route("2", "Operator")];
        hand_buses(&vm, true, vec![(street, MapStreet { routes, openstreetmap: false })]);
        let h = place_pane(&vm);
        assert!(total_of(&h).is_some_and(|t| t.contains('6')), "{h}");
    }
}

#[test]
fn a_street_only_openstreetmap_knows_says_its_frequency_is_unknown() {
    for (locale, unknown, unnumbered) in [(Locale::En, "Frequency unknown", "Route with no number"), (Locale::FrCa, "Fréquence inconnue", "Ligne sans numéro")]
    {
        let (vm, _) = map_vm_in(locale);
        let street = uids(&vm)[0];
        vm.pick(Some(&format!("s-{street}")));
        let routes = vec![mapped_route("2", "Operator"), mapped_route("", "")];
        hand_buses(&vm, false, vec![(street, MapStreet { routes, openstreetmap: true })]);
        let h = place_pane(&vm);
        let section = &h[h.find("id=\"map-place-transit\"").expect("listed without a timetable")..];
        assert_eq!(count(section, unknown), 2, "{section}");
        assert!(section.contains("Operator") && section.contains(unnumbered), "{section}");
        assert!(!section.contains("2026-") && !section.contains("6 a.m.") && !section.contains("6\u{a0}h"), "no date and no period: {section}");
    }
}

// A feed's agency is empty where the feed does not name the route's.
#[test]
fn a_route_with_no_agency_says_only_the_day_its_data_was_fetched() {
    for (locale, said) in [(Locale::En, "Data fetched on December 1, 2026"), (Locale::FrCa, "Données obtenues le 1er décembre 2026")] {
        let (vm, _) = map_vm_in(locale);
        let street = uids(&vm)[0];
        vm.pick(Some(&format!("s-{street}")));
        let route = MapRoute { agency: String::new(), ..feed_route("24", 6.0) };
        hand_buses(&vm, true, vec![(street, MapStreet { routes: vec![route], openstreetmap: false })]);
        let h = place_pane(&vm);
        assert!(h.contains(&format!("<small>{said}</small>")), "{h}");
    }
}

#[test]
fn a_junction_and_a_street_with_no_route_have_no_bus_section() {
    let (vm, _) = map_vm();
    let street = uids(&vm)[0];
    hand_buses(&vm, true, vec![(street, MapStreet { routes: Vec::new(), openstreetmap: false })]);
    vm.pick(Some(&format!("s-{street}")));
    assert!(!place_pane(&vm).contains("map-place-transit"), "only stops");
    let junction = vm.view().nodes.iter().find(|n| n.junction).unwrap().uid;
    vm.pick(Some(&format!("j-{junction}")));
    assert!(!place_pane(&vm).contains("map-place-transit"));
}
