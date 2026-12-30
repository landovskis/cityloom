//! The street's compared designs (`street::vm::compare`) over a real city's scenarios.

use crate::city::binding::CityBinding;
use crate::city::store::CityStore;
use crate::street::model::Street;
use crate::street::vm::areas::NoAreas;
use crate::street::vm::compare::StreetCompareVm;
use cityloom_util_design::compare::CompareHost;
use cityloom_util_design::compare::{DiffGroup, Pick, Summary};
use cityloom_util_design_model::scenario_terms::{Action, ScenarioStore};
use cityloom_util_ports_model::ports::Ports;
use cityloom_util_ports_model::ports::{FakePage, MemoryStorage, Page, RecordingAnnouncer, Storage, test_ports_with_time};
use cityloom_util_ports_model::scoped::ScopedStorage;
use cityloom_util_text_model::i18n::Locale;
use cityloom_util_text_model::said::Arg;
use cityloom_util_text_model::said::Said;
use std::rc::Rc;

struct Rig {
    vm: Option<Rc<StreetCompareVm>>,
    binding: CityBinding,
    page: Rc<FakePage>,
    said: Rc<RecordingAnnouncer>,
    storage: Rc<MemoryStorage>,
    ports: Ports,
}

impl Rig {
    fn vm(&self) -> &Rc<StreetCompareVm> {
        self.vm.as_ref().unwrap()
    }
}

/// A city with one street and the given scenarios, each widening the first piece by its amount; the page at
/// `/compare.html?street=E` plus `query`. `read_only` opens it as a read-only project view.
fn rig(widths: &[i32], query: &str, read_only: bool) -> Rig {
    let (mut ports, said, storage, _) = test_ports_with_time();
    let page = Rc::new(FakePage::default());
    ports.page = page.clone();
    let own: Rc<dyn Storage> = Rc::new(ScopedStorage::new(storage.clone(), "p1"));
    let store = CityStore::sample(own.clone());
    let edge = store.open().view(0).edges[0].uid;
    let binding = CityBinding::street(store, edge);
    for (i, w) in widths.iter().enumerate() {
        let id = binding.act(Action::Create(format!("Scenario {i}"))).unwrap().unwrap();
        let mut s = binding.street_editor(Some(id)).unwrap().snapshot();
        s.segments[0].width_mm += w;
        binding.keep_street_in(s, Some(id)).unwrap();
    }
    *page.path.borrow_mut() = format!("/compare.html?street={edge}{query}");
    let scoped: Rc<dyn Storage> = if read_only { Rc::new(ScopedStorage::new(storage.clone(), "p1").only_to_read()) } else { own };
    ports.storage = scoped.clone();
    let binding = CityBinding::street(CityStore::sample(scoped), edge);
    let vm = StreetCompareVm::new(
        ports.clone(),
        cityloom_util_text_model::word_testing::i18n_for(Locale::En),
        std::rc::Rc::new(binding.clone()),
        std::rc::Rc::new(NoAreas),
    );
    Rig { vm, binding, page, said, storage, ports }
}

/// A city with one street whose baseline is the sample's street changed by `baseline`, and one scenario per edit,
/// each made from that baseline and then changed by its edit; the page at `/compare.html?street=E`, comparing the
/// baseline with the first scenario.
fn rig_with(baseline: fn(&mut Street), edits: &[fn(&mut Street)]) -> Rig {
    let (mut ports, said, storage, _) = test_ports_with_time();
    let page = Rc::new(FakePage::default());
    ports.page = page.clone();
    let own: Rc<dyn Storage> = Rc::new(ScopedStorage::new(storage.clone(), "p1"));
    let store = CityStore::sample(own.clone());
    let edge = store.open().view(0).edges[0].uid;
    let binding = CityBinding::street(store, edge);
    let mut base = binding.street_editor(None).unwrap().snapshot();
    baseline(&mut base);
    binding.keep_street_in(base, None).unwrap();
    for (i, edit) in edits.iter().enumerate() {
        let id = binding.act(Action::Create(format!("Scenario {i}"))).unwrap().unwrap();
        let mut s = binding.street_editor(Some(id)).unwrap().snapshot();
        edit(&mut s);
        binding.keep_street_in(s, Some(id)).unwrap();
    }
    *page.path.borrow_mut() = format!("/compare.html?street={edge}");
    ports.storage = own.clone();
    let binding = CityBinding::street(CityStore::sample(own), edge);
    let vm = StreetCompareVm::new(
        ports.clone(),
        cityloom_util_text_model::word_testing::i18n_for(Locale::En),
        std::rc::Rc::new(binding.clone()),
        std::rc::Rc::new(NoAreas),
    );
    Rig { vm, binding, page, said, storage, ports }
}

/// The baseline as the city keeps it.
fn baseline_of(r: &Rig) -> Street {
    r.binding.street_editor(None).unwrap().snapshot()
}

fn kind(id: &str) -> usize {
    cityloom_util_text_model::catalogue::kind_index(id).unwrap()
}

