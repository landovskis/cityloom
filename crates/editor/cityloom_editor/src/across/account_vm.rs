//! The account's view-model running a merge over the real records, which the composition root puts together.

use std::rc::Rc;

use crate::account::vm::AccountVm;
use cityloom_util_ports_model::ports::{AccountReply, LinkedIdentity, Me, TestPorts, test_ports_full};
use cityloom_util_text_model::i18n::Locale;

fn new_vm(locale: Locale) -> (Rc<AccountVm>, TestPorts) {
    let t = test_ports_full();
    (AccountVm::new(t.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(locale)), t)
}

fn identity(id: &str, provider: &str, label: Option<&str>) -> LinkedIdentity {
    LinkedIdentity { id: id.into(), provider: provider.into(), label: label.map(str::to_string), created_at: String::new() }
}

fn me(store: Option<bool>, identities: Vec<LinkedIdentity>) -> Me {
    Me { id: "u".into(), display_name: "Ada".into(), store_on_server: store, identities }
}

fn sync_for(t: &TestPorts) -> Rc<crate::sync::SyncVm> {
    crate::sync::hub::reset();
    crate::sync::SyncVm::new(t.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), std::rc::Rc::new(crate::record_sources()))
}

#[test]
fn choosing_the_server_merges_the_work_and_says_how_many_places_went_each_way() {
    use cityloom_util_ports_model::ports::{WorkAsk, WorkCall, WorkPage, WorkPushed, WorkReply, WorkResult, WorkStatus};
    let (vm, t) = new_vm(Locale::En);
    let _sync = sync_for(&t);
    vm.load();
    t.account.answer(AccountReply::Me(Ok(me(None, vec![identity("a", "google", None)]))));
    // a street edited here, in the first project, before storage was turned on
    let first: Rc<dyn cityloom_util_ports_model::ports::Storage> =
        Rc::new(cityloom_util_ports_model::scoped::ScopedStorage::new(t.ports.storage.clone(), "first"));
    let store = crate::city::store::CityStore::sample(first);
    let mut s = store.open().street_editor(1, 0).unwrap().snapshot();
    s.segments[0].width_mm -= 100;
    s.segments[1].width_mm += 100;
    assert!(store.write_street(1, s));
    t.announcer.take();
    vm.choose_storage(true);
    t.account.answer(AccountReply::Done(Ok(())));
    assert_eq!(t.announcer.take(), ["Your choice is recorded: store your work on the server."]);
    assert_eq!(t.work.calls(), [WorkCall::Pull(WorkAsk::first(0))]);
    t.work.answer(WorkReply::Page(Ok(WorkPage { epoch: "e1".into(), rev: 0, more: false, records: vec![], user: None })));
    let Some(WorkCall::Push { batch, .. }) = t.work.calls().into_iter().next() else { panic!("a push was expected") };
    let result = WorkResult { kind: batch[0].kind.clone(), key: batch[0].key.clone(), status: WorkStatus::Accepted, rev: 1, record: None };
    t.work.answer(WorkReply::Pushed(Ok(WorkPushed { rev: 1, results: vec![result] })));
    let merged = "Your work was merged with your account: 1 place sent, 0 places received.";
    assert_eq!(t.announcer.take(), [merged]);
    assert_eq!(vm.merge_text().as_deref(), Some(merged));
}

#[test]
fn a_merge_that_could_not_finish_says_no_counts() {
    use cityloom_util_ports_model::ports::{WorkError, WorkReply};
    let (vm, t) = new_vm(Locale::En);
    let _sync = sync_for(&t);
    vm.load();
    t.account.answer(AccountReply::Me(Ok(me(None, vec![identity("a", "google", None)]))));
    vm.choose_storage(true);
    t.account.answer(AccountReply::Done(Ok(())));
    t.announcer.take();
    t.work.answer(WorkReply::Page(Err(WorkError::Unavailable))); // offline: it will go when the network returns
    assert_eq!((t.announcer.take(), vm.merge_text()), (vec![], None));
    assert_eq!(vm.storage(), Some(true), "the choice itself stands");
}
