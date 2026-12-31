//! The report over the map's own city: what it says of it, and how it is written.

use std::rc::Rc;

use leptos::prelude::*;

use crate::city::store::CityStore;
use crate::map::vm::MapVm;
use crate::reporting::view::ReportNotice;
use crate::reporting::vm::ReportVm;
use crate::restriction::fixtures::{bent_midpoint, bent_store, square};
use crate::restriction::model::Rule;
use crate::restriction::store::RestrictionStore;
use cityloom_report::{Block, ReportData};
use cityloom_util_ports_model::ports::{FakeMapper, MapEvent, MemoryStorage, Ports, test_ports, test_ports_with_pdf};
use cityloom_util_text_model::i18n::{I18n, Locale};
use cityloom_util_view::testing::html;

/// A map with the report of it.
struct Reported {
    map: Rc<MapVm>,
    report: Rc<ReportVm>,
}

impl std::ops::Deref for Reported {
    type Target = MapVm;
    fn deref(&self) -> &MapVm {
        &self.map
    }
}

impl Reported {
    fn report_data(&self) -> ReportData {
        self.report.report_data()
    }
    fn download_report(&self) {
        self.report.download_report();
    }
    fn report_failed(&self) -> bool {
        self.report.report_failed()
    }
    fn dismiss_report_notice(&self) {
        self.report.dismiss_report_notice();
    }
}

/// The report of `map`, asked of it as `lib.rs` asks.
fn reported(map: Rc<MapVm>, ports: Ports, i18n: Rc<I18n>, version: &'static str) -> Reported {
    let asked = map.clone();
    let report = ReportVm::new(ports, i18n, version, Box::new(move |f| asked.with_report_input(|input| f(input))));
    Reported { map, report }
}

fn sample_in(
    locale: Locale,
) -> (Reported, Rc<cityloom_util_ports_model::ports::FakePdfWriter>, Rc<cityloom_util_ports_model::ports::FakeDownloads>, Rc<MemoryStorage>) {
    let (ports, pdf, downloads) = test_ports_with_pdf();
    let storage = Rc::new(MemoryStorage::default());
    storage.set_now(1_793_966_400_000); // 2026-11-06 12:00:00 UTC
    let ports = Ports { storage: storage.clone(), ..ports };
    let i18n = cityloom_util_text_model::word_testing::i18n_for(locale);
    let map = MapVm::on_sample(ports.clone(), i18n.clone());
    (reported(map, ports, i18n, "9.9.9"), pdf, downloads, storage)
}

/// The report of the map of `ports`' area, over the sample city.
fn over_sample(ports: Ports, locale: Locale) -> Reported {
    let i18n = cityloom_util_text_model::word_testing::i18n_for(locale);
    reported(MapVm::on_sample(ports.clone(), i18n.clone()), ports, i18n, "9.9.9")
}

/// The report of the page's own map: here the default area, whose roads are not kept.
fn over_no_places(ports: Ports, locale: Locale) -> Reported {
    let i18n = cityloom_util_text_model::word_testing::i18n_for(locale);
    reported(MapVm::new(ports.clone(), i18n.clone()), ports, i18n, "9.9.9")
}

/// Bendville's map, its tiles answered, with the areas kept in storage first, round its street's midpoint.
fn ready_areas_vm(locale: Locale, areas: &[(&str, Rule)]) -> Reported {
    let (ports, _, storage) = test_ports();
    let store = bent_store(storage.clone());
    let (_, mid) = bent_midpoint(&store);
    for (name, rule) in areas {
        RestrictionStore::new(storage.clone()).add(name, *rule, square(mid, 0.0005)).unwrap();
    }
    let mapper = Rc::new(FakeMapper::default());
    let ports = Ports { mapper: mapper.clone(), ..ports };
    let i18n = cityloom_util_text_model::word_testing::i18n_for(locale);
    let map = MapVm::new(ports.clone(), i18n.clone());
    map.attach();
    mapper.say(MapEvent::Ready);
    reported(map, ports, i18n, "9.9.9")
}

fn map_html<V: IntoView + 'static>(f: impl FnOnce() -> V) -> String {
    html(|| f().into_any())
}

fn texts(page: &[Block]) -> Vec<String> {
    page.iter()
        .flat_map(|b| match b {
            Block::Heading { text, .. } | Block::Paragraph { text } => vec![text.clone()],
            Block::List { items } => items.clone(),
            Block::Table { caption, head, rows } => {
                let mut v = vec![caption.clone()];
                v.extend(head.clone());
                v.extend(rows.iter().flatten().cloned());
                v
            }
            Block::Figures { items } => items.iter().flat_map(|c| [c.caption.clone(), c.note.clone()]).collect(),
        })
        .collect()
}

fn texts_of(pages: &[Vec<Block>]) -> String {
    pages.iter().flat_map(|p| texts(p)).collect::<Vec<_>>().join("\n")
}

fn table(data: &ReportData) -> Vec<Vec<String>> {
    data.pages[1].iter().find_map(|b| if let Block::Table { rows, .. } = b { Some(rows.clone()) } else { None }).expect("the summary has a table")
}

#[test]
fn the_report_has_a_cover_a_summary_and_the_sources_pages() {
    let (vm, ..) = sample_in(Locale::En);
    let data = vm.report_data();
    assert_eq!(data.lang, "en");
    let cover = texts(&data.pages[0]);
    assert!(matches!(&data.pages[0][0], Block::Heading { level: 1, text } if *text == vm.title()));
    let joined = cover.join("\n");
    assert!(joined.contains("Design review report"), "{joined}");
    assert!(joined.contains("2026-11-06 12:00 UTC"), "{joined}");
    assert!(joined.contains("9.9.9"), "{joined}");
    assert!(joined.contains("Whole city"), "{joined}");
    assert!(joined.contains("design study"), "{joined}");
    assert!(joined.contains("placeholders"), "{joined}");
}

#[test]
fn the_report_names_the_version_it_was_made_with() {
    let (ports, ..) = test_ports_with_pdf();
    let i18n = cityloom_util_text_model::word_testing::i18n_for(Locale::En);
    let vm = reported(MapVm::new(ports.clone(), i18n.clone()), ports, i18n, "8.8.8");
    let cover = texts(&vm.report_data().pages[0]).join("\n");
    assert!(cover.contains("8.8.8"), "{cover}");
}

#[test]
fn the_summary_counts_come_from_the_city_view() {
    let (vm, ..) = sample_in(Locale::En);
    let v = vm.view();
    let rows = table(&vm.report_data());
    assert_eq!(rows.len(), 5);
    let junctions = v.nodes.iter().filter(|n| n.junction).count();
    assert!(rows[0][1].contains(&v.edges.len().to_string()) && rows[0][1].contains(&junctions.to_string()), "{:?}", rows[0]);
    assert_eq!(rows[1][1], v.edited.to_string());
    assert_eq!(rows[2][1], v.failing.to_string());
}

/// The network effects with the area rules, and the appendix, after the changed places.
const REVIEW_PAGES: usize = 2;

fn headings(data: &ReportData) -> Vec<String> {
    data.pages.iter().flatten().filter_map(|b| if let Block::Heading { level: 2, text } = b { Some(text.clone()) } else { None }).collect()
}

#[test]
fn the_report_ends_with_the_network_the_areas_and_the_appendix() {
    for (locale, last, limits) in [
        (Locale::En, ["Network effects", "Area rules", "Appendix"], "OpenStreetMap data"),
        (Locale::FrCa, ["Effets sur le réseau", "Règles de zone", "Annexe"], "données OpenStreetMap"),
    ] {
        let (vm, ..) = sample_in(locale);
        let mut data = vm.report_data();
        data.pages = without_sources(data.pages);
        assert_eq!(data.pages.len(), 2 + REVIEW_PAGES);
        let heads = headings(&data);
        assert_eq!(&heads[heads.len() - 3..], &last.map(String::from), "{heads:?}");
        assert!(!heads.iter().any(|h| h.contains(limits)), "no page on the limits of the source data: {heads:?}");
    }
}

