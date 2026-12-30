//! The street page drawn over a real project, city and areas, as the composition root puts it together.

use crate::street::model::Editor;
use crate::street::view::{self, notes, page};
use crate::street::vm::StreetVm;
use crate::street::vm::areas::NoAreas;
use crate::street::vm::watch::SheetWatch;
use cityloom_util_text_model::i18n::Locale;
use cityloom_util_text_model::units::Units;
use cityloom_util_text_model::word_testing::{button_tag, count};
use cityloom_util_view::testing::html;
use leptos::prelude::*;
use std::rc::Rc;

fn street_html<V: IntoView + 'static>(f: impl FnOnce() -> V) -> String {
    html(|| f().into_any())
}

/// A browser holding Bendville's roads in project `p1`, whose record names Bendville, with the page at `path`.
fn bendville_in_p1(path: &str) -> cityloom_util_ports_model::ports::TestPorts {
    let t = cityloom_util_ports_model::ports::test_ports_full();
    let projects = crate::project::ProjectStore::new(t.ports.storage.clone());
    let p = projects.create("Bendville").unwrap();
    assert_eq!(p.id, "p1");
    // A project from before CLM-113, checked by the built-in figures: Québec's would refuse the narrowing below.
    t.storage.forget("cityloom-project-standards@p1");
    assert!(projects.put_raw(crate::project::model::Project { area: crate::restriction::fixtures::bendville().to_query(), ..p }));
    crate::restriction::fixtures::bent_store(cityloom_util_ports_model::scoped::in_project(t.ports.clone(), "p1").storage);
    *t.page.path.borrow_mut() = path.into();
    t
}

/// Keeps a car-free area round the middle of Bendville's street among `p1`'s restrictions, and gives `p1`'s storage.
fn car_free_old_town_in_p1(t: &cityloom_util_ports_model::ports::TestPorts) -> Rc<dyn cityloom_util_ports_model::ports::Storage> {
    use crate::restriction::fixtures::{bent_midpoint, bent_store, square};
    let own = cityloom_util_ports_model::scoped::in_project(t.ports.clone(), "p1").storage;
    let (_, mid) = bent_midpoint(&bent_store(own.clone()));
    crate::restriction::store::RestrictionStore::new(own.clone()).add("Old town", crate::restriction::model::Rule::CarFree, square(mid, 0.0005)).unwrap();
    own
}

#[test]
fn a_street_opened_in_a_project_is_checked_against_the_areas_it_lies_in() {
    crate::sync::hub::reset();
    let t = bendville_in_p1("/street.html?street=1&project=p1");
    car_free_old_town_in_p1(&t);
    let sheet = crate::open_street_in(t.ports.clone(), 1).expect("Bendville's street, in p1");
    let checks = sheet.vm().area_checks();
    assert_eq!(checks.len(), 1, "the area the street lies in");
    assert!(!checks[0].ok, "a street with traffic breaks car-free");
    crate::sync::hub::reset();
}

#[test]
fn a_street_s_compared_designs_are_checked_against_the_areas_it_lies_in() {
    use crate::restriction::model::Finding;
    use cityloom_util_design::compare::CompareHost;
    use cityloom_util_design_model::scenario_terms::{Action, ScenarioStore};
    use cityloom_util_text_model::said::{Arg, Said};
    crate::sync::hub::reset();
    let t = bendville_in_p1("/compare.html?street=1&project=p1");
    let own = car_free_old_town_in_p1(&t);
    let area = crate::restriction::store::RestrictionStore::new(own.clone()).all().remove(0);
    let store = crate::restriction::fixtures::bent_store(own);
    // kept with the importer's version, so that a record written over these roads is read again
    assert!(store.keep_network_from(&crate::restriction::fixtures::bent_network(), Some(&cityloom_streetsmodel::with_importer("bend"))));
    let binding = crate::city::binding::CityBinding::street(store, 1);
    // The scenario keeps to the rule the baseline breaks: its sidewalks and nothing with a motor.
    let id = binding.act(Action::Create("Car-free".into())).unwrap().unwrap();
    let mut editor = binding.street_editor(Some(id)).unwrap();
    assert!(editor.make_pedestrian(cityloom_util_text_model::catalogue::kind_index("sidewalk").unwrap()));
    binding.keep_street_in(editor.snapshot(), Some(id)).unwrap();
    let ports = crate::project::context::peek(t.ports.clone()).expect("p1 is here");
    let vm = crate::compare_street_vm(ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En), 1).expect("Bendville's street, compared");
    let label = Finding::of(&area, &editor.snapshot()).label();
    let passes = Said::new("cmp-only-passes").with("check", Arg::Said(Box::new(label)));
    let summary = vm.summary();
    assert!(summary.groups.iter().any(|g| g.heading == "cmp-h-checks" && g.lines.contains(&passes)), "the area rule passes only in B");
    crate::sync::hub::reset();
}

