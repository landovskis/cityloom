//! The design archive: the format and its compatibility rules, the import's guarantees (nothing overwritten without a
//! choice, nothing changed by a bad archive), the commands, the section's markup and its words.

use std::collections::BTreeMap;
use std::rc::Rc;

use serde_json::{Value, json};

use crate::archive::RESOURCES;
use crate::archive::model::{self, Applied, ArchiveError, Choice, Status};
use crate::archive::text::Outcome;
use crate::archive::view::ArchiveView;
use crate::archive::vm::ArchiveVm;
use crate::city::edits::{self, EDITS_KEY, NEWEST};
use crate::city::store::CityStore;
const PRESENTATION_KEY: &str = "cityloom-presentation";
const RECORD: &str = "current";
use crate::restriction::model::Rule;
use crate::restriction::store::{RESTRICTIONS_KEY, RestrictionStore};
use crate::sync::model::{self as sync, Id, Kind};
use cityloom_util_place_model::area::Area;
use cityloom_util_ports_model::ports::{MemoryStorage, Photo, PhotoError, PhotoStore, Storage, TestPorts, test_ports_full};
use cityloom_util_text_model::i18n::Locale;
use cityloom_util_text_model::word_testing::parity_problems;
use cityloom_util_view::testing::html;

const RING: [[f64; 2]; 3] = [[-73.60, 45.52], [-73.59, 45.52], [-73.59, 45.53]];

fn device() -> TestPorts {
    let t = test_ports_full();
    t.storage.set_now(1_000_000_000_000);
    t
}

/// Work made through the stores' own write paths: a street, a junction and an area rule.
fn design(storage: &Rc<dyn Storage>) {
    let city = CityStore::sample(storage.clone());
    let view = city.open().view(0);
    let street = view.edges[0].uid;
    let mut s = city.open().street_editor(street, 0).unwrap().snapshot();
    s.segments[0].width_mm -= 100;
    s.segments[1].width_mm += 100;
    assert!(city.write_street(street, s));
    let node = view.nodes.iter().find(|n| n.junction).unwrap().uid;
    let mut j = city.open().junction_editor(node, 0).unwrap();
    assert!(j.set_corner(j.current().arms[0].uid, 7_000));
    assert!(city.write_junction(node, j.snapshot()));
    assert!(RestrictionStore::new(storage.clone()).add("Calm", Rule::CarFree, RING.to_vec()).is_some());
}

fn stored(storage: &MemoryStorage, key: &str) -> Value {
    serde_json::from_str(&storage.recall(key).unwrap_or_else(|| panic!("{key} is not kept"))).unwrap()
}

/// Every key and value the storage holds.
fn snapshot(storage: &MemoryStorage) -> BTreeMap<String, String> {
    storage.keys().into_iter().map(|k| (k.clone(), storage.recall(&k).unwrap())).collect()
}

fn archive_of(t: &TestPorts) -> String {
    model::export(&t.ports.storage, &[], "9.9.9", &crate::project::model::FakeDocument).expect("exports")
}

fn raw(edits: Value, rules: Value) -> String {
    let mut doc = json!({"kind": "cityloom-design", "format_version": 1});
    if !edits.is_null() {
        doc["edits"] = edits;
    }
    if !rules.is_null() {
        doc["restrictions"] = rules;
    }
    doc.to_string()
}

fn edits_with(version: u64, streets: Value) -> Value {
    json!({"version": version, "streets": streets, "junctions": {}})
}

// ---- the round trip ----

#[test]
fn the_design_survives_export_then_import_into_an_empty_device() {
    let (a, b) = (device(), device());
    design(&a.ports.storage);
    let text = archive_of(&a);
    let archive = model::parse_and_validate(&text, &crate::project::model::FakeDocument).expect("an archive this build made is whole");
    assert_eq!((archive.streets(), archive.junctions(), archive.rules()), (1, 1, 1));
    let done = model::apply(&archive, &b.ports.storage, Choice::KeepMine, &crate::project::model::FakeDocument).unwrap();
    assert_eq!(done, Applied { added: 3, replaced: 0, kept: 0, same: 0, ..Applied::default() });
    assert_eq!(stored(&b.storage, EDITS_KEY), stored(&a.storage, EDITS_KEY));
    assert_eq!(stored(&b.storage, RESTRICTIONS_KEY)["restrictions"], stored(&a.storage, RESTRICTIONS_KEY)["restrictions"]);
    // the imported work is an edit like any other: marked, so that a device that syncs sends it
    let doc = sync::open(&*b.ports.storage).expect("a sync document was written");
    // The archive still works on the device's own (unscoped) documents: list their records as the sync names them.
    let draft = edits::draft(b.storage.recall(EDITS_KEY).as_deref()).ok().unwrap();
    let ids: Vec<Id> = [(Kind::Street, edits::STREETS), (Kind::Junction, edits::JUNCTIONS)]
        .into_iter()
        .flat_map(|(kind, section)| draft.raw_keys(section).into_iter().map(move |key| Id { kind, key }))
        .chain(RestrictionStore::new(b.ports.storage.clone()).raw_ids().into_iter().map(|key| Id { kind: Kind::Rule, key }))
        .collect();
    assert_eq!(ids.len(), 3);
    for id in ids {
        assert!(doc.entry(&id).is_some_and(|e| e.pending), "{id:?} waits to be sent");
    }
}

#[test]
fn claims_ride_the_archive_untouched() {
    use cityloom_util_design_model::claims::{Choice as Claims, Chosen, ClaimKey, ClaimKind};
    let (a, b) = (device(), device());
    design(&a.ports.storage);
    let city = CityStore::sample(a.ports.storage.clone());
    let street = city.open().view(0).edges[0].uid;
    let chosen = Claims { chosen: vec![Chosen { key: ClaimKey::of(ClaimKind::Walking), note: "Twice as wide".into() }], transit: None };
    assert!(city.write_street_claims(street, None, Some(chosen)));
    let archive = model::parse_and_validate(&archive_of(&a), &crate::project::model::FakeDocument).unwrap();
    model::apply(&archive, &b.ports.storage, Choice::KeepMine, &crate::project::model::FakeDocument).unwrap();
    let claims = |storage: &MemoryStorage| stored(storage, EDITS_KEY)["streets"].as_object().unwrap().values().next().unwrap()["claims"].clone();
    assert!(claims(&a.storage).is_object());
    assert_eq!(claims(&b.storage), claims(&a.storage));
    assert_eq!(stored(&b.storage, EDITS_KEY)["version"], json!(edits::CLAIMS_VERSION));
}

#[test]
fn importing_an_unchanged_archive_again_finds_everything_the_same_and_changes_nothing() {
    let (a, b) = (device(), device());
    design(&a.ports.storage);
    let archive = model::parse_and_validate(&archive_of(&a), &crate::project::model::FakeDocument).unwrap();
    model::apply(&archive, &b.ports.storage, Choice::KeepMine, &crate::project::model::FakeDocument).unwrap();
    let before = snapshot(&b.storage);
    let plan = model::plan_import(&archive, &b.ports.storage, &crate::project::model::FakeDocument).unwrap();
    assert_eq!((plan.count(Status::Same), plan.count(Status::New), plan.count(Status::Conflict)), (3, 0, 0));
    let done = model::apply(&archive, &b.ports.storage, Choice::UseArchive, &crate::project::model::FakeDocument).unwrap();
    assert_eq!(done, Applied { added: 0, replaced: 0, kept: 0, same: 3, ..Applied::default() });
    assert_eq!(snapshot(&b.storage), before);
    // and the archive of the device that imported it is the same design
    let again = model::parse_and_validate(&archive_of(&b), &crate::project::model::FakeDocument).unwrap();
    assert_eq!(model::plan_import(&again, &a.ports.storage, &crate::project::model::FakeDocument).unwrap().count(Status::Same), 3);
}

#[test]
fn an_export_of_a_dated_area_names_its_position_and_reads_the_checksum_of_its_date() {
    let t = device();
    let area = Area::new("Rimouski", 48.4489, -68.524).dated("2026-04-23");
    assert!(CityStore::choose(&*t.ports.storage, &area));
    assert!(CityStore::for_area(t.ports.storage.clone(), area.clone()).keep_network_from(&Default::default(), Some("ab12")));
    let doc: Value = serde_json::from_str(&archive_of(&t)).unwrap();
    assert_eq!(doc["source"]["area_key"], "48.4489,-68.5240");
    assert_eq!(doc["source"]["tile_checksum"], "ab12");
    assert_eq!(doc["area"], area.to_query());
}

#[test]
fn an_export_holds_the_design_and_what_made_it_and_nothing_of_the_account_or_the_network() {
    let a = device();
    design(&a.ports.storage);
    a.storage.remember("cityloom-lang", "fr-CA");
    a.storage.remember("cityloom-theme", "dark");
    a.storage.remember("cityloom-network", "{\"big\":true}");
    let doc: Value = serde_json::from_str(&archive_of(&a)).unwrap();
    let keys: Vec<&str> = doc.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys, ["app_version", "area", "created_at", "edits", "format_version", "kind", "restrictions", "source"]);
    assert_eq!((doc["kind"].as_str(), doc["format_version"].as_u64()), (Some("cityloom-design"), Some(1)));
    assert_eq!(doc["created_at"], "2001-09-09T01:46:40.000Z");
    assert_eq!(doc["app_version"], "9.9.9");
    assert_eq!(doc["source"]["importer_version"], cityloom_streetsmodel::IMPORTER_VERSION);
    assert!(!doc.to_string().contains("fr-CA") && !doc.to_string().contains("big"));
}

#[test]
fn the_file_is_named_by_the_day_and_is_never_a_bare_dot_cityloom() {
    assert_eq!(model::file_name(1_000_000_000_000), "cityloom-2001-09-09.cityloom-design.json");
    assert!(!model::file_name(0).ends_with(".citymodel"));
}

// ---- nothing is overwritten without a choice ----

/// A device whose street is edited one way, and an archive whose same street is edited another, with one new rule.
fn conflict() -> (TestPorts, String, BTreeMap<String, String>) {
    let (a, b) = (device(), device());
    design(&a.ports.storage);
    design(&b.ports.storage);
    let city = CityStore::sample(a.ports.storage.clone());
    let street = city.open().view(0).edges[0].uid;
    let mut s = city.open().street_editor(street, 0).unwrap().snapshot();
    s.segments[0].width_mm -= 200;
    s.segments[1].width_mm += 200;
    assert!(city.write_street(street, s));
    assert!(RestrictionStore::new(a.ports.storage.clone()).add("Slow", Rule::SpeedLimit { kmh: 30 }, RING.to_vec()).is_some());
    let text = archive_of(&a);
    let before = snapshot(&b.storage);
    (b, text, before)
}

#[test]
fn a_place_that_differs_is_a_conflict_and_nothing_is_written_until_the_person_chooses() {
    let (b, text, before) = conflict();
    let vm =
        ArchiveVm::new(b.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), "9.9.9", crate::project::model::FakeDocument::handed());
    vm.import_text(&text);
    assert!(!vm.detail_text().unwrap().contains("presentation"), "nothing is said of one where there is none");
    assert!(vm.confirming());
    assert_eq!(snapshot(&b.storage), before, "asking writes nothing");
    assert!(vm.summary_text().unwrap().contains("1 differ"), "{:?}", vm.summary_text());
    assert_eq!(b.announcer.take().len(), 1, "the question is announced");
    vm.cancel();
    assert_eq!((snapshot(&b.storage), vm.confirming()), (before, false));
    assert_eq!(vm.result_text().unwrap(), "Import cancelled. Nothing on this device was changed.");
}

#[test]
fn keeping_mine_adds_only_what_is_new_and_leaves_the_place_that_differs() {
    let (b, text, before) = conflict();
    let vm =
        ArchiveVm::new(b.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), "9.9.9", crate::project::model::FakeDocument::handed());
    vm.import_text(&text);
    vm.choose(Choice::KeepMine);
    assert_eq!(b.storage.recall(EDITS_KEY), before.get(EDITS_KEY).cloned(), "the street here is as it was");
    assert_eq!(RestrictionStore::new(b.ports.storage.clone()).all().len(), 2, "the new rule was added");
    assert!(vm.result_text().unwrap().starts_with("Import finished. Added: 1. Replaced: 0. Kept as they were here: 1."), "{:?}", vm.result_text());
}