fn piece_lines(r: &Rig) -> Vec<Said> {
    group(&r.vm().summary(), "cmp-h-pieces").lines.clone()
}

/// The lines as the page says them in English.
fn english(lines: &[Said]) -> Vec<String> {
    lines.iter().map(cityloom_util_text_model::word_testing::en).collect()
}

#[test]
fn a_piece_added_in_b_is_listed_with_its_kind_and_width() {
    let r = rig_with(
        |_| {},
        &[|s| {
            s.segments.insert(1, crate::street::model::Segment::new(s.next_uid, kind("bike"), 1_500));
            s.next_uid += 1;
        }],
    );
    let lines = piece_lines(&r);
    let added = Said::new("cmp-piece-added").with("kind", Arg::KindLower("bike")).with("width", Arg::Length(1_500));
    assert_eq!(lines, [added], "the one piece added, and nothing else");
    assert_eq!(english(&lines), ["Added: bike lane, 1.5 m"]);
}

#[test]
fn a_piece_removed_in_b_is_listed_with_its_kind_and_width() {
    let r = rig_with(
        |_| {},
        &[|s| {
            s.segments.pop();
        }],
    );
    let gone = baseline_of(&r).segments.last().unwrap().clone();
    assert_eq!((gone.kind, gone.width_mm), (kind("sidewalk"), 3_500), "the sample's last piece");
    let lines = piece_lines(&r);
    let removed = Said::new("cmp-piece-removed").with("kind", Arg::KindLower("sidewalk")).with("width", Arg::Length(3_500));
    assert_eq!(lines, [removed], "the one piece removed, and nothing else");
    assert_eq!(english(&lines), ["Removed: sidewalk, 3.5 m"]);
}

#[test]
fn a_piece_of_another_kind_in_b_is_listed_as_becoming_it() {
    let r = rig_with(
        |_| {},
        &[|s| {
            let bike = kind("bike");
            s.segments[1].kind = bike;
            s.segments[1].material = cityloom_util_text_model::catalogue::KINDS[bike].materials[0];
            s.segments[1].curb = None;
        }],
    );
    assert_eq!(baseline_of(&r).segments[1].kind, kind("planting"), "the sample's second piece");
    let lines = piece_lines(&r);
    let becomes = Said::new("cmp-piece-kind").with("from", Arg::Kind("planting")).with("to", Arg::KindLower("bike"));
    assert_eq!(lines, [becomes], "the one piece of another kind, neither added nor removed");
    assert_eq!(english(&lines), ["Planting strip becomes bike lane"]);
}

#[test]
fn each_other_difference_is_named_in_also() {
    use crate::street::model::{Calming, CalmingKind, Green, GreenKind, Instance, Speed, Stop, StopKind, TreeSize, Use, Zone};
    use cityloom_util_text_model::catalogue::{KINDS, Side};
    /// Two stretches, the second from 20 m on with its own section, its first piece widened by `widen_mm`.
    fn zones(s: &mut Street, widen_mm: i32) {
        s.length_mm = Some(60_000);
        let mut section = s.segments.clone();
        section[0].width_mm += widen_mm;
        let zone = |from_mm, segments| Zone { from_mm, segments, name: None, speed: Speed::Undecided };
        s.zones = vec![zone(0, None), zone(20_000, Some(section))];
    }
    let cases: [(&str, fn(&mut Street)); 7] = [
        ("cmp-other-speed", |s| s.speed = if s.speed == Speed::Kmh(30) { Speed::Kmh(40) } else { Speed::Kmh(30) }),
        ("cmp-other-stretches", |s| zones(s, 1_000)),
        ("cmp-other-piece-details", |s| {
            let p = s.segments.iter_mut().find(|p| KINDS[p.kind].materials.len() > 1).unwrap();
            p.material = KINDS[p.kind].materials.iter().copied().find(|&m| m != p.material).unwrap();
        }),
        ("cmp-other-curbside", |s| s.curb.push(Instance { side: Side::Right, from_mm: 1_000, length_mm: 5_000, use_: Use::Loading })),
        ("cmp-other-stops", |s| s.stops.push(Stop { side: Side::Right, from_mm: 8_000, length_mm: 12_000, kind: StopKind::Curb, shelter: false, name: None })),
        ("cmp-other-calming", |s| s.calming.push(Calming { from_mm: 30_000, length_mm: 7_000, kind: CalmingKind::Table, first: None })),
        ("cmp-other-green", |s| {
            s.green.push(Green { kind: GreenKind::Tree, from_mm: 2_000, length_mm: 500, offset_mm: 1_000, width_mm: 800, size: Some(TreeSize::M) })
        }),
    ];
    let edits: Vec<fn(&mut Street)> = cases.iter().map(|(_, edit)| *edit).collect();
    let r = rig_with(|s| zones(s, 500), &edits);
    let ids: Vec<u32> = r.binding.scenarios().iter().map(|(id, _)| *id).collect();
    assert_eq!(ids.len(), cases.len());
    for ((key, _), id) in cases.iter().zip(ids) {
        r.vm().choose(Pick::B, Some(id));
        let also: Vec<&str> = r.vm().summary().also.iter().map(|s| s.key).collect();
        assert_eq!(also, [*key], "the scenario for {key}");
    }
    r.vm().choose(Pick::B, None);
    assert!(r.vm().summary().also.is_empty(), "the baseline against itself differs in none of them");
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
    let r = rig(&[500, 900], "", false);
    let first = r.binding.scenarios()[0].0;
    let state = r.vm().compare_state();
    assert_eq!((state.pick_now(Pick::A), state.pick_now(Pick::B)), (None, Some(first)));
    assert!(state.refusal().is_none());
}

