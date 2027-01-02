//! `sync::local` over the records that the later slices keep: it needs `record_sources`, which the composition root puts
//! together.

use std::rc::Rc;

use serde_json::Value;

use crate::city::edits::{self, Draft, EDITS_KEY, STREETS};
use crate::project::store::{PLACEHOLDER_NAME, ProjectStore};
use crate::record_sources;
use crate::street::model::StreetExt;
use crate::sync::local::{ids, legacy_hold, projects, read, remove, usable, write};
use crate::sync::model::AREA_RECORD;
use crate::sync::model::{Id, Kind};
use cityloom_util_ports_model::ports::Storage;
use cityloom_util_ports_model::ports::{MemoryStorage, test_ports};
use serde_json::json;

/// Where the first project keeps its edits.
const FIRST_EDITS: &str = "cityloom-edits@first";

/// `body` stamped as made against the importer of the cutoff, so that it is not stale (`edits::is_stale`).
fn stamped(mut body: Value) -> Value {
    body["import"] = json!(edits::STALE_BEFORE_IMPORT);
    body
}

fn storage() -> (Rc<dyn Storage>, Rc<MemoryStorage>) {
    let (ports, _, memory) = test_ports();
    (ports.storage, memory)
}

#[test]
fn claims_ride_the_sync_untouched_and_lock_older_builds_out() {
    let (s, memory) = storage();
    let street = Id::new(Kind::Street, "w1~n2~n3");
    let body = stamped(json!({"ways": [1], "street": {}, "claims": {"chosen": [{"key": {"kind": "walking"}, "note": "Twice as wide"}]}}));
    assert!(write(&record_sources(), &s, &street, &body));
    assert_eq!(read(&record_sources(), &s, &street).as_ref(), Some(&body), "sent and received as kept");
    let doc: Value = serde_json::from_str(&memory.recall(FIRST_EDITS).unwrap()).unwrap();
    assert_eq!(doc["version"], json!(edits::CLAIMS_VERSION), "a build that does not know claims leaves the document alone");

    let copy = json!({"street": {"sources": [{"feed": "f-a", "version": "v1", "date": "2026-12-21"}]}});
    let body = stamped(json!({"ways": [1], "street": {}, "claims": {"chosen": [{"key": {"kind": "bus-lane"}}], "transit": copy}}));
    assert!(write(&record_sources(), &s, &street, &body));
    assert_eq!(read(&record_sources(), &s, &street).as_ref(), Some(&body), "the copy travels as kept");
    let doc: Value = serde_json::from_str(&memory.recall(FIRST_EDITS).unwrap()).unwrap();
    assert_eq!(doc["version"], json!(edits::TRANSIT_CLAIMS_VERSION), "a build that does not know transit claims leaves the document alone");
}

#[test]
fn each_kind_is_listed_read_written_and_removed_without_marking() {
    let (s, memory) = storage();
    let street = Id::new(Kind::Street, "w1~n2~n3");
    let junction = Id::new(Kind::Junction, "n7");
    let rule = Id::new(Kind::Rule, "r-abc");
    let area = Id::new(Kind::Area, AREA_RECORD);
    assert_eq!(ids(&record_sources(), &s), Vec::<Id>::new());
    let ring = json!([[-73.6, 45.52], [-73.59, 45.52], [-73.59, 45.53]]);
    let bodies = [
        (street.clone(), stamped(json!({"ways": [1], "street": {"x": 1}, "newer": {"z": [1]}}))),
        (junction.clone(), stamped(json!({"nodes": [7]}))),
        (rule.clone(), json!({"name": "R", "rule": {"kind": "car_free"}, "ring": ring})),
        (area.clone(), json!({"query": "area=45.5000,-73.6000&name=Home"})),
    ];
    for (id, body) in &bodies {
        assert!(write(&record_sources(), &s, id, body), "{id:?}");
        assert_eq!(read(&record_sources(), &s, id).as_ref(), Some(body), "{id:?}");
    }
    let mut listed = ids(&record_sources(), &s);
    listed.sort();
    assert_eq!(listed, [street.clone(), junction.clone(), rule.clone(), area.clone()]);
    for (id, _) in &bodies {
        assert!(remove(&record_sources(), &s, id), "{id:?}");
    }
    assert_eq!(read(&record_sources(), &s, &street), None);
    assert_eq!(read(&record_sources(), &s, &junction), None);
    assert_eq!(read(&record_sources(), &s, &rule), None);
    assert!(read(&record_sources(), &s, &area).is_some(), "the chosen area is never removed, only replaced");
    assert_eq!(memory.recall("cityloom-sync"), None, "reading and writing for the sync is not an edit");
}

