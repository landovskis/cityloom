//! The map pages: Streets, Transit and Cycling. What each shows and where the rail leads (`map_page`), and that their
//! files in web/ do not drift apart.

use cityloom_plugin::{Category, MapTools, Page, Plugin, PluginKind, PluginRegistry, Words};

use crate::map::model::network::Check;
use crate::map::model::tools::Tools;
use crate::shared::goals::Goal;
use crate::shared::i18n::{Args, Locale};
use crate::shell::RailItem;
use crate::{map_page, plugins};

const MAP: &str = include_str!("../../../../web/map.html");
const TRANSIT: &str = include_str!("../../../../web/transit.html");
const CYCLING: &str = include_str!("../../../../web/cycling.html");

/// A plugin no crate declares.
pub(crate) struct StandIn {
    pub(crate) kind: PluginKind,
    pub(crate) words: Words,
    pub(crate) page: Option<Page>,
}

impl StandIn {
    /// With no words, and a page that is not a map's.
    pub(crate) fn new(kind: PluginKind) -> Self {
        StandIn { kind, words: Words::NONE, page: Some(Page { file: "stand-in.html", map: None }) }
    }
}

impl Plugin for StandIn {
    fn id(&self) -> &'static str {
        "stand-in"
    }

    fn kind(&self) -> PluginKind {
        self.kind
    }

    fn words(&self) -> Words {
        self.words
    }

    fn page(&self) -> Option<Page> {
        self.page
    }
}

fn files(rail: &[RailItem]) -> Vec<(Category, &'static str)> {
    rail.iter().map(|item| (item.category, item.file)).collect()
}

#[test]
fn the_map_shows_what_no_plugin_s_page_takes_with_the_verdicts() {
    let (category, tools, _) = map_page("/map.html?project=p1", &plugins());
    assert_eq!(category, Category::Streets);
    assert_eq!(tools.goals, [Goal::ThroughTraffic, Goal::SchoolRoute]);
    assert_eq!(tools.checks, [Check::Access, Check::Crossings, Check::Lanes, Check::Walking]);
    assert!(tools.verdicts);
    assert_eq!(tools.title, "map-page-title");
}

#[test]
fn the_transit_and_cycling_pages_show_their_plugin_s_tools_and_no_verdicts() {
    let (category, tools, _) = map_page("/transit.html?project=p1&view=1", &plugins());
    assert_eq!((category, tools), (Category::Transit, Tools::only(&["buses"], &["transit", "routes", "route-stops"], "transit-page-title")));
    let (category, tools, _) = map_page("/cycling.html", &plugins());
    assert_eq!(category, Category::Cycling);
    assert_eq!((tools.goals, tools.checks), (vec![], vec![Check::Cycling]));
    assert!(!tools.verdicts);
    assert_eq!(tools.title, "cycling-page-title");
}

#[test]
fn the_rail_leads_to_each_category_s_page_on_every_map_page() {
    for path in ["/map.html", "/transit.html", "/cycling.html"] {
        let (.., rail) = map_page(path, &plugins());
        assert_eq!(files(&rail), [(Category::Streets, "map.html"), (Category::Transit, "transit.html"), (Category::Cycling, "cycling.html")], "{path}");
    }
}

#[test]
fn another_plugin_s_page_takes_its_tools_off_the_map_and_its_category_s_place_on_the_rail() {
    let page = Page { file: "stand-in.html", map: Some(MapTools { goals: &[], checks: &["walking"], title: "stand-in-title" }) };
    let stand_in = StandIn { page: Some(page), ..StandIn::new(PluginKind::Travel(Category::Cycling)) };
    let mut registry = PluginRegistry::new();
    for plugin in plugins().iter() {
        registry.register(if plugin.id() == "cycling" { &stand_in } else { plugin });
    }
    let (_, tools, rail) = map_page("/map.html", &registry);
    assert_eq!(tools.checks, [Check::Cycling, Check::Access, Check::Crossings, Check::Lanes]);
    assert_eq!(files(&rail)[2], (Category::Cycling, "stand-in.html"));
}

/// `Tools::only` leaves out an id it does not know, so a misspelled one would leave a page without its tool.
#[test]
fn every_goal_and_check_a_plugin_s_page_takes_is_one_the_map_has() {
    for plugin in plugins().iter() {
        let Some(map) = plugin.page().and_then(|page| page.map) else { continue };
        for goal in map.goals {
            assert!(Goal::from_id(goal).is_some(), "{}: no goal {goal}", plugin.id());
        }
        for check in map.checks {
            assert!(Check::ALL.iter().any(|c| c.id() == *check), "{}: no check {check}", plugin.id());
        }
    }
}