#[test]
fn a_street_opened_in_a_project_keeps_its_edits_in_that_project_only() {
    use cityloom_util_ports_model::ports::Storage;
    crate::sync::hub::reset();
    let t = bendville_in_p1("/street.html?street=1&project=p1");
    let sheet = crate::open_street_in(t.ports.clone(), 1).expect("Bendville's street, in p1");
    assert!(t.navigator.take().is_empty());
    let vm = sheet.vm();
    let u = vm.view_now().segments[0].uid;
    assert!(vm.apply(|e| e.nudge_width(u, -100)));
    vm.flush();
    assert!(t.storage.recall("cityloom-edits@p1").is_some_and(|v| !v.is_empty()));
    for other in ["cityloom-edits", "cityloom-edits@first"] {
        assert_eq!(t.storage.recall(other), None, "{other}");
    }
    crate::sync::hub::reset();
}

#[test]
fn once_a_sync_removes_the_street_s_project_its_last_edit_is_neither_kept_nor_marked() {
    use crate::sync::model::{Change, Id, Kind, Loaded, Origin, load};
    use cityloom_util_ports_model::ports::Storage;
    crate::sync::hub::reset();
    let t = bendville_in_p1("/street.html?street=1&project=p1");
    let sheet = crate::open_street_in(t.ports.clone(), 1).expect("Bendville's street, in p1");
    let vm = sheet.vm();
    let u = vm.view_now().segments[0].uid;
    // an edit still waiting in the keeper when the project is deleted on another device
    assert!(vm.apply(|e| e.nudge_width(u, -100)));
    assert!(crate::project::ProjectStore::new(t.ports.storage.clone()).remove_raw("p1"));
    crate::sync::hub::publish(&[Change { id: Id::new(Kind::Project, "p1"), origin: Origin::Remote }]);
    assert_eq!(t.navigator.take_replaced(), [crate::project::context::MISSING_HREF]);
    vm.flush();
    assert!(t.storage.recall("cityloom-edits@p1").is_none_or(|v| v.is_empty()), "the gone project's work does not come back");
    if let Loaded::Current(doc) = load(&*t.storage) {
        // (the project's own record and its area were marked when the test made them)
        assert!(doc.records.keys().all(|name| !name.starts_with("street/")), "the street is not marked: {:?}", doc.records.keys().collect::<Vec<_>>());
    }
    crate::sync::hub::reset();
}

#[test]
fn a_street_page_for_a_project_that_is_not_here_opens_nothing_and_goes_to_the_list() {
    use cityloom_util_ports_model::ports::Storage;
    crate::sync::hub::reset();
    let t = bendville_in_p1("/street.html?street=1&project=gone");
    assert!(crate::open_street_in(t.ports.clone(), 1).is_none());
    assert_eq!(t.navigator.take_replaced(), [crate::project::context::MISSING_HREF]);
    assert!(t.storage.keys().iter().all(|k| !k.ends_with("@gone")), "{:?}", t.storage.keys());
    crate::sync::hub::reset();
}

#[test]
fn a_street_page_for_no_street_of_the_city_goes_to_the_map_of_its_project() {
    crate::sync::hub::reset();
    let t = bendville_in_p1("/street.html?street=99&project=p1");
    assert!(crate::open_street_in(t.ports.clone(), 99).is_none());
    assert!(crate::open_street_in(t.ports.clone(), 0).is_none());
    assert_eq!(t.navigator.take_replaced(), ["map.html?project=p1", "map.html?project=p1"]);
    crate::sync::hub::reset();
}

/// A street of project `p1` on a page that shows the project read-only.
fn read_only_street() -> Rc<StreetVm> {
    use cityloom_util_ports_model::ports::Storage;
    let (ports, ..) = cityloom_util_ports_model::ports::test_ports();
    let storage: Rc<dyn Storage> = Rc::new(cityloom_util_ports_model::scoped::ScopedStorage::new(ports.storage.clone(), "p1").only_to_read());
    StreetVm::new(
        cityloom_util_ports_model::ports::Ports { storage, ..ports },
        cityloom_util_text_model::word_testing::i18n_for(Locale::En),
        Editor::new(0),
        None,
        Rc::new(NoAreas),
    )
}

/// The opening tag of the first element whose markup holds `needle`.
fn tag_with(h: &str, needle: &str) -> String {
    let at = h.find(needle).unwrap_or_else(|| panic!("{needle}: {h}"));
    let start = h[..at].rfind('<').unwrap();
    let end = h[at..].find('>').unwrap() + at;
    h[start..=end].to_string()
}

/// The opening tag of the element with `id`.
fn tag_of(h: &str, id: &str) -> String {
    tag_with(h, &format!("id=\"{id}\""))
}

/// The Checks tab of the street's notes, with the count of failing checks after its name.
fn checks_tab(vm: &Rc<StreetVm>) -> String {
    let h = street_html(|| view! { <view::notes_tray::StreetNotes vm=vm.clone() chosen=crate::shell::tray::chosen_tab()/> });
    let at = h.find("id=\"t-checks\"").expect("the Checks tab");
    h[at..at + h[at..].find("</button>").unwrap()].to_string()
}