#[test]
fn a_milestone_is_listed_read_written_and_removed_in_its_project_without_marking() {
    let (s, memory) = storage();
    assert!(write(&record_sources(), &s, &Id::new(Kind::Project, "p1"), &project_body("Plateau")));
    let first = Id::new(Kind::Milestone, "m-abc");
    let other = Id::new(Kind::Milestone, "p1:m-def");
    let body = |name: &str| json!({"name": name, "created_at": "2027-01-01T00:00:00.000Z", "app_version": "9", "summary": {"streets": 1, "junctions": 0, "rules": 0}, "edits": {"version": 5}, "newer": [1]});
    for (id, name) in [(&first, "One"), (&other, "Two")] {
        assert!(write(&record_sources(), &s, id, &body(name)), "{id:?}");
        assert_eq!(read(&record_sources(), &s, id), Some(body(name)), "{id:?}");
    }
    assert!(memory.recall("cityloom-milestones@first").is_some() && memory.recall("cityloom-milestones@p1").is_some());
    let mut listed: Vec<Id> = ids(&record_sources(), &s).into_iter().filter(|id| id.kind == Kind::Milestone).collect();
    listed.sort();
    assert_eq!(listed, [first.clone(), other.clone()]);
    assert!(
        remove(&record_sources(), &s, &first) && remove(&record_sources(), &s, &other) && remove(&record_sources(), &s, &other),
        "removing what is gone is done"
    );
    assert_eq!((read(&record_sources(), &s, &first), read(&record_sources(), &s, &other)), (None, None));
    assert_eq!(memory.recall("cityloom-sync"), None, "reading and writing for the sync is not an edit");
}

#[test]
fn a_standards_record_is_listed_read_written_and_removed_in_its_project_without_marking() {
    let (s, memory) = storage();
    assert!(write(&record_sources(), &s, &Id::new(Kind::Project, "p1"), &project_body("Plateau")));
    let first = Id::new(Kind::Standards, "current");
    let other = Id::new(Kind::Standards, "p1:current");
    let shipped = json!({"version": 1, "profile": {"shipped": "qc-mtq"}});
    let builtin = json!({"version": 1, "profile": "builtin"});
    for (id, body) in [(&first, &shipped), (&other, &builtin)] {
        assert!(write(&record_sources(), &s, id, body), "{id:?}");
        assert_eq!(read(&record_sources(), &s, id).as_ref(), Some(body), "{id:?}");
    }
    assert!(memory.recall("cityloom-project-standards@first").is_some() && memory.recall("cityloom-project-standards@p1").is_some());
    let mut listed: Vec<Id> = ids(&record_sources(), &s).into_iter().filter(|id| id.kind == Kind::Standards).collect();
    listed.sort();
    assert_eq!(listed, [first.clone(), other.clone()]);
    assert!(!write(&record_sources(), &s, &other, &json!({"version": 1, "profile": "nothing"})), "a body that is no profile is not kept");
    assert!(
        remove(&record_sources(), &s, &first) && remove(&record_sources(), &s, &other) && remove(&record_sources(), &s, &other),
        "removing what is gone is done"
    );
    assert_eq!((read(&record_sources(), &s, &first), read(&record_sources(), &s, &other)), (None, None));
    assert_eq!(memory.recall("cityloom-sync"), None, "reading and writing for the sync is not an edit");
}

#[test]
fn a_standards_record_before_its_project_creates_no_project() {
    let (s, _) = storage();
    let body = json!({"version": 1, "profile": {"shipped": "qc-mtq"}});
    assert!(write(&record_sources(), &s, &Id::new(Kind::Standards, "p9:current"), &body), "kept, waiting for its project");
    assert!(ProjectStore::new(s.clone()).get("p9").is_none(), "no placeholder project is made for a profile");
    assert!(write(&record_sources(), &s, &Id::new(Kind::Project, "p9"), &project_body("Later")));
    assert_eq!(read(&record_sources(), &s, &Id::new(Kind::Standards, "p9:current")), Some(body));
}

