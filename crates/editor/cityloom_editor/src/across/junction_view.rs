//! The junction page's views and openers, over a real city and the composition root.

use std::rc::Rc;

use leptos::prelude::*;

use crate::junction::model::Junction;
use crate::junction::view::page;
use crate::junction::vm::JunctionVm;
use cityloom_util_text_model::units::Units;
use cityloom_util_text_model::word_testing::{button_tag, count};
use cityloom_util_view::testing::html;

fn shared(sample: usize) -> Rc<JunctionVm> {
    JunctionVm::new(
        cityloom_util_browser::platform::browser_ports(),
        cityloom_util_text_model::word_testing::i18n_for(cityloom_util_text_model::i18n::Locale::En),
        Junction::new(sample),
        None,
    )
}

#[test]
fn a_junction_page_for_a_project_not_here_goes_to_the_list_and_for_no_junction_to_its_project_s_map() {
    use cityloom_util_ports_model::ports::Storage;
    crate::sync::hub::reset();
    let t = cityloom_util_ports_model::ports::test_ports_full();
    assert_eq!(crate::project::ProjectStore::new(t.ports.storage.clone()).create("P").unwrap().id, "p1");
    *t.page.path.borrow_mut() = "/intersection.html?junction=3&project=gone".into();
    assert!(!crate::enter_junction_in(t.ports.clone(), 3));
    assert!(crate::open_junction_in(t.ports.clone(), 3).is_none());
    assert_eq!(t.navigator.take_replaced(), [crate::project::context::MISSING_HREF, crate::project::context::MISSING_HREF]);
    assert!(t.storage.keys().iter().all(|k| !k.ends_with("@gone")), "{:?}", t.storage.keys());
    // a junction the project's city does not have (no roads are kept here): back to that project's map
    *t.page.path.borrow_mut() = "/intersection.html?junction=999&project=p1".into();
    assert!(!crate::enter_junction_in(t.ports.clone(), 999));
    assert!(!crate::enter_junction_in(t.ports.clone(), 0));
    assert_eq!(t.navigator.take_replaced(), ["map.html?project=p1", "map.html?project=p1"]);
    crate::sync::hub::reset();
}

/// A junction of project `p1` on a page that shows the project read-only.
fn read_only_junction(sample: usize) -> Rc<JunctionVm> {
    read_only_of(Junction::new(sample))
}

fn read_only_of(j: Junction) -> Rc<JunctionVm> {
    use cityloom_util_ports_model::ports::Storage;
    let (ports, ..) = cityloom_util_ports_model::ports::test_ports();
    let storage: Rc<dyn Storage> = Rc::new(cityloom_util_ports_model::scoped::ScopedStorage::new(ports.storage.clone(), "p1").only_to_read());
    let ports = cityloom_util_ports_model::ports::Ports { storage, ..ports };
    JunctionVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(cityloom_util_text_model::i18n::Locale::En), j, None)
}

#[test]
fn the_junction_page_and_the_page_of_one_that_cannot_be_drawn_start_in_the_stored_language() {
    // open_junction and mount_bare_shell both take their words from i18n_browser.
    use cityloom_util_text_model::i18n::{LANG_KEY, Locale};
    let (ports, page, _) = cityloom_util_ports_model::ports::test_ports_with_page();
    ports.storage.remember(LANG_KEY, "fr-CA");
    let i18n = crate::i18n_browser(&ports);
    assert_eq!(i18n.locale_now(), Locale::FrCa);
    assert_eq!(*page.lang.borrow(), "fr-CA", "the document says the language the page is in");
    let h = html(|| view! { <page::Stuck i18n=i18n.clone() map="map.html"/> }.into_any());
    assert!(h.contains("Cette jonction ne peut pas être dessinée"), "{h}");
}