#[test]
fn the_review_pages_come_after_the_changed_places() {
    let (vm, _, _, storage) = sample_in(Locale::En);
    let street = vm.view().edges.iter().find(|e| !e.freeway).unwrap().uid;
    widen_street(&storage, street, 1000);
    vm.reload();
    let mut data = vm.report_data();
    data.pages = without_sources(data.pages);
    assert_eq!(data.pages.len(), 3 + REVIEW_PAGES);
    assert!(matches!(&data.pages[2][0], Block::Heading { level: 2, text } if text != "Network effects"), "{:?}", data.pages[2][0]);
    assert_eq!(headings(&data).iter().filter(|h| h.as_str() == "Network effects").count(), 1);
}

#[test]
fn a_city_with_no_places_has_no_review_pages_and_no_appendix() {
    let (ports, ..) = test_ports_with_pdf();
    let vm = over_no_places(ports, Locale::En);
    assert_eq!(vm.report_data().pages.len(), 2);
}

#[test]
fn a_declared_area_and_its_streets_are_in_the_report() {
    let vm = ready_areas_vm(Locale::En, &[("Old town", Rule::CarFree)]);
    let data = vm.report_data();
    let areas = data.pages.iter().find(|p| p.iter().any(|b| matches!(b, Block::Heading { text, .. } if text == "Area rules"))).expect("an Area rules page");
    let all = texts(areas).join("\n");
    assert!(all.contains("Old town"), "{all}");
    assert!(!all.contains("No area rules"), "{all}");
}

#[test]
fn the_network_findings_of_the_city_are_in_the_report() {
    let (vm, ..) = sample_in(Locale::En);
    let found = vm.network_rules().iter().map(|r| r.count).sum::<usize>();
    let page = vm.report_data().pages.into_iter().find(|p| matches!(&p[0], Block::Heading { text, .. } if text == "Network effects")).unwrap();
    let (_, _, rows) = page.iter().find_map(|b| if let Block::Table { caption, head, rows } = b { Some((caption, head, rows)) } else { None }).unwrap();
    assert_eq!(rows.len(), 6);
    let listed: usize = rows.iter().map(|r| r[1].split(' ').next().unwrap().parse::<usize>().unwrap_or(0)).sum();
    assert_eq!(listed, found, "{rows:?}");
}

#[test]
fn pass_and_fail_are_words() {
    let (vm, ..) = sample_in(Locale::En);
    let rows = table(&vm.report_data());
    assert_eq!(rows[2][2], "Pass");
    assert_eq!(rows[3][2], "Pass");
    assert_eq!(rows[4][2], "Pass");
}

#[test]
fn a_failing_place_is_a_fail() {
    let (vm, _, _, storage) = sample_in(Locale::En);
    let street = vm.view().edges.iter().find(|e| !e.freeway).unwrap().uid;
    let store = CityStore::sample(storage);
    let mut e = store.open().street_editor(street, 0).unwrap();
    let u = e.view().segments[0].uid;
    e.set_width(u, e.view().segments[0].width_mm + 8000);
    assert!(store.write_street(street, e.snapshot()));
    vm.reload();
    assert!(vm.view().failing > 0, "the edit must break a check");
    let rows = table(&vm.report_data());
    assert_eq!((rows[1][1].as_str(), rows[2][1].as_str(), rows[2][2].as_str()), ("1", vm.view().failing.to_string().as_str(), "Fail"));
}

#[test]
fn the_sources_page_lists_each_cited_rule_with_its_references_and_says_the_rest_are_placeholders() {
    let (vm, ..) = sample_in(Locale::En);
    let page = texts_of(&vm.report_data().pages[2..]);
    assert!(page.contains("Room for the transition") && page.contains("Lane drops"), "{page}");
    assert!(page.contains("Regional Municipality of York") && page.contains("Ministère des Transports du Québec"), "{page}");
    assert!(page.contains("placeholder"), "{page}");
    let (fr, ..) = sample_in(Locale::FrCa);
    let page = texts_of(&fr.report_data().pages[2..]);
    assert!(page.contains("Place pour la transition") && page.contains("provisoire"), "{page}");
}

#[test]
fn the_report_follows_the_interface_language() {
    let (en, ..) = sample_in(Locale::En);
    let (fr, ..) = sample_in(Locale::FrCa);
    let (en, fr) = (en.report_data(), fr.report_data());
    assert_eq!((en.lang.as_str(), fr.lang.as_str()), ("en", "fr-CA"));
    assert_ne!(texts(&en.pages[0]), texts(&fr.pages[0]));
    assert_ne!(en.title, fr.title);
    assert!(texts(&fr.pages[0]).join("\n").contains("Ville entière"));
}

#[test]
fn a_city_with_no_places_says_there_is_nothing_to_report() {
    let (ports, ..) = test_ports_with_pdf();
    let vm = over_no_places(ports, Locale::En); // the default area, whose roads are not kept
    let data = vm.report_data();
    assert!(!data.pages[1].iter().any(|b| matches!(b, Block::Table { .. })));
    assert!(texts(&data.pages[1]).join("\n").contains("There is nothing to report"));
}

#[test]
fn no_problems_and_no_notices_says_none_found_with_pass() {
    let (vm, ..) = sample_in(Locale::En);
    let page = texts(&vm.report_data().pages[1]).join("\n");
    assert!(page.contains("No network problems and no notices were found: Pass"), "{page}");
}

#[test]
fn a_long_area_name_is_kept_whole() {
    let name = "A very long area name that goes on and on past any sensible width, Saint-Jean-Baptiste-de-la-Salle-des-Neiges, Québec, Canada";
    let built = crate::reporting::vm::report::build(
        &crate::reporting::vm::report::Facts { area: name.to_string(), ..Default::default() },
        "1.0.0",
        0,
        &cityloom_util_text_model::word_testing::i18n_for(Locale::En),
    );
    assert!(matches!(&built.pages[0][0], Block::Heading { level: 1, text } if text == name));
}

// ---- the pages of the changed places ----

/// A street of the sample city with its first piece made `by` wider, written as another page would.
fn widen_street(storage: &Rc<MemoryStorage>, uid: u32, by: i32) {
    let store = CityStore::sample(storage.clone());
    let mut e = store.open().street_editor(uid, 0).unwrap();
    let u = e.view().segments[0].uid;
    e.set_width(u, e.view().segments[0].width_mm + by);
    assert!(store.write_street(uid, e.snapshot()));
}

fn change_junction(storage: &Rc<MemoryStorage>, uid: u32) {
    let store = CityStore::sample(storage.clone());
    let mut j = store.open().junction_editor(uid, 0).unwrap();
    let next = (j.snapshot().control + 1) % crate::junction::model::CONTROLS.len();
    assert!(j.set_control(next));
    assert!(store.write_junction(uid, j.snapshot()));
}

fn a_street(vm: &MapVm) -> u32 {
    vm.view().edges.iter().find(|e| !e.freeway).unwrap().uid
}

/// The pages of the changed places: after the cover and the summary, before the review pages and the appendix.
fn without_sources(pages: Vec<Vec<Block>>) -> Vec<Vec<Block>> {
    pages.into_iter().filter(|p| !matches!(p.first(), Some(Block::Heading { level: 2, text }) if text.starts_with("Sources"))).collect()
}

fn pages(vm: &Reported) -> Vec<Vec<Block>> {
    let all = without_sources(vm.report_data().pages);
    let end = all.len().saturating_sub(REVIEW_PAGES).max(2);
    all[2..end].to_vec()
}

fn figures(page: &[Block]) -> Vec<&cityloom_report::Captioned> {
    page.iter().flat_map(|b| if let Block::Figures { items } = b { items.iter().collect() } else { Vec::new() }).collect()
}

fn tables(page: &[Block]) -> Vec<(&Vec<String>, &Vec<Vec<String>>)> {
    page.iter().filter_map(|b| if let Block::Table { head, rows, .. } = b { Some((head, rows)) } else { None }).collect()
}

