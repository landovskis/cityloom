//! The map pages: Streets, Transit and Cycling. What each shows and where the rail leads (`map_page`), and that their
//! files in web/ do not drift apart.

use cityloom_map_plugin::{MapPlugin, MapTools};
use cityloom_plugin::{Category, PluginKind};

use crate::map::model::network::Check;
use crate::map::model::tools::Tools;
use crate::shared::goals::Goal;
use crate::shared::i18n::{Args, Locale};
use crate::shell::RailItem;
use cityloom_registry::MAPS;

use crate::{PAGES, StandInMap, map_page, plugins};

const MAP: &str = include_str!("../../../../../web/map.html");
const TRANSIT: &str = include_str!("../../../../../web/transit.html");
const CYCLING: &str = include_str!("../../../../../web/cycling.html");

fn files(rail: &[RailItem]) -> Vec<(Category, &'static str)> {
    rail.iter().map(|item| (item.category, item.file)).collect()
}

#[test]
fn the_map_shows_the_streets_plugin_s_tools_with_the_verdicts() {
    let (category, tools, _) = map_page("/map.html?project=p1", MAPS);
    assert_eq!(category, Category::Streets);
    assert_eq!(tools.goals, [Goal::ThroughTraffic, Goal::SchoolRoute]);
    assert_eq!(tools.checks, [Check::Access, Check::Crossings, Check::Lanes, Check::Walking]);
    assert!(tools.verdicts);
    assert_eq!(tools.title, "map-page-title");
}

#[test]
fn the_transit_and_cycling_pages_show_their_plugin_s_tools_and_no_verdicts() {
    let (category, tools, _) = map_page("/transit.html?project=p1&view=1", MAPS);
    assert_eq!((category, tools), (Category::Transit, Tools::only(&["buses"], &["transit", "routes", "route-stops"], "transit-page-title")));
    let (category, tools, _) = map_page("/cycling.html", MAPS);
    assert_eq!(category, Category::Cycling);
    assert_eq!((tools.goals, tools.checks), (vec![], vec![Check::Cycling]));
    assert!(!tools.verdicts);
    assert_eq!(tools.title, "cycling-page-title");
}

#[test]
fn the_rail_leads_to_each_category_s_page_on_every_map_page() {
    for path in ["/map.html", "/transit.html", "/cycling.html"] {
        let (.., rail) = map_page(path, MAPS);
        assert_eq!(files(&rail), [(Category::Streets, "map.html"), (Category::Transit, "transit.html"), (Category::Cycling, "cycling.html")], "{path}");
    }
}

#[test]
fn another_plugin_s_page_takes_its_category_s_place_on_the_rail_and_leaves_the_streets_map_as_it_is() {
    let tools = MapTools { goals: &[], checks: &["walking"], title: "stand-in-title", verdicts: false };
    let stand_in = StandInMap { id: "stand-in", kind: PluginKind::Travel(Category::Cycling), file: "stand-in.html", tools };
    let with_stand_in: Vec<&dyn MapPlugin> = MAPS.iter().map(|&map| if map.id() == "cycling" { &stand_in } else { map }).collect();
    let (_, streets, rail) = map_page("/map.html", &with_stand_in);
    assert_eq!(streets, map_page("/map.html", MAPS).1);
    assert_eq!(files(&rail)[2], (Category::Cycling, "stand-in.html"));
    let (category, shown, _) = map_page("/stand-in.html", &with_stand_in);
    assert_eq!((category, shown), (Category::Cycling, Tools::only(&[], &["walking"], "stand-in-title")));
}

#[test]
fn a_path_that_is_no_plugin_s_map_shows_the_streets_map() {
    let streets = map_page("/map.html", MAPS).1;
    for path in ["/", "/elsewhere.html"] {
        let (category, tools, _) = map_page(path, MAPS);
        assert_eq!((category, tools), (Category::Streets, streets.clone()), "{path}");
    }
}

/// Nothing lands on a map page unless its plugin lists it, so what is left out is shown nowhere.
#[test]
fn every_goal_and_check_of_the_map_is_listed_by_a_map_plugin() {
    for goal in Goal::ALL {
        assert!(MAPS.iter().any(|p| p.tools().goals.contains(&goal.id())), "goal {}", goal.id());
    }
    for check in Check::ALL {
        assert!(MAPS.iter().any(|p| p.tools().checks.contains(&check.id())), "check {}", check.id());
    }
}