#[test]
fn opening_the_junction_page_puts_the_stored_profile_in_force() {
    /// Puts the sync's hub back however the test ends.
    struct HubReset;
    impl Drop for HubReset {
        fn drop(&mut self) {
            crate::sync::hub::reset();
        }
    }
    crate::sync::hub::reset();
    let _hub = HubReset;
    let _restore = crate::standards::model::Restore;
    let t = cityloom_util_ports_model::ports::test_ports_full();
    assert_eq!(crate::project::ProjectStore::new(t.ports.storage.clone()).create("P").unwrap().id, "p1");
    // A project from before CLM-113: it follows the browser's chosen profile.
    t.storage.forget("cityloom-project-standards@p1");
    let profiles = crate::standards::store::StandardsStore::new(t.ports.storage.clone());
    let id = profiles.create("Clear").unwrap();
    assert!(profiles.select(Some(&id)).is_ok());
    crate::standards::model::set_active(None);
    *t.page.path.borrow_mut() = "/intersection.html?junction=999&project=p1".into();
    let _ = crate::open_junction_in(t.ports.clone(), 999);
    assert_eq!(crate::standards::model::active_name(), Some(cityloom_util_text_model::said::Arg::Text("Clear".into())), "in force before any junction is read");
}

// ---- the junction's scenarios ---------------------------------------------------------------

/// A junction of the sample city, bound to it, so that it keeps scenarios.
fn city_junction() -> Rc<JunctionVm> {
    let (ports, ..) = cityloom_util_ports_model::ports::test_ports();
    let store = crate::city::store::CityStore::sample(ports.storage.clone());
    let node = store.open().view(0).nodes.iter().find(|n| n.junction).unwrap().uid;
    let junction = store.open().junction_editor(node, 0).unwrap();
    let binding = Rc::new(crate::city::binding::CityBinding::junction(store, node));
    JunctionVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(cityloom_util_text_model::i18n::Locale::En), junction, Some(binding))
}

fn scenarios_drawn(s: &Rc<JunctionVm>) -> String {
    let s = s.clone();
    html(move || view! { <page::Scenarios vm=s/> }.into_any())
}

