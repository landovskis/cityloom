//! The session's view-model with a real sync, which reads `record_sources`.

use std::rc::Rc;

use crate::shell::session::{Session, SessionVm};
use cityloom_util_ports_model::ports::{AccountCall, AccountReply, LinkedIdentity, Me, TestPorts, test_ports_full};
use cityloom_util_text_model::i18n::Locale;

fn vm(locale: Locale) -> (Rc<SessionVm>, TestPorts) {
    let t = test_ports_full();
    (SessionVm::new(t.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(locale)), t)
}

fn me(name: &str) -> Me {
    Me {
        id: "u".into(),
        display_name: name.into(),
        store_on_server: None,
        identities: vec![LinkedIdentity { id: "ab".into(), provider: "google".into(), label: None, created_at: String::new() }],
    }
}

#[test]
fn a_person_who_stores_their_work_on_the_server_starts_the_sync_and_signing_out_stops_it() {
    use cityloom_util_ports_model::ports::{WorkAsk, WorkCall, WorkPage, WorkReply};
    crate::sync::hub::reset();
    let (vm, t) = vm(Locale::En);
    vm.set_sync(crate::sync::SyncVm::new(
        t.ports.clone(),
        cityloom_util_text_model::word_testing::i18n_for(Locale::En),
        std::rc::Rc::new(crate::record_sources()),
    ));
    vm.start();
    assert_eq!(vm.sync_status(), None, "nothing is synced before it is known");
    t.account.answer(AccountReply::Me(Ok(Me { store_on_server: Some(true), ..me("Ada") })));
    assert_eq!(t.work.calls(), [WorkCall::Pull(WorkAsk::first(0))]);
    assert_eq!(vm.sync_status().as_deref(), Some("Not synced yet"));
    t.work.answer(WorkReply::Page(Ok(WorkPage { epoch: "e1".into(), rev: 0, more: false, records: vec![], user: None })));
    assert_eq!(vm.sync_status().as_deref(), Some("Synced"));
    vm.sign_out();
    t.account.answer(AccountReply::Done(Ok(())));
    assert_eq!(vm.sync_status(), None);
}

#[test]
fn a_page_that_believes_in_another_account_than_the_cookies_reads_the_session_again_and_syncs_as_the_new_one() {
    use cityloom_util_ports_model::ports::{WorkAsk, WorkCall, WorkPage, WorkReply};
    crate::sync::hub::reset();
    let (vm, t) = vm(Locale::En);
    vm.set_sync(crate::sync::SyncVm::new(
        t.ports.clone(),
        cityloom_util_text_model::word_testing::i18n_for(Locale::En),
        std::rc::Rc::new(crate::record_sources()),
    ));
    vm.start();
    t.account.answer(AccountReply::Me(Ok(Me { id: "ada".into(), store_on_server: Some(true), ..me("Ada") })));
    // signed in as Bob in another tab meanwhile: the server answers for Bob
    t.work.answer(WorkReply::Page(Ok(WorkPage { epoch: "e1".into(), rev: 0, more: false, records: vec![], user: Some("bob".into()) })));
    assert_eq!(t.account.calls(), [AccountCall::Me], "who is signed in is asked again");
    assert_eq!(vm.sync_status(), None, "and nothing is synced for Ada");
    t.account.answer(AccountReply::Me(Ok(Me { id: "bob".into(), store_on_server: Some(true), ..me("Bob") })));
    assert_eq!(vm.state(), Session::SignedIn { name: "Bob".into() });
    assert_eq!(t.work.calls(), [WorkCall::Pull(WorkAsk::first(0))], "the sync starts again, as Bob");
}

#[test]
fn a_person_who_has_not_chosen_server_storage_is_not_synced() {
    crate::sync::hub::reset();
    for choice in [None, Some(false)] {
        let (vm, t) = vm(Locale::En);
        vm.set_sync(crate::sync::SyncVm::new(
            t.ports.clone(),
            cityloom_util_text_model::word_testing::i18n_for(Locale::En),
            std::rc::Rc::new(crate::record_sources()),
        ));
        vm.start();
        t.account.answer(AccountReply::Me(Ok(Me { store_on_server: choice, ..me("Ada") })));
        assert_eq!((t.work.calls(), vm.sync_status()), (vec![], None), "{choice:?}");
    }
}