#[test]
fn one_page_per_edited_place_and_none_for_unedited() {
    let (vm, _, _, storage) = sample_in(Locale::En);
    assert!(pages(&vm).is_empty());
    let street = a_street(&vm);
    widen_street(&storage, street, 300);
    vm.reload();
    assert_eq!(pages(&vm).len(), 1);
    let junction = vm.view().nodes.iter().find(|n| n.junction).unwrap().uid;
    change_junction(&storage, junction);
    vm.reload();
    let p = pages(&vm);
    assert_eq!(p.len(), vm.view().edited);
    assert_eq!(p.len(), 2);
}

#[test]
fn no_edit_gives_no_place_pages() {
    let (vm, ..) = sample_in(Locale::En);
    assert_eq!(without_sources(vm.report_data().pages).len(), 2 + REVIEW_PAGES);
}

#[test]
fn the_street_page_has_before_and_after_figures_with_captions() {
    let (vm, _, _, storage) = sample_in(Locale::En);
    widen_street(&storage, a_street(&vm), 300);
    vm.reload();
    let page = &pages(&vm)[0];
    assert!(matches!(&page[0], Block::Heading { .. }));
    let f = figures(page);
    assert_eq!(f.len(), 2);
    assert_eq!((f[0].caption.as_str(), f[1].caption.as_str()), ("Before", "After"));
    assert!(f.iter().all(|c| !c.alt.is_empty() && !c.figure.items.is_empty()));
    assert_ne!(f[0].figure, f[1].figure);
    assert!(texts(page).join("\n").contains("Width:"), "{:?}", texts(page));
}

#[test]
fn the_width_table_gives_before_and_after_shares() {
    let (vm, _, _, storage) = sample_in(Locale::En);
    widen_street(&storage, a_street(&vm), 300);
    vm.reload();
    let page = &pages(&vm)[0];
    let (head, rows) = tables(page)[0];
    assert_eq!(head.as_slice(), ["Mode", "Before", "After"]);
    assert_eq!(rows.len(), 5);
    assert_eq!(rows[0][0], "Walking");
    assert!(rows.iter().all(|r| r[1].contains('%') && r[2].contains('%')));
    assert!(rows.iter().any(|r| r[1] != r[2]), "{rows:?}");
}

#[test]
fn a_failing_check_is_a_fail_row_and_a_passing_place_says_all_pass() {
    let (vm, _, _, storage) = sample_in(Locale::En);
    let street = a_street(&vm);
    widen_street(&storage, street, 8000);
    vm.reload();
    assert!(vm.view().failing > 0);
    let page = &pages(&vm)[0];
    let (head, fails) = tables(page).into_iter().find(|(h, _)| h[0] == "Check").expect("a checks table");
    assert_eq!(head.as_slice(), ["Check", "Before", "After", "Detail"]);
    assert!(fails.iter().any(|r| r[1] == "Pass" && r[2] == "Fail" && !r[3].is_empty()), "an edit that breaks a check: {fails:?}");
    assert!(fails.iter().all(|r| r[1] == "Fail" || r[2] == "Fail"), "{fails:?}");
    assert!(texts(page).join("\n").contains("Before is the layout as imported"));
    let (vm, _, _, storage) = sample_in(Locale::En);
    let store = CityStore::sample(storage.clone());
    let street = a_street(&vm);
    let mut e = store.open().street_editor(street, 0).unwrap();
    assert!(e.set_speed(Some(30)));
    assert!(store.write_street(street, e.snapshot()));
    vm.reload();
    assert_eq!(vm.view().failing, 0);
    let page = &pages(&vm)[0];
    assert!(!tables(page).iter().any(|(h, _)| h[0] == "Check"));
    assert!(texts(page).join("\n").contains("pass: Pass."), "{:?}", texts(page));
}

fn pairs<'a>(said: &'a cityloom_util_text_model::said::Said, states: &[(Option<bool>, Option<bool>)]) -> Vec<crate::reporting::vm::report::CheckPair<'a>> {
    states.iter().map(|&(before, after)| crate::reporting::vm::report::CheckPair { id: "x", before, after, label: said, detail: said }).collect()
}

#[test]
fn more_than_eight_failing_checks_are_cut_with_a_count() {
    let said = cityloom_util_text_model::said::Said::new("report-pass");
    let checks = pairs(&said, &[(Some(true), Some(false)); 11]);
    let blocks = crate::reporting::vm::report::checks_block(
        &checks,
        &cityloom_util_text_model::word_testing::i18n_for(Locale::En),
        cityloom_util_text_model::units::Units::Metres,
    );
    let (_, rows) = tables(&blocks)[0];
    assert_eq!(rows.len(), 9);
    assert_eq!(rows[8][0], "3 more failing checks");
    assert_eq!(rows[..8].iter().filter(|r| r[1] == "Pass" && r[2] == "Fail").count(), 8);
}

#[test]
fn the_checks_table_puts_before_beside_after_and_lists_a_check_failing_in_either() {
    let said = cityloom_util_text_model::said::Said::new("report-pass");
    let checks =
        pairs(&said, &[(Some(false), Some(true)), (Some(true), Some(false)), (Some(false), Some(false)), (Some(true), Some(true)), (Some(false), None)]);
    let blocks = crate::reporting::vm::report::checks_block(
        &checks,
        &cityloom_util_text_model::word_testing::i18n_for(Locale::En),
        cityloom_util_text_model::units::Units::Metres,
    );
    let (_, rows) = tables(&blocks)[0];
    let states: Vec<(&str, &str)> = rows.iter().map(|r| (r[1].as_str(), r[2].as_str())).collect();
    // those failing now first, then those that only failed before; the passing one is not listed
    assert_eq!(states, [("Pass", "Fail"), ("Fail", "Fail"), ("Fail", "Pass"), ("Fail", "n/a")]);
    assert!(!rows[0][3].is_empty() && !rows[1][3].is_empty(), "a failing After result has its detail");
    assert!(rows[2][3].is_empty() && rows[3][3].is_empty());
}

#[test]
fn the_plural_messages_read_right_in_french_for_zero_one_and_many() {
    let fr = cityloom_util_text_model::word_testing::i18n_for(Locale::FrCa);
    let line =
        |added: i64, removed: i64| fr.tr_now("report-place-pieces", &cityloom_util_text_model::i18n::Args::new().num("added", added).num("removed", removed));
    assert_eq!(line(2, 0), "Éléments\u{a0}: 2 ajoutés, 0 retiré.");
    assert_eq!(line(0, 1), "Éléments\u{a0}: 0 ajouté, 1 retiré.");
    assert_eq!(line(1, 1), "Éléments\u{a0}: 1 ajouté, 1 retiré.");
    let pass = |n: i64| fr.tr_now("report-place-all-pass", &cityloom_util_text_model::i18n::Args::new().num("n", n).str("result", "Réussite"));
    assert_eq!(pass(0), "0 vérification réussie\u{a0}: Réussite.");
    assert_eq!(pass(1), "1 vérification réussie\u{a0}: Réussite.");
    assert_eq!(pass(5), "5 vérifications réussies\u{a0}: Réussite.");
}

#[test]
fn a_junction_that_cannot_be_drawn_gets_a_text_page() {
    let (vm, _, _, storage) = sample_in(Locale::En);
    let junction = vm.view().nodes.iter().find(|n| n.junction).unwrap().uid;
    change_junction(&storage, junction);
    let store = CityStore::sample(storage.clone());
    let city = store.open();
    let mut view = city.view(0);
    let plain = view.nodes.iter().position(|n| !n.junction).expect("a node that is no junction");
    view.nodes[plain].junction = true;
    view.nodes[plain].edited = true;
    let (pages, left, _) = crate::reporting::vm::report::place_pages(&city, &view, 0, &vm.i18n(), vm.units());
    assert_eq!(left, 0);
    let undrawn = pages.iter().find(|p| texts(p).join("\n").contains("could not be drawn")).expect("a text page");
    assert!(matches!(&undrawn[0], Block::Heading { .. }));
    assert!(figures(undrawn).is_empty() && tables(undrawn).is_empty());
    assert!(pages.iter().any(|p| !figures(p).is_empty()), "the junction that can be drawn has figures");
}