#[test]
fn using_the_archive_replaces_the_place_that_differs_and_marks_it() {
    let (b, text, before) = conflict();
    let archive = model::parse_and_validate(&text, &crate::project::model::FakeDocument).unwrap();
    let done = model::apply(&archive, &b.ports.storage, Choice::UseArchive, &crate::project::model::FakeDocument).unwrap();
    assert_eq!((done.added, done.replaced, done.kept), (1, 1, 0));
    assert_ne!(b.storage.recall(EDITS_KEY), before.get(EDITS_KEY).cloned());
    let key = archive.plan_keys(Kind::Street).remove(0);
    assert_eq!(stored(&b.storage, EDITS_KEY)["streets"][&key], serde_json::from_str::<Value>(&text).unwrap()["edits"]["streets"][&key]);
    assert!(sync::open(&*b.ports.storage).unwrap().entry(&Id::new(Kind::Street, &key)).is_some_and(|e| e.pending));
}

impl model::Archive {
    fn plan_keys(&self, kind: Kind) -> Vec<String> {
        let b = device();
        model::plan_import(self, &b.ports.storage, &crate::project::model::FakeDocument)
            .unwrap()
            .entries
            .into_iter()
            .filter(|e| e.kind == kind)
            .map(|e| e.key)
            .collect()
    }
}

// ---- an archive that cannot be taken leaves everything as it was ----

fn valid() -> Value {
    serde_json::from_str(&{
        let a = device();
        design(&a.ports.storage);
        archive_of(&a)
    })
    .unwrap()
}

