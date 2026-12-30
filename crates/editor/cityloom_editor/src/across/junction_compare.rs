//! The junction comparison's view-model (`junction::vm::compare`) over a real city.

use crate::junction::model::read_model::JView;
use crate::junction::vm::compare::JunctionCompareVm;
use crate::junction::vm::home::JunctionHome;
use cityloom_util_design::compare::{CompareHost, DiffGroup, Pick, Summary};
use cityloom_util_ports_model::ports::Ports;
use cityloom_util_text_model::said::Said;
use cityloom_util_text_model::units::Units;
use std::rc::Rc;

use crate::city::binding::CityBinding;
use crate::city::store::CityStore;
use crate::junction::model::{Junction, PRIORITY, SIGNAL};
use cityloom_util_design_model::scenario_terms::{Action, ScenarioStore};
use cityloom_util_ports_model::ports::{FakePage, MemoryStorage, Page, RecordingAnnouncer, Storage, test_ports_with_time};
use cityloom_util_ports_model::scoped::ScopedStorage;
use cityloom_util_text_model::i18n::Locale;
use cityloom_util_text_model::said::say_now;

struct Rig {
    vm: Option<Rc<JunctionCompareVm>>,
    binding: CityBinding,
    page: Rc<FakePage>,
    said: Rc<RecordingAnnouncer>,
    storage: Rc<MemoryStorage>,
    ports: Ports,
}

impl Rig {
    fn vm(&self) -> &Rc<JunctionCompareVm> {
        self.vm.as_ref().unwrap()
    }
}

/// A control other than the one the junction has.
fn other_control(view: &JView) -> usize {
    if view.control_index == PRIORITY { SIGNAL } else { PRIORITY }
}

/// A city with one junction and `scenarios` scenarios, each changing the control; the page at
/// `/compare.html?junction=N` plus `query`.
fn rig(scenarios: usize, query: &str) -> Rig {
    let (mut ports, said, storage, _) = test_ports_with_time();
    let page = Rc::new(FakePage::default());
    ports.page = page.clone();
    let own: Rc<dyn Storage> = Rc::new(ScopedStorage::new(storage.clone(), "p1"));
    let store = CityStore::sample(own.clone());
    let node = store.open().view(0).nodes.iter().find(|n| n.junction).unwrap().uid;
    let binding = CityBinding::junction(store, node);
    for i in 0..scenarios {
        let id = binding.act(Action::Create(format!("Scenario {i}"))).unwrap().unwrap();
        let mut j = binding.junction_editor(Some(id)).unwrap();
        let to = other_control(&j.view());
        assert!(j.set_control(to));
        binding.keep_junction_in(j.snapshot(), Some(id)).unwrap();
    }
    *page.path.borrow_mut() = format!("/compare.html?junction={node}{query}");
    ports.storage = own.clone();
    let binding = CityBinding::junction(CityStore::sample(own), node);
    let vm = JunctionCompareVm::new(ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), Rc::new(binding.clone()));
    Rig { vm, binding, page, said, storage, ports }
}

/// A city with one junction and one scenario, which `edit` makes from the baseline; the page at
/// `/compare.html?junction=N`. As `rig(1, "")`, with `edit` instead of a changed control.
fn rig_with(edit: impl Fn(&mut Junction) -> bool) -> Rig {
    let (mut ports, said, storage, _) = test_ports_with_time();
    let page = Rc::new(FakePage::default());
    ports.page = page.clone();
    let own: Rc<dyn Storage> = Rc::new(ScopedStorage::new(storage.clone(), "p1"));
    let store = CityStore::sample(own.clone());
    let node = store.open().view(0).nodes.iter().find(|n| n.junction).unwrap().uid;
    let binding = CityBinding::junction(store, node);
    let id = binding.act(Action::Create("Scenario 0".to_string())).unwrap().unwrap();
    let mut j = binding.junction_editor(Some(id)).unwrap();
    assert!(edit(&mut j));
    binding.keep_junction_in(j.snapshot(), Some(id)).unwrap();
    *page.path.borrow_mut() = format!("/compare.html?junction={node}");
    ports.storage = own.clone();
    let binding = CityBinding::junction(CityStore::sample(own), node);
    let vm = JunctionCompareVm::new(ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), Rc::new(binding.clone()));
    Rig { vm, binding, page, said, storage, ports }
}

fn stored(storage: &MemoryStorage) -> Vec<(String, Option<String>)> {
    let mut keys = storage.keys();
    keys.sort();
    keys.into_iter().map(|k| (k.clone(), storage.recall(&k))).collect()
}

fn group<'a>(summary: &'a Summary, heading: &str) -> &'a DiffGroup {
    summary.groups.iter().find(|g| g.heading == heading).unwrap()
}

#[test]
fn it_opens_on_the_baseline_and_the_first_scenario() {
    let r = rig(2, "");
    let first = r.binding.scenarios()[0].0;
    let state = r.vm().compare_state();
    assert_eq!((state.pick_now(Pick::A), state.pick_now(Pick::B)), (None, Some(first)));
    assert!(state.refusal().is_none());
    let (a, b) = r.vm().views();
    assert_ne!(a.control_index, b.control_index);
}

#[test]
fn a_changed_control_is_a_line_of_the_control_group() {
    let r = rig(1, "");
    let summary = r.vm().summary();
    let control = group(&summary, "cmp-h-control");
    assert!(control.lines.iter().any(|l| l.key == "cmp-jn-control"), "{summary:?}");
    assert!(!summary.is_same());
    let headings: Vec<_> = summary.groups.iter().map(|g| g.heading).collect();
    assert_eq!(headings, ["cmp-h-control", "cmp-h-arms", "cmp-h-signal", "cmp-h-checks"]);
}