/// A page left out of `PROJECT_PAGES` would be linked without its project.
#[test]
fn every_plugin_s_page_opens_inside_a_project() {
    for plugin in plugins().iter() {
        let Some(page) = plugin.page() else { continue };
        assert!(crate::shared::project_id::PROJECT_PAGES.contains(&page.file), "{}: {}", plugin.id(), page.file);
    }
}

/// `page` without the section headed `heading`, its lines and all.
fn without_section(page: &str, heading: &str) -> String {
    let open = page.find(&format!(r#"<section aria-labelledby="{heading}">"#)).unwrap_or_else(|| panic!("no section {heading}"));
    let from = page[..open].rfind('\n').map_or(0, |at| at + 1);
    let to = open + page[open..].find("</section>\n").expect("the section ends") + "</section>\n".len();
    format!("{}{}", &page[..from], &page[to..])
}

fn retitled(page: &str, key: &str, title: &str) -> String {
    let map_title = "<title>CityLoom city map</title>";
    let map_heading = r#"data-i18n="map-city-map">City map</h1>"#;
    assert_eq!(page.matches(map_title).count(), 1);
    assert_eq!(page.matches(map_heading).count(), 1);
    page.replace(map_title, &format!("<title>{title}</title>")).replace(map_heading, &format!(r#"data-i18n="{key}">{title}</h1>"#))
}

#[test]
fn the_category_pages_are_the_map_page_less_the_sections_they_lack() {
    let english = crate::shared::testing::i18n_for(Locale::En);
    let renamed = |page: &str, plugin: &dyn Plugin| {
        let key = plugin.page().and_then(|page| page.map).expect("a map page").title;
        retitled(page, key, &english.tr_now(key, &Args::new()))
    };
    let transit = renamed(&without_section(MAP, "h-checks"), &crate::transit::PLUGIN);
    assert_eq!(TRANSIT, transit);
    let cycling = renamed(&without_section(&without_section(MAP, "h-checks"), "h-goal"), &crate::cycling::PLUGIN);
    assert_eq!(CYCLING, cycling);
}

#[test]
fn every_word_of_the_category_pages_is_a_message_in_both_languages() {
    for locale in [Locale::En, Locale::FrCa] {
        let i18n = crate::shared::testing::i18n_for(locale);
        for (name, page) in [("transit", TRANSIT), ("cycling", CYCLING)] {
            let keys = crate::shell::view::i18n_keys(page);
            assert!(!keys.is_empty(), "{name}.html");
            for (key, _) in keys {
                assert_ne!(i18n.tr_now(&key, &Args::new()), key, "{name}.html, {locale:?}");
            }
        }
    }
}

/// The map's inset is measured, and the shell's links are rewritten, after the rail is in the page.
#[test]
fn the_rail_is_in_the_page_before_the_map_is_drawn() {
    let src = include_str!("../lib.rs");
    let mount = &src[src.find("pub fn mount_map(").expect("the map's entry point")..];
    let rail = mount.find("mount_rail(").expect("the rail is mounted");
    assert!(rail < mount.find("map::draw_page(").expect("the page is drawn"));
    for (name, page) in [("map", MAP), ("transit", TRANSIT), ("cycling", CYCLING)] {
        let slot = r#"</header>
  <div id="rail-slot" style="display: contents"></div>"#;
        assert!(page.contains(slot), "{name}.html: the rail's place is right after the bar");
    }
}

#[test]
fn an_output_plugin_with_a_map_page_is_not_on_the_rail_and_takes_no_tools() {
    let page = Page { file: "stand-in.html", map: Some(MapTools { goals: &["buses"], checks: &["walking"], title: "stand-in-title" }) };
    let stand_in = StandIn { page: Some(page), ..StandIn::new(PluginKind::Output) };
    let mut registry = plugins();
    registry.register(&stand_in);
    let (_, plain, plain_rail) = map_page("/map.html", &plugins());
    for path in ["/map.html", "/stand-in.html"] {
        let (category, tools, rail) = map_page(path, &registry);
        assert_eq!(category, Category::Streets, "{path}");
        assert_eq!(tools, plain, "{path}");
        assert_eq!(files(&rail), files(&plain_rail), "{path}");
    }
}