#[test]
fn every_kind_of_bad_archive_gets_its_own_error_and_leaves_storage_byte_identical() {
    let good = valid();
    let truncated = good.to_string()[..good.to_string().len() / 2].to_string();
    let with = |f: &dyn Fn(&mut Value)| {
        let mut v = good.clone();
        f(&mut v);
        v.to_string()
    };
    let cases: Vec<(&str, String, ArchiveError)> = vec![
        ("empty", String::new(), ArchiveError::NotJson),
        ("garbage", "not json at all".into(), ArchiveError::NotJson),
        ("binary", "\u{0}\u{1}\u{2}PK".into(), ArchiveError::NotJson),
        ("truncated", truncated, ArchiveError::NotJson),
        ("array", "[1,2]".into(), ArchiveError::NotAnArchive),
        ("area archive", r#"{"kind":"cityloom-area","format_version":1}"#.into(), ArchiveError::NotAnArchive),
        ("some other json", r#"{"streets":{}}"#.into(), ArchiveError::NotAnArchive),
        ("no format version", with(&|v| drop(v.as_object_mut().unwrap().remove("format_version"))), ArchiveError::Damaged(model::PART_HEADER)),
        ("format version zero", with(&|v| v["format_version"] = json!(0)), ArchiveError::Damaged(model::PART_HEADER)),
        ("format version as text", with(&|v| v["format_version"] = json!("1")), ArchiveError::Damaged(model::PART_HEADER)),
        ("future format", with(&|v| v["format_version"] = json!(2)), ArchiveError::FutureFormat(2)),
        ("far future format", with(&|v| v["format_version"] = json!(99)), ArchiveError::FutureFormat(99)),
        ("newer edits", with(&|v| v["edits"]["version"] = json!(NEWEST + 1)), ArchiveError::EditsNewer(u64::from(NEWEST) + 1)),
        ("old edits", with(&|v| v["edits"]["version"] = json!(3)), ArchiveError::EditsOld(3)),
        ("edits without a version", with(&|v| drop(v["edits"].as_object_mut().unwrap().remove("version"))), ArchiveError::Damaged(model::PART_EDITS)),
        ("edits that are not an object", with(&|v| v["edits"] = json!([1])), ArchiveError::Damaged(model::PART_EDITS)),
        ("streets that are not an object", with(&|v| v["edits"]["streets"] = json!(5)), ArchiveError::Damaged(model::PART_EDITS)),
        ("a street that is not an object", with(&|v| v["edits"]["streets"] = json!({"w1~n2~n3": 7})), ArchiveError::Damaged(model::PART_EDITS)),
        ("a key the sync cannot carry", with(&|v| v["edits"]["streets"] = json!({"a b": {}})), ArchiveError::Damaged(model::PART_EDITS)),
        // imported into the first project it would travel as project p-abc's
        ("a key naming another project", with(&|v| v["edits"]["junctions"] = json!({"p-abc:n7": {}})), ArchiveError::Damaged(model::PART_EDITS)),
        ("a rule id naming another project", with(&|v| v["restrictions"]["restrictions"] = json!({"p-abc:r-1": {}})), ArchiveError::Damaged(model::PART_RULES)),
        ("newer rules", with(&|v| v["restrictions"]["version"] = json!(2)), ArchiveError::RulesNewer(2)),
        ("rules without a version", with(&|v| drop(v["restrictions"].as_object_mut().unwrap().remove("version"))), ArchiveError::Damaged(model::PART_RULES)),
        ("rules that are not a table", with(&|v| v["restrictions"]["restrictions"] = json!("x")), ArchiveError::Damaged(model::PART_RULES)),
        ("a rule that is not an object", with(&|v| v["restrictions"]["restrictions"] = json!({"r1": 1})), ArchiveError::Damaged(model::PART_RULES)),
        ("a header field of the wrong type", with(&|v| v["created_at"] = json!(5)), ArchiveError::Damaged(model::PART_HEADER)),
        ("too large", format!("{{\"kind\":\"cityloom-design\",\"pad\":\"{}\"}}", "x".repeat(model::MAX_BYTES)), ArchiveError::TooLarge),
    ];
    for (name, text, expected) in cases {
        assert_eq!(model::parse_and_validate(&text, &crate::project::model::FakeDocument).unwrap_err(), expected, "{name}");
        // the same through the command: a specific message, and storage is untouched, on a device that has work
        let t = device();
        design(&t.ports.storage);
        let before = snapshot(&t.storage);
        let vm = ArchiveVm::new(
            t.ports.clone(),
            cityloom_util_text_model::word_testing::i18n_for(Locale::En),
            "9.9.9",
            crate::project::model::FakeDocument::handed(),
        );
        t.announcer.take();
        vm.import_text(&text);
        assert_eq!(snapshot(&t.storage), before, "{name}");
        let said = vm.result_text().unwrap();
        assert!(said.ends_with("Nothing on this device was changed."), "{name}: {said}");
        assert!(vm.result_is_error() && !vm.confirming(), "{name}");
        assert_eq!(t.announcer.take(), vec![said], "{name}: the error is announced");
    }
}

#[test]
fn the_errors_say_what_is_wrong_in_both_languages() {
    let said = |locale, e: ArchiveError| {
        cityloom_util_text_model::said::say_now(&cityloom_util_text_model::word_testing::i18n_for(locale), Default::default(), &e.said())
    };
    assert!(said(Locale::En, ArchiveError::FutureFormat(2)).contains("format version 2, made by a newer CityLoom"));
    assert!(said(Locale::FrCa, ArchiveError::FutureFormat(2)).contains("version 2 du format"));
    assert!(said(Locale::En, ArchiveError::Damaged(model::PART_RULES)).contains("its area rules cannot be read"));
    assert!(said(Locale::FrCa, ArchiveError::Damaged(model::PART_EDITS)).contains("modifications des rues et des intersections"));
    assert!(said(Locale::En, ArchiveError::TooLarge).contains("10 MB"));
}

// ---- what the panel says when this device's work or storage refuses an import ----

const LOCAL_EDITS_DAMAGED: [(Locale, &str); 2] = [
    (Locale::En, "The street and junction edits on this device cannot be read, so nothing was imported, to protect them. Nothing on this device was changed."),
    (
        Locale::FrCa,
        "Les modifications des rues et des intersections de cet appareil sont illisibles; rien n’a donc été importé, afin de les protéger. Rien n’a été modifié sur cet appareil.",
    ),
];

/// A fresh device whose `key` holds `bad`, an `ArchiveVm` over it in `locale`, and the import of an archive of
/// `design`. Checks that the panel shows `expected` as a refusal, asks nothing, said it once, and wrote nothing.
fn refused_by_local_work(key: &str, bad: &str, locale: Locale, expected: &str) {
    let a = device();
    design(&a.ports.storage);
    let text = archive_of(&a);
    let b = device();
    b.storage.remember(key, bad);
    let before = snapshot(&b.storage);
    let vm = ArchiveVm::new(b.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(locale), "9.9.9", crate::project::model::FakeDocument::handed());
    b.announcer.take();
    vm.import_text(&text);
    assert_eq!(vm.result_text().as_deref(), Some(expected), "{locale:?}");
    assert!(vm.result_is_error(), "{locale:?}: a refusal is shown as an error");
    assert!(!vm.confirming(), "{locale:?}: nothing is asked");
    assert_eq!(b.announcer.take(), vec![expected.to_string()], "{locale:?}: the refusal is announced once");
    assert_eq!(snapshot(&b.storage), before, "{locale:?}: nothing on this device was changed");
}

#[test]
fn the_panel_says_this_device_s_edits_cannot_be_read_in_both_languages() {
    for (locale, expected) in LOCAL_EDITS_DAMAGED {
        refused_by_local_work(EDITS_KEY, "{ not json", locale, expected);
    }
}

#[test]
fn the_panel_says_this_device_s_edits_are_from_a_newer_cityloom_in_both_languages() {
    for (locale, expected) in [
        (
            Locale::En,
            "The street and junction edits on this device were saved by a newer CityLoom, so this one does not change them. Nothing was imported and nothing on this device was changed.",
        ),
        (
            Locale::FrCa,
            "Les modifications des rues et des intersections de cet appareil ont été enregistrées par une version de CityLoom plus récente, et celle-ci ne les modifie donc pas. Rien n’a été importé et rien n’a été modifié sur cet appareil.",
        ),
    ] {
        refused_by_local_work(EDITS_KEY, r#"{"version":99,"streets":{}}"#, locale, expected);
    }
}

#[test]
fn the_panel_says_this_device_s_area_rules_cannot_be_read_in_both_languages() {
    for (locale, expected) in [
        (Locale::En, "The area rules on this device cannot be read, so nothing was imported, to protect them. Nothing on this device was changed."),
        (
            Locale::FrCa,
            "Les règles de zone de cet appareil sont illisibles; rien n’a donc été importé, afin de les protéger. Rien n’a été modifié sur cet appareil.",
        ),
    ] {
        refused_by_local_work(RESTRICTIONS_KEY, "garbage", locale, expected);
    }
}

#[test]
fn the_panel_says_this_device_s_area_rules_are_from_a_newer_cityloom_in_both_languages() {
    for (locale, expected) in [
        (
            Locale::En,
            "The area rules on this device were saved by a newer CityLoom, so this one does not change them. Nothing was imported and nothing on this device was changed.",
        ),
        (
            Locale::FrCa,
            "Les règles de zone de cet appareil ont été enregistrées par une version de CityLoom plus récente, et celle-ci ne les modifie donc pas. Rien n’a été importé et rien n’a été modifié sur cet appareil.",
        ),
    ] {
        refused_by_local_work(RESTRICTIONS_KEY, r#"{"version":2,"restrictions":{}}"#, locale, expected);
    }
}

#[test]
fn the_panel_says_the_browser_would_not_keep_the_import_in_both_languages() {
    let a = device();
    design(&a.ports.storage);
    let text = archive_of(&a);
    for (locale, expected) in [
        (
            Locale::En,
            "This browser would not keep the imported work; its storage may be full or blocked. What had been written was put back, so nothing on this device was changed.",
        ),
        (
            Locale::FrCa,
            "Ce navigateur n’a pas conservé le travail importé; son espace de stockage est peut-être plein ou bloqué. Ce qui avait été écrit a été remis en place\u{a0}: rien n’a été modifié sur cet appareil.",
        ),
    ] {
        let b = device();
        b.storage.refuse(EDITS_KEY);
        let vm =
            ArchiveVm::new(b.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(locale), "9.9.9", crate::project::model::FakeDocument::handed());
        b.announcer.take();
        vm.import_text(&text);
        assert_eq!(vm.result_text().as_deref(), Some(expected), "{locale:?}");
        assert!(vm.result_is_error(), "{locale:?}: a refusal is shown as an error");
        assert!(!vm.confirming(), "{locale:?}: nothing is asked");
        assert_eq!(b.announcer.take(), vec![expected.to_string()], "{locale:?}: the refusal is announced once");
        assert_eq!(b.storage.recall(EDITS_KEY), None, "{locale:?}: no edits were kept");
        // the rules, written first, are put back: this device had none, so its document is back to holding none
        assert!(RestrictionStore::new(b.ports.storage.clone()).all().is_empty(), "{locale:?}: the rules were put back");
    }
}

#[test]
fn a_refusal_after_the_person_chooses_is_said_in_both_languages() {
    for (locale, expected) in LOCAL_EDITS_DAMAGED {
        let (b, text, _) = conflict();
        let vm =
            ArchiveVm::new(b.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(locale), "9.9.9", crate::project::model::FakeDocument::handed());
        vm.import_text(&text);
        assert!(vm.confirming(), "{locale:?}: the import waits on the person's choice");
        b.storage.remember(EDITS_KEY, "{ not json");
        vm.choose(Choice::UseArchive);
        assert_eq!(vm.result_text().as_deref(), Some(expected), "{locale:?}");
        assert!(vm.result_is_error(), "{locale:?}: a refusal is shown as an error");
        assert!(!vm.confirming(), "{locale:?}: the question is gone");
        assert_eq!(b.announcer.take().last().map(String::as_str), Some(expected), "{locale:?}: the refusal is announced");
    }
}

#[test]
fn local_work_that_cannot_take_records_stops_the_import_and_is_left_byte_identical() {
    let text = archive_of(&{
        let a = device();
        design(&a.ports.storage);
        a
    });
    let archive = model::parse_and_validate(&text, &crate::project::model::FakeDocument).unwrap();
    for (key, bad, expected) in [
        (EDITS_KEY, "{ not json", ArchiveError::LocalEdits { newer: false }),
        (EDITS_KEY, r#"{"version":99,"streets":{}}"#, ArchiveError::LocalEdits { newer: true }),
        (EDITS_KEY, r#"{"version":2,"streets":{}}"#, ArchiveError::LocalEdits { newer: false }),
        (RESTRICTIONS_KEY, "garbage", ArchiveError::LocalRules { newer: false }),
        (RESTRICTIONS_KEY, r#"{"version":2,"restrictions":{}}"#, ArchiveError::LocalRules { newer: true }),
    ] {
        let b = device();
        b.storage.remember(key, bad);
        let before = snapshot(&b.storage);
        assert_eq!(model::plan_import(&archive, &b.ports.storage, &crate::project::model::FakeDocument).unwrap_err(), expected, "{bad}");
        assert_eq!(model::apply(&archive, &b.ports.storage, Choice::UseArchive, &crate::project::model::FakeDocument).unwrap_err(), expected, "{bad}");
        assert_eq!(snapshot(&b.storage), before, "{bad}: no copy aside, no marks, nothing written");
    }
}

#[test]
fn a_document_that_the_archive_has_nothing_for_does_not_stop_the_import() {
    let rules_only = raw(Value::Null, json!({"version": 1, "restrictions": {"r-1": {"name": "A", "rule": {"kind": "car_free"}, "ring": RING}}}));
    let b = device();
    b.storage.remember(EDITS_KEY, "damaged");
    let archive = model::parse_and_validate(&rules_only, &crate::project::model::FakeDocument).unwrap();
    assert_eq!(model::apply(&archive, &b.ports.storage, Choice::KeepMine, &crate::project::model::FakeDocument).unwrap().added, 1);
    assert_eq!(b.storage.recall(EDITS_KEY).as_deref(), Some("damaged"));
}

#[test]
fn a_write_that_fails_puts_back_what_was_written() {
    let a = device();
    design(&a.ports.storage);
    let archive = model::parse_and_validate(&archive_of(&a), &crate::project::model::FakeDocument).unwrap();
    // the rules are written first; the edits then fail: the rules go back to what they were
    let b = device();
    assert!(RestrictionStore::new(b.ports.storage.clone()).add("Mine", Rule::CarFree, RING.to_vec()).is_some());
    let rules_before = b.storage.recall(RESTRICTIONS_KEY);
    b.storage.refuse(EDITS_KEY);
    assert_eq!(model::apply(&archive, &b.ports.storage, Choice::KeepMine, &crate::project::model::FakeDocument).unwrap_err(), ArchiveError::StorageRefused);
    assert_eq!(b.storage.recall(RESTRICTIONS_KEY), rules_before);
    assert_eq!(b.storage.recall(EDITS_KEY), None);
    let marked = sync::open(&*b.ports.storage).unwrap();
    assert!(marked.records.keys().all(|name| name.starts_with("rule/")), "only the rule b added itself is marked: {:?}", marked.records.keys());
}

// ---- compatibility ----

#[test]
fn fields_this_build_does_not_know_are_ignored_and_reserved_ones_are_neither_read_nor_written() {
    let text = json!({
        "kind": "cityloom-design", "format_version": 1, "app_version": "9.9.9", "created_at": "2030-01-01T00:00:00.000Z",
        "source": {"area_key": "1,2", "something_new": [1]}, "future_top_level": {"a": 1},
        "notes": {"w1~n2~n3": "a note"}, "scenarios": [{"name": "later"}],
        "edits": edits_with(5, json!({"w1~n2~n3": {"ways": [1], "import": 11, "street": {}, "from_a_newer_build": {"x": [1, 2]}}})),
    })
    .to_string();
    let archive = model::parse_and_validate(&text, &crate::project::model::FakeDocument).expect("unknown fields are not an error");
    assert_eq!((archive.format_version, archive.app_version.as_str(), archive.source.area_key.as_deref()), (1, "9.9.9", Some("1,2")));
    let b = device();
    assert_eq!(model::apply(&archive, &b.ports.storage, Choice::KeepMine, &crate::project::model::FakeDocument).unwrap().added, 1);
    assert_eq!(stored(&b.storage, EDITS_KEY)["streets"]["w1~n2~n3"]["from_a_newer_build"], json!({"x": [1, 2]}), "a record travels as it is");
    // this build's own export of that device writes neither reserved field
    let out: Value = serde_json::from_str(&archive_of(&b)).unwrap();
    assert!(out.get("notes").is_none() && out.get("scenarios").is_none() && out.get("future_top_level").is_none());
}

#[test]
fn a_minimal_version_1_archive_is_read() {
    let archive = model::parse_and_validate(r#"{"kind":"cityloom-design","format_version":1}"#, &crate::project::model::FakeDocument).unwrap();
    assert!(archive.is_empty());
    let b = device();
    let done = model::apply(&archive, &b.ports.storage, Choice::KeepMine, &crate::project::model::FakeDocument).unwrap();
    assert_eq!(done, Applied::default());
    assert!(b.storage.keys().is_empty());
    let vm =
        ArchiveVm::new(b.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), "9.9.9", crate::project::model::FakeDocument::handed());
    vm.import_text(r#"{"kind":"cityloom-design","format_version":1}"#);
    assert_eq!(vm.result_text().unwrap(), "Nothing to import: everything in this archive is already on this device.");
}

#[test]
fn a_stale_record_in_an_archive_is_not_imported() {
    let stamped = json!({"street": {}, "import": 11});
    let streets = json!({"w1~n2~n3": stamped, "w4~n5~n6": {"street": {}}, "w7~n8~n9": {"street": {}, "import": 10}});
    let archive = model::parse_and_validate(&raw(edits_with(17, streets), Value::Null), &crate::project::model::FakeDocument).unwrap();
    assert_eq!(archive.streets(), 1);
    let b = device();
    let plan = model::plan_import(&archive, &b.ports.storage, &crate::project::model::FakeDocument).unwrap();
    assert_eq!(plan.entries.len(), 1);
    assert_eq!(model::apply(&archive, &b.ports.storage, Choice::KeepMine, &crate::project::model::FakeDocument).unwrap().added, 1);
    let kept = stored(&b.storage, EDITS_KEY);
    assert_eq!(kept["streets"].as_object().unwrap().keys().collect::<Vec<_>>(), ["w1~n2~n3"]);
}

const STALE_ONLY: &str =
    "Nothing to import: this archive was saved before the map was rebuilt with one street per block, so its street and junction edits no longer apply.";

fn import_text_of(text: &str, locale: Locale) -> String {
    let b = device();
    let vm = ArchiveVm::new(b.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(locale), "9.9.9", crate::project::model::FakeDocument::handed());
    vm.import_text(text);
    vm.result_text().unwrap()
}

#[test]
fn an_archive_holding_only_stale_records_says_so_and_not_that_everything_is_already_here() {
    let streets = json!({"w1~n2~n3": {"street": {}}, "w4~n5~n6": {"street": {}, "import": 10}});
    let text = raw(edits_with(17, streets), Value::Null);
    assert_eq!(model::parse_and_validate(&text, &crate::project::model::FakeDocument).unwrap().stale(), 2);
    assert_eq!(import_text_of(&text, Locale::En), STALE_ONLY);
    assert!(import_text_of(&text, Locale::FrCa).starts_with("Rien à importer\u{a0}: cette archive a été enregistrée avant"));
}

#[test]
fn an_archive_of_stale_and_current_records_that_are_already_here_keeps_the_usual_outcome() {
    let a = device();
    design(&a.ports.storage);
    let mut doc = valid();
    doc["edits"]["streets"]["w9~n8~n7"] = json!({"street": {}});
    let text = doc.to_string();
    let vm =
        ArchiveVm::new(a.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), "9.9.9", crate::project::model::FakeDocument::handed());
    vm.import_text(&text);
    assert_eq!(vm.result_text().unwrap(), "Nothing to import: everything in this archive is already on this device.");
}

#[test]
fn edits_of_every_version_this_build_reads_are_accepted_and_written_at_the_version_their_content_needs() {
    // (content of one street record, the version a document holding it is written as)
    let plain = json!({"street": {}, "import": 11});
    let cases = [
        (4, plain.clone(), 5),
        (5, plain.clone(), 5),
        (6, json!({"street": {"zones": [{"from_mm": 0}]}}), 6),
        (7, json!({"street": {"speed_kmh": null}}), 7),
        (8, json!({"street": {"curb": [{"side": "right"}]}}), 8),
        (9, json!({"street": {"stops": [{"side": "right"}]}}), 9),
        (11, json!({"street": {"green": [{"kind": "tree"}]}}), 11),
        (12, json!({"street": {"calming": [{"from_mm": 0, "length_mm": 7000, "kind": "table"}]}}), 12),
        (13, json!({"street": {"zones": [{"from_mm": 0}, {"from_mm": 20000, "speed_kmh": 30}]}}), 13),
        (14, json!({"street": {"calming": [{"from_mm": 0, "length_mm": 24000, "kind": "chicane"}]}}), 14),
        (15, json!({"street": {"calming": [{"from_mm": 0, "length_mm": 2000, "kind": "modal_filter"}]}}), 15),
        (16, json!({"street": {}, "scenarios": [{"id": 1, "name": "A", "design": {}}]}), 16),
        (17, json!({"street": {}, "import": 11}), 17),
        (18, plain.clone(), 5),
        (19, plain.clone(), 5),
        (20, plain.clone(), 5),
        (21, plain.clone(), 5),
        (22, plain.clone(), 5),
        (23, plain.clone(), 5),
        (24, plain.clone(), 5),
        (25, json!({"street": {"pieces_sourced": true}}), 25),
        (26, json!({"street": {}, "claims": {"chosen": [{"key": {"kind": "walking"}}]}}), 26),
        (27, json!({"street": {"curb_chosen": true}}), 27),
        (28, json!({"street": {}, "claims": {"chosen": [{"key": {"kind": "bus-lane"}}], "transit": {}}}), 28),
        (NEWEST.into(), plain.clone(), 5),
    ];
    assert_eq!(
        NEWEST, 28,
        "a new edits version needs a row here (18, a crossing on call, 19, passive detection, 20, an actuated street, 21, a bike movement on detection, 22, a street given transit priority, 23, a street with pre-emption on, and 24, time-of-day plans, are a junction's: below)"
    );
    for (version, mut record, written) in cases {
        record["import"] = json!(11); // an unstamped record is stale and never imported
        let text = raw(edits_with(version, json!({"w1~n2~n3": record})), Value::Null);
        let archive = model::parse_and_validate(&text, &crate::project::model::FakeDocument).unwrap_or_else(|e| panic!("version {version}: {e:?}"));
        let b = device();
        assert_eq!(model::apply(&archive, &b.ports.storage, Choice::KeepMine, &crate::project::model::FakeDocument).unwrap().added, 1, "version {version}");
        // the import stamp every imported record needs makes the document at least version 17; what the record holds
        // above that (a chosen curb, 27, or a transit claim, 28) raises it further
        assert_eq!(stored(&b.storage, EDITS_KEY)["version"], u32::max(written, edits::IMPORT_STAMP_VERSION), "version {version}");
    }
    // a signal plan needs version 10
    let signal = json!({"state": {"signal_plan": {"phases": []}}});
    let doc = json!({"version": 5, "streets": {}, "junctions": {"n7": signal}});
    let mut doc = doc;
    doc["junctions"]["n7"]["import"] = json!(11);
    let b = device();
    let archive = model::parse_and_validate(&raw(doc, Value::Null), &crate::project::model::FakeDocument).unwrap();
    assert_eq!(model::apply(&archive, &b.ports.storage, Choice::KeepMine, &crate::project::model::FakeDocument).unwrap().added, 1);
    assert_eq!(stored(&b.storage, EDITS_KEY)["version"], edits::IMPORT_STAMP_VERSION);
    // a crossing on call needs version 18
    let calls = json!({"state": {"arms": [{"calls": 12}]}, "import": 11});
    let doc = json!({"version": 18, "streets": {}, "junctions": {"n8": calls}});
    let b = device();
    let archive = model::parse_and_validate(&raw(doc, Value::Null), &crate::project::model::FakeDocument).unwrap();
    assert_eq!(model::apply(&archive, &b.ports.storage, Choice::KeepMine, &crate::project::model::FakeDocument).unwrap().added, 1);
    assert_eq!(stored(&b.storage, EDITS_KEY)["version"], edits::CALLS_VERSION);
    // a crossing on call with passive detection needs version 19
    let passive = json!({"state": {"arms": [{"calls": 12, "detection": "passive"}]}, "import": 11});
    let doc = json!({"version": 19, "streets": {}, "junctions": {"n9": passive}});
    let b = device();
    let archive = model::parse_and_validate(&raw(doc, Value::Null), &crate::project::model::FakeDocument).unwrap();
    assert_eq!(model::apply(&archive, &b.ports.storage, Choice::KeepMine, &crate::project::model::FakeDocument).unwrap().added, 1);
    assert_eq!(stored(&b.storage, EDITS_KEY)["version"], edits::DETECTION_VERSION);
    // an actuated street needs version 20
    let actuated = json!({"state": {"arms": [{"actuation": {"min_green_s": 7, "gap_s": 3, "max_green_s": 45, "vehicles": 300}}]}, "import": 11});
    let doc = json!({"version": 20, "streets": {}, "junctions": {"n9": actuated}});
    let b = device();
    let archive = model::parse_and_validate(&raw(doc, Value::Null), &crate::project::model::FakeDocument).unwrap();
    assert_eq!(model::apply(&archive, &b.ports.storage, Choice::KeepMine, &crate::project::model::FakeDocument).unwrap().added, 1);
    assert_eq!(stored(&b.storage, EDITS_KEY)["version"], edits::ACTUATION_VERSION);
    // a bike movement on detection needs version 21
    let detected = json!({"state": {"arms": [{"cyclists": 30}]}, "import": 11});
    let doc = json!({"version": 21, "streets": {}, "junctions": {"n9": detected}});
    let b = device();
    let archive = model::parse_and_validate(&raw(doc, Value::Null), &crate::project::model::FakeDocument).unwrap();
    assert_eq!(model::apply(&archive, &b.ports.storage, Choice::KeepMine, &crate::project::model::FakeDocument).unwrap().added, 1);
    assert_eq!(stored(&b.storage, EDITS_KEY)["version"], edits::BICYCLE_VERSION);
    // a street given transit priority needs version 22
    let given = json!({"state": {"arms": [{"transit_priority": {"mode": "extension", "buses": 12}}]}, "import": 11});
    let doc = json!({"version": 22, "streets": {}, "junctions": {"n9": given}});
    let b = device();
    let archive = model::parse_and_validate(&raw(doc, Value::Null), &crate::project::model::FakeDocument).unwrap();
    assert_eq!(model::apply(&archive, &b.ports.storage, Choice::KeepMine, &crate::project::model::FakeDocument).unwrap().added, 1);
    assert_eq!(stored(&b.storage, EDITS_KEY)["version"], edits::TRANSIT_VERSION);
    // a street with pre-emption on needs version 23
    let on = json!({"state": {"arms": [{"preemption": 2}]}, "import": 11});
    let doc = json!({"version": 23, "streets": {}, "junctions": {"n9": on}});
    let b = device();
    let archive = model::parse_and_validate(&raw(doc, Value::Null), &crate::project::model::FakeDocument).unwrap();
    assert_eq!(model::apply(&archive, &b.ports.storage, Choice::KeepMine, &crate::project::model::FakeDocument).unwrap().added, 1);
    assert_eq!(stored(&b.storage, EDITS_KEY)["version"], edits::PREEMPTION_VERSION);
    // a junction with time-of-day plans needs version 24
    let planned = json!({"state": {"arms": [], "plans": [{"id": 1, "name": "Night"}]}, "import": 11});
    let doc = json!({"version": 24, "streets": {}, "junctions": {"n9": planned}});
    let b = device();
    let archive = model::parse_and_validate(&raw(doc, Value::Null), &crate::project::model::FakeDocument).unwrap();
    assert_eq!(model::apply(&archive, &b.ports.storage, Choice::KeepMine, &crate::project::model::FakeDocument).unwrap().added, 1);
    assert_eq!(stored(&b.storage, EDITS_KEY)["version"], edits::PLANS_VERSION);
    // a street with the sources of its pieces needs version 25
    let sourced = json!({"street": {"pieces_sourced": true}, "import": 11});
    let doc = json!({"version": 25, "streets": {"w1~n2~n3": sourced}, "junctions": {}});
    let b = device();
    let archive = model::parse_and_validate(&raw(doc, Value::Null), &crate::project::model::FakeDocument).unwrap();
    assert_eq!(model::apply(&archive, &b.ports.storage, Choice::KeepMine, &crate::project::model::FakeDocument).unwrap().added, 1);
    assert_eq!(stored(&b.storage, EDITS_KEY)["version"], edits::SOURCE_VERSION);
    for refused in [3, NEWEST + 1] {
        assert!(
            model::parse_and_validate(&raw(edits_with(refused.into(), json!({})), Value::Null), &crate::project::model::FakeDocument).is_err(),
            "version {refused}"
        );
    }
}

#[test]
fn new_records_join_a_document_that_holds_others_and_the_others_are_not_touched() {
    let b = device();
    b.storage.remember(EDITS_KEY, &edits_with(5, json!({"w9~n8~n7": {"street": {}, "theirs": 1}})).to_string());
    let archive =
        model::parse_and_validate(&raw(edits_with(5, json!({"w1~n2~n3": {"street": {}, "import": 11}})), Value::Null), &crate::project::model::FakeDocument)
            .unwrap();
    model::apply(&archive, &b.ports.storage, Choice::KeepMine, &crate::project::model::FakeDocument).unwrap();
    let doc = stored(&b.storage, EDITS_KEY);
    assert_eq!(doc["streets"]["w9~n8~n7"], json!({"street": {}, "theirs": 1}));
    assert!(doc["streets"]["w1~n2~n3"].is_object());
    assert!(matches!(edits::parse(b.storage.recall(EDITS_KEY).as_deref()), edits::Document::Current(_)));
}

// ---- the commands ----

#[test]
fn export_offers_a_file_and_says_so_and_with_no_work_makes_none() {
    let t = device();
    let vm =
        ArchiveVm::new(t.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), "9.9.9", crate::project::model::FakeDocument::handed());
    vm.export();
    assert_eq!(t.files.take_saved(), vec![]);
    assert_eq!(vm.result_text().unwrap(), "You have no design work to export yet, so no file was made.");
    design(&t.ports.storage);
    t.announcer.take();
    vm.export();
    let saved = t.files.take_saved();
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].0, "cityloom-2001-09-09.cityloom-design.json");
    assert!(model::parse_and_validate(&saved[0].1, &crate::project::model::FakeDocument).is_ok());
    assert_eq!(vm.result_text().unwrap(), "Saved cityloom-2001-09-09.cityloom-design.json with 3 records of your design work.");
    assert_eq!(t.announcer.take(), vec![vm.result_text().unwrap()]);
    t.files.refuse_saves(true);
    vm.export();
    assert!(vm.result_text().unwrap().starts_with("The file could not be offered"));
}

#[test]
fn with_no_project_open_the_archive_of_the_page_does_nothing_and_with_one_it_works_in_it() {
    use crate::project::ProjectStore;
    let a = device();
    design(&a.ports.storage);
    let text = archive_of(&a);
    let b = device();
    // none opened, then one opened and deleted since: the page resolves no project
    for gone in [false, true] {
        if gone {
            let p = ProjectStore::new(b.ports.storage.clone()).create("Gone").unwrap();
            assert!(ProjectStore::new(b.ports.storage.clone()).open(&p.id));
            assert!(ProjectStore::new(b.ports.storage.clone()).delete(&p.id, &crate::project::model::FakeDocument));
        }
        let before = snapshot(&b.storage);
        let vm = ArchiveVm::for_page(
            b.ports.clone(),
            cityloom_util_text_model::word_testing::i18n_for(Locale::En),
            "9.9.9",
            crate::project::model::FakeDocument::handed(),
        );
        b.files.stage("x.cityloom-design.json", &text);
        vm.import();
        vm.import_text(&text);
        vm.choose(Choice::UseArchive);
        vm.export();
        assert_eq!(snapshot(&b.storage), before, "nothing written and nothing marked");
        assert_eq!(b.files.take_saved(), vec![]);
        assert_eq!(vm.result_text(), None);
    }
    // the page's project: the import goes into it
    let p = ProjectStore::new(b.ports.storage.clone()).create("Here").unwrap();
    *b.page.path.borrow_mut() = format!("/account.html?project={}", p.id);
    let vm = ArchiveVm::for_page(
        b.ports.clone(),
        cityloom_util_text_model::word_testing::i18n_for(Locale::En),
        "9.9.9",
        crate::project::model::FakeDocument::handed(),
    );
    vm.import_text(&text);
    assert!(b.storage.recall(&format!("{EDITS_KEY}@{}", p.id)).is_some_and(|v| !v.is_empty()));
    assert_eq!(b.storage.recall(EDITS_KEY), None);
}

/// A device with two projects, `first` holding `design` and `p1` holding only a street of its own and a rule of its
/// own; the page is opened in `p1`.
fn two_projects() -> (TestPorts, String) {
    use crate::project::ProjectStore;
    use cityloom_util_ports_model::scoped::in_project;
    let t = device();
    let projects = ProjectStore::new(t.ports.storage.clone());
    let first = projects.create("First").unwrap();
    let p1 = projects.create("Other").unwrap();
    design(&in_project(t.ports.clone(), &first.id).storage);
    let own = in_project(t.ports.clone(), &p1.id).storage;
    let city = CityStore::sample(own.clone());
    let street = city.open().view(0).edges[1].uid;
    let mut s = city.open().street_editor(street, 0).unwrap().snapshot();
    s.segments[0].width_mm -= 300;
    s.segments[1].width_mm += 300;
    assert!(city.write_street(street, s));
    assert!(RestrictionStore::new(own).add("Only here", Rule::SpeedLimit { kmh: 20 }, RING.to_vec()).is_some());
    *t.page.path.borrow_mut() = format!("/account.html?project={}", p1.id);
    (t, p1.id)
}

#[test]
fn an_export_from_a_project_holds_that_project_s_work_and_none_of_another_s() {
    let (t, p1) = two_projects();
    let vm = ArchiveVm::for_page(
        t.ports.clone(),
        cityloom_util_text_model::word_testing::i18n_for(Locale::En),
        "9.9.9",
        crate::project::model::FakeDocument::handed(),
    );
    vm.export();
    let saved = t.files.take_saved();
    assert_eq!(saved.len(), 1);
    let archive = model::parse_and_validate(&saved[0].1, &crate::project::model::FakeDocument).unwrap();
    assert_eq!((archive.streets(), archive.junctions(), archive.rules()), (1, 0, 1));
    let doc: Value = serde_json::from_str(&saved[0].1).unwrap();
    assert_eq!(doc["edits"]["streets"], stored(&t.storage, &format!("{EDITS_KEY}@{p1}"))["streets"]);
    let names: Vec<&str> = doc["restrictions"]["restrictions"].as_object().unwrap().values().filter_map(|r| r["name"].as_str()).collect();
    assert_eq!(names, ["Only here"]);
}

#[test]
fn an_import_into_a_project_writes_only_that_project_s_documents_and_marks_only_its_records() {
    let (t, p1) = two_projects();
    // The archive: what p1 holds (the same), a street p1 holds edited another way (a conflict), and a junction and a
    // rule it does not hold (new).
    let a = device();
    design(&a.ports.storage);
    // the street p1 holds, edited another way on another device
    let c = device();
    let city = CityStore::sample(c.ports.storage.clone());
    let street = city.open().view(0).edges[1].uid;
    let mut s = city.open().street_editor(street, 0).unwrap().snapshot();
    s.segments[0].width_mm -= 500;
    s.segments[1].width_mm += 500;
    assert!(city.write_street(street, s));
    let differs = stored(&c.storage, EDITS_KEY)["streets"].clone();
    let key = differs.as_object().unwrap().keys().next().unwrap().clone();
    assert!(stored(&t.storage, &format!("{EDITS_KEY}@{p1}"))["streets"].get(&key).is_some(), "p1 holds that street");
    let mut doc: Value = serde_json::from_str(&archive_of(&a)).unwrap();
    doc["edits"]["streets"] = differs;
    let mut rules = stored(&t.storage, &format!("{RESTRICTIONS_KEY}@{p1}"))["restrictions"].clone();
    let theirs = doc["restrictions"]["restrictions"].as_object().unwrap().values().next().unwrap().clone();
    rules["r9"] = theirs;
    doc["restrictions"]["restrictions"] = rules;
    let text = doc.to_string();

    let before = snapshot(&t.storage);
    let vm = ArchiveVm::for_page(
        t.ports.clone(),
        cityloom_util_text_model::word_testing::i18n_for(Locale::En),
        "9.9.9",
        crate::project::model::FakeDocument::handed(),
    );
    vm.import_text(&text);
    assert!(vm.confirming(), "{:?}", vm.result_text());
    let plan = model::plan_import(
        &model::parse_and_validate(&text, &crate::project::model::FakeDocument).unwrap(),
        &cityloom_util_ports_model::scoped::in_project(t.ports.clone(), &p1).storage,
        &crate::project::model::FakeDocument,
    )
    .unwrap();
    assert_eq!((plan.count(Status::New), plan.count(Status::Same), plan.count(Status::Conflict)), (2, 1, 1));
    vm.choose(Choice::UseArchive);
    assert!(vm.result_text().unwrap().starts_with("Import finished. Added: 2. Replaced: 1."), "{:?}", vm.result_text());

    let after = snapshot(&t.storage);
    let changed: Vec<&String> =
        after.keys().chain(before.keys()).filter(|k| before.get(*k) != after.get(*k)).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
    let edits_here = format!("{EDITS_KEY}@{p1}");
    let rules_here = format!("{RESTRICTIONS_KEY}@{p1}");
    assert_eq!(
        changed,
        [&edits_here, &rules_here, &sync::SYNC_KEY.to_string()].into_iter().collect::<std::collections::BTreeSet<_>>().into_iter().collect::<Vec<_>>()
    );
    assert_eq!(stored(&t.storage, &edits_here)["streets"][&key], doc["edits"]["streets"][&key]);
    // every record the import marked is one of p1's
    let earlier = MemoryStorage::default();
    if let Some(doc) = before.get(sync::SYNC_KEY) {
        earlier.remember(sync::SYNC_KEY, doc);
    }
    let was = sync::open(&earlier).map(|d| d.records).unwrap_or_default();
    let now = sync::open(&*t.ports.storage).unwrap().records;
    let marked: Vec<&String> = now.iter().filter(|(name, e)| was.get(*name) != Some(*e)).map(|(name, _)| name).collect();
    // the new junction and rule (the replaced street was already waiting to be sent, as p1's own edit)
    assert_eq!(marked.len(), 2, "{marked:?}");
    let replaced = Id::new(Kind::Street, &cityloom_util_ports_model::project_id::wire_key(&p1, &key));
    assert!(now.get(&replaced.name()).is_some_and(|e| e.pending), "{replaced:?} waits to be sent");
    for name in marked {
        let id = Id::from_name(name).unwrap();
        assert_eq!(cityloom_util_ports_model::project_id::split_key(&id.key).0, p1, "{name}");
    }
}

#[test]
fn export_refuses_work_it_cannot_read_rather_than_make_an_archive_that_lacks_it() {
    let t = device();
    t.storage.remember(EDITS_KEY, "damaged");
    let vm =
        ArchiveVm::new(t.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), "9.9.9", crate::project::model::FakeDocument::handed());
    vm.export();
    assert_eq!(t.files.take_saved(), vec![]);
    assert!(vm.result_is_error());
    assert_eq!(t.storage.recall(EDITS_KEY).as_deref(), Some("damaged"));
}

#[test]
fn import_reads_the_file_the_person_picked_and_a_cancelled_chooser_does_nothing() {
    let a = device();
    design(&a.ports.storage);
    let text = archive_of(&a);
    let b = device();
    let vm =
        ArchiveVm::new(b.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), "9.9.9", crate::project::model::FakeDocument::handed());
    vm.import();
    assert_eq!((vm.result_text(), b.storage.keys().len()), (None, 0), "no file chosen: nothing happens");
    b.files.stage("mine.cityloom-design.json", &text);
    vm.import();
    assert_eq!(vm.result_text().unwrap(), "Import finished. Added: 3. Replaced: 0. Kept as they were here: 0. Already identical: 0.");
    assert_eq!(
        model::plan_import(
            &model::parse_and_validate(&text, &crate::project::model::FakeDocument).unwrap(),
            &b.ports.storage,
            &crate::project::model::FakeDocument
        )
        .unwrap()
        .count(Status::Same),
        3
    );
}

#[test]
fn the_result_follows_a_language_switch() {
    let a = device();
    let i18n = cityloom_util_text_model::word_testing::i18n_for(Locale::En);
    let vm = ArchiveVm::new(a.ports.clone(), i18n.clone(), "9.9.9", crate::project::model::FakeDocument::handed());
    vm.import_text("nonsense");
    let english = vm.result_text().unwrap();
    i18n.set(Locale::FrCa);
    assert_ne!(vm.result_text().unwrap(), english);
    assert!(vm.result_text().unwrap().contains("Rien n’a été modifié"));
    assert!(matches!(Outcome::Cancelled, Outcome::Cancelled));
}

// ---- the section and its words ----

fn section(vm: &Rc<ArchiveVm>) -> String {
    let vm = vm.clone();
    html(move || view_of(vm))
}

fn view_of(vm: Rc<ArchiveVm>) -> leptos::prelude::AnyView {
    use leptos::prelude::*;
    view! { <ArchiveView vm=vm/> }.into_any()
}

#[test]
fn the_section_has_labelled_buttons_and_shows_the_question_and_the_result() {
    let (b, text, _) = conflict();
    let vm =
        ArchiveVm::new(b.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), "9.9.9", crate::project::model::FakeDocument::handed());
    let idle = section(&vm);
    for id in ["archive-export", "archive-import"] {
        assert!(idle.contains(&format!("id=\"{id}\"")), "{id}");
    }
    assert!(idle.contains("aria-labelledby=\"h-archive\"") && idle.contains("Design archive") && idle.contains("Export design"));
    assert!(idle.contains("aria-describedby=\"archive-import-help\"") && idle.contains("id=\"archive-import-help\""));
    assert!(!idle.contains("archive-confirm"));
    vm.import_text(&text);
    let asking = section(&vm);
    for needle in [
        "role=\"group\"",
        "id=\"archive-keep\"",
        "id=\"archive-use\"",
        "id=\"archive-cancel\"",
        "aria-describedby=\"archive-confirm-summary archive-confirm-profile\"",
        "Keep mine",
    ] {
        assert!(asking.contains(needle), "{needle}");
    }
    vm.choose(Choice::UseArchive);
    let done = section(&vm);
    assert!(done.contains("id=\"archive-result\"") && done.contains("tabindex=\"-1\"") && done.contains("Import finished"));
    assert!(!done.contains("archive-confirm"));
    vm.import_text("nope");
    assert!(section(&vm).contains("notice--error"));
}

#[test]
fn the_ftl_files_have_the_same_messages_and_variables() {
    assert_eq!(parity_problems(RESOURCES.en, RESOURCES.fr), Vec::<String>::new());
}

#[test]
fn the_french_section_is_in_french() {
    let t = device();
    let vm =
        ArchiveVm::new(t.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::FrCa), "9.9.9", crate::project::model::FakeDocument::handed());
    let page = section(&vm);
    assert!(page.contains("Archive de conception") && page.contains("Exporter la conception"));
}