fn bendville_street(areas: &[(&str, crate::restriction::model::Rule)], locale: Locale) -> Rc<StreetVm> {
    use crate::restriction::fixtures::{bent_midpoint, bent_store, square};
    let (ports, _, storage) = cityloom_util_ports_model::ports::test_ports();
    let store = bent_store(storage.clone());
    let (_, mid) = bent_midpoint(&store);
    for (name, rule) in areas {
        crate::restriction::store::RestrictionStore::new(storage.clone()).add(name, *rule, square(mid, 0.0005)).unwrap();
    }
    let street = store.open().street_editor(1, 0).unwrap();
    let binding = crate::city::binding::CityBinding::street(store, 1);
    let areas = Rc::new(crate::restriction::on_street::HeldAreas::holding(&ports, &binding.store, 1));
    StreetVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(locale), street, Some(std::rc::Rc::new(binding)), areas)
}

#[test]
fn each_area_holding_the_street_is_a_check_and_a_failing_one_is_counted() {
    use crate::restriction::model::Rule;
    let vm = bendville_street(&[("Car zone", Rule::CarFree), ("Slow zone", Rule::SpeedLimit { kmh: 30 })], Locale::En);
    let h = street_html(|| view! { <notes::Checks vm=vm.clone()/> });
    assert!(h.contains("Area rule: Car zone") && h.contains("Car-free: the street does not keep to it.") && h.contains("It has 2 driving lanes."), "{h}");
    assert!(h.contains("Area rule: Slow zone") && h.contains("Speed not known: OpenStreetMap gives none and none is set."), "{h}");
    let editor_failing = vm.view_now().checks.iter().filter(|c| !c.ok).count();
    let n = editor_failing + 1;
    let pill = street_html(|| view! { <notes::FitChecks vm=vm.clone()/> });
    assert!(pill.contains(&format!("{n} check")), "the car-free row counts, a speed limit with no speed does not: {pill}");
    let badge = checks_tab(&vm);
    assert!(badge.contains("tab-list__count") && badge.contains(&format!(">{n}<")), "{badge}");
}

#[test]
fn the_area_rows_are_said_in_french_too() {
    use crate::restriction::model::Rule;
    let vm = bendville_street(&[("Zone piétonne", Rule::CarFree), ("Zone lente", Rule::SpeedLimit { kmh: 30 })], Locale::FrCa);
    let h = street_html(|| view! { <notes::Checks vm=vm.clone()/> });
    assert!(h.contains("Règle de zone\u{a0}: Zone piétonne") && h.contains("la rue ne la respecte pas."), "{h}");
    assert!(h.contains("<span class=\"sr-only\">\u{a0}: échec</span>") && h.contains("Vitesse inconnue"), "{h}");
    assert!(!h.contains("Area rule"), "{h}");
    let editor_failing = vm.view_now().checks.iter().filter(|c| !c.ok).count();
    let n = editor_failing + 1;
    let pill = street_html(|| view! { <notes::FitChecks vm=vm.clone()/> });
    assert!(pill.contains(&n.to_string()), "{pill}");
    let badge = checks_tab(&vm);
    assert!(badge.contains(&format!(">{n}<")), "{badge}");
}

#[test]
fn a_street_in_no_area_has_no_area_row() {
    let vm = bendville_street(&[], Locale::En);
    assert!(!street_html(|| view! { <notes::Checks vm=vm.clone()/> }).contains("Area rule"));
}

#[test]
fn a_street_over_the_limit_of_an_area_fails_its_row() {
    use crate::restriction::model::Rule;
    let vm = bendville_street(&[("Slow zone", Rule::SpeedLimit { kmh: 30 })], Locale::En);
    assert!(vm.set_speed(Some(50)));
    let h = street_html(|| view! { <notes::Checks vm=vm.clone()/> });
    assert!(h.contains("Area rule: Slow zone") && h.contains("Speed limit 50 km/h, over the area\u{2019}s 30 km/h.") && h.contains("class=\"bad\""), "{h}");
    let n = vm.view_now().checks.iter().filter(|c| !c.ok).count() + 1;
    let pill = street_html(|| view! { <notes::FitChecks vm=vm.clone()/> });
    assert!(pill.contains(&format!("{n} check")), "{pill}");
}

// ---- the street's scenarios ---------------------------------------------------------------

/// A street of the sample city, bound to it, so that it keeps scenarios.
fn city_street() -> Rc<StreetVm> {
    let (ports, ..) = cityloom_util_ports_model::ports::test_ports();
    let store = crate::city::store::CityStore::sample(ports.storage.clone());
    let edge = store.open().view(0).edges[0].uid;
    let street = store.open().street_editor(edge, 0).unwrap();
    let binding = crate::city::binding::CityBinding::street(store, edge);
    StreetVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En), street, Some(std::rc::Rc::new(binding)), Rc::new(NoAreas))
}

