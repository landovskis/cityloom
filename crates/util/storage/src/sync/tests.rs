//! What `sync` does with no record of another slice: its words, its marks and its stand-in for the server. The
//! view-model is tested over the real records in the composition root (`across/sync_vm.rs`).

use std::rc::Rc;

use serde_json::{Value, json};

use crate::sync::model::{self, Id, Kind};
use crate::sync::testing::{Row, ServerSim, T0};
use crate::sync::vm::Status;
use crate::sync::{RESOURCES, text};
use cityloom_util_ports_model::ports::{MemoryStorage, WorkPut, WorkStatus};
use cityloom_util_text_model::i18n::{Args, Locale};

#[test]
fn the_ftl_files_have_the_same_messages_and_variables() {
    assert_eq!(cityloom_util_text_model::word_testing::parity_problems(RESOURCES.en, RESOURCES.fr), Vec::<String>::new());
}

#[test]
fn the_server_stand_in_decides_as_the_shared_truth_table_says() {
    // The file the server's own unit test reads (src/store/work.rs): the stand-in cannot drift from the rule.
    let cases: Vec<Value> = serde_json::from_str(include_str!("../../tests/data/accept_rules.json")).unwrap();
    assert!(cases.len() >= 7, "the table is not empty");
    let secs = |v: &Value| cityloom_util_text_model::time::stamp(T0 + v.as_i64().unwrap() as u64 * 1000);
    for case in cases {
        let (name, kind) = (case["name"].as_str().unwrap(), case["put"]["kind"].as_str().unwrap());
        let server = ServerSim::new();
        if let Some(row) = case["row"].as_object() {
            let rev = row["rev"].as_i64().unwrap();
            server.rev.set(rev);
            server.rows.borrow_mut().insert(
                (kind.into(), "a".into()),
                Row { rev, edited_at: secs(&row["edited_at"]), deleted: false, body: Some(json!({"was": true})), corrupt: false },
            );
        }
        *server.now.borrow_mut() = Some(secs(&case["now"]));
        let put = WorkPut {
            kind: kind.into(),
            key: "a".into(),
            base_rev: case["put"]["base_rev"].as_i64().unwrap(),
            edited_at: secs(&case["put"]["edited_at"]),
            deleted: false,
            body: Some(json!({"is": true})),
        };
        let got = server.pushed(vec![put]).unwrap();
        let verdict = if got.results[0].status == WorkStatus::Accepted { "accepted" } else { "superseded" };
        assert_eq!((verdict, got.results[0].rev), (case["verdict"].as_str().unwrap(), case["rev"].as_i64().unwrap()), "{name}");
        assert_eq!(server.row(kind, "a").unwrap().edited_at, secs(&case["at"]), "{name}");
    }
}

#[test]
fn the_status_and_the_announcements_are_said_in_both_languages() {
    let en = cityloom_util_text_model::word_testing::i18n_for(Locale::En);
    let fr = cityloom_util_text_model::word_testing::i18n_for(Locale::FrCa);
    assert_eq!(text::status_text(&en, Status::Off), None);
    assert_eq!(text::status_text(&en, Status::Synced).as_deref(), Some("Synced"));
    assert_eq!(text::status_text(&fr, Status::NotSynced).as_deref(), Some("Pas encore synchronisé"));
    let merged = |i: &cityloom_util_text_model::i18n::I18n, sent, received| i.tr_now("sync-merged", &Args::new().num("sent", sent).num("received", received));
    assert_eq!(merged(&en, 1, 0), "Your work was merged with your account: 1 place sent, 0 places received.");
    assert_eq!(merged(&en, 3, 2), "Your work was merged with your account: 3 places sent, 2 places received.");
    assert_eq!(merged(&fr, 0, 1), "Votre travail a été fusionné avec votre compte\u{a0}: 0 lieu envoyé, 1 lieu reçu.");
    assert!(en.missing().is_empty() && fr.missing().is_empty());
}

#[test]
fn the_numbers_and_units_of_the_french_messages_do_not_break_across_lines() {
    let fr = cityloom_util_text_model::word_testing::i18n_for(Locale::FrCa);
    assert_eq!(
        fr.tr_now("sync-too-large-bytes", &Args::new()),
        "Le serveur conserve au plus 16\u{a0}Mo de travail par compte; le reste demeure sur cet appareil seulement."
    );
    assert!(fr.tr_now("sync-too-large-records", &Args::new()).contains("5\u{a0}000\u{a0}enregistrements"));
    assert!(fr.tr_now("sync-too-large-record", &Args::new()).contains("64\u{a0}Ko"));
}