// ---- a project's standards profile travels with its design (CLM-113) ----

mod profile {
    use serde_json::{Value, json};

    use super::{design, device};
    use crate::archive::model::{self, ArchiveError, Choice, PART_PROFILE, Status};
    use crate::archive::vm::ArchiveVm;
    use crate::standards::model::Standards;
    use crate::standards::per_project::{KEY, Kept, OwnCopy, Read, document, keep, read};
    use cityloom_util_ports_model::ports::{Storage, TestPorts};
    use cityloom_util_text_model::i18n::Locale;

    fn with_profile(kept: Option<&Kept>) -> TestPorts {
        let t = device();
        design(&t.ports.storage);
        if let Some(kept) = kept {
            keep(&*t.ports.storage, kept).unwrap();
        }
        t
    }

    fn archive(kept: Option<&Kept>) -> String {
        model::export(&with_profile(kept).ports.storage, &[], "9.9.9", &crate::project::model::FakeDocument).unwrap()
    }

    fn device_keeping(kept: Option<&Kept>) -> TestPorts {
        let t = device();
        if let Some(kept) = kept {
            keep(&*t.ports.storage, kept).unwrap();
        }
        t
    }

    fn qc() -> Kept {
        Kept::Shipped("qc-mtq".into())
    }

    #[test]
    fn an_export_holds_the_project_profile() {
        let copy = OwnCopy { uid: "u1".into(), name: "Mine".into(), standards: Standards::default(), source: Some("b1:s1".into()) };
        let text = archive(Some(&Kept::Own(Box::new(copy.clone()))));
        let v: Value = serde_json::from_str(&text).unwrap();
        let bare = Kept::Own(Box::new(OwnCopy { source: None, ..copy }));
        assert_eq!(v["standards"], document(&bare), "the sharer's browser stays behind");
        assert_eq!(model::parse_and_validate(&text, &crate::project::model::FakeDocument).unwrap().standards, Some(bare));
    }