#[test]
fn a_junction_page_says_the_control_before_and_after() {
    let (vm, _, _, storage) = sample_in(Locale::En);
    change_junction(&storage, vm.view().nodes.iter().find(|n| n.junction).unwrap().uid);
    vm.reload();
    let page = &pages(&vm)[0];
    assert_eq!(figures(page).len(), 2);
    assert!(texts(page).join("\n").contains("Control:"), "{:?}", texts(page));
}

/// The page with its checks replaced by the worst case: `MAX_FAILING_ROWS` plus three failing checks, each with a long
/// detail, so that the table is as long as a page's table gets.
fn with_worst_checks(mut page: Vec<Block>, i18n: &cityloom_util_text_model::i18n::I18n) -> Vec<Block> {
    use cityloom_util_text_model::said::{Arg, Said};
    let keep = page.iter().rposition(|b| matches!(b, Block::Figures { .. }) || matches!(b, Block::Table { head, .. } if head.len() == 3)).unwrap();
    page.truncate(keep + 1);
    let long =
        |n: usize| Said::new("city-name").with("name", Arg::Text(format!("Détail {n}\u{a0}: ").to_string() + &"un texte très long qui continue ".repeat(8)));
    let (label, detail): (Vec<Said>, Vec<Said>) = (0..crate::reporting::vm::report::MAX_FAILING_ROWS + 3).map(|n| (long(n), long(n))).unzip();
    let checks: Vec<_> = label
        .iter()
        .zip(&detail)
        .map(|(l, d)| crate::reporting::vm::report::CheckPair { id: "x", before: Some(true), after: Some(false), label: l, detail: d })
        .collect();
    page.extend(crate::reporting::vm::report::checks_block(&checks, i18n, cityloom_util_text_model::units::Units::Metres));
    page
}

fn written_text(pages: Vec<Vec<Block>>, lang: &str) -> String {
    let data = ReportData { lang: lang.to_string(), title: "Rapport".to_string(), pages };
    let bytes = cityloom_report_pdf::write_pdf(
        &data,
        include_bytes!("../../../../../web/fonts/NotoSans-Regular.ttf"),
        include_bytes!("../../../../../web/fonts/NotoSans-Bold.ttf"),
    )
    .expect("a place page is written whole: the writer fails on a line it would cut");
    let doc = lopdf::Document::load_mem(&bytes).unwrap();
    let numbers: Vec<u32> = doc.get_pages().keys().copied().collect();
    doc.extract_text(&numbers).unwrap()
}

#[test]
fn the_whole_report_of_the_sample_city_is_written_in_both_languages() {
    for (locale, tag, heading) in [(Locale::En, "en", "Appendix"), (Locale::FrCa, "fr-CA", "Annexe")] {
        let (vm, ..) = sample_in(locale);
        let text = written_text(vm.report_data().pages, tag);
        assert!(text.contains(heading), "{text}");
    }
}

#[test]
fn review_pages_full_of_findings_are_written_whole_in_both_languages() {
    use crate::map::model::report_input::AreaStreet;
    use crate::restriction::model::{Conflict, Restriction};
    use cityloom_map_plugin::network::{Check, NetworkFinding, NetworkReport, Place, PlaceKind, Severity};
    use cityloom_util_text_model::said::Said;
    for (locale, tag) in [(Locale::En, "en"), (Locale::FrCa, "fr-CA")] {
        let i18n = cityloom_util_text_model::word_testing::i18n_for(locale);
        let place = |uid| Place { kind: PlaceKind::Street, uid, name: Said::new("city-unnamed") };
        let network = NetworkReport {
            findings: Check::ALL
                .iter()
                .flat_map(|&rule| {
                    (0..crate::reporting::review::MAX_ROWS + 3).map(move |_| NetworkFinding {
                        rule,
                        severity: Severity::Problem,
                        said: Said::new("net-crossing-missing"),
                        places: (0..6).map(place).collect(),
                    })
                })
                .collect(),
            unreadable: 7,
            routes: (0..crate::reporting::review::MAX_ROUTE_ROWS + 3)
                .map(|n| cityloom_map_plugin::network::RouteCoverage {
                    name: n.to_string(),
                    agency: "Société de transport de Montréal".into(),
                    length_mm: 12_000_000,
                    lane_mm: 3_000_000,
                    imported_mm: 0,
                })
                .collect(),
            route_stops: Vec::new(),
        };
        let rule = Rule::SpeedLimit { kmh: 30 };
        let areas: Vec<_> = (0..5)
            .map(|i| {
                let streets = (0..crate::reporting::review::MAX_AREA_STREETS as u32 + 4)
                    .map(|u| AreaStreet {
                        area: format!("r{i}"),
                        uid: u,
                        href: String::new(),
                        name: Said::new("city-unnamed"),
                        rule,
                        conflicts: vec![Conflict::Speed { kmh: 60 }],
                        speed_unknown: false,
                    })
                    .collect();
                (Restriction { id: format!("r{i}"), name: "Zone de la très longue rue Saint-Jean-Baptiste".into(), rule, ring: vec![] }, streets)
            })
            .collect();
        let units = cityloom_util_text_model::units::Units::Metres;
        let pages = vec![
            [crate::reporting::review::network_page(&network, &i18n, units), crate::reporting::review::area_page(&areas, &i18n, units)].concat(),
            crate::reporting::review::appendix(&i18n),
        ];
        let text = written_text(pages, tag);
        assert!(!text.is_empty());
    }
}

#[test]
fn the_worst_street_page_and_junction_page_are_written_whole_in_fr_ca() {
    let (vm, _, _, storage) = sample_in(Locale::FrCa);
    let street = a_street(&vm);
    widen_street(&storage, street, 8000);
    change_junction(&storage, vm.view().nodes.iter().find(|n| n.junction).unwrap().uid);
    let city = CityStore::sample(storage.clone()).open();
    let mut view = city.view(0);
    view.edges.iter_mut().find(|e| e.uid == street).unwrap().zones = 3;
    let (pages, _, _) = crate::reporting::vm::report::place_pages(&city, &view, 0, &vm.i18n(), vm.units());
    assert_eq!(pages.len(), 2);
    let i18n = vm.i18n();
    let worst: Vec<Vec<Block>> = pages.into_iter().map(|p| with_worst_checks(p, &i18n)).collect();
    for page in worst {
        let text = written_text(vec![page], "fr-CA");
        assert!(text.contains("Détail 0"), "{text}");
        assert!(text.contains("Détail 7"), "the eighth row is kept");
        assert!(text.contains("3 autres vérifications"), "the count of the rest is kept: {text}");
    }
}

#[test]
fn more_than_forty_edited_places_give_forty_pages_and_a_note() {
    assert_eq!(crate::reporting::vm::report::MAX_PLACES, 40);
    let (vm, _, _, storage) = sample_in(Locale::En);
    let streets: Vec<u32> = vm.view().edges.iter().take(3).map(|e| e.uid).collect();
    for s in &streets {
        widen_street(&storage, *s, 100);
    }
    vm.reload();
    let city = CityStore::sample(storage.clone()).open();
    let view = city.view(0);
    let (pages, left, _) = crate::reporting::vm::report::place_pages_up_to(2, &city, &view, 0, &vm.i18n(), vm.units());
    assert_eq!((pages.len(), left), (2, view.edited - 2));
    let facts = crate::reporting::vm::report::Facts { places: 5, edited: 3, place_pages: pages, left_out: left, ..Default::default() };
    let data = crate::reporting::vm::report::build(&facts, "1.0.0", 0, &cityloom_util_text_model::word_testing::i18n_for(Locale::En));
    // The facts carry no review pages, so only the appendix follows the two changed places.
    assert_eq!(without_sources(data.pages.clone()).len(), 4 + 1);
    assert!(texts(&data.pages[1]).join("\n").contains("not shown"), "{:?}", texts(&data.pages[1]));
}