#[test]
fn a_mixed_edit_queues_the_valid_changes_together_and_reports_only_the_refused_key() {
    use crate::sync::repository::{self, Edit};
    use cityloom_util_ports_model::ports::Storage;
    let storage = MemoryStorage::default();
    let scoped = cityloom_util_ports_model::scoped::ScopedStorage::new(Rc::new(storage), "p1");
    let events = Rc::new(std::cell::RefCell::new(Vec::new()));
    let heard = events.clone();
    crate::sync::hub::on_marked(scoped.identity(), move |ids, mark| {
        heard.borrow_mut().push((ids.to_vec(), matches!(mark, crate::sync::hub::Mark::Queued)));
    });
    repository::queue(&scoped, [Edit::Unchanged]);
    assert!(events.borrow().is_empty());
    repository::queue(
        &scoped,
        [Edit::Put(Id::new(Kind::Street, "new")), Edit::Remove(Id::new(Kind::Street, "old")), Edit::Put(Id::new(Kind::Rule, "bad key"))],
    );
    let new = Id::new(Kind::Street, "p1:new");
    let old = Id::new(Kind::Street, "p1:old");
    let doc = model::open(&scoped).unwrap();
    assert_eq!(doc.records.len(), 2);
    assert!(!doc.entry(&new).unwrap().deleted);
    assert!(doc.entry(&old).unwrap().deleted);
    assert_eq!(
        *events.borrow(),
        [
            (vec![model::MarkId::Wire(new), model::MarkId::Wire(old)], true),
            (vec![model::MarkId::Invalid { project: Some("p1".into()), id: Id::new(Kind::Rule, "bad key") }], false),
        ]
    );
}

#[test]
fn a_mark_through_a_project_scoped_storage_carries_the_project_in_its_key() {
    let inner = Rc::new(MemoryStorage::default());
    let scoped = cityloom_util_ports_model::scoped::ScopedStorage::new(inner.clone(), "p1");
    assert!(model::mark(&scoped, Kind::Street, "w1", false));
    let doc = model::open(&scoped).unwrap();
    assert!(doc.entry(&Id::new(Kind::Street, "p1:w1")).is_some());
    assert!(doc.entry(&Id::new(Kind::Street, "w1")).is_none());

    let plain = MemoryStorage::default();
    assert!(model::mark(&plain, Kind::Street, "w1", false));
    let doc = model::open(&plain).unwrap();
    assert!(doc.entry(&Id::new(Kind::Street, "w1")).is_some());
    assert!(doc.entry(&Id::new(Kind::Street, "p1:w1")).is_none());
}

#[test]
fn a_mark_whose_wire_key_would_name_another_project_is_not_kept() {
    let inner = Rc::new(MemoryStorage::default());
    let first = cityloom_util_ports_model::scoped::ScopedStorage::new(inner.clone(), "first");
    assert!(!model::mark(&first, Kind::Street, "p-abc:w1", false), "it would travel as project p-abc's w1");
    assert!(model::open(&first).unwrap().records.is_empty());
    let other = cityloom_util_ports_model::scoped::ScopedStorage::new(inner.clone(), "p1");
    assert!(model::mark(&other, Kind::Street, "p-abc:w1", false), "p1:p-abc:w1 comes back as p1's");
    assert!(!model::mark(&other, Kind::Rule, "", false), "a project prefix cannot make an empty local key valid");
}

#[test]
fn a_mark_whose_wire_key_the_server_would_refuse_is_not_kept() {
    // Review Focus 1: a record the server answers 400 for would stop every batch it is in.
    let inner = Rc::new(MemoryStorage::default());
    let scoped = cityloom_util_ports_model::scoped::ScopedStorage::new(inner.clone(), "p-0123456789ab");
    let long = format!("w{}", "1".repeat(189));
    assert!(!model::mark(&scoped, Kind::Street, &long, false), "p-0123456789ab:{long} is 205 characters");
    assert!(model::open(&scoped).unwrap().records.is_empty());
    assert!(model::mark(&*inner, Kind::Street, &long, false), "bare, the same key fits");
}

/// The six kinds every build has known since the sync began; each kind after them raised `KINDS` (CLM-113), so a
/// device an older build stepped over catches up. A new kind without a raised `KINDS` fails here.
#[test]
fn each_kind_after_the_first_six_raises_kinds() {
    assert_eq!(Kind::ALL.len(), 6 + model::KINDS as usize);
}

#[test]
fn a_new_document_needs_no_catch_up() {
    assert_eq!(model::SyncDoc::new().kinds, model::KINDS);
}

#[test]
fn a_removal_waits_only_for_a_server_and_can_be_taken_back_until_sent() {
    let id = Id::new(Kind::Photo, "p-1");
    let entry = |pending, deleted, rev| model::Entry { edited_at: cityloom_util_text_model::time::stamp(T0), pending, deleted, rev, blocked: false };
    let mut doc = model::SyncDoc::new();
    doc.records.insert(id.name(), entry(true, true, 3));
    assert!(!doc.removal_waits(&id), "nothing is synced");
    doc.user = Some("ada".into());
    assert!(doc.removal_waits(&id));
    for (rev, pending) in [(3, false), (0, true)] {
        doc.records.insert(id.name(), entry(true, true, rev));
        doc.withdraw_removal(&id);
        assert_eq!(doc.entry(&id), Some(&entry(pending, false, rev)), "rev {rev}");
    }
    for (pending, deleted) in [(false, true), (true, false), (false, false)] {
        doc.records.insert(id.name(), entry(pending, deleted, 3));
        assert!(!doc.removal_waits(&id));
        doc.withdraw_removal(&id);
        assert_eq!(doc.entry(&id), Some(&entry(pending, deleted, 3)), "not a waiting removal: left as it is");
    }
}