    #[test]
    fn an_import_with_the_same_profile_asks_nothing() {
        let text = archive(Some(&qc()));
        let b = device_keeping(Some(&qc()));
        let plan = model::plan_import(
            &model::parse_and_validate(&text, &crate::project::model::FakeDocument).unwrap(),
            &b.ports.storage,
            &crate::project::model::FakeDocument,
        )
        .unwrap();
        assert_eq!(plan.profile, Some(Status::Same));
        let vm = ArchiveVm::new(
            b.ports.clone(),
            cityloom_util_text_model::word_testing::i18n_for(Locale::En),
            "9.9.9",
            crate::project::model::FakeDocument::handed(),
        );
        vm.import_text(&text);
        assert!(!vm.confirming());
    }

    #[test]
    fn a_different_profile_is_a_conflict() {
        let a = model::parse_and_validate(&archive(Some(&qc())), &crate::project::model::FakeDocument).unwrap();
        let b = device_keeping(Some(&Kept::Builtin));
        assert_eq!(model::plan_import(&a, &b.ports.storage, &crate::project::model::FakeDocument).unwrap().profile, Some(Status::Conflict));
        let kept = model::apply(&a, &b.ports.storage, Choice::KeepMine, &crate::project::model::FakeDocument).unwrap();
        assert!(kept.profile_kept && !kept.profile_replaced);
        assert_eq!(read(&*b.ports.storage), Read::Kept(Kept::Builtin));
        let used = model::apply(&a, &b.ports.storage, Choice::UseArchive, &crate::project::model::FakeDocument).unwrap();
        assert!(used.profile_replaced && !used.profile_kept);
        assert_eq!(read(&*b.ports.storage), Read::Kept(qc()));
        let crate::sync::model::Loaded::Current(doc) = crate::sync::model::load(&*b.ports.storage) else { panic!("a sync document") };
        assert!(doc.records.get("standards/current").is_some_and(|e| e.pending), "marked for the sync");
    }

    #[test]
    fn a_legacy_project_is_asked_too() {
        let text = archive(Some(&qc()));
        let b = device_keeping(None);
        assert_eq!(
            model::plan_import(
                &model::parse_and_validate(&text, &crate::project::model::FakeDocument).unwrap(),
                &b.ports.storage,
                &crate::project::model::FakeDocument
            )
            .unwrap()
            .profile,
            Some(Status::Conflict)
        );
        let vm = ArchiveVm::new(
            b.ports.clone(),
            cityloom_util_text_model::word_testing::i18n_for(Locale::En),
            "9.9.9",
            crate::project::model::FakeDocument::handed(),
        );
        vm.import_text(&text);
        assert!(vm.confirming());
        vm.choose(Choice::UseArchive);
        assert_eq!(read(&*b.ports.storage), Read::Kept(qc()));
    }