fn scenarios_drawn(s: &Rc<StreetVm>) -> String {
    let s = s.clone();
    html(move || view! { <page::Scenarios vm=s/> }.into_any())
}

#[test]
fn the_scenarios_are_a_labelled_menu_with_the_baseline_first_and_the_actions_under_a_disclosure() {
    use cityloom_util_design::scenarios::ScenarioHost;
    let owner = Owner::new();
    owner.set();
    let s = city_street();
    assert!(s.create_scenario("Wider bike lane") && s.switch_scenario(None));
    let h = scenarios_drawn(&s);
    assert!(
        h.contains(r#"<section aria-labelledby="scenario-h" class="scenarios">"#) && h.contains(r#"<h2 id="scenario-h" class="scenario-h">Scenarios</h2>"#),
        "{h}"
    );
    assert!(
        h.contains(r#"<label for="scenario-pick">Design shown</label>"#) && h.contains(r#"<select id="scenario-pick" aria-describedby="scenario-mode""#),
        "{h}"
    );
    let baseline = h.find(r#"<option value="">Baseline (what the map shows)</option>"#).expect("the baseline is offered");
    assert!(h.find(">Wider bike lane</option>").unwrap() > baseline, "the baseline first: {h}");
    assert!(h.contains("Baseline: edits change the design the map shows."), "{h}");
    assert!(h.contains("<details id=\"scenario-manage\" class=\"fold\">") && h.contains(">Manage scenarios</span>"), "{h}");
    assert!(h.contains(r#"<label for="scenario-name">Scenario name</label>"#) && h.contains(r#"aria-describedby="scenario-refusal""#), "{h}");
    assert!(!button_tag(&h, "scenario-new").contains("disabled"));
    for id in ["scenario-duplicate", "scenario-rename", "scenario-delete"] {
        assert!(button_tag(&h, id).contains("disabled"), "the baseline cannot be {id}: {h}");
    }
}

#[test]
fn in_a_scenario_the_section_says_where_edits_go_and_a_delete_asks_to_be_confirmed() {
    use cityloom_util_design::scenarios::ScenarioHost;
    let owner = Owner::new();
    owner.set();
    let s = city_street();
    assert!(s.create_scenario("Wider bike lane"));
    let h = scenarios_drawn(&s);
    assert!(h.contains("Scenario “Wider bike lane”: edits change this scenario only."), "{h}");
    for id in ["scenario-duplicate", "scenario-rename", "scenario-delete"] {
        assert!(!button_tag(&h, id).contains("disabled"), "{id}: {h}");
    }
    // both labels are always there, one hidden, so that the button keeps the width of the longer and nothing moves
    let labels = |h: &str| (h.contains(r#"<span class="swap-on">Delete</span>"#), h.contains(r#"<span class="swap-off">Confirm delete</span>"#));
    assert_eq!(labels(&h), (true, true), "{h}");
    assert!(!s.delete_scenario());
    let h = scenarios_drawn(&s);
    assert!(h.contains(r#"<span class="swap-off">Delete</span>"#) && h.contains(r#"<span class="swap-on">Confirm delete</span>"#), "{h}");
}

#[test]
fn a_refused_name_is_said_under_the_field_it_describes_in_the_language_of_the_page() {
    use cityloom_util_design::scenarios::ScenarioHost;
    let owner = Owner::new();
    owner.set();
    let s = city_street();
    assert!(!s.create_scenario("  "));
    let h = scenarios_drawn(&s);
    assert!(h.contains(r#"aria-invalid="true""#), "{h}");
    assert!(h.contains(r#"<p id="scenario-refusal" class="scenario-refusal">Give the scenario a name.</p>"#), "{h}");
    s.i18n().set(Locale::FrCa);
    let h = scenarios_drawn(&s);
    assert!(h.contains("Donnez un nom au scénario.") && h.contains(">Scénarios</h2>") && h.contains("Gérer les scénarios"), "{h}");
}

#[test]
fn shown_read_only_the_scenarios_menu_is_offered_and_the_name_and_actions_are_locked() {
    use cityloom_util_ports_model::ports::Storage;
    let owner = Owner::new();
    owner.set();
    let (ports, ..) = cityloom_util_ports_model::ports::test_ports();
    let storage: Rc<dyn Storage> = Rc::new(cityloom_util_ports_model::scoped::ScopedStorage::new(ports.storage.clone(), "p1").only_to_read());
    let store = crate::city::store::CityStore::sample(storage.clone());
    let edge = store.open().view(0).edges[0].uid;
    let street = store.open().street_editor(edge, 0).unwrap();
    let binding = crate::city::binding::CityBinding::street(store, edge);
    let s = StreetVm::new(
        cityloom_util_ports_model::ports::Ports { storage, ..ports },
        cityloom_util_text_model::word_testing::i18n_for(Locale::En),
        street,
        Some(std::rc::Rc::new(binding)),
        Rc::new(NoAreas),
    );
    let h = scenarios_drawn(&s);
    let picker = h.find(r#"<select id="scenario-pick""#).expect("the menu of designs is offered");
    let locked = h.find(r#"<fieldset disabled class="read-only-controls""#).expect("the editing controls are locked");
    assert!(picker < locked, "the menu stays outside: {h}");
    for id in ["scenario-name", "scenario-new", "scenario-duplicate", "scenario-rename", "scenario-delete"] {
        assert!(h.find(&format!(r#"id="{id}""#)).unwrap() > locked, "{id} is inside the locked fieldset: {h}");
    }
    assert!(!scenarios_drawn(&city_street()).contains("read-only-controls"), "a page that can edit locks nothing");
}

/// A street of the sample city kept in `storage`, bound to it, so that it keeps scenarios.
fn street_kept_in(storage: Rc<dyn cityloom_util_ports_model::ports::Storage>) -> (Rc<StreetVm>, u32) {
    let (ports, ..) = cityloom_util_ports_model::ports::test_ports();
    let store = crate::city::store::CityStore::sample(storage.clone());
    let edge = store.open().view(0).edges[0].uid;
    let street = store.open().street_editor(edge, 0).unwrap();
    let binding = crate::city::binding::CityBinding::street(store, edge);
    (
        StreetVm::new(
            cityloom_util_ports_model::ports::Ports { storage, ..ports },
            cityloom_util_text_model::word_testing::i18n_for(Locale::En),
            street,
            Some(std::rc::Rc::new(binding)),
            Rc::new(NoAreas),
        ),
        edge,
    )
}

fn project_storage(read_only: bool) -> Rc<dyn cityloom_util_ports_model::ports::Storage> {
    let (ports, ..) = cityloom_util_ports_model::ports::test_ports();
    let scoped = cityloom_util_ports_model::scoped::ScopedStorage::new(ports.storage.clone(), "p1");
    Rc::new(if read_only { scoped.only_to_read() } else { scoped })
}

#[test]
fn the_compare_link_appears_with_the_first_scenario_names_the_design_shown_and_goes_with_the_last() {
    use cityloom_util_design::scenarios::ScenarioHost;
    let owner = Owner::new();
    owner.set();
    let (s, edge) = street_kept_in(project_storage(false));
    assert!(!scenarios_drawn(&s).contains("scenario-compare"), "no scenario, nothing to compare");
    assert!(s.create_scenario("Wider"));
    let h = scenarios_drawn(&s);
    assert!(h.contains(&format!(r#"id="scenario-compare" href="compare.html?street={edge}&amp;b=1&amp;project=p1" class="btn btn--outline""#)), "{h}");
    assert!(h.contains(">Compare designs</a>"), "{h}");
    let manage = h.find(r#"<details id="scenario-manage""#).unwrap();
    assert!(h.find("scenario-compare").unwrap() < manage, "outside the management disclosure: {h}");
    // the baseline shown: no design B is named
    assert!(s.switch_scenario(None));
    assert!(scenarios_drawn(&s).contains(&format!(r#"href="compare.html?street={edge}&amp;project=p1""#)));
    assert!(s.switch_scenario(Some(1)) && !s.delete_scenario() && s.delete_scenario());
    assert!(!scenarios_drawn(&s).contains("scenario-compare"), "the last scenario is gone");
}

#[test]
fn shown_read_only_the_compare_link_keeps_the_page_read_only_and_stays_outside_the_lock() {
    use cityloom_util_design::scenarios::ScenarioHost;
    let owner = Owner::new();
    owner.set();
    // the scenario is made where the project can be edited, then the same records are opened read-only
    let (ports, ..) = cityloom_util_ports_model::ports::test_ports();
    let base = ports.storage.clone();
    let editable: Rc<dyn cityloom_util_ports_model::ports::Storage> = Rc::new(cityloom_util_ports_model::scoped::ScopedStorage::new(base.clone(), "p1"));
    let read_only: Rc<dyn cityloom_util_ports_model::ports::Storage> =
        Rc::new(cityloom_util_ports_model::scoped::ScopedStorage::new(base, "p1").only_to_read());
    let (s, _) = street_kept_in(editable);
    assert!(s.create_scenario("Wider"));
    let (s, edge) = street_kept_in(read_only);
    assert_eq!(s.compare_href().as_deref(), Some(format!("compare.html?street={edge}&project=p1&view=1").as_str()));
    let h = scenarios_drawn(&s);
    let locked = h.find(r#"<fieldset disabled class="read-only-controls""#).expect("locked");
    assert!(h.find(r#"id="scenario-compare""#).expect("the link is offered") < locked, "{h}");
}

// ---- the comparison page's street half ---------------------------------------------------

#[test]
fn compare_draws_a_plan_and_an_iso_for_each_design_and_the_summary() {
    use crate::street::vm::compare::StreetCompareVm;
    let (ports, ..) = cityloom_util_ports_model::ports::test_ports();
    let store = crate::city::store::CityStore::sample(ports.storage.clone());
    let edge = store.open().view(0).edges[0].uid;
    let binding = crate::city::binding::CityBinding::street(store, edge);
    let vm = StreetCompareVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En), std::rc::Rc::new(binding), Rc::new(NoAreas)).unwrap();
    let h = html(move || view! { <view::compare::StreetCompare vm=vm/> }.into_any());
    assert_eq!(count(&h, "class=\"compare-plan\""), 2, "{h}");
    assert_eq!(count(&h, "class=\"compare-iso\""), 2, "{h}");
    assert_eq!(count(&h, "class=\"eye-frame\""), 2, "the two at eye level: {h}");
    assert_eq!(count(&h, "role=\"img\""), 6, "{h}");
    assert_eq!(count(&h, "<svg"), 6, "{h}");
    assert!(!h.contains("aria-label=\"\""), "{h}");
    // the drawings' and the name of the switch that puts the person on a side
    assert_eq!(count(&h, "aria-label=\""), 7, "{h}");
    assert!(h.contains("What differs in B"), "{h}");
}

// ---- the street at eye level ---------------------------------------------------

/// The eye-level pictures of the street page, as they open, without the dialog that holds them.
fn eye_html(s: &Rc<StreetVm>) -> String {
    let designs = {
        let w = SheetWatch::new(s.clone());
        move || ["Before", "After"].map(str::to_string).into_iter().zip(w.eye_designs()).collect()
    };
    street_html(|| view! { <view::eye::EyeLevel i18n=s.i18n().clone() designs=designs units=|| Units::Metres/> })
}

#[test]
fn the_eye_level_button_opens_a_dialog_that_is_empty_until_then_read_only_or_not() {
    for s in [read_only_street(), city_street()] {
        let h = street_html(|| view! { <view::eye::StreetEye vm=s.clone()/> });
        assert!(tag_of(&h, "eye-btn").contains("aria-haspopup=\"dialog\""), "{h}");
        assert!(tag_of(&h, "eye-dialog").contains("aria-labelledby=\"eye-dialog-h\""), "{h}");
        assert!(!h.contains("eye-picture") && !h.contains("eye-along"), "nothing is drawn while it is closed: {h}");
    }
}

#[test]
fn a_street_of_the_city_is_seen_before_and_after_from_one_place_with_words_for_each() {
    let s = city_street();
    let kinds = |e: &Editor| e.view().segments.len();
    let before = s.read(kinds);
    s.apply(|e| e.add(cityloom_util_text_model::catalogue::kind_index("bike").unwrap(), 2) > 0);
    let walks = s.eye_designs();
    assert_eq!(walks.iter().map(|w| w.runs[0].segments.len()).collect::<Vec<_>>(), [before, before + 1]);
    let h = eye_html(&s);
    assert_eq!((count(&h, "<figcaption>"), count(&h, "eye-sky"), count(&h, "class=\"eye-words\"")), (2, 2, 2), "{h}");
    assert_eq!((count(&h, "Bike lane, "), count(&h, "From left to right: ")), (1, 2), "{h}");
    let slider = tag_of(&h, "eye-along");
    assert!(slider.contains("type=\"range\"") && slider.contains("aria-valuetext=\"0 m from the start\""), "{slider}");
    // Each picture's own patterns and filters: neither shadows the other's, nor the page's drawing's.
    assert!(h.contains("id=\"eye-0-iso-m-asphalt\"") && h.contains("id=\"eye-1-iso-m-asphalt\"") && !h.contains(" id=\"iso-m-"), "{h}");
}

// ---- the piece panel's OpenStreetMap source ---------------------------------------------------

/// A street of the sample city with every piece read from way 7 (version 3), bound to a city that keeps that way
/// with `tags` (none: the network holds no way, so its tags were not kept), and the first piece's uid. `edit` changes the
/// street before the page opens over it.
fn sourced_street(locale: Locale, tags: Option<&[(&str, &str)]>, edit: impl FnOnce(&mut crate::street::model::Street)) -> (Rc<StreetVm>, u32) {
    use cityloom_streetsmodel::street::{PieceSource, ReadWay, RoadSide};
    use cityloom_streetsmodel::{Network, SourceWay};
    let (ports, ..) = cityloom_util_ports_model::ports::test_ports();
    let store = crate::city::store::CityStore::sample(ports.storage.clone());
    let edge = store.open().view(0).edges[0].uid;
    let mut street = store.open().street_editor(edge, 0).unwrap().snapshot();
    street.pieces_sourced = true;
    for piece in &mut street.segments {
        piece.source = Some(PieceSource {
            kind: piece.kind,
            read_width_mm: piece.width_mm,
            width_mm: piece.width_mm,
            direction: piece.direction,
            variants: Vec::new(),
            side: RoadSide::Middle,
            lanes: Vec::new(),
            ways: vec![ReadWay { id: 7, version: Some(3), against: false }],
            tracks: Vec::new(),
        });
    }
    edit(&mut street);
    if let Some(tags) = tags {
        let way = SourceWay { id: 7, version: Some(3), tags: tags.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect() };
        assert!(store.keep_network(&Network { ways: vec![way], ..Network::default() }));
    }
    let binding = crate::city::binding::CityBinding::street(store, edge);
    let uid = street.segments[0].uid;
    (
        StreetVm::new(
            ports,
            cityloom_util_text_model::word_testing::i18n_for(locale),
            Editor::from_street(&street, &street, 0),
            Some(std::rc::Rc::new(binding)),
            Rc::new(NoAreas),
        ),
        uid,
    )
}

fn osm_html(s: &Rc<StreetVm>, uid: u32) -> String {
    let w = SheetWatch::new(s.clone());
    street_html(|| crate::street::view::osm_source::osm_source_section(w, uid))
}

#[test]
fn the_osm_source_section_is_closed_until_opened() {
    let (s, uid) = sourced_street(Locale::En, Some(&[("lanes", "2")]), |_| {});
    let h = osm_html(&s, uid);
    assert!(h.contains("id=\"i-h-osm\"") && h.contains(">OpenStreetMap source</h3>"), "{h}");
    assert!(h.contains("<details") && h.contains("osm-src"), "{h}");
    let open = h.split("<details").skip(1).any(|d| d.split('>').next().is_some_and(|tag| tag.contains(" open")));
    assert!(!open, "{h}");
}

#[test]
fn it_links_each_way_to_openstreetmap_in_a_new_tab() {
    let (s, uid) = sourced_street(Locale::En, Some(&[("lanes", "2")]), |_| {});
    let h = osm_html(&s, uid);
    assert!(h.contains("href=\"https://www.openstreetmap.org/way/7\""), "{h}");
    assert!(h.contains("target=\"_blank\"") && h.contains("rel=\"noopener noreferrer\""), "{h}");
    assert!(h.contains("Way 7 (v3)"), "{h}");
}

#[test]
fn a_way_link_s_name_says_what_is_shown_and_that_it_opens_openstreetmap_in_a_new_tab() {
    let (s, uid) = sourced_street(Locale::En, None, |_| {});
    let h = osm_html(&s, uid);
    assert!(h.contains("aria-label=\"Way 7 (v3) on OpenStreetMap (opens in a new tab)\""), "{h}");
    let (s, uid) = sourced_street(Locale::FrCa, None, |_| {});
    let h = osm_html(&s, uid);
    assert!(h.contains("aria-label=\"Chemin 7 (v3) dans OpenStreetMap (s’ouvre dans un nouvel onglet)\""), "{h}");
}

#[test]
fn the_deciding_tags_have_a_visible_label_and_the_rest_are_the_other_tags() {
    let (s, uid) = sourced_street(Locale::En, Some(&[("highway", "residential"), ("name", "Main")]), |street| {
        read_at_the_right(street, cityloom_streetsmodel::LaneKind::Driving, cityloom_streetsmodel::Direction::Forward, false)
    });
    let h = osm_html(&s, uid);
    let id = format!("osm-{uid}-way-7");
    let label = h.split("<p ").find(|p| p.starts_with(&format!("id=\"{id}\""))).expect("the label");
    assert!(label.split("</p>").next().unwrap().ends_with(">Tags that decided this piece"), "{h}");
    assert!(h.contains(&format!("aria-labelledby=\"{id}\"")), "{h}");
    assert!(h.contains(">Other tags</summary>") && !h.contains("All tags"), "{h}");
    let (s, uid) = sourced_street(Locale::FrCa, Some(&[("name", "Main")]), |_| {});
    let h = osm_html(&s, uid);
    assert!(h.contains(">Autres étiquettes</summary>"), "{h}");
}

#[test]
fn it_shows_tag_keys_and_values_as_text() {
    let (s, uid) = sourced_street(Locale::En, Some(&[("name", "<b>x</b>")]), |_| {});
    let h = osm_html(&s, uid);
    assert!(h.contains("&lt;b&gt;x&lt;/b&gt;") && !h.contains("<b>x</b>"), "{h}");
    assert!(h.contains("<dt>name</dt>"), "{h}");
}

#[test]
fn it_says_an_added_piece_was_added() {
    let (s, uid) = sourced_street(Locale::En, None, |street| street.segments[0].source = None);
    let h = osm_html(&s, uid);
    assert!(h.contains("Added here, not read from OpenStreetMap") && h.contains("It was not read from OpenStreetMap"), "{h}");
    assert!(!h.contains("openstreetmap.org/way"), "{h}");
}

#[test]
fn it_says_a_ways_tags_were_not_kept() {
    let (s, uid) = sourced_street(Locale::En, None, |_| {});
    let h = osm_html(&s, uid);
    assert!(h.contains("Way 7 (v3)") && h.contains("Its tags were not kept with this area."), "{h}");
}

#[test]
fn it_says_what_an_edited_piece_was_read_as() {
    let (s, uid) = sourced_street(Locale::En, Some(&[("lanes", "2")]), |street| street.segments[0].width_mm += 300);
    let h = osm_html(&s, uid);
    assert!(h.contains("Edited since it was read from OpenStreetMap") && h.contains("Edited; read as "), "{h}");
}

#[test]
fn it_is_worded_in_french() {
    let (s, uid) = sourced_street(Locale::FrCa, None, |_| {});
    let h = osm_html(&s, uid);
    assert!(h.contains(">Source OpenStreetMap</h3>") && h.contains("Chemin 7 (v3)"), "{h}");
    assert!(!h.contains("OpenStreetMap source") && !h.contains("Way 7"), "{h}");
}

#[test]
fn a_piece_whose_tags_were_not_kept_is_not_said_to_have_a_default_width() {
    let (s, uid) = sourced_street(Locale::En, Some(&[("lanes", "2")]), |_| {});
    assert!(osm_html(&s, uid).contains("No width tag"), "the sentence is there when the way is held");
    let (s, uid) = sourced_street(Locale::En, None, |_| {});
    let h = osm_html(&s, uid);
    assert!(h.contains("Its tags were not kept with this area.") && !h.contains("No width tag"), "{h}");
}

#[test]
fn an_edited_piece_says_its_tags_describe_it_as_read() {
    let line = "These tags describe the piece as it was read.";
    let (s, uid) = sourced_street(Locale::En, Some(&[("lanes", "2")]), |street| street.segments[0].width_mm += 300);
    let h = osm_html(&s, uid);
    let at = h.find(line).unwrap_or_else(|| panic!("{h}"));
    assert!(at < h.find("openstreetmap.org/way/7").unwrap(), "{h}");
    let (s, uid) = sourced_street(Locale::En, Some(&[("lanes", "2")]), |_| {});
    let h = osm_html(&s, uid);
    assert!(!h.contains(line), "{h}");
}

/// Makes the first piece of `street` one read from the right side of way 7, a lane of `kind` running `direction`,
/// with `tracks` mapped apart.
fn read_at_the_right(
    street: &mut crate::street::model::Street,
    kind: cityloom_streetsmodel::LaneKind,
    direction: cityloom_streetsmodel::Direction,
    tracks: bool,
) {
    use cityloom_streetsmodel::street::{ReadLane, RoadSide};
    let source = street.segments[0].source.as_mut().unwrap();
    source.side = RoadSide::Right;
    source.lanes = vec![ReadLane { kind, direction, width_mm: 2_000, buffer_type: None }];
    if tracks {
        source.tracks = vec![cityloom_streetsmodel::WayRef::new(9)];
    }
}

#[test]
fn a_separately_mapped_sidewalk_is_said_to_be_drawn_beside_the_road() {
    let separate = |street: &mut crate::street::model::Street| {
        read_at_the_right(street, cityloom_streetsmodel::LaneKind::Sidewalk, cityloom_streetsmodel::Direction::Both, false)
    };
    let (s, uid) = sourced_street(Locale::En, Some(&[("sidewalk:right", "separate")]), separate);
    let h = osm_html(&s, uid);
    assert!(h.contains("the sidewalk is mapped as a way of its own; the importer still draws it beside the road."), "{h}");
    assert_eq!(h.matches("mapped as a way of its own").count(), 1, "said once: {h}");
    let (s, uid) = sourced_street(Locale::FrCa, Some(&[("sidewalk:right", "separate")]), separate);
    let h = osm_html(&s, uid);
    assert!(h.contains("le trottoir est cartographié comme un chemin distinct; l’importation le dessine quand même à côté de la chaussée."), "{h}");
}

#[test]
fn a_two_way_track_is_said_to_be_a_way_that_runs_both_ways() {
    let both = |street: &mut crate::street::model::Street| {
        read_at_the_right(street, cityloom_streetsmodel::LaneKind::Bike, cityloom_streetsmodel::Direction::Both, true)
    };
    let (s, uid) = sourced_street(Locale::En, Some(&[("highway", "residential")]), both);
    let h = osm_html(&s, uid);
    assert!(h.contains("runs both ways (a cycleway") && h.contains("so the importer read cycleway:right:oneway as no."), "{h}");
    let (s, uid) = sourced_street(Locale::FrCa, Some(&[("highway", "residential")]), both);
    let h = osm_html(&s, uid);
    assert!(h.contains("a donc lu cycleway:right:oneway comme no."), "{h}");
}

#[test]
fn a_way_with_no_rewrites_draws_no_list_of_them() {
    let (s, uid) = sourced_street(Locale::En, Some(&[("lanes", "2")]), |_| {});
    let h = osm_html(&s, uid);
    assert!(h.contains("openstreetmap.org/way/7") && !h.contains("<ul"), "{h}");
}

#[test]
fn the_claims_panel_draws_for_a_street_of_the_city() {
    let owner = Owner::new();
    owner.set();
    let s = city_street();
    let h = html({
        let s = s.clone();
        move || view! { <page::Claims vm=s/> }.into_any()
    });
    assert!(h.contains("Nothing here has changed yet, so there is nothing to claim."), "{h}");
}