#[test]
fn a_newer_standards_document_pauses_the_kind() {
    let (s, memory) = storage();
    memory.remember("cityloom-project-standards@first", r#"{"version":9,"profile":"later"}"#);
    assert!(!usable(&record_sources(), &s, Kind::Standards));
    assert!(usable(&record_sources(), &s, Kind::Street));
    assert!(!write(&record_sources(), &s, &Id::new(Kind::Standards, "current"), &json!({"version": 1, "profile": "builtin"})));
}

#[test]
fn a_damaged_milestones_document_pauses_milestones_alone() {
    let (s, memory) = storage();
    memory.remember("cityloom-milestones@first", "not json");
    assert!(!usable(&record_sources(), &s, Kind::Milestone));
    assert!(usable(&record_sources(), &s, Kind::Street) && usable(&record_sources(), &s, Kind::Rule) && usable(&record_sources(), &s, Kind::Project));
    assert!(!write(&record_sources(), &s, &Id::new(Kind::Milestone, "m-abc"), &json!({"name": "A"})));
    assert!(!remove(&record_sources(), &s, &Id::new(Kind::Milestone, "m-abc")));
    assert_eq!(memory.recall("cityloom-milestones@first").as_deref(), Some("not json"), "not written over");
    assert_eq!(memory.recall("cityloom-milestones-damaged@first"), None, "and not copied aside: the editors do that");
}

#[test]
fn a_presentation_is_listed_read_written_and_removed_in_its_project_without_marking() {
    let (s, memory) = storage();
    assert!(write(&record_sources(), &s, &Id::new(Kind::Project, "p1"), &project_body("Plateau")));
    let first = Id::new(Kind::Presentation, "current");
    let other = Id::new(Kind::Presentation, "p1:current");
    let body = |title: &str| json!({"version": 1, "language": "fr", "title": title, "steps": [{"place": "n1"}], "newer": [1]});
    for (id, title) in [(&first, "One"), (&other, "Two")] {
        assert!(write(&record_sources(), &s, id, &body(title)), "{id:?}");
        assert_eq!(read(&record_sources(), &s, id), Some(body(title)), "{id:?}");
    }
    assert!(memory.recall("cityloom-presentation@first").is_some() && memory.recall("cityloom-presentation@p1").is_some());
    let mut listed: Vec<Id> = ids(&record_sources(), &s).into_iter().filter(|id| id.kind == Kind::Presentation).collect();
    listed.sort();
    assert_eq!(listed, [first.clone(), other.clone()]);
    assert!(
        remove(&record_sources(), &s, &first) && remove(&record_sources(), &s, &other) && remove(&record_sources(), &s, &other),
        "removing what is gone is done"
    );
    assert_eq!((read(&record_sources(), &s, &first), read(&record_sources(), &s, &other)), (None, None));
    assert!(ids(&record_sources(), &s).iter().all(|id| id.kind != Kind::Presentation));
    assert_eq!(memory.recall("cityloom-sync"), None, "reading and writing for the sync is not an edit");
}

#[test]
fn a_damaged_presentation_pauses_presentations_alone() {
    let (s, memory) = storage();
    memory.remember("cityloom-presentation@first", "not json");
    assert!(!usable(&record_sources(), &s, Kind::Presentation));
    assert!(
        usable(&record_sources(), &s, Kind::Street)
            && usable(&record_sources(), &s, Kind::Rule)
            && usable(&record_sources(), &s, Kind::Milestone)
            && usable(&record_sources(), &s, Kind::Project)
    );
    assert!(!write(&record_sources(), &s, &Id::new(Kind::Presentation, "current"), &json!({"version": 1})));
    assert!(!remove(&record_sources(), &s, &Id::new(Kind::Presentation, "current")));
    assert_eq!(memory.recall("cityloom-presentation@first").as_deref(), Some("not json"), "not written over");
    assert_eq!(memory.recall("cityloom-presentation-damaged@first"), None, "and not copied aside: the editors do that");
}

fn many_zone_record(zones: usize) -> Value {
    use crate::city::edits::StreetRecord;
    use crate::street::model::{Street, zoned};
    use cityloom_util_text_model::catalogue::Side;
    let starts: Vec<i32> = (0..zones as i32).map(|i| i * 5_000).collect();
    let mut street = zoned(Street::sample(0, Side::Right), &starts, zones as i32 * 5_000);
    for (i, zone) in street.zones.iter_mut().enumerate() {
        let mut own = street.segments.clone();
        own[0].width_mm += 10 * i as i32;
        zone.segments = Some(own);
        zone.name = Some(format!("Zone {i}"));
    }
    let record = StreetRecord {
        ways: [7].into(),
        nodes: [1, 2].into(),
        leaving: [(1, 90)].into(),
        street,
        scenarios: Default::default(),
        claims: None,
        import: Some(edits::STALE_BEFORE_IMPORT),
    };
    serde_json::to_value(record).unwrap()
}

#[test]
fn writing_a_zoned_street_through_the_sync_makes_the_document_the_import_stamp_version_so_an_older_build_will_not_touch_it() {
    let (s, memory) = storage();
    let version = || serde_json::from_str::<Value>(&memory.recall(FIRST_EDITS).unwrap()).unwrap()["version"].clone();
    let zoned = Id::new(Kind::Street, "w7~n1~n2");
    let body = many_zone_record(2);
    assert!(write(&record_sources(), &s, &zoned, &body));
    assert_eq!(version(), edits::IMPORT_STAMP_VERSION, "the newest version: a stamped record is kept, with its zones");
    assert_eq!(read(&record_sources(), &s, &zoned), Some(body), "and the record is read back whole");
}

#[test]
fn a_many_zone_street_record_fits_a_keepalive_batch() {
    use crate::sync::model::{Entry, KEEPALIVE_BYTES, SyncDoc, next_batch};
    let body = many_zone_record(20);
    let mut doc = SyncDoc::new();
    doc.records.insert("street/w7~n1~n2".into(), Entry { edited_at: "2027-01-15T08:00:00.000Z".into(), pending: true, deleted: false, rev: 0, blocked: false });
    let batch = next_batch(&doc, &|_| Some(body.clone()), &|_| true, true);
    assert_eq!(batch.len(), 1, "a 20-zone record is sent in a keepalive batch");
    let size = serde_json::to_string(&batch[0]).unwrap().len();
    assert!(size < KEEPALIVE_BYTES, "{size} bytes");
}

#[test]
fn an_area_that_is_not_an_area_is_refused() {
    let (s, _) = storage();
    let area = Id::new(Kind::Area, AREA_RECORD);
    assert!(!write(&record_sources(), &s, &area, &json!({"query": "area=nonsense"})));
    assert!(!write(&record_sources(), &s, &area, &json!({"other": 1})));
    assert_eq!(read(&record_sources(), &s, &area), None);
}

#[test]
fn a_document_from_a_newer_build_or_a_damaged_one_is_unusable_and_never_written_or_replaced() {
    // sync_..._unusable: Review Focus 4
    let (s, memory) = storage();
    memory.remember(FIRST_EDITS, r#"{"version":99,"streets":{}}"#);
    memory.remember("cityloom-restrictions@first", "{broken");
    assert!(!usable(&record_sources(), &s, Kind::Street) && !usable(&record_sources(), &s, Kind::Junction) && !usable(&record_sources(), &s, Kind::Rule));
    assert!(usable(&record_sources(), &s, Kind::Area));
    assert!(!write(&record_sources(), &s, &Id::new(Kind::Street, "k"), &stamped(json!({}))));
    assert!(!write(&record_sources(), &s, &Id::new(Kind::Rule, "r-1"), &json!({"name": "x", "rule": {"kind": "car_free"}, "ring": []})));
    assert!(!remove(&record_sources(), &s, &Id::new(Kind::Street, "k")));
    assert!(!remove(&record_sources(), &s, &Id::new(Kind::Rule, "r-1")));
    assert_eq!(ids(&record_sources(), &s), Vec::<Id>::new());
    assert_eq!(memory.recall(FIRST_EDITS).as_deref(), Some(r#"{"version":99,"streets":{}}"#));
    assert_eq!(memory.recall("cityloom-restrictions@first").as_deref(), Some("{broken"));
    assert_eq!(memory.recall("cityloom-restrictions-damaged@first"), None, "no copy aside either: the editors do that when the person next edits");
}

fn project_body(name: &str) -> Value {
    json!({"id": "ignored", "name": name, "area": cityloom_util_place_model::area::default_area().to_query(), "created_at": "2027-01-15T08:00:00.000Z"})
}

fn list_ids(s: &Rc<dyn Storage>) -> Vec<String> {
    ProjectStore::new(s.clone()).list().into_iter().map(|p| p.id).collect()
}

#[test]
fn a_stale_record_is_neither_listed_nor_read() {
    // project `first` was never opened since the discard came, so its stale records are still kept
    let (s, memory) = storage();
    let doc = json!({
        "version": edits::IMPORT_STAMP_VERSION,
        "streets": {"w1~n1~n2": {"ways": [1]}, "w2~n2~n3": {"ways": [2], "import": edits::STALE_BEFORE_IMPORT}},
        "junctions": {"n7": {"nodes": [7], "import": 10}},
    });
    memory.remember(FIRST_EDITS, &doc.to_string());
    let (stale_street, stale_junction) = (Id::new(Kind::Street, "w1~n1~n2"), Id::new(Kind::Junction, "n7"));
    let stamped = Id::new(Kind::Street, "w2~n2~n3");
    assert_eq!(ids(&record_sources(), &s), [stamped.clone()]);
    assert_eq!((read(&record_sources(), &s, &stale_street), read(&record_sources(), &s, &stale_junction)), (None, None));
    assert_eq!(read(&record_sources(), &s, &stamped), Some(json!({"ways": [2], "import": edits::STALE_BEFORE_IMPORT})));
}

#[test]
fn a_stale_body_is_not_written() {
    let (s, memory) = storage();
    let street = Id::new(Kind::Street, "w1~n1~n2");
    assert!(write(&record_sources(), &s, &street, &json!({"ways": [1], "import": 10})), "done with, so that it is not tried again");
    assert!(memory.recall(FIRST_EDITS).is_none_or(|doc| !doc.contains("w1~n1~n2")), "but not kept");
    assert!(write(&record_sources(), &s, &street, &json!({"ways": [1], "import": edits::STALE_BEFORE_IMPORT})));
    assert!(memory.recall(FIRST_EDITS).unwrap().contains("w1~n1~n2"), "a stamped one is");
}

#[test]
fn two_projects_keep_the_same_place_apart_under_their_wire_keys() {
    let (s, memory) = storage();
    assert!(write(&record_sources(), &s, &Id::new(Kind::Project, "p1"), &project_body("Plateau")));
    let first = Id::new(Kind::Street, "w1");
    let other = Id::new(Kind::Street, "p1:w1");
    assert!(write(&record_sources(), &s, &first, &stamped(json!({"mine": "first"}))));
    assert!(write(&record_sources(), &s, &other, &stamped(json!({"mine": "p1"}))));
    let mut listed = ids(&record_sources(), &s);
    listed.sort();
    assert_eq!(listed, [other.clone(), first.clone(), Id::new(Kind::Project, "p1")]);
    assert!(memory.recall("cityloom-edits@p1").unwrap().contains("\"p1\""));
    assert!(!memory.recall("cityloom-edits@p1").unwrap().contains("\"first\""));
    assert!(memory.recall("cityloom-edits@first").unwrap().contains("\"first\""));
    assert_eq!(memory.recall(EDITS_KEY), None, "the first project's records are its own too");
    assert_eq!(read(&record_sources(), &s, &first), Some(stamped(json!({"mine": "first"}))));
    assert_eq!(read(&record_sources(), &s, &other), Some(stamped(json!({"mine": "p1"}))));
    assert!(remove(&record_sources(), &s, &other));
    assert_eq!(read(&record_sources(), &s, &other), None);
    assert_eq!(read(&record_sources(), &s, &first), Some(stamped(json!({"mine": "first"}))), "removing it from p1 leaves the first project's");
    assert_eq!(memory.recall("cityloom-sync"), None);
}

#[test]
fn a_copy_of_a_shared_design_is_never_listed_read_or_sent() {
    let (s, _) = storage();
    let mut draft = Draft::new();
    assert!(draft.put_raw(STREETS, "w1", json!({"mine": "shared"})));
    let copy = crate::project::copies::keep(&s, "tok", "Shared", &cityloom_util_place_model::area::default_area().to_query(), &[(EDITS_KEY, &draft.to_json())])
        .unwrap();
    assert!(crate::project::context::find(&*s, &copy).is_some(), "the pages find it");
    assert!(ProjectStore::new(s.clone()).get(&copy).is_none(), "the person's list does not");
    assert!(!projects(&record_sources(), &s).contains(&copy));
    assert!(ids(&record_sources(), &s).iter().all(|id| !id.key.starts_with(&copy)), "{:?}", ids(&record_sources(), &s));
    assert_eq!(read(&record_sources(), &s, &Id::new(Kind::Project, &copy)), None, "its record never leaves the device");
    assert!(usable(&record_sources(), &s, Kind::Street));
}

#[test]
fn rules_and_the_area_go_by_project_too() {
    let (s, memory) = storage();
    assert!(write(&record_sources(), &s, &Id::new(Kind::Project, "p1"), &project_body("Plateau")));
    let ring = json!([[-73.6, 45.52], [-73.59, 45.52], [-73.59, 45.53]]);
    let rule = Id::new(Kind::Rule, "p1:r-abc");
    let area = Id::new(Kind::Area, "p1:current");
    assert!(write(&record_sources(), &s, &rule, &json!({"name": "R", "rule": {"kind": "car_free"}, "ring": ring})));
    assert!(write(&record_sources(), &s, &area, &json!({"query": "area=45.5000,-73.6000&name=Home"})));
    assert!(memory.recall("cityloom-restrictions@p1").is_some_and(|d| d.contains("r-abc")));
    assert_eq!(memory.recall("cityloom-area@p1").as_deref(), Some("area=45.5000,-73.6000&name=Home"));
    assert_eq!(memory.recall("cityloom-restrictions"), None);
    assert_eq!(read(&record_sources(), &s, &Id::new(Kind::Rule, "r-abc")), None, "the first project has no such rule");
    let mut listed = ids(&record_sources(), &s);
    listed.sort();
    assert_eq!(listed, [rule.clone(), area.clone(), Id::new(Kind::Project, "p1")]);
    assert!(remove(&record_sources(), &s, &rule));
    assert_eq!(read(&record_sources(), &s, &rule), None);
    assert_eq!(memory.recall("cityloom-sync"), None, "incoming rule writes and removals do not queue local edits");
}

#[test]
fn a_project_record_is_kept_in_the_list_without_a_mark_and_replaced_in_place() {
    let (s, memory) = storage();
    assert!(write(&record_sources(), &s, &Id::new(Kind::Project, "p1"), &project_body("Plateau")));
    assert!(write(&record_sources(), &s, &Id::new(Kind::Project, "p2"), &project_body("Rosemont")));
    assert!(write(&record_sources(), &s, &Id::new(Kind::Project, "p1"), &project_body("Le Plateau")));
    let list = ProjectStore::new(s.clone()).list();
    assert_eq!(list.iter().map(|p| (p.id.as_str(), p.name.as_str())).collect::<Vec<_>>(), [("p1", "Le Plateau"), ("p2", "Rosemont")]);
    assert_eq!(read(&record_sources(), &s, &Id::new(Kind::Project, "p1")).unwrap()["name"], "Le Plateau");
    assert_eq!(read(&record_sources(), &s, &Id::new(Kind::Project, "p1")).unwrap()["id"], "p1", "the key names the project, not the body");
    assert_eq!(read(&record_sources(), &s, &Id::new(Kind::Project, "p9")), None);
    assert_eq!(memory.recall("cityloom-sync"), None, "the sync's own writes are never marked");
}

#[test]
fn a_project_record_that_is_not_a_project_is_refused() {
    let (s, _) = storage();
    let p1 = Id::new(Kind::Project, "p1");
    assert!(!write(&record_sources(), &s, &p1, &json!({"name": "No area"})));
    assert!(!write(&record_sources(), &s, &p1, &json!({"name": "X", "area": "area=nonsense", "created_at": "2027-01-15T08:00:00.000Z"})));
    assert!(!write(&record_sources(), &s, &Id::new(Kind::Project, "Not An Id"), &project_body("X")));
    assert_eq!(list_ids(&s), Vec::<String>::new());
}

#[test]
fn removing_a_project_record_removes_its_places_and_its_entry_without_a_mark() {
    let (s, memory) = storage();
    assert!(write(&record_sources(), &s, &Id::new(Kind::Project, "p1"), &project_body("Plateau")));
    assert!(write(&record_sources(), &s, &Id::new(Kind::Project, "p2"), &project_body("Rosemont")));
    assert!(write(&record_sources(), &s, &Id::new(Kind::Street, "p1:w1"), &stamped(json!({"x": 1}))));
    assert!(write(&record_sources(), &s, &Id::new(Kind::Street, "p2:w1"), &stamped(json!({"x": 2}))));
    assert!(ProjectStore::new(s.clone()).open("p1"));
    assert!(remove(&record_sources(), &s, &Id::new(Kind::Project, "p1")));
    assert_eq!(list_ids(&s), ["p2"]);
    assert!(memory.recall("cityloom-edits@p1").is_none_or(|v| v.is_empty()));
    assert_eq!(read(&record_sources(), &s, &Id::new(Kind::Street, "p1:w1")), None);
    assert_eq!(read(&record_sources(), &s, &Id::new(Kind::Street, "p2:w1")), Some(stamped(json!({"x": 2}))));
    assert_eq!(ProjectStore::new(s.clone()).last_opened(), None);
    assert_eq!(memory.recall("cityloom-sync"), None);
    assert!(remove(&record_sources(), &s, &Id::new(Kind::Project, "p1")), "removing what is gone is done");
}

#[test]
fn a_record_for_a_project_not_in_the_list_brings_a_placeholder_that_its_own_record_replaces() {
    let (s, memory) = storage();
    memory.set_now(1_800_000_000_000);
    assert!(write(&record_sources(), &s, &Id::new(Kind::Street, "p9:w1"), &stamped(json!({"x": 1}))));
    let placeholder = ProjectStore::new(s.clone()).get("p9").expect("its places are reachable");
    assert_eq!(placeholder.name, PLACEHOLDER_NAME);
    assert_eq!(placeholder.area, cityloom_util_place_model::area::default_area().to_query());
    assert_eq!(placeholder.created_at, cityloom_util_text_model::time::stamp(1_800_000_000_000));
    assert!(placeholder.placeholder);
    assert!(write(&record_sources(), &s, &Id::new(Kind::Street, "p9:w2"), &stamped(json!({"x": 2}))));
    assert_eq!(ProjectStore::new(s.clone()).list().len(), 1, "one placeholder");
    // the placeholder never leaves the device: it would replace the project's name elsewhere
    assert_eq!(read(&record_sources(), &s, &Id::new(Kind::Project, "p9")), None);
    assert!(!ids(&record_sources(), &s).contains(&Id::new(Kind::Project, "p9")));
    assert!(ids(&record_sources(), &s).contains(&Id::new(Kind::Street, "p9:w1")), "its places do go");
    assert!(write(
        &record_sources(),
        &s,
        &Id::new(Kind::Project, "p9"),
        &json!({"name": "Verdun", "area": cityloom_util_place_model::area::default_area().to_query(), "created_at": "2027-01-15T08:00:00.000Z", "placeholder": true})
    ));
    let list = ProjectStore::new(s.clone()).list();
    assert_eq!(list.iter().map(|p| (p.id.as_str(), p.name.as_str(), p.placeholder)).collect::<Vec<_>>(), [("p9", "Verdun", false)]);
    assert!(ids(&record_sources(), &s).contains(&Id::new(Kind::Project, "p9")));
    assert_eq!(read(&record_sources(), &s, &Id::new(Kind::Street, "p9:w1")), Some(stamped(json!({"x": 1}))));
    assert_eq!(memory.recall("cityloom-sync"), None);
}

#[test]
fn removing_a_record_of_a_project_not_in_the_list_adds_nothing() {
    let (s, memory) = storage();
    assert!(remove(&record_sources(), &s, &Id::new(Kind::Street, "p8:w1")));
    assert!(remove(&record_sources(), &s, &Id::new(Kind::Rule, "p8:r-abc")));
    assert_eq!(list_ids(&s), Vec::<String>::new());
    assert_eq!(memory.recall("cityloom-edits@p8"), None);
    assert_eq!(memory.recall("cityloom-restrictions@p8"), None);
}

#[test]
fn a_record_for_a_project_is_refused_while_the_list_cannot_be_changed() {
    let (s, memory) = storage();
    memory.remember(crate::project::PROJECTS_KEY, r#"{"version":99,"projects":[]}"#);
    assert!(!usable(&record_sources(), &s, Kind::Project));
    assert!(!write(&record_sources(), &s, &Id::new(Kind::Street, "p9:w1"), &stamped(json!({"x": 1}))));
    assert!(!write(&record_sources(), &s, &Id::new(Kind::Project, "p9"), &project_body("Verdun")));
    assert!(!remove(&record_sources(), &s, &Id::new(Kind::Project, "p9")));
    assert_eq!(memory.recall("cityloom-edits@p9"), None);
}

#[test]
fn the_places_wait_while_work_from_before_projects_waits_to_be_moved() {
    let (s, memory) = storage();
    for legacy in ["cityloom-edits", "cityloom-restrictions"] {
        memory.remember(legacy, "{}");
        for kind in [Kind::Street, Kind::Junction, Kind::Rule, Kind::Area] {
            assert!(!usable(&record_sources(), &s, kind), "{legacy}: {kind:?}");
        }
        assert!(usable(&record_sources(), &s, Kind::Project), "the projects still come and go: a pulled `first` takes the work");
        memory.remember(legacy, " ");
        assert!(usable(&record_sources(), &s, Kind::Street), "a blank key is no work");
    }
    // with another project listed the move can no longer run: nothing waits on it
    memory.remember("cityloom-edits", "{}");
    assert!(write(&record_sources(), &s, &Id::new(Kind::Project, "p1"), &project_body("Plateau")));
    assert!(usable(&record_sources(), &s, Kind::Street));
}

#[test]
fn work_under_the_old_keys_is_held_only_while_the_move_is_unfinished() {
    let (s, memory) = storage();
    let street = Id::new(Kind::Street, "w1");
    let area = Id::new(Kind::Area, AREA_RECORD);
    // nothing kept under the old edits or rules: no move is waiting, nothing is held, not even an area left behind
    memory.remember("cityloom-area", &cityloom_util_place_model::area::default_area().to_query());
    assert!(legacy_hold(&record_sources(), &s).is_none());
    let mut draft = Draft::new();
    assert!(draft.put_raw(STREETS, "w1", stamped(json!({"x": 1}))));
    memory.remember(EDITS_KEY, &draft.to_json());
    let hold = legacy_hold(&record_sources(), &s).expect("a move is waiting");
    assert!(hold.holds(&street));
    assert!(!hold.holds(&Id::new(Kind::Street, "w2")), "gone from the old document: a removal");
    assert!(!hold.holds(&Id::new(Kind::Street, "p1:w1")), "another project's");
    assert!(hold.holds(&area), "a Montreal area the move would take");
    // an area the move would leave behind is not held
    memory.remember("cityloom-area", &cityloom_util_place_model::area::Area::new("Berlin", 52.5, 13.4).to_query());
    assert!(!legacy_hold(&record_sources(), &s).unwrap().holds(&area));
    // once `first` holds it, it is sent from there
    assert!(write(&record_sources(), &s, &street, &stamped(json!({"x": 2}))));
    assert!(!legacy_hold(&record_sources(), &s).unwrap().holds(&street));
}

#[test]
fn an_old_document_that_cannot_be_read_holds_every_record_of_its_kinds() {
    let (s, memory) = storage();
    memory.remember(EDITS_KEY, "{broken");
    let hold = legacy_hold(&record_sources(), &s).expect("a move is waiting");
    assert!(hold.holds(&Id::new(Kind::Street, "w9")) && hold.holds(&Id::new(Kind::Junction, "n9")));
    assert!(!hold.holds(&Id::new(Kind::Rule, "r-9")), "the rules are readable, and hold none");
    memory.remember(EDITS_KEY, "");
    memory.remember("cityloom-restrictions", "{broken");
    let hold = legacy_hold(&record_sources(), &s).expect("a move is waiting");
    assert!(hold.holds(&Id::new(Kind::Rule, "r-9")));
    assert!(!hold.holds(&Id::new(Kind::Street, "w9")));
}

#[test]
fn a_damaged_document_in_any_project_pauses_its_kind() {
    let (s, memory) = storage();
    assert!(write(&record_sources(), &s, &Id::new(Kind::Project, "p1"), &project_body("Plateau")));
    assert!(usable(&record_sources(), &s, Kind::Street) && usable(&record_sources(), &s, Kind::Rule) && usable(&record_sources(), &s, Kind::Project));
    memory.remember("cityloom-edits@p1", "{broken");
    assert!(!usable(&record_sources(), &s, Kind::Street) && !usable(&record_sources(), &s, Kind::Junction));
    assert!(usable(&record_sources(), &s, Kind::Rule));
    assert!(!write(&record_sources(), &s, &Id::new(Kind::Street, "p1:w1"), &stamped(json!({}))));
    assert_eq!(memory.recall("cityloom-edits@p1").as_deref(), Some("{broken"));
}

#[test]
fn a_wire_key_over_two_hundred_characters_is_not_listed_but_stays_readable() {
    // Review Focus 1. A random project id has 14 characters: with its `:` a 190-character key becomes 205.
    let (s, _) = storage();
    let project = "p-0123456789ab";
    assert!(write(&record_sources(), &s, &Id::new(Kind::Project, project), &project_body("Plateau")));
    let long = format!("w{}", "1".repeat(189));
    assert_eq!(long.len(), 190);
    let id = Id::new(Kind::Street, &format!("{project}:{long}"));
    assert_eq!(id.key.len(), 205);
    assert!(write(&record_sources(), &s, &id, &stamped(json!({"x": 1}))));
    assert!(write(&record_sources(), &s, &Id::new(Kind::Street, &long), &stamped(json!({"x": 2}))));
    let listed = ids(&record_sources(), &s);
    assert!(!listed.contains(&id), "{} characters", id.key.len());
    assert!(listed.contains(&Id::new(Kind::Street, &long)), "the first project's bare key fits");
    assert_eq!(read(&record_sources(), &s, &id), Some(stamped(json!({"x": 1}))));
}

#[test]
fn a_key_the_server_would_refuse_is_not_listed() {
    let (s, _) = storage();
    assert!(write(&record_sources(), &s, &Id::new(Kind::Street, "has space"), &stamped(json!({}))));
    assert!(write(&record_sources(), &s, &Id::new(Kind::Street, "fine"), &stamped(json!({}))));
    assert_eq!(ids(&record_sources(), &s), [Id::new(Kind::Street, "fine")]);
}