fn list_items(page: &[Block]) -> Option<&Vec<String>> {
    page.iter().find_map(|b| if let Block::List { items } = b { Some(items) } else { None })
}

/// The street's claims, as the city now keeps it.
fn street_claims_of(storage: &Rc<MemoryStorage>, uid: u32) -> Vec<cityloom_util_design_model::claims::Claim> {
    let city = CityStore::sample(storage.clone()).open();
    let (before, after) = (city.street_editor_today(uid, 0).unwrap(), city.street_editor(uid, 0).unwrap());
    crate::street::model::claims::claims(&before.view(), &before.snapshot(), &after.view(), &after.snapshot(), None)
}

/// The street's claims as the page offers them, worded in English.
fn offered_claims(storage: &Rc<MemoryStorage>, uid: u32) -> Vec<String> {
    let claims = street_claims_of(storage, uid);
    let i18n = cityloom_util_text_model::word_testing::i18n_for(Locale::En);
    claims
        .iter()
        .map(|c| {
            cityloom_util_text_model::said::say_now(&i18n, cityloom_util_text_model::units::Units::Metres, &cityloom_util_design_model::claims::with_meets(c))
        })
        .collect()
}

/// A street widened by a whole sidewalk's worth and given a speed limit: several claims.
fn change_street(storage: &Rc<MemoryStorage>, uid: u32) {
    widen_street(storage, uid, 3000);
    let store = CityStore::sample(storage.clone());
    let mut e = store.open().street_editor(uid, 0).unwrap();
    let speed = if e.view().speed_kmh == Some(30) { 40 } else { 30 };
    assert!(e.set_speed(Some(speed)));
    assert!(store.write_street(uid, e.snapshot()));
}

#[test]
fn a_changed_street_page_opens_with_its_first_three_claims() {
    use crate::street::model::{GreenForm, GreenKind};
    let (vm, _, _, storage) = sample_in(Locale::En);
    let street = a_street(&vm);
    change_street(&storage, street);
    let store = CityStore::sample(storage.clone());
    let mut e = store.open().street_editor(street, 0).unwrap();
    e.add_green_clear(&GreenForm::new(GreenKind::Bed)).expect("a bed fits");
    e.add_calming(crate::street::model::CalmingKind::Table, 10_000, 7_000).expect("a raised table fits");
    assert!(store.write_street(street, e.snapshot()));
    vm.reload();
    let offered = offered_claims(&storage, street);
    assert!(offered.len() > 3, "the change makes more claims than the page shows: {offered:?}");
    let page = &pages(&vm)[0];
    assert!(matches!(&page[0], Block::Heading { .. }));
    let Block::List { items } = &page[1] else { panic!("the claims follow the heading: {page:?}") };
    assert_eq!(items, &offered.iter().take(3).cloned().collect::<Vec<_>>(), "never chosen: the first three, most telling first");
}

#[test]
fn a_chosen_order_and_note_lead_the_page() {
    use cityloom_util_design_model::claims::{Choice, Chosen};
    let (vm, _, _, storage) = sample_in(Locale::En);
    let street = a_street(&vm);
    change_street(&storage, street);
    let claims = street_claims_of(&storage, street);
    let (first, second) = (claims[0].key, claims[1].key);
    let choice = Choice { chosen: vec![Chosen { key: second, note: "For the school".into() }, Chosen { key: first, note: String::new() }], transit: None };
    assert!(CityStore::sample(storage.clone()).write_street_claims(street, None, Some(choice)));
    vm.reload();
    let offered = offered_claims(&storage, street);
    let items = list_items(&pages(&vm)[0]).expect("a list").clone();
    assert_eq!(items, [format!("{} — For the school", offered[1]), offered[0].clone()]);
}

/// The figures a design keeps: one feed, fetched 2026-12-21.
fn feed_dates() -> Vec<cityloom_util_design_model::place_facts::FeedDate> {
    vec![cityloom_util_design_model::place_facts::FeedDate { feed: "f-a".into(), version: "v1".into(), date: "2026-12-21".into() }]
}

#[test]
fn a_transit_claim_is_printed_from_the_figures_the_design_keeps_with_their_source() {
    use cityloom_util_design_model::claims::{Choice, Chosen, ClaimKey, ClaimKind};
    use cityloom_util_design_model::place_facts::{PlaceRoute, StreetPlaceFacts, TransitCopy};
    let (vm, _, _, storage) = sample_in(Locale::En);
    let street = a_street(&vm);
    change_street(&storage, street);
    let store = CityStore::sample(storage.clone());
    let mut e = store.open().street_editor(street, 0).unwrap();
    assert!(e.add(cityloom_util_text_model::catalogue::kind_index("bus").unwrap(), 1) != 0);
    assert!(store.write_street(street, e.snapshot()));
    let route = PlaceRoute {
        id: "24".into(),
        reference: "24".into(),
        agency: "STM".into(),
        feed: Some("f-a".into()),
        forward: true,
        backward: true,
        hourly: Some(([600; 6], [600; 6])),
    };
    let street_facts = StreetPlaceFacts { sources: feed_dates(), routes: vec![route], stops: Vec::new() };
    // chosen, with words on another claim: both are printed
    let chosen = [(ClaimKind::BusLane, "School side"), (ClaimKind::Speed, "Slower")];
    let chosen = chosen.map(|(kind, note)| Chosen { key: ClaimKey::of(kind), note: note.into() }).to_vec();
    let choice = Choice { chosen, transit: Some(TransitCopy { street: Some(street_facts), junction: None }) };
    assert!(CityStore::sample(storage.clone()).write_street_claims(street, None, Some(choice)));
    vm.reload();
    let items = list_items(&pages(&vm)[0]).expect("a list").clone();
    assert_eq!(items.len(), 2, "{items:?}");
    assert!(items[0].starts_with("Bus lane: route 24, "), "{items:?}");
    assert!(items[0].ends_with(" (STM, schedule of 2026-12-21) — School side"), "{items:?}");
    assert!(items[1].starts_with("Speed limit") && items[1].ends_with(" — Slower"), "{items:?}");
    let city = CityStore::sample(storage.clone()).open();
    let fr = cityloom_util_text_model::word_testing::i18n_for(Locale::FrCa);
    let (french, _, _) = crate::reporting::vm::report::place_pages(&city, &city.view(0), 0, &fr, vm.units());
    let items = list_items(&french[0]).expect("a list");
    assert!(items[0].ends_with(" (STM, horaire du 2026-12-21) — School side"), "{items:?}");
}

/// A bus lane on each of `streets`, its claim chosen from figures of `feed` as fetched on `date`.
fn bus_lanes(vm: &Reported, storage: &Rc<MemoryStorage>, streets: &[(u32, &str, &str)]) {
    use cityloom_util_design_model::claims::{Choice, Chosen, ClaimKey, ClaimKind};
    use cityloom_util_design_model::place_facts::{FeedDate, PlaceRoute, StreetPlaceFacts, TransitCopy};
    for &(street, feed, date) in streets {
        let store = CityStore::sample(storage.clone());
        let mut e = store.open().street_editor(street, 0).unwrap();
        assert!(e.add(cityloom_util_text_model::catalogue::kind_index("bus").unwrap(), 1) != 0);
        assert!(store.write_street(street, e.snapshot()));
        let route = PlaceRoute {
            id: "24".into(),
            reference: "24".into(),
            agency: "STM".into(),
            feed: Some(feed.into()),
            forward: true,
            backward: true,
            hourly: Some(([600; 6], [600; 6])),
        };
        let sources = vec![FeedDate { feed: feed.into(), version: "v1".into(), date: date.into() }];
        let facts = StreetPlaceFacts { sources, routes: vec![route], stops: Vec::new() };
        let chosen = vec![Chosen { key: ClaimKey::of(ClaimKind::BusLane), note: String::new() }];
        let choice = Choice { chosen, transit: Some(TransitCopy { street: Some(facts), junction: None }) };
        assert!(CityStore::sample(storage.clone()).write_street_claims(street, None, Some(choice)));
    }
    vm.reload();
}