#[test]
fn a_wider_piece_in_b_is_in_space_pieces_and_checks() {
    let r = rig(&[3000], "", false);
    let summary = r.vm().summary();
    assert!(!group(&summary, "cmp-h-space").lines.is_empty(), "{summary:?}");
    assert!(group(&summary, "cmp-h-pieces").lines.iter().any(|l| l.key == "cmp-piece-width"), "{summary:?}");
    let checks = group(&summary, "cmp-h-checks");
    assert!(!checks.lines.is_empty(), "a piece 3 m wider flips a check: {summary:?}");
    assert!(checks.lines.iter().all(|l| l.key == "cmp-only-passes" || l.key == "cmp-only-fails"));
    assert!(!summary.is_same());
}

#[test]
fn a_place_with_no_scenarios_compares_the_baseline_with_itself() {
    let r = rig(&[], "", false);
    let state = r.vm().compare_state();
    assert_eq!((state.pick_now(Pick::A), state.pick_now(Pick::B)), (None, None));
    assert!(r.vm().summary().is_same());
}

#[test]
fn the_same_design_twice_is_the_same() {
    let r = rig(&[500, 900], "", false);
    let id = r.binding.scenarios()[1].0;
    r.vm().choose(Pick::A, Some(id));
    r.vm().choose(Pick::B, Some(id));
    let summary = r.vm().summary();
    assert!(summary.is_same(), "{summary:?}");
    assert!(summary.also.is_empty());
}

#[test]
fn a_deleted_scenario_in_the_address_falls_back_and_is_said() {
    let r = rig(&[500], "&b=99", false);
    assert_eq!(r.vm().compare_state().pick_now(Pick::B), None);
    assert_eq!(r.vm().compare_state().refusal(), Some(Said::new("scenario-missing")));
}

#[test]
fn choosing_a_deleted_scenario_falls_back_to_the_baseline_and_says_so() {
    let r = rig(&[500], "", false);
    r.vm().choose(Pick::B, Some(99));
    assert_eq!(r.vm().compare_state().pick_now(Pick::B), None);
    assert_eq!(r.vm().compare_state().refusal(), Some(Said::new("scenario-missing")));
    r.vm().choose(Pick::B, None);
    assert!(r.vm().compare_state().refusal().is_none());
}

#[test]
fn choosing_rewrites_the_address_and_says_the_headline() {
    let r = rig(&[500, 900], "", false);
    let second = r.binding.scenarios()[1].0;
    r.vm().choose(Pick::B, Some(second));
    let path = r.page.path();
    assert!(path.ends_with(&format!("a=base&b={second}")), "{path}");
    let said = r.said.take();
    let n = r.vm().summary().groups.iter().map(|g| g.lines.len()).sum::<usize>() + r.vm().summary().also.len();
    assert_eq!(said, [format!("Scenario 1 differs from Baseline in {n} ways.")]);
}

#[test]
fn opening_and_choosing_write_nothing() {
    let r = rig(&[500, 900], "", false);
    let before = stored(&r.storage);
    let again = StreetCompareVm::new(
        r.ports.clone(),
        cityloom_util_text_model::word_testing::i18n_for(Locale::En),
        std::rc::Rc::new(r.binding.clone()),
        std::rc::Rc::new(NoAreas),
    )
    .unwrap();
    let ids: Vec<u32> = r.binding.scenarios().iter().map(|(id, _)| *id).collect();
    again.choose(Pick::A, Some(ids[1]));
    again.choose(Pick::B, None);
    assert_eq!(stored(&r.storage), before);
}

#[test]
fn read_only_back_link_keeps_view() {
    let r = rig(&[500], "&view=1", true);
    let vm = r.vm();
    assert!(vm.back_href().contains("view=1"), "{}", vm.back_href());
    assert!(vm.back_href().contains("street.html?street="));
    assert_eq!(vm.back_key(), "cmp-back-street");
}

#[test]
fn the_baseline_is_named_in_the_language_of_the_page() {
    let r = rig(&[], "", false);
    r.vm().i18n().set(Locale::FrCa);
    r.vm().choose(Pick::B, None);
    assert_eq!(r.said.take(), ["Référence et Référence sont identiques."]);
}