    #[test]
    fn an_archive_without_profile_leaves_it() {
        let a = model::parse_and_validate(&archive(None), &crate::project::model::FakeDocument).unwrap();
        assert_eq!(a.standards, None);
        let b = device_keeping(Some(&Kept::Builtin));
        assert_eq!(model::plan_import(&a, &b.ports.storage, &crate::project::model::FakeDocument).unwrap().profile, None);
        let done = model::apply(&a, &b.ports.storage, Choice::UseArchive, &crate::project::model::FakeDocument).unwrap();
        assert!(!done.profile_replaced && !done.profile_kept);
        assert_eq!(read(&*b.ports.storage), Read::Kept(Kept::Builtin));
    }

    #[test]
    fn the_question_names_both_profiles() {
        let text = archive(Some(&qc()));
        let b = device_keeping(None);
        let vm = ArchiveVm::new(
            b.ports.clone(),
            cityloom_util_text_model::word_testing::i18n_for(Locale::En),
            "9.9.9",
            crate::project::model::FakeDocument::handed(),
        );
        vm.import_text(&text);
        let summary = vm.summary_text().unwrap();
        assert!(summary.contains("this browser's choice") && summary.contains("Québec (MTQ)"), "{summary}");
        let fr = device_keeping(Some(&Kept::Builtin));
        let vm = ArchiveVm::new(
            fr.ports.clone(),
            cityloom_util_text_model::word_testing::i18n_for(Locale::FrCa),
            "9.9.9",
            crate::project::model::FakeDocument::handed(),
        );
        vm.import_text(&text);
        let summary = vm.summary_text().unwrap();
        assert!(summary.contains("normes de base") && summary.contains("Québec (MTQ)"), "{summary}");
    }

    #[test]
    fn when_places_differ_too_the_profile_is_named_beside_them() {
        let a = with_profile(Some(&qc()));
        let text = model::export(&a.ports.storage, &[], "9.9.9", &crate::project::model::FakeDocument).unwrap();
        let b = with_profile(Some(&Kept::Builtin));
        // the same places, made differently: every one differs
        let mut s: Value = serde_json::from_str(&b.storage.recall(crate::city::edits::EDITS_KEY).unwrap()).unwrap();
        for (_, street) in s["streets"].as_object_mut().unwrap() {
            street["street"]["name"] = json!("Elsewhere");
        }
        b.storage.remember(crate::city::edits::EDITS_KEY, &s.to_string());
        let vm = ArchiveVm::new(
            b.ports.clone(),
            cityloom_util_text_model::word_testing::i18n_for(Locale::En),
            "9.9.9",
            crate::project::model::FakeDocument::handed(),
        );
        vm.import_text(&text);
        assert!(vm.confirming());
        assert!(vm.profile_text().is_some_and(|t| t.contains("Québec (MTQ)")), "{:?}", vm.profile_text());
        let said = b.announcer.take();
        assert!(said.iter().any(|s| s.contains("Québec (MTQ)")), "a screen reader hears the profile too: {said:?}");
        let html = super::section(&vm);
        assert!(html.contains("aria-describedby=\"archive-confirm-summary archive-confirm-profile\""), "{html}");
    }

    #[test]
    fn a_failed_import_leaves_the_profile_unmarked_and_as_it_was() {
        let a = model::parse_and_validate(&archive(Some(&qc())), &crate::project::model::FakeDocument).unwrap();
        for here in [None, Some(Kept::Builtin)] {
            let b = device_keeping(here.as_ref());
            let marks = || crate::sync::model::open(&*b.ports.storage).map(|d| format!("{:?}", d.records.get("standards/current"))).unwrap_or_default();
            let (before, marked_before) = (b.storage.recall(KEY), marks());
            b.storage.refuse(crate::city::edits::EDITS_KEY);
            assert_eq!(model::apply(&a, &b.ports.storage, Choice::UseArchive, &crate::project::model::FakeDocument), Err(ArchiveError::StorageRefused));
            assert_eq!(b.storage.recall(KEY), before, "{here:?}");
            assert_eq!(marks(), marked_before, "nothing sends the archive's profile ({here:?})");
        }
    }

    #[test]
    fn an_import_that_only_changes_the_profile_says_so() {
        let text = archive(Some(&qc()));
        let b = with_profile(Some(&Kept::Builtin));
        let vm = ArchiveVm::new(
            b.ports.clone(),
            cityloom_util_text_model::word_testing::i18n_for(Locale::En),
            "9.9.9",
            crate::project::model::FakeDocument::handed(),
        );
        vm.import_text(&text);
        assert!(vm.confirming() && vm.detail_text().is_none() && vm.profile_text().is_none(), "the summary says it alone");
        vm.choose(Choice::UseArchive);
        assert!(vm.result_text().unwrap().contains("now uses the archive's standards profile"), "{:?}", vm.result_text());
        vm.import_text(&archive(Some(&Kept::Builtin)));
        vm.choose(Choice::KeepMine);
        assert!(vm.result_text().unwrap().contains("keeps its own standards profile"), "{:?}", vm.result_text());
    }

    #[test]
    fn a_refused_profile_write_puts_the_places_back() {
        let a = model::parse_and_validate(&archive(Some(&qc())), &crate::project::model::FakeDocument).unwrap();
        let b = device_keeping(Some(&Kept::Builtin));
        b.storage.refuse(KEY);
        assert_eq!(model::apply(&a, &b.ports.storage, Choice::UseArchive, &crate::project::model::FakeDocument), Err(ArchiveError::StorageRefused));
        let draft = crate::city::edits::draft(b.storage.recall(crate::city::edits::EDITS_KEY).as_deref()).unwrap();
        assert!(draft.raw_keys(crate::city::edits::STREETS).is_empty(), "the places went back");
        assert_eq!(read(&*b.ports.storage), Read::Kept(Kept::Builtin));
    }

    #[test]
    fn a_damaged_or_newer_profile_is_refused() {
        let text = archive(Some(&qc()));
        let mut v: Value = serde_json::from_str(&text).unwrap();
        v["standards"] = json!({"version": 1, "profile": 7});
        assert_eq!(model::parse_and_validate(&v.to_string(), &crate::project::model::FakeDocument), Err(ArchiveError::Damaged(PART_PROFILE)));
        let newer = crate::standards::per_project::VERSION + 1;
        v["standards"] = json!({"version": newer, "profile": "builtin"});
        assert_eq!(model::parse_and_validate(&v.to_string(), &crate::project::model::FakeDocument), Err(ArchiveError::ProfileNewer(newer.into())));
    }

    #[test]
    fn a_newer_profile_here_stops_the_import_of_a_profile() {
        let a = model::parse_and_validate(&archive(Some(&qc())), &crate::project::model::FakeDocument).unwrap();
        let b = device_keeping(None);
        b.storage.remember(KEY, r#"{"version": 9, "profile": "builtin"}"#);
        assert_eq!(model::plan_import(&a, &b.ports.storage, &crate::project::model::FakeDocument), Err(ArchiveError::LocalProfileNewer));
    }
}

// ---- the presentation (CLM-125) ----

fn presentation(title: &str) -> Value {
    json!({"version": 1, "language": "en", "title": title, "presenter": "", "closing": "", "after": null, "steps": [], "later": true})
}

fn current() -> Id {
    Id { kind: Kind::Presentation, key: RECORD.to_string() }
}

fn pending(storage: &MemoryStorage, id: &Id) -> bool {
    sync::open(storage).is_some_and(|doc| doc.entry(id).is_some_and(|e| e.pending))
}

#[test]
fn an_archive_round_trips_the_presentation() {
    let (a, b) = (device(), device());
    design(&a.ports.storage);
    a.storage.remember(PRESENTATION_KEY, &presentation("Rachel").to_string());
    let text = archive_of(&a);
    let doc: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(doc["presentation"], presentation("Rachel"), "the store's own document, a newer build's field too");
    assert_eq!(doc["format_version"], 1);
    let archive = model::parse_and_validate(&text, &crate::project::model::FakeDocument).unwrap();
    let done = model::apply(&archive, &b.ports.storage, Choice::KeepMine, &crate::project::model::FakeDocument).unwrap();
    assert_eq!(done, Applied { added: 4, replaced: 0, kept: 0, same: 0, ..Applied::default() });
    assert_eq!(stored(&b.storage, PRESENTATION_KEY), presentation("Rachel"));
    assert!(pending(&b.storage, &current()), "marked, so that a device that syncs sends it");
    assert_eq!(
        model::apply(&archive, &b.ports.storage, Choice::UseArchive, &crate::project::model::FakeDocument).unwrap(),
        Applied { same: 4, ..Applied::default() }
    );
}

#[test]
fn a_presentation_that_differs_follows_the_choice_made_for_the_import() {
    let (a, b) = (device(), device());
    a.storage.remember(PRESENTATION_KEY, &presentation("Theirs").to_string());
    b.storage.remember(PRESENTATION_KEY, &presentation("Mine").to_string());
    let text = archive_of(&a);
    let archive = model::parse_and_validate(&text, &crate::project::model::FakeDocument).unwrap();
    assert!(!archive.is_empty(), "a presentation alone is work");
    let done = model::apply(&archive, &b.ports.storage, Choice::KeepMine, &crate::project::model::FakeDocument).unwrap();
    assert_eq!(done, Applied { kept: 1, ..Applied::default() });
    assert_eq!(stored(&b.storage, PRESENTATION_KEY), presentation("Mine"));
    assert!(!pending(&b.storage, &current()));

    // The person is asked, rather than theirs being kept without a word.
    let vm =
        ArchiveVm::new(b.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), "9.9.9", crate::project::model::FakeDocument::handed());
    vm.import_text(&text);
    assert!(vm.summary_text().is_some());
    assert_eq!(vm.detail_text().unwrap(), "Streets: 0. Junctions: 0. Area rules: 0. The presentation differs.");
    vm.choose(Choice::UseArchive);
    assert_eq!(stored(&b.storage, PRESENTATION_KEY), presentation("Theirs"));
    assert!(pending(&b.storage, &current()));
    assert!(vm.result_text().unwrap().contains("Replaced: 1."));
}

#[test]
fn a_presentation_that_differs_is_said_in_french() {
    let (a, b) = (device(), device());
    a.storage.remember(PRESENTATION_KEY, &presentation("Theirs").to_string());
    b.storage.remember(PRESENTATION_KEY, &presentation("Mine").to_string());
    let vm =
        ArchiveVm::new(b.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::FrCa), "9.9.9", crate::project::model::FakeDocument::handed());
    vm.import_text(&archive_of(&a));
    let detail = vm.detail_text().unwrap();
    assert!(detail.ends_with(" La présentation diffère."), "{detail}");
}

#[test]
fn a_project_with_only_a_presentation_is_exported() {
    let t = device();
    t.storage.remember(PRESENTATION_KEY, &presentation("Rachel").to_string());
    let vm =
        ArchiveVm::new(t.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), "9.9.9", crate::project::model::FakeDocument::handed());
    vm.export();
    assert_eq!(t.files.take_saved().len(), 1, "{:?}", vm.result_text());
}

#[test]
fn an_import_into_a_project_writes_and_marks_its_presentation() {
    let (a, b) = (device(), device());
    a.storage.remember(PRESENTATION_KEY, &presentation("Rachel").to_string());
    let archive = model::parse_and_validate(&archive_of(&a), &crate::project::model::FakeDocument).unwrap();
    let scoped = cityloom_util_ports_model::scoped::in_project(b.ports.clone(), "p1").storage;
    model::apply(&archive, &scoped, Choice::KeepMine, &crate::project::model::FakeDocument).unwrap();
    assert_eq!(stored(&b.storage, &format!("{PRESENTATION_KEY}@p1")), presentation("Rachel"));
    assert!(b.storage.recall(PRESENTATION_KEY).is_none());
    assert!(pending(&b.storage, &Id { kind: Kind::Presentation, key: format!("p1:{RECORD}") }));
}

#[test]
fn an_archive_from_before_presentations_imports_as_before() {
    let (a, b) = (device(), device());
    design(&a.ports.storage);
    let text = archive_of(&a);
    assert!(serde_json::from_str::<Value>(&text).unwrap().get("presentation").is_none(), "no field without one");
    b.storage.remember(PRESENTATION_KEY, &presentation("Mine").to_string());
    let archive = model::parse_and_validate(&text, &crate::project::model::FakeDocument).unwrap();
    assert_eq!(
        model::apply(&archive, &b.ports.storage, Choice::UseArchive, &crate::project::model::FakeDocument).unwrap(),
        Applied { added: 3, ..Applied::default() }
    );
    assert_eq!(stored(&b.storage, PRESENTATION_KEY), presentation("Mine"));
    assert!(!pending(&b.storage, &current()));
}