#[test]
fn a_place_with_no_scenarios_compares_the_baseline_with_itself() {
    let r = rig(0, "");
    let state = r.vm().compare_state();
    assert_eq!((state.pick_now(Pick::A), state.pick_now(Pick::B)), (None, None));
    assert!(r.vm().summary().is_same());
}

#[test]
fn the_same_design_twice_is_the_same() {
    let r = rig(2, "");
    let id = r.binding.scenarios()[1].0;
    r.vm().choose(Pick::A, Some(id));
    r.vm().choose(Pick::B, Some(id));
    let summary = r.vm().summary();
    assert!(summary.is_same(), "{summary:?}");
    assert!(summary.also.is_empty());
}

#[test]
fn a_deleted_scenario_in_the_address_falls_back_and_is_said() {
    let r = rig(1, "&b=99");
    assert_eq!(r.vm().compare_state().pick_now(Pick::B), None);
    assert_eq!(r.vm().compare_state().refusal(), Some(Said::new("scenario-missing")));
}

#[test]
fn choosing_a_deleted_scenario_falls_back_to_the_baseline_and_says_so() {
    let r = rig(1, "");
    r.vm().choose(Pick::B, Some(99));
    assert_eq!(r.vm().compare_state().pick_now(Pick::B), None);
    assert_eq!(r.vm().compare_state().refusal(), Some(Said::new("scenario-missing")));
    r.vm().choose(Pick::B, None);
    assert!(r.vm().compare_state().refusal().is_none());
}

#[test]
fn choosing_rewrites_the_address_and_says_the_headline() {
    let r = rig(2, "");
    let second = r.binding.scenarios()[1].0;
    r.vm().choose(Pick::B, Some(second));
    let path = r.page.path();
    assert!(path.ends_with(&format!("a=base&b={second}")), "{path}");
    let said = r.said.take();
    let summary = r.vm().summary();
    let headline = summary.headline("Baseline", "Scenario 1");
    assert_eq!(headline.key, "cmp-differs");
    assert_eq!(said, [say_now(&r.vm().i18n(), Units::default(), &headline)]);
    assert!(said[0].starts_with("Scenario 1 differs from Baseline in "), "{said:?}");
}

#[test]
fn opening_and_choosing_write_nothing() {
    let r = rig(2, "");
    let before = stored(&r.storage);
    let again = JunctionCompareVm::new(r.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), Rc::new(r.binding.clone())).unwrap();
    let ids: Vec<u32> = r.binding.scenarios().iter().map(|(id, _)| *id).collect();
    again.choose(Pick::A, Some(ids[1]));
    again.choose(Pick::B, None);
    assert_eq!(stored(&r.storage), before);
}

#[test]
fn the_back_link_names_the_junction_and_keeps_view() {
    let r = rig(1, "&view=1");
    let vm = r.vm();
    let node = r.binding.node().unwrap();
    assert!(vm.back_href().contains(&format!("intersection.html?junction={node}")), "{}", vm.back_href());
    assert_eq!(vm.back_key(), "cmp-back-junction");
}

#[test]
fn a_street_is_not_a_junction() {
    let (ports, ..) = test_ports_with_time();
    let store = CityStore::sample(ports.storage.clone());
    let edge = store.open().view(0).edges[0].uid;
    let binding = CityBinding::street(store, edge);
    assert!(JunctionCompareVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En), Rc::new(binding)).is_none());
}

#[test]
fn the_baseline_is_named_in_the_language_of_the_page() {
    let r = rig(0, "");
    r.vm().i18n().set(Locale::FrCa);
    r.vm().choose(Pick::B, None);
    assert_eq!(r.said.take(), ["Référence et Référence sont identiques."]);
}

/// Every group of the summary is empty.
fn no_lines(summary: &Summary) -> bool {
    summary.groups.iter().all(|g| g.lines.is_empty())
}

#[test]
fn a_raised_table_is_named_among_the_other_differences() {
    let r = rig_with(|j| j.set_raised(true));
    let summary = r.vm().summary();
    assert_eq!(summary.also, [Said::new("cmp-other-raised")], "{summary:?}");
    assert!(no_lines(&summary), "{summary:?}");
    assert_eq!(say_now(&cityloom_util_text_model::word_testing::i18n_for(Locale::En), Units::default(), &summary.also[0]), "the raised table");
    assert_eq!(say_now(&cityloom_util_text_model::word_testing::i18n_for(Locale::FrCa), Units::default(), &summary.also[0]), "le carrefour surélevé");
}

#[test]
fn a_changed_corner_is_named_among_the_other_differences() {
    let r = rig_with(|j| {
        let v = j.view();
        let (uid, radius_mm) = (v.corners[0].uid, v.corners[0].radius_mm);
        j.set_corner(uid, radius_mm + 1000)
    });
    let summary = r.vm().summary();
    assert_eq!(summary.also, [Said::new("cmp-other-corners")], "{summary:?}");
    assert!(no_lines(&summary), "{summary:?}");
    assert_eq!(say_now(&cityloom_util_text_model::word_testing::i18n_for(Locale::En), Units::default(), &summary.also[0]), "corners");
    assert_eq!(say_now(&cityloom_util_text_model::word_testing::i18n_for(Locale::FrCa), Units::default(), &summary.also[0]), "les coins");
}