#[test]
fn the_junction_s_scenarios_are_a_labelled_menu_and_a_name_field_with_its_refusal() {
    use cityloom_util_design::scenarios::ScenarioHost;
    let owner = Owner::new();
    owner.set();
    let s = city_junction();
    let h = scenarios_drawn(&s);
    assert!(
        h.contains(r#"<label for="scenario-pick">Design shown</label>"#) && h.contains(r#"<option value="">Baseline (what the map shows)</option>"#),
        "{h}"
    );
    assert!(button_tag(&h, "scenario-delete").contains("disabled"), "{h}");
    assert!(s.create_scenario("Raised"));
    assert!(!s.create_scenario("raised"));
    let h = scenarios_drawn(&s);
    assert!(h.contains(">Raised</option>") && h.contains("Scenario “Raised”: edits change this scenario only."), "{h}");
    assert!(h.contains(r#"aria-invalid="true""#) && h.contains("Another scenario is already called “raised”."), "{h}");
    assert!(!button_tag(&h, "scenario-delete").contains("disabled"));
    assert!(!scenarios_drawn(&shared(0)).contains("scenario"), "a sample junction keeps none");
}

/// A junction of the sample city kept in `storage`, bound to it, so that it keeps scenarios.
fn junction_in(storage: Rc<dyn cityloom_util_ports_model::ports::Storage>) -> (Rc<JunctionVm>, u32) {
    let (ports, ..) = cityloom_util_ports_model::ports::test_ports();
    let store = crate::city::store::CityStore::sample(storage.clone());
    let node = store.open().view(0).nodes.iter().find(|n| n.junction).unwrap().uid;
    let junction = store.open().junction_editor(node, 0).unwrap();
    let binding = Rc::new(crate::city::binding::CityBinding::junction(store, node));
    (
        JunctionVm::new(
            cityloom_util_ports_model::ports::Ports { storage, ..ports },
            cityloom_util_text_model::word_testing::i18n_for(cityloom_util_text_model::i18n::Locale::En),
            junction,
            Some(binding),
        ),
        node,
    )
}

#[test]
fn the_junction_s_compare_link_names_the_junction_and_the_design_shown_and_keeps_read_only() {
    use cityloom_util_design::scenarios::ScenarioHost;
    use cityloom_util_ports_model::ports::Storage;
    use cityloom_util_ports_model::scoped::ScopedStorage;
    let owner = Owner::new();
    owner.set();
    let (ports, ..) = cityloom_util_ports_model::ports::test_ports();
    let base = ports.storage.clone();
    let editable: Rc<dyn Storage> = Rc::new(ScopedStorage::new(base.clone(), "p1"));
    let (s, node) = junction_in(editable);
    assert!(!scenarios_drawn(&s).contains("scenario-compare"));
    assert!(s.create_scenario("Raised"));
    let h = scenarios_drawn(&s);
    assert!(h.contains(&format!(r#"id="scenario-compare" href="compare.html?junction={node}&amp;b=1&amp;project=p1" class="btn btn--outline""#)), "{h}");
    assert!(s.switch_scenario(None));
    assert!(scenarios_drawn(&s).contains(&format!(r#"href="compare.html?junction={node}&amp;project=p1""#)));
    // the same project opened read-only: the link keeps view=1 and is outside the lock
    let read_only: Rc<dyn Storage> = Rc::new(ScopedStorage::new(base, "p1").only_to_read());
    let (s, _) = junction_in(read_only);
    assert_eq!(s.compare_href().as_deref(), Some(format!("compare.html?junction={node}&project=p1&view=1").as_str()));
    let h = scenarios_drawn(&s);
    let locked = h.find(r#"<fieldset disabled class="read-only-controls""#).expect("locked");
    assert!(h.find(r#"id="scenario-compare""#).expect("the link is offered") < locked, "{h}");
}

// ---- the comparison page's junction half --------------------------------------------------

#[test]
fn compare_draws_an_iso_for_each_design_and_the_summary() {
    use crate::junction::vm::compare::JunctionCompareVm;
    let (ports, ..) = cityloom_util_ports_model::ports::test_ports();
    let store = crate::city::store::CityStore::sample(ports.storage.clone());
    let node = store.open().view(0).nodes.iter().find(|n| n.junction).unwrap().uid;
    let binding = Rc::new(crate::city::binding::CityBinding::junction(store, node));
    let vm = JunctionCompareVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(cityloom_util_text_model::i18n::Locale::En), binding).unwrap();
    let h = html(move || view! { <crate::junction::view::compare::JunctionCompare vm=vm/> }.into_any());
    assert_eq!(count(&h, "class=\"compare-iso\""), 2, "{h}");
    assert_eq!(count(&h, "class=\"eye-frame\""), 2, "the two at eye level: {h}");
    assert_eq!(count(&h, "role=\"img\""), 4, "{h}");
    assert_eq!(count(&h, "<svg"), 4, "{h}");
    assert!(!h.contains("aria-label=\"\""), "{h}");
    assert_eq!(count(&h, "aria-label=\""), 4, "{h}");
    assert!(h.contains("What differs in B"), "{h}");
}

// ---- the junction at eye level (CLM-118) --------------------------------------------------

fn eye_html(s: &Rc<JunctionVm>) -> String {
    let w = crate::junction::vm::watch::Watch::new(s.clone());
    let designs = move || ["Before", "After"].map(str::to_string).into_iter().zip(w.eye_designs()).collect();
    html(|| view! { <crate::junction::view::eye::EyeLevel i18n=s.i18n().clone() designs=designs units=|| Units::Metres/> }.into_any())
}

#[test]
fn the_eye_level_button_opens_a_dialog_that_is_empty_until_then_read_only_or_not() {
    for s in [read_only_junction(0), city_junction()] {
        let h = html(|| view! { <crate::junction::view::eye::JunctionEye vm=s.clone()/> }.into_any());
        assert!(h.contains("id=\"eye-btn\"") && h.contains("aria-haspopup=\"dialog\""), "{h}");
        assert!(!h.contains("eye-picture") && !h.contains("eye-corner"), "nothing is drawn while it is closed: {h}");
    }
}

#[test]
fn a_junction_of_the_city_is_seen_before_and_after_from_one_corner_with_words_for_each() {
    let s = city_junction();
    let across = crate::junction::vm::eye::chosen(&s.eye_designs(), None, None).unwrap().across;
    s.apply(|j| j.set_crossing(across, false));
    let h = eye_html(&s);
    assert_eq!((count(&h, "<figcaption>"), count(&h, "eye-sky"), count(&h, "class=\"eye-words\"")), (2, 2, 2), "{h}");
    assert_eq!((count(&h, "The crossing of "), count(&h, "No crossing of ")), (1, 1), "{h}");
    assert_eq!(count(&h, "<select"), 2, "{h}");
}