/// The paragraphs of the Sources pages about the transit feeds, whose heading is `heading`.
fn feed_lines(vm: &Reported, heading: &str) -> Vec<String> {
    let blocks: Vec<Block> = vm.report_data().pages.into_iter().flatten().collect();
    let Some(at) = blocks.iter().position(|b| matches!(b, Block::Heading { level: 3, text } if text == heading)) else { return Vec::new() };
    blocks[at + 1..]
        .iter()
        .map_while(|b| match b {
            Block::Paragraph { text } if !text.starts_with("Every other rule") && !text.starts_with("Toutes les autres") => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn two_streets(vm: &Reported) -> [u32; 2] {
    let mut streets = vm.view().edges.iter().filter(|e| !e.freeway).map(|e| e.uid).collect::<Vec<_>>().into_iter();
    [streets.next().unwrap(), streets.next().unwrap()]
}

const STM: &str = "f-f25d-socitdetransportdemontral";

#[test]
fn the_sources_pages_list_each_feed_a_printed_claim_rests_on_once_with_its_licence() {
    let (vm, _, _, storage) = sample_in(Locale::En);
    let [first, second] = two_streets(&vm);
    bus_lanes(&vm, &storage, &[(first, STM, "2026-12-21"), (second, STM, "2026-12-21")]);
    let feed = cityloom_util_design_model::place_facts::feeds().into_iter().find(|f| f.id == STM).unwrap();
    let lines = feed_lines(&vm, "Transit data");
    assert_eq!(lines, [format!("{}, schedule of 2026-12-21. Licence: {} {}", feed.agency, feed.licence, feed.licence_url)]);
}

#[test]
fn a_feed_the_design_keeps_but_no_printed_claim_uses_is_not_listed() {
    use cityloom_util_design_model::place_facts::{FeedDate, PlaceRoute};
    let (vm, _, _, storage) = sample_in(Locale::En);
    let [first, _] = two_streets(&vm);
    bus_lanes(&vm, &storage, &[(first, STM, "2026-12-21")]);
    let store = CityStore::sample(storage.clone());
    let mut choice = store.open().street_claims(first, None).unwrap();
    let facts = choice.transit.as_mut().unwrap().street.as_mut().unwrap();
    // a route that runs neither way along the street: its feed is kept with the design, and no claim names it
    facts.routes.push(PlaceRoute { id: "9".into(), reference: "9".into(), agency: "exo".into(), feed: Some("f-idle".into()), ..Default::default() });
    facts.sources.push(FeedDate { feed: "f-idle".into(), version: "v1".into(), date: "2026-12-21".into() });
    assert!(store.write_street_claims(first, None, Some(choice)));
    vm.reload();
    let lines = feed_lines(&vm, "Transit data");
    assert!(lines.len() == 1 && !lines[0].starts_with("f-idle"), "{lines:?}");
}

#[test]
fn a_french_report_says_in_french_what_is_not_the_name_of_a_licence() {
    for (part, french) in [("RTC", "les conditions propres à l’agence"), ("Levis", "CC BY 4.0, usage non commercial seulement")] {
        let (vm, _, _, storage) = sample_in(Locale::FrCa);
        let [first, _] = two_streets(&vm);
        let feed = cityloom_util_design_model::place_facts::feeds()
            .into_iter()
            .find(|f| if part == "RTC" { f.licence.contains("own licence") } else { f.licence.contains("non-commercial") })
            .unwrap();
        bus_lanes(&vm, &storage, &[(first, &feed.id, "2026-12-21")]);
        let lines = feed_lines(&vm, "Données de transport en commun");
        assert!(lines[0].contains(&format!("Licence\u{a0}: {french} https://")) || lines[0].contains(&format!("Licence\u{a0}: {french} http://")), "{lines:?}");
    }
}

#[test]
fn a_feeds_fixed_wording_is_printed_and_in_french_the_line_is_french() {
    let (vm, _, _, storage) = sample_in(Locale::FrCa);
    let [first, _] = two_streets(&vm);
    let feed = cityloom_util_design_model::place_facts::feeds().into_iter().find(|f| f.credit.is_some()).unwrap();
    bus_lanes(&vm, &storage, &[(first, &feed.id, "2026-12-21")]);
    let lines = feed_lines(&vm, "Données de transport en commun");
    assert!(lines[0].starts_with(&format!("{}, horaire du 2026-12-21. Licence\u{a0}: ", feed.agency)), "{lines:?}");
    assert!(lines[0].ends_with(&feed.licence_url), "nothing runs on from the address: {lines:?}");
    assert_eq!(lines[1..], [feed.credit.clone().unwrap()]);
}

#[test]
fn a_feed_no_longer_in_the_list_is_still_named() {
    let (vm, _, _, storage) = sample_in(Locale::En);
    let [first, _] = two_streets(&vm);
    bus_lanes(&vm, &storage, &[(first, "f-gone", "2026-12-21")]);
    assert_eq!(feed_lines(&vm, "Transit data"), ["f-gone, schedule of 2026-12-21. Its licence is not in this version’s list of feeds."]);
}

#[test]
fn figures_a_design_keeps_name_no_feed_where_no_transit_claim_is_chosen() {
    use cityloom_util_design_model::claims::{Choice, Chosen, ClaimKey, ClaimKind};
    let (vm, _, _, storage) = sample_in(Locale::En);
    let [first, _] = two_streets(&vm);
    change_street(&storage, first);
    bus_lanes(&vm, &storage, &[(first, STM, "2026-12-21")]);
    let store = CityStore::sample(storage.clone());
    let kept = store.open().street_claims(first, None).unwrap();
    let speed = vec![Chosen { key: ClaimKey::of(ClaimKind::Speed), note: String::new() }];
    assert!(store.write_street_claims(first, None, Some(Choice { chosen: speed, ..kept })));
    vm.reload();
    assert_eq!(list_items(&pages(&vm)[0]).map(Vec::len), Some(1));
    assert_eq!(feed_lines(&vm, "Transit data"), Vec::<String>::new());
}

#[test]
fn with_no_transit_claim_printed_the_sources_pages_name_no_feed() {
    let (vm, _, _, storage) = sample_in(Locale::En);
    let [first, _] = two_streets(&vm);
    change_street(&storage, first);
    vm.reload();
    assert_eq!(feed_lines(&vm, "Transit data"), Vec::<String>::new());
}

#[test]
fn a_junctions_transit_claim_is_printed_for_the_streets_the_kept_figures_name() {
    use cityloom_util_design_model::claims::{Choice, Chosen, ClaimKey, ClaimKind};
    use cityloom_util_design_model::place_facts::{ArmRoute, JunctionPlaceFacts, TransitCopy};
    let (vm, _, _, storage) = sample_in(Locale::En);
    let node = vm.view().nodes.iter().find(|n| n.junction).unwrap().uid;
    let store = CityStore::sample(storage.clone());
    let mut j = store.open().junction_editor(node, 0).unwrap();
    let uids: Vec<u32> = j.current().arms.iter().map(|a| a.uid).collect();
    assert!(uids.iter().any(|&uid| j.set_approach(uid, 2)), "a queue jump on some street");
    assert!(store.write_junction(node, j.snapshot()));
    let city = CityStore::sample(storage.clone()).open();
    let route = |from: String| ArmRoute { from, reference: "24".into(), feed: "f-a".into(), agency: "STM".into() };
    let routes = j.current().arms.iter().filter_map(|a| city.street_key(a.edge)).map(route).collect();
    let copy = TransitCopy { street: None, junction: Some(JunctionPlaceFacts { sources: feed_dates(), routes }) };
    let chosen = vec![Chosen { key: ClaimKey::of(ClaimKind::QueueJump), note: String::new() }];
    assert!(CityStore::sample(storage.clone()).write_junction_claims(node, None, Some(Choice { chosen, transit: Some(copy) })));
    vm.reload();
    let items = list_items(&pages(&vm)[0]).expect("a list").clone();
    assert_eq!(items.len(), 1, "{items:?}");
    assert!(items[0].starts_with("Queue jump"), "{items:?}");
    assert!(items[0].ends_with("route 24. (STM, schedule of 2026-12-21)"), "{items:?}");
    assert_eq!(feed_lines(&vm, "Transit data"), ["f-a, schedule of 2026-12-21. Its licence is not in this version’s list of feeds."]);
}

#[test]
fn an_empty_choice_puts_no_list() {
    use cityloom_util_design_model::claims::Choice;
    let (vm, _, _, storage) = sample_in(Locale::En);
    let street = a_street(&vm);
    change_street(&storage, street);
    assert!(CityStore::sample(storage.clone()).write_street_claims(street, None, Some(Choice::default())));
    vm.reload();
    assert_eq!(list_items(&pages(&vm)[0]), None, "every claim dropped: no list");
}

#[test]
fn a_changed_junction_page_opens_with_its_claim() {
    let (vm, _, _, storage) = sample_in(Locale::En);
    change_junction(&storage, vm.view().nodes.iter().find(|n| n.junction).unwrap().uid);
    vm.reload();
    let page = &pages(&vm)[0];
    let Block::List { items } = &page[1] else { panic!("the claims follow the heading: {page:?}") };
    assert_eq!(items.len(), 1, "{items:?}");
    assert!(items[0].starts_with("Control: "), "{items:?}");
}

#[test]
fn a_junction_page_follows_its_saved_choice() {
    use cityloom_util_design_model::claims::{Choice, Chosen, ClaimKey, ClaimKind};
    let (vm, _, _, storage) = sample_in(Locale::En);
    let node = vm.view().nodes.iter().find(|n| n.junction).unwrap().uid;
    change_junction(&storage, node);
    let note = Choice { chosen: vec![Chosen { key: ClaimKey::of(ClaimKind::Control), note: "Safer at night".into() }], transit: None };
    assert!(CityStore::sample(storage.clone()).write_junction_claims(node, None, Some(note)));
    vm.reload();
    let items = list_items(&pages(&vm)[0]).expect("a list").clone();
    assert!(items.len() == 1 && items[0].ends_with(" — Safer at night"), "{items:?}");
    assert!(CityStore::sample(storage.clone()).write_junction_claims(node, None, Some(Choice::default())));
    vm.reload();
    assert_eq!(list_items(&pages(&vm)[0]), None, "every claim dropped: no list");
}

#[test]
fn a_chosen_claim_that_no_longer_holds_is_left_out_and_not_replaced() {
    use cityloom_util_design_model::claims::{Choice, Chosen, ClaimKey, ClaimKind};
    let (vm, _, _, storage) = sample_in(Locale::En);
    let street = a_street(&vm);
    change_street(&storage, street);
    let offered = offered_claims(&storage, street);
    let gone = Chosen { key: ClaimKey::of(ClaimKind::Transit), note: "Bus lane".into() };
    let first = street_claims_of(&storage, street)[0].key;
    let choice = Choice { chosen: vec![gone.clone(), Chosen { key: first, note: String::new() }], transit: None };
    assert!(CityStore::sample(storage.clone()).write_street_claims(street, None, Some(choice)));
    vm.reload();
    assert_eq!(list_items(&pages(&vm)[0]).expect("a list"), &vec![offered[0].clone()], "the one that holds, nothing added");
    assert!(CityStore::sample(storage.clone()).write_street_claims(street, None, Some(Choice { chosen: vec![gone], transit: None })));
    vm.reload();
    assert_eq!(list_items(&pages(&vm)[0]), None, "only a claim that no longer holds: no list");
}

#[test]
fn an_undrawable_junction_page_has_no_claims() {
    let (vm, _, _, storage) = sample_in(Locale::En);
    let node = vm.view().nodes.iter().find(|n| !n.junction).unwrap().uid;
    let city = CityStore::sample(storage.clone()).open();
    let mut view = city.view(0);
    let n = view.nodes.iter_mut().find(|n| n.uid == node).unwrap();
    n.junction = true;
    n.edited = true;
    let (pages, _, _) = crate::reporting::vm::report::place_pages(&city, &view, 0, &vm.i18n(), vm.units());
    let page = pages.iter().find(|p| texts(p).join("\n").contains("could not be drawn")).expect("the undrawn junction's page");
    assert_eq!(list_items(page), None, "{page:?}");
}

#[test]
fn the_claims_are_written_in_fr_ca() {
    let (vm, _, _, storage) = sample_in(Locale::FrCa);
    let street = a_street(&vm);
    change_street(&storage, street);
    vm.reload();
    let items = list_items(&pages(&vm)[0]).expect("a list").clone();
    assert!(items.iter().any(|i| i.contains("\u{a0}:")), "French spacing: {items:?}");
    assert!(!items.iter().any(|i| i.contains(" before") || i.contains(" after")), "no English: {items:?}");
}

#[test]
fn a_zoned_street_says_it_is_drawn_at_its_first_zone() {
    let (vm, _, _, storage) = sample_in(Locale::En);
    let street = a_street(&vm);
    widen_street(&storage, street, 300);
    let city = CityStore::sample(storage.clone()).open();
    let mut view = city.view(0);
    view.edges.iter_mut().find(|e| e.uid == street).unwrap().zones = 3;
    let (pages, _, _) = crate::reporting::vm::report::place_pages(&city, &view, 0, &vm.i18n(), vm.units());
    assert!(texts(&pages[0]).join("\n").contains("drawn at its first zone"));
    let (pages, _, _) = crate::reporting::vm::report::place_pages(&city, &city.view(0), 0, &vm.i18n(), vm.units());
    assert!(!texts(&pages[0]).join("\n").contains("first zone"));
}

#[test]
fn a_long_street_name_is_kept_whole_in_the_heading() {
    let (vm, _, _, storage) = sample_in(Locale::En);
    let street = a_street(&vm);
    widen_street(&storage, street, 300);
    let city = CityStore::sample(storage.clone()).open();
    let mut view = city.view(0);
    let long = "Avenue du Très Long Nom de Rue Qui Continue Encore et Encore Jusqu’à Dépasser La Largeur De La Page";
    view.edges.iter_mut().find(|e| e.uid == street).unwrap().called =
        cityloom_util_text_model::said::Said::new("city-name").with("name", cityloom_util_text_model::said::Arg::Text(long.to_string()));
    let (pages, _, _) = crate::reporting::vm::report::place_pages(&city, &view, 0, &vm.i18n(), vm.units());
    assert!(matches!(&pages[0][0], Block::Heading { text, .. } if text.contains(long)), "{:?}", pages[0][0]);
}

#[test]
fn the_pages_are_in_fr_ca_when_the_page_is_french() {
    let (vm, _, _, storage) = sample_in(Locale::FrCa);
    widen_street(&storage, a_street(&vm), 300);
    change_junction(&storage, vm.view().nodes.iter().find(|n| n.junction).unwrap().uid);
    vm.reload();
    let p = pages(&vm);
    let all: String = p.iter().flat_map(|pg| texts(pg)).collect::<Vec<_>>().join("\n");
    assert!(all.contains("Avant") && all.contains("Après") && all.contains("Largeur") && all.contains("Signalisation"), "{all}");
    assert!(!all.contains("Before") && !all.contains("Width"), "{all}");
    let f = figures(&p[1]);
    assert!(f.iter().all(|c| c.alt.contains("Avant") || c.alt.contains("Après")));
}

#[test]
fn download_report_saves_the_pdf_it_is_given() {
    let (vm, pdf, downloads, _) = sample_in(Locale::En);
    vm.download_report();
    let json = pdf.asked().remove(0);
    assert_eq!(serde_json::from_str::<ReportData>(&json).unwrap(), vm.report_data());
    assert!(pdf.answer_with(Ok(b"%PDF".to_vec())));
    let saved = downloads.saved();
    assert_eq!(saved.len(), 1);
    assert_eq!((saved[0].1.as_str(), saved[0].2.as_slice()), ("application/pdf", &b"%PDF"[..]));
    assert!(saved[0].0.starts_with("cityloom-") && saved[0].0.ends_with(".pdf") && !saved[0].0.contains(' '), "{}", saved[0].0);
}

#[test]
fn download_report_says_when_the_writer_fails() {
    let (ports, pdf, downloads) = test_ports_with_pdf();
    let said = Rc::new(cityloom_util_ports_model::ports::RecordingAnnouncer::default());
    let ports = Ports { announcer: said.clone(), ..ports };
    let vm = over_sample(ports, Locale::En);
    vm.download_report();
    pdf.answer_with(Err("boom".to_string()));
    assert!(downloads.saved().is_empty());
    let heard = said.take();
    assert_eq!(heard.len(), 1);
    assert!(heard[0].contains("could not be made"), "{heard:?}");
    // and the next try is allowed
    vm.download_report();
    assert_eq!(pdf.asked().len(), 1);
}

#[test]
fn download_report_says_when_the_file_cannot_be_saved() {
    let (ports, pdf, downloads) = test_ports_with_pdf();
    let said = Rc::new(cityloom_util_ports_model::ports::RecordingAnnouncer::default());
    let ports = Ports { announcer: said.clone(), ..ports };
    let vm = over_sample(ports, Locale::En);
    downloads.fail();
    vm.download_report();
    pdf.answer_with(Ok(b"%PDF".to_vec()));
    let heard = said.take();
    assert_eq!(heard.len(), 1);
    assert!(heard[0].contains("could not be made"), "{heard:?}");
}

#[test]
fn a_failed_report_shows_a_notice_that_the_next_attempt_clears() {
    let (ports, pdf, _downloads) = test_ports_with_pdf();
    let vm = over_sample(ports, Locale::En);
    assert!(!vm.report_failed());
    vm.download_report();
    assert!(!vm.report_failed());
    pdf.answer_with(Err("boom".to_string()));
    assert!(vm.report_failed());
    vm.download_report();
    assert!(!vm.report_failed(), "a new attempt starts with no notice");
    pdf.answer_with(Ok(b"%PDF".to_vec()));
    assert!(!vm.report_failed());
}

#[test]
fn a_report_that_cannot_be_saved_shows_the_notice_and_dismissing_clears_it() {
    let (ports, pdf, downloads) = test_ports_with_pdf();
    let vm = over_sample(ports, Locale::En);
    downloads.fail();
    vm.download_report();
    pdf.answer_with(Ok(b"%PDF".to_vec()));
    assert!(vm.report_failed());
    vm.dismiss_report_notice();
    assert!(!vm.report_failed());
}

#[test]
fn the_notice_is_drawn_as_visible_text_with_a_named_close_button_and_follows_the_language() {
    let (ports, pdf, _d) = test_ports_with_pdf();
    let vm = over_sample(ports, Locale::En);
    let none = map_html(|| view! { <ReportNotice vm=vm.report.clone()/> });
    assert!(!none.contains("could not be made"), "{none}");
    vm.download_report();
    pdf.answer_with(Err("boom".to_string()));
    let h = map_html(|| view! { <ReportNotice vm=vm.report.clone()/> });
    assert!(h.contains("role=\"status\"") && h.contains("The report could not be made. Try again."), "{h}");
    assert!(h.contains("<button") && h.contains("aria-label=\"Dismiss\""), "{h}");
    vm.i18n().set(Locale::FrCa);
    let h = map_html(|| view! { <ReportNotice vm=vm.report.clone()/> });
    assert!(h.contains("n’a pas pu être produit") && h.contains("aria-label=\"Fermer\""), "{h}");
}

#[test]
fn the_french_cover_gives_the_export_date_and_time_in_the_french_way() {
    let (vm, ..) = sample_in(Locale::FrCa);
    let joined = texts(&vm.report_data().pages[0]).join("\n");
    assert!(
        joined.contains("Date d’exportation\u{202f}: 2026-11-06 12\u{a0}h\u{a0}00 UTC")
            || joined.contains("Date d’exportation\u{a0}: 2026-11-06 12\u{a0}h\u{a0}00 UTC"),
        "{joined}"
    );
}

#[test]
fn a_second_download_while_one_runs_saves_one_file() {
    let (vm, pdf, downloads, _) = sample_in(Locale::En);
    vm.download_report();
    vm.download_report();
    assert_eq!(pdf.asked().len(), 1);
    pdf.answer_with(Ok(vec![1]));
    assert_eq!(downloads.saved().len(), 1);
}

fn facts() -> crate::reporting::vm::report::Facts {
    crate::reporting::vm::report::Facts { area: "Bendville".into(), streets: 2, junctions: 1, places: 3, problems: 2, notices: 3, ..Default::default() }
}

fn built(facts: &crate::reporting::vm::report::Facts, locale: Locale) -> ReportData {
    crate::reporting::vm::report::build(facts, "1.0.0", 0, &cityloom_util_text_model::word_testing::i18n_for(locale))
}

#[test]
fn problems_fail_notices_notice_and_the_none_found_line_is_absent() {
    let en = built(&facts(), Locale::En);
    let rows = table(&en);
    assert_eq!((rows[3][2].as_str(), rows[4][2].as_str()), ("Fail", "Notice"));
    assert_eq!((rows[3][1].as_str(), rows[4][1].as_str()), ("2", "3"));
    assert!(!texts(&en.pages[1]).join("\n").contains("were found"));
    let fr = built(&facts(), Locale::FrCa);
    let rows = table(&fr);
    assert_eq!((rows[3][2].as_str(), rows[4][2].as_str()), ("Échec", "À noter"));
}

#[test]
fn the_city_figure_uses_singular_and_plural() {
    let one = crate::reporting::vm::report::Facts { streets: 1, junctions: 1, ..facts() };
    assert_eq!(table(&built(&one, Locale::En))[0][1], "1 street, 1 junction");
    assert_eq!(table(&built(&facts(), Locale::En))[0][1], "2 streets, 1 junction");
}

#[test]
fn the_report_follows_a_switch_of_language() {
    let (vm, ..) = sample_in(Locale::En);
    vm.i18n().set(Locale::FrCa);
    assert_eq!(vm.report_data().lang, "fr-CA");
}

/// A profile called `name`, kept and chosen in `storage`, with the access width `access_mm`.
fn keep_profile(storage: &Rc<MemoryStorage>, name: &str, access_mm: i32) {
    let profiles = crate::standards::store::StandardsStore::new(storage.clone());
    let id = profiles.create(name).unwrap();
    let standards = crate::standards::model::Standards { access_lane_mm: access_mm, ..Default::default() };
    assert!(profiles.update(&id, standards).is_ok() && profiles.select(Some(&id)).is_ok());
}

#[test]
fn the_report_names_the_stored_profile_and_marks_the_rules_whose_figures_it_sets() {
    let _restore = crate::standards::model::Restore;
    let (vm, _, _, storage) = sample_in(Locale::En);
    let text = |vm: &Reported| format!("{:?}", vm.report_data().pages);
    let set_by = "Source: set by the standards profile";
    assert!(text(&vm).contains("The checks use the built-in standards.") && !text(&vm).contains(set_by));
    keep_profile(&storage, "Wide", 4_000);
    vm.reload();
    let report = text(&vm);
    assert!(report.contains(r#"The checks use the standard \"Wide\"."#), "on the cover");
    let access = &report[report.find("Room for emergency vehicles").expect("the access rule's sources")..];
    assert!(access[..access.find("Heading").unwrap_or(access.len())].contains(set_by), "{access}");
}