#[test]
fn a_presentation_this_build_cannot_keep_is_ignored() {
    for unkept in [json!({"version": 2}), json!({}), json!(7), json!("x"), Value::Null] {
        let text = json!({"kind": "cityloom-design", "format_version": 1, "presentation": unkept}).to_string();
        let archive = model::parse_and_validate(&text, &crate::project::model::FakeDocument).expect("ignored, not an error");
        assert!(archive.is_empty());
        let b = device();
        assert_eq!(model::apply(&archive, &b.ports.storage, Choice::UseArchive, &crate::project::model::FakeDocument).unwrap(), Applied::default());
        assert!(b.storage.keys().is_empty(), "{unkept}");
    }
}

#[test]
fn a_local_presentation_that_cannot_be_changed_stops_an_import_that_has_one() {
    let a = device();
    design(&a.ports.storage);
    let without = model::parse_and_validate(&archive_of(&a), &crate::project::model::FakeDocument).unwrap();
    a.storage.remember(PRESENTATION_KEY, &presentation("Theirs").to_string());
    let with = model::parse_and_validate(&archive_of(&a), &crate::project::model::FakeDocument).unwrap();
    for (bad, newer) in [("{not json", false), ("{\"version\":2}", true)] {
        let b = device();
        b.storage.remember(PRESENTATION_KEY, bad);
        let before = snapshot(&b.storage);
        let expected = ArchiveError::LocalPresentation { newer };
        assert_eq!(model::apply(&with, &b.ports.storage, Choice::UseArchive, &crate::project::model::FakeDocument).unwrap_err(), expected, "{bad}");
        assert_eq!(snapshot(&b.storage), before, "{bad}: nothing written");
        assert!(model::apply(&without, &b.ports.storage, Choice::KeepMine, &crate::project::model::FakeDocument).is_ok(), "nothing of it to import: no matter");
        assert_eq!(b.storage.recall(PRESENTATION_KEY).as_deref(), Some(bad));
        assert_eq!(
            model::export(&b.ports.storage, &[], "9.9.9", &crate::project::model::FakeDocument),
            Err(ArchiveError::ExportUnreadable),
            "{bad}: never exported without it"
        );
        let said = cityloom_util_text_model::word_testing::en(&expected.said());
        assert!(said.contains("presentation") && said.contains("Nothing"), "{said}");
    }
}

#[test]
fn a_refused_profile_write_puts_back_the_presentation_too() {
    use crate::standards::per_project::{self, Kept, Read};
    // With a presentation of this device's own, and with none (put back as a blank document, which is none).
    for mine in [Some(presentation("Mine")), None] {
        let (a, b) = (device(), device());
        design(&a.ports.storage);
        a.storage.remember(PRESENTATION_KEY, &presentation("Theirs").to_string());
        per_project::keep(&*a.ports.storage, &Kept::Shipped("qc-mtq".into())).unwrap();
        let archive = model::parse_and_validate(&archive_of(&a), &crate::project::model::FakeDocument).unwrap();
        per_project::keep(&*b.ports.storage, &Kept::Builtin).unwrap();
        if let Some(mine) = &mine {
            b.storage.remember(PRESENTATION_KEY, &mine.to_string());
        }
        b.storage.refuse(per_project::KEY);
        assert_eq!(
            model::apply(&archive, &b.ports.storage, Choice::UseArchive, &crate::project::model::FakeDocument),
            Err(ArchiveError::StorageRefused),
            "{mine:?}"
        );
        assert_eq!(crate::project::model::TravellingDocument::raw(&crate::project::model::FakeDocument, &b.ports.storage), mine, "the presentation went back");
        assert_eq!(per_project::read(&*b.ports.storage), Read::Kept(Kept::Builtin));
        if let crate::sync::model::Loaded::Current(doc) = crate::sync::model::load(&*b.ports.storage) {
            assert!(doc.records.iter().all(|(name, e)| !e.pending || name == "standards/current"), "{mine:?}: nothing of the import marked");
        }
    }
}

#[test]
fn a_presentation_write_that_fails_puts_back_the_rest() {
    let (a, b) = (device(), device());
    design(&a.ports.storage);
    a.storage.remember(PRESENTATION_KEY, &presentation("Theirs").to_string());
    let archive = model::parse_and_validate(&archive_of(&a), &crate::project::model::FakeDocument).unwrap();
    // This device has work of its own, which the archive's would add to and replace.
    design(&b.ports.storage);
    assert!(RestrictionStore::new(b.ports.storage.clone()).add("Mine", Rule::CarFree, RING.to_vec()).is_some());
    let mut edits = stored(&b.storage, EDITS_KEY);
    edits["streets"].as_object_mut().unwrap().values_mut().next().unwrap()["mine"] = json!(true);
    b.storage.remember(EDITS_KEY, &edits.to_string());
    b.storage.remember(PRESENTATION_KEY, &presentation("Mine").to_string());
    let documents = |t: &TestPorts| [EDITS_KEY, RESTRICTIONS_KEY, PRESENTATION_KEY].map(|key| stored(&t.storage, key));
    let (before, marks) = (documents(&b), b.storage.recall(sync::SYNC_KEY));
    b.storage.refuse(PRESENTATION_KEY);
    assert_eq!(model::apply(&archive, &b.ports.storage, Choice::UseArchive, &crate::project::model::FakeDocument).unwrap_err(), ArchiveError::StorageRefused);
    assert_eq!(documents(&b), before);
    assert_eq!(b.storage.recall(sync::SYNC_KEY), marks, "nothing marked");
}

// ---- the presentation's photos (CLM-125) ----

fn picture(id: &str, size: usize) -> Photo {
    Photo { id: id.into(), alt: format!("Photo {id}"), mime: "image/jpeg".into(), bytes: vec![7; size] }
}

/// A device whose presentation names `ids` in one step (the parser does not hold a step to three), holding `held`.
fn pictured(ids: &[&str], held: &[&str]) -> TestPorts {
    let t = device();
    let doc = json!({"version": 1, "title": "Rachel", "steps": [{"place": "w1", "photos": ids}]});
    t.storage.remember(PRESENTATION_KEY, &doc.to_string());
    for id in held {
        t.photos.put(&format!("first:{id}"), picture(id, 10), Box::new(|_| {}));
    }
    t
}

fn held(t: &TestPorts) -> Vec<String> {
    let out = Rc::new(std::cell::RefCell::new(Vec::new()));
    let answer = out.clone();
    t.photos.keys("", Box::new(move |keys| *answer.borrow_mut() = keys));
    out.take()
}

fn named(t: &TestPorts) -> Value {
    serde_json::from_str::<Value>(&t.storage.recall(PRESENTATION_KEY).unwrap()).unwrap()["steps"][0]["photos"].clone()
}

fn archive_vm(t: &TestPorts) -> Rc<ArchiveVm> {
    ArchiveVm::new(t.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), "9.9.9", crate::project::model::FakeDocument::handed())
}

/// The archive `t` offers, with what it then says.
fn exported(t: &TestPorts) -> (String, String) {
    let vm = archive_vm(t);
    vm.export();
    let (_, text) = t.files.take_saved().pop().expect("a file");
    (text, vm.result_text().unwrap())
}

#[test]
fn an_archive_round_trips_photos() {
    let a = pictured(&["p-1", "p-2"], &["p-1", "p-2", "p-unused"]);
    let (text, said) = exported(&a);
    assert!(!said.contains("photo"), "{said}");
    let doc: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(doc["format_version"], 1);
    assert_eq!(doc["photos"].as_object().unwrap().keys().collect::<Vec<_>>(), ["p-1", "p-2"], "only what the steps name");
    let b = device();
    let vm = archive_vm(&b);
    vm.import_text(&text);
    assert_eq!(vm.result_text().unwrap(), "Import finished. Added: 1. Replaced: 0. Kept as they were here: 0. Already identical: 0.");
    assert_eq!(held(&b), ["first:p-1", "first:p-2"]);
    assert_eq!(named(&b), json!(["p-1", "p-2"]));
    let out = Rc::new(std::cell::RefCell::new(Vec::new()));
    let answer = out.clone();
    b.photos.get_many(vec!["first:p-2".into()], Box::new(move |found| *answer.borrow_mut() = found));
    assert_eq!(out.take(), [("first:p-2".to_string(), picture("p-2", 10))]);
    for id in ["p-1", "p-2"] {
        assert!(sync::open(&*b.storage).unwrap().entry(&Id::new(Kind::Photo, id)).is_some_and(|e| e.pending && !e.deleted), "{id}");
    }
}

#[test]
fn an_archive_without_photos_has_no_photos_field() {
    let (text, _) = exported(&pictured(&["p-1"], &[]));
    assert!(serde_json::from_str::<Value>(&text).unwrap().get("photos").is_none());
}

#[test]
fn a_photo_the_exporting_or_importing_device_does_not_get_is_said_and_not_named() {
    let (text, said) = exported(&pictured(&["p-1", "p-gone"], &["p-1"]));
    assert!(said.contains("1 photo is not on this device, so it is not in the file."), "{said}");
    let b = device();
    let vm = archive_vm(&b);
    vm.import_text(&text);
    assert!(vm.result_text().unwrap().contains("1 photo could not be imported"), "{:?}", vm.result_text());
    assert_eq!(named(&b), json!(["p-1"]));
    let full = device();
    full.photos.set_full(true);
    let vm = archive_vm(&full);
    vm.import_text(&text);
    assert!(vm.result_text().unwrap().contains("2 photos could not be imported"), "{:?}", vm.result_text());
    assert_eq!(named(&full), json!([]));
}

#[test]
fn a_photo_already_here_is_kept_named_though_the_file_lacks_it() {
    let (text, _) = exported(&pictured(&["p-1", "p-2"], &["p-1"]));
    let b = pictured(&["p-1", "p-2"], &["p-2"]);
    let vm = archive_vm(&b);
    vm.import_text(&text);
    assert!(!vm.confirming(), "the same presentation");
    assert_eq!(vm.result_text().unwrap(), "Import finished. Photos added: 1.");
    assert_eq!(held(&b), ["first:p-1", "first:p-2"]);
    assert_eq!(named(&b), json!(["p-1", "p-2"]));
}

#[test]
fn keeping_my_presentation_takes_no_photo_from_the_file() {
    let (text, _) = exported(&pictured(&["p-1"], &["p-1"]));
    let b = pictured(&["p-mine"], &["p-mine"]);
    let vm = archive_vm(&b);
    vm.import_text(&text);
    vm.choose(Choice::KeepMine);
    assert_eq!((held(&b), named(&b)), (vec!["first:p-mine".to_string()], json!(["p-mine"])));
}

#[test]
fn a_refused_import_takes_back_the_photos_it_put() {
    let (text, _) = exported(&pictured(&["p-1", "p-2"], &["p-1", "p-2"]));
    let b = device();
    b.photos.put("first:p-2", picture("p-2", 10), Box::new(|_| {}));
    b.storage.refuse(PRESENTATION_KEY);
    let vm = archive_vm(&b);
    vm.import_text(&text);
    assert!(vm.result_is_error());
    assert_eq!(held(&b), ["first:p-2"], "only what this import put");
}

#[test]
fn an_archive_over_the_limit_is_refused_and_not_offered() {
    let ids: Vec<String> = (0..30).map(|n| format!("p-{n}")).collect();
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    let a = pictured(&ids, &[]);
    for id in &ids {
        a.photos.put(&format!("first:{id}"), picture(id, 300_000), Box::new(|_| {}));
    }
    let vm = archive_vm(&a);
    vm.export();
    assert!(a.files.take_saved().is_empty());
    assert_eq!(
        vm.result_text(),
        Some(cityloom_util_text_model::said::say_now(&vm.i18n(), cityloom_util_text_model::units::Units::Metres, &ArchiveError::TooLarge.said()))
    );
}

#[test]
fn a_malformed_photo_in_a_file_is_ignored_with_its_reference() {
    let (text, _) = exported(&pictured(&["p-1", "p-2"], &["p-1", "p-2"]));
    for broken in [json!({"alt": "a", "mime": "image/jpeg", "data": "%%%"}), json!({"alt": "a", "mime": "text/html", "data": "AQID"}), json!(3)] {
        let mut doc: Value = serde_json::from_str(&text).unwrap();
        doc["photos"]["p-1"] = broken;
        let b = device();
        archive_vm(&b).import_text(&doc.to_string());
        assert_eq!((held(&b), named(&b)), (vec!["first:p-2".to_string()], json!(["p-2"])));
    }
}

/// The sync entry of the first project's photo `id`: whether it says removed, and waits.
fn photo_mark(t: &TestPorts, id: &str) -> Option<(bool, bool)> {
    sync::open(&*t.storage).unwrap().entry(&Id::new(Kind::Photo, id)).map(|e| (e.deleted, e.pending))
}