/// `Tools::only` leaves out an id it does not know, so a misspelled one would leave a page without its tool.
#[test]
fn every_goal_and_check_a_plugin_s_page_takes_is_one_the_map_has() {
    for plugin in MAPS {
        let map = plugin.tools();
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
    let pages = PAGES.iter().map(|p| (p.id(), p.file()));
    for (id, file) in pages.chain(MAPS.iter().map(|p| (p.id(), p.map_file()))) {
        assert!(crate::shared::project_id::PROJECT_PAGES.contains(&file), "{id}: {file}");
    }
}

/// The types that `texts` implement `name` for, but for the tests' stand-ins.
fn implementers<'a>(name: &str, texts: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    texts
        .into_iter()
        .flat_map(str::lines)
        .filter_map(|line| line.strip_prefix("impl ")?.split_once(" for "))
        .filter(|(held, _)| held.rsplit("::").next() == Some(name))
        .filter_map(|(_, rest)| rest.split_whitespace().next())
        .filter(|held| !held.starts_with("StandIn"))
        .map(str::to_string)
        .collect()
}

/// `implementers` in the sources of the editor crates that the test is given (BUILD.bazel's `data`).
fn implementations(name: &str) -> Vec<String> {
    let mut texts = Vec::new();
    rust_files(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."), &mut texts);
    implementers(name, texts.iter().map(String::as_str))
}

/// Adds the text of every `.rs` file under `dir`.
fn rust_files(dir: &std::path::Path, out: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
        let path = entry.unwrap().path();
        // Through links: Bazel's runfiles are links to the files.
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            out.push(std::fs::read_to_string(path).unwrap());
        }
    }
}

#[test]
fn an_implementation_is_found_however_the_trait_is_named() {
    let text =
        "impl PagePlugin for APlugin {\nimpl cityloom_page_plugin::PagePlugin for BPlugin {\nimpl MapPlugin for CPlugin {\nimpl PagePlugin for StandInMap {\n";
    assert_eq!(implementers("PagePlugin", [text]), ["APlugin", "BPlugin"]);
}

#[test]
fn every_page_plugin_is_listed_with_its_file() {
    let held: Vec<_> = PAGES.iter().map(|p| (p.id(), p.file())).collect();
    assert_eq!(held, [("street", "street.html"), ("junction", "intersection.html"), ("presentation_screen", "present.html"),]);
    assert_eq!(implementations("PagePlugin").len(), PAGES.len());
    let ids: Vec<_> = plugins().iter().map(|p| p.id()).collect();
    assert!(PAGES.iter().all(|p| ids.contains(&p.id())));
}

#[test]
fn every_map_plugin_is_listed_with_its_tools() {
    let held: Vec<_> = MAPS.iter().map(|p| (p.id(), p.map_file(), p.tools())).collect();
    let street =
        MapTools { goals: &["through-traffic", "school-route"], checks: &["access", "crossings", "lanes", "walking"], title: "map-page-title", verdicts: true };
    let transit = MapTools { goals: &["buses"], checks: &["transit", "routes", "route-stops"], title: "transit-page-title", verdicts: false };
    let cycling = MapTools { goals: &[], checks: &["cycling"], title: "cycling-page-title", verdicts: false };
    assert_eq!(held, [("street", "map.html", street), ("transit", "transit.html", transit), ("cycling", "cycling.html", cycling)]);
    assert_eq!(implementations("MapPlugin").len(), MAPS.len());
    let ids: Vec<_> = plugins().iter().map(|p| p.id()).collect();
    assert!(MAPS.iter().all(|p| ids.contains(&p.id())));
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
    let renamed = |page: &str, plugin: &dyn MapPlugin| {
        let key = plugin.tools().title;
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
    let tools = MapTools { goals: &["buses"], checks: &["walking"], title: "stand-in-title", verdicts: false };
    let stand_in = StandInMap { id: "stand-in", kind: PluginKind::Output, file: "stand-in.html", tools };
    let mut with_stand_in = MAPS.to_vec();
    with_stand_in.push(&stand_in);
    let (_, plain, plain_rail) = map_page("/map.html", MAPS);
    for path in ["/map.html", "/stand-in.html"] {
        let (category, tools, rail) = map_page(path, &with_stand_in);
        assert_eq!(category, Category::Streets, "{path}");
        assert_eq!(tools, plain, "{path}");
        assert_eq!(files(&rail), files(&plain_rail), "{path}");
    }
}

/// A list kept here would be an edit of the editor for every new plugin.
#[test]
fn the_editor_keeps_no_list_of_its_own() {
    let src = include_str!("../lib.rs");
    for list in ["const PLUGINS", "const MAPS", "const STANDARDS"] {
        assert!(!src.contains(list), "{list}");
    }
}