#[test]
fn a_replacing_import_deletes_the_photos_it_replaced() {
    for user in [None, Some("ada".to_string())] {
        replacing_import(user);
    }
}

/// Where an account is synced, the replaced photo's bytes wait for the server to have its removal.
fn replacing_import(user: Option<String>) {
    let (text, _) = exported(&pictured(&["p-both", "p-new"], &["p-both", "p-new"]));
    let b = pictured(&["p-both", "p-old"], &["p-both", "p-old"]);
    // Sent and received: the server holds it, so no sweep would ever take it.
    let mut doc = sync::SyncDoc::new();
    let waits = user.is_some();
    doc.user = user;
    let entry = sync::Entry { edited_at: "2001-01-01T00:00:00.000Z".into(), pending: false, deleted: false, rev: 7, blocked: false };
    doc.records.insert(Id::new(Kind::Photo, "p-old").name(), entry);
    assert!(sync::save(&*b.storage, &doc));
    let vm = archive_vm(&b);
    vm.import_text(&text);
    vm.choose(Choice::UseArchive);
    assert_eq!(named(&b), json!(["p-both", "p-new"]));
    let left: &[&str] = if waits { &["first:p-both", "first:p-new", "first:p-old"] } else { &["first:p-both", "first:p-new"] };
    assert_eq!(held(&b), left);
    assert_eq!(photo_mark(&b, "p-old"), Some((true, true)), "a removal waits to be sent");
    assert_eq!(photo_mark(&b, "p-new"), Some((false, true)));
}

#[test]
fn a_refused_or_kept_import_deletes_no_photo() {
    let (text, _) = exported(&pictured(&["p-new"], &["p-new"]));
    for refuse in [false, true] {
        let b = pictured(&["p-old"], &["p-old"]);
        if refuse {
            b.storage.refuse(PRESENTATION_KEY);
        }
        let vm = archive_vm(&b);
        vm.import_text(&text);
        vm.choose(if refuse { Choice::UseArchive } else { Choice::KeepMine });
        assert_eq!((held(&b), named(&b)), (vec!["first:p-old".to_string()], json!(["p-old"])), "{refuse}");
    }
}

/// A device that names a photo it lacks exports, then imports its own file: nothing differs.
#[test]
fn importing_ones_own_file_that_lacks_a_photo_is_not_a_difference() {
    let t = pictured(&["p-1", "p-gone"], &["p-1"]);
    let (text, _) = exported(&t);
    let vm = archive_vm(&t);
    vm.import_text(&text);
    assert!(!vm.confirming());
    assert_eq!(vm.result_text().unwrap(), "Nothing to import: everything in this archive is already on this device.");
    assert_eq!(named(&t), json!(["p-1", "p-gone"]));
}

#[test]
fn a_photo_not_kept_for_an_unchanged_presentation_leaves_it_as_it_is() {
    let (text, _) = exported(&pictured(&["p-1"], &["p-1"]));
    let b = pictured(&["p-1"], &[]);
    b.photos.set_full(true);
    let before = b.storage.recall(PRESENTATION_KEY);
    let vm = archive_vm(&b);
    vm.import_text(&text);
    assert!(!vm.confirming());
    let said = vm.result_text().unwrap();
    assert!(said.contains("Kept as they were here: 0. Already identical: 1.") && said.contains("1 photo could not be imported"), "{said}");
    assert_eq!(b.storage.recall(PRESENTATION_KEY), before);
    assert_eq!(photo_mark(&b, "p-1"), None);
}

/// A photo store whose reads never answer.
struct SilentPhotos;

impl PhotoStore for SilentPhotos {
    fn put(&self, _: &str, _: Photo, _: Box<dyn FnOnce(Result<(), PhotoError>)>) {}
    fn get(&self, _: &str, _: Box<dyn FnOnce(Option<Photo>)>) {}
    fn get_many(&self, _: Vec<String>, _: Box<dyn FnOnce(Vec<(String, Photo)>)>) {}
    fn remove(&self, _: &str, _: Box<dyn FnOnce(bool)>) {}
    fn keys(&self, _: &str, _: Box<dyn FnOnce(Vec<String>)>) {}
}

#[test]
fn an_export_or_import_asked_while_one_waits_is_said_to_be_busy() {
    for (locale, words) in [
        (Locale::En, "Still working on the last export or import. Try again in a moment."),
        (Locale::FrCa, "L’exportation ou l’importation précédente est toujours en cours. Réessayez dans un instant."),
    ] {
        let t = pictured(&["p-1"], &[]);
        let mut ports = t.ports.clone();
        ports.photos = Rc::new(SilentPhotos);
        let vm = ArchiveVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(locale), "9.9.9", crate::project::model::FakeDocument::handed());
        vm.export();
        assert_eq!(vm.result_text(), None, "waiting");
        t.files.stage("x.cityloom-design.json", "{}");
        for ask in [|vm: &Rc<ArchiveVm>| vm.export(), |vm: &Rc<ArchiveVm>| vm.import_text("{}"), |vm: &Rc<ArchiveVm>| vm.import()] {
            t.announcer.take();
            ask(&vm);
            assert_eq!(t.announcer.take(), [words]);
            assert_eq!(vm.result_text().as_deref(), Some(words));
        }
    }
}

/// A photo store whose removals answer only when the test says.
#[derive(Default)]
struct LateRemovals {
    kept: cityloom_util_ports_model::ports::MemoryPhotos,
    waiting: std::cell::RefCell<Vec<Box<dyn FnOnce()>>>,
}

impl PhotoStore for LateRemovals {
    fn put(&self, key: &str, photo: Photo, done: Box<dyn FnOnce(Result<(), PhotoError>)>) {
        self.kept.put(key, photo, done);
    }
    fn get(&self, key: &str, done: Box<dyn FnOnce(Option<Photo>)>) {
        self.kept.get(key, done);
    }
    fn get_many(&self, keys: Vec<String>, done: Box<dyn FnOnce(Vec<(String, Photo)>)>) {
        self.kept.get_many(keys, done);
    }
    fn remove(&self, key: &str, done: Box<dyn FnOnce(bool)>) {
        self.kept.remove(key, Box::new(|_| {}));
        self.waiting.borrow_mut().push(Box::new(move || done(true)));
    }
    fn keys(&self, prefix: &str, done: Box<dyn FnOnce(Vec<String>)>) {
        self.kept.keys(prefix, done);
    }
}

#[test]
fn a_failed_sync_mark_is_reported_after_photo_cleanup_finishes() {
    let (text, _) = exported(&pictured(&["p-new"], &["p-new"]));
    let b = pictured(&["p-old"], &[]);
    let store = Rc::new(LateRemovals::default());
    store.put("first:p-old", picture("p-old", 10), Box::new(|_| {}));
    let mut ports = b.ports.clone();
    ports.photos = store.clone();
    let vm = ArchiveVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En), "9.9.9", crate::project::model::FakeDocument::handed());
    b.storage.refuse(crate::sync::model::SYNC_KEY);
    vm.import_text(&text);
    vm.choose(Choice::UseArchive);
    assert_eq!(vm.result_text(), None);
    for answer in store.waiting.take() {
        answer();
    }
    let result = vm.result_text().unwrap();
    assert!(result.starts_with("Import finished."));
    assert!(result.ends_with("Saved in this browser, but the change could not be queued for sync."));
    assert_eq!(b.announcer.take().last(), Some(&result));
}

/// The import is not over while the photos it replaced are still being removed.
#[test]
fn an_export_asked_while_an_import_removes_the_replaced_photos_is_told_it_is_busy() {
    let (text, _) = exported(&pictured(&["p-new"], &["p-new"]));
    let b = pictured(&["p-old"], &[]);
    let store = Rc::new(LateRemovals::default());
    store.put("first:p-old", picture("p-old", 10), Box::new(|_| {}));
    let mut ports = b.ports.clone();
    ports.photos = store.clone();
    let vm = ArchiveVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En), "9.9.9", crate::project::model::FakeDocument::handed());
    vm.import_text(&text);
    vm.choose(Choice::UseArchive);
    assert_eq!(vm.result_text(), None, "the removal has not answered");
    vm.export();
    assert_eq!(vm.result_text().as_deref(), Some("Still working on the last export or import. Try again in a moment."));
    assert!(b.files.take_saved().is_empty());
    for answer in store.waiting.take() {
        answer();
    }
    assert!(vm.result_text().unwrap().starts_with("Import finished."), "{:?}", vm.result_text());
    vm.export();
    assert_eq!(b.files.take_saved().len(), 1);
}

// ---- photos beside a standards profile (CLM-113) ----

fn keep_profile(t: &TestPorts, kept: crate::standards::per_project::Kept) {
    crate::standards::per_project::keep(&*t.ports.storage, &kept).unwrap();
}

fn profile_of(t: &TestPorts) -> crate::standards::per_project::Read {
    crate::standards::per_project::read(&*t.ports.storage)
}

fn mtq() -> crate::standards::per_project::Kept {
    crate::standards::per_project::Kept::Shipped("qc-mtq".into())
}

#[test]
fn an_import_with_a_different_profile_and_photos_asks_and_applies_both() {
    let a = pictured(&["p-new"], &["p-new"]);
    keep_profile(&a, mtq());
    let (text, _) = exported(&a);

    for choice in [Choice::UseArchive, Choice::KeepMine] {
        let b = pictured(&["p-old"], &["p-old"]);
        keep_profile(&b, crate::standards::per_project::Kept::Builtin);
        let vm = archive_vm(&b);
        vm.import_text(&text);
        assert!(vm.confirming(), "{choice:?}");
        assert!(vm.profile_text().is_some(), "{choice:?}: the profile is named beside the presentation");
        assert_eq!(held(&b), ["first:p-old"], "{choice:?}: nothing before the answer");
        vm.choose(choice);
        assert!(!vm.result_is_error(), "{choice:?}: {:?}", vm.result_text());
        let (photo, profile) = match choice {
            Choice::UseArchive => ("p-new", mtq()),
            Choice::KeepMine => ("p-old", crate::standards::per_project::Kept::Builtin),
        };
        assert_eq!((held(&b), named(&b)), (vec![format!("first:{photo}")], json!([photo])), "{choice:?}");
        assert_eq!(profile_of(&b), crate::standards::per_project::Read::Kept(profile), "{choice:?}");
    }

    // Only the profile differs, and the file brings a photo this device lacks: asked, and the photo comes either way.
    let a = pictured(&["p-1"], &["p-1"]);
    keep_profile(&a, mtq());
    let (text, _) = exported(&a);
    for (choice, profile) in [(Choice::UseArchive, mtq()), (Choice::KeepMine, crate::standards::per_project::Kept::Builtin)] {
        let b = pictured(&["p-1"], &[]);
        keep_profile(&b, crate::standards::per_project::Kept::Builtin);
        let vm = archive_vm(&b);
        vm.import_text(&text);
        assert!(vm.confirming() && vm.detail_text().is_none(), "{choice:?}: only the profile differs");
        vm.choose(choice);
        assert!(!vm.result_is_error(), "{choice:?}: {:?}", vm.result_text());
        assert_eq!((held(&b), named(&b)), (vec!["first:p-1".to_string()], json!(["p-1"])), "{choice:?}");
        assert_eq!(profile_of(&b), crate::standards::per_project::Read::Kept(profile), "{choice:?}");
        assert_eq!(photo_mark(&b, "p-1"), Some((false, true)), "{choice:?}: sent by the sync");
    }
}

#[test]
fn a_refused_profile_write_takes_back_the_put_photos_and_deletes_no_replaced_one() {
    let a = pictured(&["p-new"], &["p-new"]);
    keep_profile(&a, mtq());
    let (text, _) = exported(&a);
    let b = pictured(&["p-old"], &["p-old"]);
    keep_profile(&b, crate::standards::per_project::Kept::Builtin);
    let before = b.storage.recall(PRESENTATION_KEY);
    b.storage.refuse(crate::standards::per_project::KEY);
    let vm = archive_vm(&b);
    vm.import_text(&text);
    vm.choose(Choice::UseArchive);
    assert!(vm.result_is_error());
    assert_eq!(held(&b), ["first:p-old"], "what was put is taken back, and the picture here stays");
    assert_eq!(b.storage.recall(PRESENTATION_KEY), before);
    assert_eq!(profile_of(&b), crate::standards::per_project::Read::Kept(crate::standards::per_project::Kept::Builtin));
    assert_eq!((photo_mark(&b, "p-new"), photo_mark(&b, "p-old")), (None, None), "nothing marked");
}
