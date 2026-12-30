//! The shell over what the composition root hands it (`shell_ports_over`, `record_sources`) and over the later slices.

use crate::street::vm::areas::NoAreas;
use cityloom_util_text_model::i18n::Locale;

#[test]
fn the_account_menu_says_whether_the_work_is_synced_in_both_languages() {
    use crate::shell::session::SessionVm;
    use crate::shell::session_view::SessionMenu;
    use cityloom_util_ports_model::ports::{AccountReply, Me, WorkPage, WorkReply, test_ports_full};
    use cityloom_util_view::testing::html;
    use leptos::prelude::*;

    crate::sync::hub::reset();
    for (locale, pending, synced) in [(Locale::En, "Not synced yet", "Synced"), (Locale::FrCa, "Pas encore synchronisé", "Synchronisé")] {
        let t = test_ports_full();
        let vm = SessionVm::new(t.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(locale));
        vm.set_sync(crate::sync::SyncVm::new(
            t.ports.clone(),
            cityloom_util_text_model::word_testing::i18n_for(locale),
            std::rc::Rc::new(crate::record_sources()),
        ));
        vm.start();
        let me = Me { id: "u".into(), display_name: "Ada".into(), store_on_server: Some(true), identities: vec![] };
        t.account.answer(AccountReply::Me(Ok(me)));
        let draw = |vm: &std::rc::Rc<SessionVm>| {
            let vm = vm.clone();
            html(move || view! { <SessionMenu vm=vm/> }.into_any())
        };
        let out = draw(&vm);
        assert!(out.contains(r#"id="sync-status""#) && out.contains(pending), "{locale:?}: {out}");
        t.work.answer(WorkReply::Page(Ok(WorkPage { epoch: "e1".into(), rev: 0, more: false, records: vec![], user: None })));
        let out = draw(&vm);
        assert!(out.contains(&format!(">{synced}<")), "{locale:?}: {out}");
        let signed_out = {
            let t = test_ports_full();
            let vm = SessionVm::new(t.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(locale));
            // a sync is attached, and nothing is synced: the choice was never made
            vm.set_sync(crate::sync::SyncVm::new(
                t.ports.clone(),
                cityloom_util_text_model::word_testing::i18n_for(locale),
                std::rc::Rc::new(crate::record_sources()),
            ));
            vm.start();
            t.account.answer(AccountReply::Me(Ok(Me { store_on_server: None, id: "u".into(), display_name: "Ada".into(), identities: vec![] })));
            draw(&vm)
        };
        assert!(!signed_out.contains("sync-status"), "no status where nothing is synced: {signed_out}");
    }
}

#[test]
fn the_shell_builds_the_sync_and_the_session_reports_to_it() {
    let (ports, ..) = cityloom_util_ports_model::ports::test_ports_with_time();
    crate::sync::hub::reset();
    let vm = crate::shell::vm::ShellVm::new_with(
        crate::shell_ports_over(&ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En)),
        ports,
        cityloom_util_text_model::word_testing::i18n_for(Locale::En),
        std::rc::Rc::new(crate::shell::Bare::default()),
        crate::shell::vm::Panels { details_word: "details-details", tabs: vec![], notes_default_open: true },
        false,
    );
    assert_eq!(vm.sync().status(), crate::sync::Status::Off);
    assert!(crate::sync::hub::current().is_some(), "the page's sync is where the other pages reach it");
}

#[test]
fn the_shell_s_links_to_the_map_and_the_editors_stay_in_the_page_s_project() {
    let shell = |target: std::rc::Rc<dyn crate::shell::Target>| {
        crate::sync::hub::reset();
        let (ports, ..) = cityloom_util_ports_model::ports::test_ports_with_time();
        crate::shell::vm::ShellVm::new_with(
            crate::shell_ports_over(&ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En)),
            ports,
            cityloom_util_text_model::word_testing::i18n_for(Locale::En),
            target,
            crate::shell::vm::Panels { details_word: "details-details", tabs: vec![], notes_default_open: true },
            false,
        )
    };
    let vm = shell(std::rc::Rc::new(crate::shell::Bare::in_project(Some("p1".into()))));
    assert_eq!(vm.link("map.html"), "map.html?project=p1");
    assert_eq!(vm.link("transit.html"), "transit.html?project=p1");
    assert_eq!(vm.link("street.html"), "street.html?project=p1");
    assert_eq!(vm.link("index.html"), "index.html");
    assert_eq!(vm.link("account.html"), "account.html");
    assert_eq!(shell(std::rc::Rc::new(crate::shell::Bare::default())).link("map.html"), "map.html", "a page outside a project");
    // an editor's page is in the project its storage is
    let (ports, ..) = cityloom_util_ports_model::ports::test_ports();
    let street = crate::street::vm::StreetVm::new(
        cityloom_util_ports_model::scoped::in_project(ports, "p2"),
        cityloom_util_text_model::word_testing::i18n_for(Locale::En),
        crate::street::model::Editor::new(0),
        None,
        std::rc::Rc::new(NoAreas),
    );
    assert_eq!(shell(street).link("map.html"), "map.html?project=p2");
    crate::sync::hub::reset();
}

#[test]
fn a_page_opened_offline_learns_it_is_signed_in_when_the_network_returns_and_starts_the_sync_once() {
    use cityloom_util_ports_model::ports::{AccountCall, AccountError, AccountReply, Me, WorkAsk, WorkCall, WorkPage, WorkReply, test_ports_full};
    crate::sync::hub::reset();
    let t = test_ports_full();
    let vm = crate::shell::vm::ShellVm::new_with(
        crate::shell_ports_over(&t.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En)),
        t.ports.clone(),
        cityloom_util_text_model::word_testing::i18n_for(Locale::En),
        std::rc::Rc::new(crate::shell::Bare::default()),
        crate::shell::vm::Panels { details_word: "details-details", tabs: vec![], notes_default_open: true },
        false,
    );
    vm.session().start();
    t.account.answer(AccountReply::Me(Err(AccountError::Unavailable)));
    assert_eq!(vm.session().state(), crate::shell::session::Session::Unavailable);
    vm.network_back();
    assert_eq!(t.account.calls(), [AccountCall::Me], "the network is back: who is signed in is asked again");
    let ada = Me { id: "u".into(), display_name: "Ada".into(), store_on_server: Some(true), identities: vec![] };
    t.account.answer(AccountReply::Me(Ok(ada)));
    assert_eq!(vm.session().state(), crate::shell::session::Session::SignedIn { name: "Ada".into() });
    assert_eq!(t.work.calls(), [WorkCall::Pull(WorkAsk::first(0))], "one sync start");
    t.work.answer(WorkReply::Page(Ok(WorkPage { epoch: "e1".into(), rev: 0, more: false, records: vec![], user: None })));
    vm.network_back();
    assert_eq!(t.account.calls(), [], "a person who is known is not asked again");
    assert_eq!(t.work.calls(), [WorkCall::Pull(WorkAsk::first(0).with_epoch(Some("e1".into())))], "it syncs as any known page does");
}

/// A copy of a shared design (#221) is only ever looked at: the top bar says so, and the links keep it so, whether or
/// not the address says `view=1`.
#[test]
fn a_copy_of_a_shared_design_is_shown_read_only_whatever_its_address_says() {
    crate::sync::hub::reset();
    let (ports, page, storage) = cityloom_util_ports_model::ports::test_ports_with_page();
    let root: std::rc::Rc<dyn cityloom_util_ports_model::ports::Storage> = storage.clone();
    let copy = crate::project::copies::keep(&root, "tok", "Shared", "q", &[]).unwrap();
    *page.path.borrow_mut() = format!("/street.html?street=7&project={copy}");
    let target = std::rc::Rc::new(crate::shell::Bare::in_project(Some(copy.clone())));
    let vm = crate::shell::vm::ShellVm::new_with(
        crate::shell_ports_over(&ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En)),
        ports,
        cityloom_util_text_model::word_testing::i18n_for(Locale::En),
        target,
        crate::shell::vm::Panels { details_word: "details-details", tabs: vec![], notes_default_open: true },
        false,
    );
    assert!(vm.read_only());
    assert_eq!(vm.link("map.html"), format!("map.html?project={copy}&view=1"));
    assert_eq!(vm.link("cycling.html"), format!("cycling.html?project={copy}&view=1"));
    crate::sync::hub::reset();
}

/// A shell over the street page of a copy of a shared design (#221), what it says recorded.
fn shell_of_a_copy(
    locale: Locale,
) -> (
    std::rc::Rc<crate::shell::vm::ShellVm>,
    std::rc::Rc<cityloom_util_ports_model::ports::RecordingAnnouncer>,
    std::rc::Rc<cityloom_util_ports_model::ports::MemoryStorage>,
    String,
) {
    crate::sync::hub::reset();
    let (mut ports, page, storage) = cityloom_util_ports_model::ports::test_ports_with_page();
    let said = std::rc::Rc::new(cityloom_util_ports_model::ports::RecordingAnnouncer::default());
    ports.announcer = said.clone();
    let root: std::rc::Rc<dyn cityloom_util_ports_model::ports::Storage> = storage.clone();
    let copy = crate::project::copies::keep(&root, "tok", "Shared", "area=45.5,-73.5&name=Plateau", &[("cityloom-restrictions", "{}")]).unwrap();
    *page.path.borrow_mut() = format!("/street.html?street=7&project={copy}&view=1");
    let target = std::rc::Rc::new(crate::shell::Bare::in_project(Some(copy.clone())));
    let vm = crate::shell::vm::ShellVm::new_with(
        crate::shell_ports_over(&ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En)),
        ports,
        cityloom_util_text_model::word_testing::i18n_for(locale),
        target,
        crate::shell::vm::Panels { details_word: "details-details", tabs: vec![], notes_default_open: true },
        false,
    );
    (vm, said, storage, copy)
}

/// A copy of a shared design can be made one of the person's projects to edit (#223): it is said, and the same page of
/// the new project, opened to edit, is offered; the copy itself stays read-only.
#[test]
fn a_copy_of_a_shared_design_is_forked_to_a_project_of_ones_own_and_it_is_said() {
    let (vm, said, storage, copy) = shell_of_a_copy(Locale::En);
    assert!(vm.can_fork());
    assert_eq!(vm.forked(), None);
    vm.fork();
    let projects = crate::project::ProjectStore::new(storage.clone()).list();
    assert_eq!(projects.len(), 1, "one new project of the person's own");
    let id = projects[0].id.clone();
    assert_eq!(projects[0].name, "Shared");
    assert_eq!(said.take(), ["A copy of Shared is now one of your projects. Open it to make changes."]);
    assert_eq!(vm.forked(), Some(format!("street.html?street=7&project={id}")));
    assert!(!vm.can_fork(), "the copy is made: the page offers to open it");
    assert_eq!(vm.fork_error(), None);
    assert!(vm.read_only(), "this page still shows the shared design");
    assert!(crate::project::copies::is_copy(&*storage, &copy));
    crate::sync::hub::reset();
}

#[test]
fn a_fork_is_said_in_french() {
    let (vm, said, _, _) = shell_of_a_copy(Locale::FrCa);
    vm.fork();
    assert_eq!(said.take(), ["Une copie de Shared fait maintenant partie de vos projets. Ouvrez-la pour la modifier."]);
    crate::sync::hub::reset();
}

/// A photo store that keeps back the answer to `get_many`, as IndexedDB answers later, or never.
#[derive(Default)]
struct HeldPhotos {
    kept: cityloom_util_ports_model::ports::MemoryPhotos,
    held: std::cell::RefCell<Vec<Box<dyn FnOnce()>>>,
}

impl cityloom_util_ports_model::ports::PhotoStore for HeldPhotos {
    fn put(&self, key: &str, photo: cityloom_util_ports_model::ports::Photo, done: Box<dyn FnOnce(Result<(), cityloom_util_ports_model::ports::PhotoError>)>) {
        self.kept.put(key, photo, done);
    }
    fn get(&self, key: &str, done: Box<dyn FnOnce(Option<cityloom_util_ports_model::ports::Photo>)>) {
        self.kept.get(key, done);
    }
    fn get_many(&self, _: Vec<String>, done: Box<dyn FnOnce(Vec<(String, cityloom_util_ports_model::ports::Photo)>)>) {
        self.held.borrow_mut().push(Box::new(move || done(Vec::new())));
    }
    fn remove(&self, key: &str, done: Box<dyn FnOnce(bool)>) {
        self.kept.remove(key, done);
    }
    fn keys(&self, prefix: &str, done: Box<dyn FnOnce(Vec<String>)>) {
        self.kept.keys(prefix, done);
    }
}

/// A shell over a copy whose presentation names one photo, forked, its photo not yet copied.
fn forking_a_pictured_copy(
    locale: Locale,
) -> (
    std::rc::Rc<crate::shell::vm::ShellVm>,
    std::rc::Rc<cityloom_util_ports_model::ports::RecordingAnnouncer>,
    std::rc::Rc<cityloom_util_ports_model::ports::MemoryStorage>,
    std::rc::Rc<HeldPhotos>,
) {
    crate::sync::hub::reset();
    let (mut ports, page, storage) = cityloom_util_ports_model::ports::test_ports_with_page();
    let said = std::rc::Rc::new(cityloom_util_ports_model::ports::RecordingAnnouncer::default());
    let photos = std::rc::Rc::new(HeldPhotos::default());
    ports.announcer = said.clone();
    ports.photos = photos.clone();
    let root: std::rc::Rc<dyn cityloom_util_ports_model::ports::Storage> = storage.clone();
    let presentation = r#"{"version":1,"title":"Rachel","steps":[{"place":"w1","photos":["p-1"]}]}"#;
    let copy = crate::project::copies::keep(&root, "tok", "Shared", "area=45.5,-73.5&name=Plateau", &[("cityloom-presentation", presentation)]).unwrap();
    *page.path.borrow_mut() = format!("/street.html?street=7&project={copy}&view=1");
    let target = std::rc::Rc::new(crate::shell::Bare::in_project(Some(copy)));
    let shell = crate::shell_ports_over(&ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En));
    let vm = crate::shell::vm::ShellVm::new_with(
        shell,
        ports,
        cityloom_util_text_model::word_testing::i18n_for(locale),
        target,
        crate::shell::vm::Panels { details_word: "details-details", tabs: vec![], notes_default_open: true },
        false,
    );
    vm.fork();
    (vm, said, storage, photos)
}

#[test]
fn the_fork_button_waits_while_the_photos_are_copied_and_stays_in_the_tab_order() {
    let (vm, _, _, _) = shell_of_a_copy(Locale::En);
    assert!(!fork_html(vm).contains("aria-disabled"));
    let (vm, _, _, _) = forking_a_pictured_copy(Locale::En);
    assert!(vm.forked().is_none(), "the store has not answered");
    let html = fork_html(vm);
    let button = cityloom_util_text_model::word_testing::button_tag(&html, "fork-btn");
    assert!(button.contains(r#"aria-disabled="true""#) && !button.contains(" disabled"), "{button}");
    crate::sync::hub::reset();
}

/// The copy was changed, or deleted, while its photos were copied: said as such, and a deleted one is not offered.
#[test]
fn a_copy_changed_or_deleted_while_its_photos_were_copied_is_said_as_such() {
    for (locale, left) in [
        (Locale::En, "1 photo of the shared design was not copied: your copy was changed or deleted while the photos were being copied."),
        (Locale::FrCa, "1 photo de l’aménagement partagé n’a pas été copiée\u{a0}: votre copie a été modifiée ou supprimée pendant la copie des photos."),
    ] {
        for deleted in [false, true] {
            let (vm, said, storage, photos) = forking_a_pictured_copy(locale);
            let store = crate::project::ProjectStore::new(storage.clone());
            let new = store.list()[0].id.clone();
            if deleted {
                store.delete(&new, &crate::PresentationDocument);
            } else {
                use cityloom_util_ports_model::ports::Storage as _;
                assert!(storage.remember(&format!("cityloom-presentation@{new}"), r#"{"version":1,"title":"Mine","steps":[]}"#));
            }
            for answer in photos.held.take() {
                answer();
            }
            let said = said.take().join(" ");
            assert!(said.ends_with(left), "{said}");
            assert_eq!(vm.forked().is_none(), deleted);
            let html = fork_html(vm.clone());
            assert_eq!(html.contains(r#"id="fork-open""#), !deleted, "{html}");
            if deleted {
                assert_eq!(said, left, "a copy that is gone is not said to be among the projects");
                assert_eq!(vm.fork_error().as_deref(), Some(left));
                assert!(html.contains(left) && !cityloom_util_text_model::word_testing::button_tag(&html, "fork-btn").contains("aria-disabled"), "{html}");
            } else {
                assert!(vm.fork_note().ends_with(left), "{}", vm.fork_note());
            }
            crate::sync::hub::reset();
        }
    }
}

/// Only a copy of a shared design is forked: a project of the person's own opened with `view=1` is theirs already.
#[test]
fn a_project_of_ones_own_shown_read_only_offers_no_fork() {
    crate::sync::hub::reset();
    let (ports, page, storage) = cityloom_util_ports_model::ports::test_ports_with_page();
    let own = crate::project::ProjectStore::new(storage.clone()).create("Mine").unwrap();
    *page.path.borrow_mut() = format!("/map.html?project={}&view=1", own.id);
    let target = std::rc::Rc::new(crate::shell::Bare::in_project(Some(own.id.clone())));
    let vm = crate::shell::vm::ShellVm::new_with(
        crate::shell_ports_over(&ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En)),
        ports,
        cityloom_util_text_model::word_testing::i18n_for(Locale::En),
        target,
        crate::shell::vm::Panels { details_word: "details-details", tabs: vec![], notes_default_open: true },
        false,
    );
    assert!(vm.read_only() && !vm.can_fork());
    vm.fork();
    assert_eq!(crate::project::ProjectStore::new(storage.clone()).list().len(), 1, "nothing made");
    crate::sync::hub::reset();
}

/// A fork the browser cannot keep, or of a copy gone meanwhile (another tab opened ten other links), is said, shown
/// beside the button, and leaves no project; the button stays to try again.
#[test]
fn a_fork_that_fails_is_said_and_leaves_nothing() {
    use cityloom_util_ports_model::ports::Storage;
    let (vm, said, storage, _) = shell_of_a_copy(Locale::En);
    storage.refuse("cityloom-restrictions@p1");
    vm.fork();
    let full = "No copy was made: this browser could not keep it. Free some space and try again.";
    assert_eq!(said.take(), [full]);
    assert_eq!(vm.fork_error().as_deref(), Some(full));
    assert!(vm.can_fork() && vm.forked().is_none());
    assert!(crate::project::ProjectStore::new(storage.clone()).list().is_empty());

    storage.refuse_nothing();
    storage.remember(crate::project::copies::COPIES_KEY, "");
    vm.fork();
    let gone = "No copy was made: this shared design is no longer kept on this device. Open its link again.";
    assert_eq!(said.take(), [gone]);
    assert_eq!(vm.fork_error().as_deref(), Some(gone));
    crate::sync::hub::reset();
}

/// A list of projects a newer CityLoom wrote cannot take the fork: freeing space would not help, reloading the page
/// (and so this CityLoom) would.
#[test]
fn a_fork_refused_by_a_newer_list_of_projects_says_to_reload() {
    use cityloom_util_ports_model::ports::Storage;
    for (locale, words) in [
        (Locale::En, "No copy was made: your projects were last changed by a newer CityLoom. Reload the page and try again."),
        (
            Locale::FrCa,
            "Aucune copie n’a été faite\u{a0}: vos projets ont été modifiés en dernier par une version plus récente de CityLoom. Rechargez la page et réessayez.",
        ),
    ] {
        let (vm, said, storage, _) = shell_of_a_copy(locale);
        storage.remember(crate::project::store::PROJECTS_KEY, "{\"version\":99,\"projects\":[]}");
        vm.fork();
        assert_eq!(said.take(), [words]);
        assert_eq!(vm.fork_error().as_deref(), Some(words));
        assert!(vm.can_fork(), "the button stays");
        crate::sync::hub::reset();
    }
}

fn fork_html(vm: std::rc::Rc<crate::shell::vm::ShellVm>) -> String {
    cityloom_util_view::testing::html(move || {
        use leptos::prelude::IntoAny;
        leptos::view! { <crate::shell::view::ForkAction vm=vm/> }.into_any()
    })
}

/// A copy's pages say, in a notice of their own (the top bar has no room for it), that the design was shared and how to
/// change it, and hold the fork there; not a live region: what it does is announced when it is done.
#[test]
fn a_copy_s_pages_hold_the_fork_in_a_notice_of_its_own() {
    let notice = |locale: Locale| {
        let (vm, _, _, _) = shell_of_a_copy(locale);
        let html = cityloom_util_view::testing::html(move || {
            use leptos::prelude::IntoAny;
            leptos::view! { <crate::shell::view::ForkNotice vm=vm/> }.into_any()
        });
        crate::sync::hub::reset();
        html
    };
    let en = notice(Locale::En);
    assert!(en.contains(r#"class="shell-notice fork-notice""#), "{en}");
    assert!(en.contains("This design was shared with you. To change it, make a copy of your own."), "{en}");
    assert!(en.contains(r#"id="fork-btn""#), "{en}");
    assert!(!en.contains("role="), "no live region: {en}");
    let fr = notice(Locale::FrCa);
    assert!(fr.contains("Cet aménagement a été partagé avec vous. Pour le modifier, faites-en une copie à vous."), "{fr}");

    // once forked, the notice says so where it can be seen, not only to a screen reader
    let (vm, _, _, _) = shell_of_a_copy(Locale::En);
    vm.fork();
    let forked = cityloom_util_view::testing::html(move || {
        use leptos::prelude::IntoAny;
        leptos::view! { <crate::shell::view::ForkNotice vm=vm/> }.into_any()
    });
    crate::sync::hub::reset();
    assert!(forked.contains("A copy of Shared is now one of your projects. Open it to make changes."), "{forked}");
    assert!(!forked.contains("To change it, make a copy of your own."), "{forked}");
}

/// The notice of a copy offers the fork as a button (keyboard reachable, described by what it does); once forked, a
/// link to the new project in its place; a failure is shown beside the button.
#[test]
fn the_fork_is_a_described_button_then_a_link_to_the_new_project() {
    let (vm, _, storage, _) = shell_of_a_copy(Locale::En);
    let before = fork_html(vm.clone());
    assert!(before.contains(r#"<button type="button" id="fork-btn""#), "{before}");
    assert!(before.contains(r#"aria-describedby="fork-hint""#), "{before}");
    assert!(before.contains(">Edit a copy<"), "{before}");
    assert!(before.contains("Adds a copy of this design to your projects, where you can change it."), "{before}");
    assert!(!before.contains("fork-open"), "{before}");
    assert!(!before.contains(r#"id="fork-error""#), "no failure shown: {before}");
    vm.fork();
    let id = crate::project::ProjectStore::new(storage.clone()).list()[0].id.clone();
    let after = fork_html(vm.clone());
    assert!(!after.contains("fork-btn"), "{after}");
    assert!(after.contains(&format!(r#"href="street.html?street=7&amp;project={id}""#)), "{after}");
    assert!(after.contains(r#"id="fork-open""#) && after.contains(">Open your copy<"), "{after}");
    crate::sync::hub::reset();

    let (vm, _, storage, _) = shell_of_a_copy(Locale::FrCa);
    storage.refuse("cityloom-restrictions@p1");
    vm.fork();
    let failed = fork_html(vm);
    assert!(failed.contains(">Modifier une copie<"), "{failed}");
    assert!(failed.contains(r#"id="fork-error""#), "{failed}");
    assert!(failed.contains(r#"aria-describedby="fork-hint fork-error""#), "the button holds why it failed: {failed}");
    assert!(failed.contains("Aucune copie n’a été faite\u{a0}: ce navigateur n’a pas pu la conserver."), "{failed}");
    crate::sync::hub::reset();
}

/// A page whose address opens its project read-only (`view=1`): the shell's links to the project's pages keep it, and
/// its top bar says so in the page's language.
#[test]
fn a_page_shown_read_only_says_so_and_its_links_keep_it_read_only() {
    let shell = |path: &str| {
        crate::sync::hub::reset();
        let (ports, page, _) = cityloom_util_ports_model::ports::test_ports_with_page();
        *page.path.borrow_mut() = path.to_string();
        let target = std::rc::Rc::new(crate::shell::Bare::in_project(Some("p1".into())));
        crate::shell::vm::ShellVm::new_with(
            crate::shell_ports_over(&ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En)),
            ports,
            cityloom_util_text_model::word_testing::i18n_for(Locale::En),
            target,
            crate::shell::vm::Panels { details_word: "details-details", tabs: vec![], notes_default_open: true },
            false,
        )
    };
    let vm = shell("/map.html?project=p1&view=1");
    assert!(vm.read_only());
    assert_eq!(vm.link("street.html?street=7"), "street.html?street=7&project=p1&view=1");
    assert_eq!(vm.link("index.html"), "index.html", "the list of projects is no page of the project");
    let vm = shell("/map.html?project=p1");
    assert!(!vm.read_only());
    assert_eq!(vm.link("street.html?street=7"), "street.html?street=7&project=p1");
    crate::sync::hub::reset();

    let tag = |locale: Locale| {
        let i18n = cityloom_util_text_model::word_testing::i18n_for(locale);
        cityloom_util_view::testing::html(move || {
            use leptos::prelude::IntoAny;
            leptos::view! { <crate::shell::view::ReadOnlyTag i18n=i18n/> }.into_any()
        })
    };
    let en = tag(Locale::En);
    assert!(en.contains(r#"id="read-only-tag""#), "{en}");
    assert!(en.contains(">Read-only<"), "{en}");
    assert!(en.contains("This design is open read-only: you can look at it, but not change it."), "{en}");
    let fr = tag(Locale::FrCa);
    assert!(fr.contains(">Lecture seule<"), "{fr}");
    assert!(fr.contains("Cet aménagement est ouvert en lecture seule\u{a0}: vous pouvez le consulter, mais pas le modifier."), "{fr}");
}

/// A street shown read-only, opened where the other drive side's region is kept: the shell gives the street that region
/// on load, which is not taken and says nothing. Choosing a region there is refused like any edit: it is said, the
/// street keeps its own, the menu shows that one, and neither the region kept nor "region chosen" is said or written.
#[test]
fn a_page_shown_read_only_takes_no_region_says_nothing_on_load_and_refuses_a_choice() {
    use cityloom_util_ports_model::keys::REGION_KEY;
    use cityloom_util_ports_model::ports::{RecordingAnnouncer, Storage};
    use std::rc::Rc;
    crate::sync::hub::reset();
    let (mut ports, page, storage) = cityloom_util_ports_model::ports::test_ports_with_page();
    let said = Rc::new(RecordingAnnouncer::default());
    ports.announcer = said.clone();
    *page.path.borrow_mut() = "/street.html?street=7&project=p1&view=1".into();
    storage.remember(REGION_KEY, "united-kingdom");
    let view: Rc<dyn Storage> = Rc::new(cityloom_util_ports_model::scoped::ScopedStorage::new(storage.clone(), "p1").only_to_read());
    let street = crate::street::vm::StreetVm::new(
        cityloom_util_ports_model::ports::Ports { storage: view, ..ports.clone() },
        cityloom_util_text_model::word_testing::i18n_for(Locale::En),
        crate::street::model::Editor::new(0),
        None,
        std::rc::Rc::new(NoAreas),
    );
    let before = street.read(|e| e.snapshot());
    let shell = crate::shell::vm::ShellVm::new_with(
        crate::shell_ports_over(&ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En)),
        ports,
        cityloom_util_text_model::word_testing::i18n_for(Locale::En),
        street.clone(),
        crate::shell::vm::Panels { details_word: "details-details", tabs: vec![], notes_default_open: true },
        false,
    );
    assert!(shell.read_only() && shell.region_locked());
    assert!(said.take().is_empty(), "nothing said on load");
    assert_eq!(street.read(|e| e.snapshot()), before, "the design keeps its drive side");
    let own = shell.region();
    assert_ne!(own, "united-kingdom", "the menu shows the street's region");
    shell.choose_region("japan");
    assert_eq!(said.take(), ["This design is open read-only: nothing can be changed."]);
    assert_eq!((shell.region(), street.read(|e| e.snapshot())), (own, before));
    assert_eq!(storage.recall(REGION_KEY).as_deref(), Some("united-kingdom"), "the region kept is not changed");
    crate::sync::hub::reset();
}

/// A map shown read-only: its region is only how the city is shown (the person's preference, not the design), so it
/// is chosen, kept and said as on any page.
#[test]
fn a_map_shown_read_only_still_takes_a_region_keeps_it_and_says_it() {
    use cityloom_util_ports_model::keys::REGION_KEY;
    use cityloom_util_ports_model::ports::{RecordingAnnouncer, Storage};
    use std::rc::Rc;
    crate::sync::hub::reset();
    let (mut ports, page, storage) = cityloom_util_ports_model::ports::test_ports_with_page();
    let said = Rc::new(RecordingAnnouncer::default());
    ports.announcer = said.clone();
    *page.path.borrow_mut() = "/map.html?project=p1&view=1".into();
    let target = Rc::new(crate::shell::Bare::in_project(Some("p1".into())));
    let shell = crate::shell::vm::ShellVm::new_with(
        crate::shell_ports_over(&ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En)),
        ports,
        cityloom_util_text_model::word_testing::i18n_for(Locale::En),
        target,
        crate::shell::vm::Panels { details_word: "details-details", tabs: vec![], notes_default_open: true },
        false,
    );
    assert!(shell.read_only() && !shell.region_locked());
    shell.choose_region("japan");
    assert_eq!(shell.region(), "japan");
    assert_eq!(storage.recall(REGION_KEY).as_deref(), Some("japan"));
    let words = said.take();
    assert!(words.len() == 1 && words[0].contains("Japan"), "{words:?}");
    crate::sync::hub::reset();
}

mod edits_cleared {
    use std::rc::Rc;

    use crate::shell::vm::ShellVm;
    use crate::shell::{Bare, view::EditsClearedNotice};
    use cityloom_util_ports_model::ports::{MemoryStorage, RecordingAnnouncer, Storage, test_ports_with_page};
    use cityloom_util_text_model::i18n::{Args, Locale};

    const MESSAGE: &str = "The map was rebuilt with one street per block, so your earlier street and junction edits were cleared.";

    fn edits_document(import: Option<u32>) -> String {
        let record = match import {
            Some(n) => serde_json::json!({"ways": [1], "import": n}),
            None => serde_json::json!({"ways": [1]}),
        };
        serde_json::json!({"version": crate::city::edits::IMPORT_STAMP_VERSION, "streets": {"w1~n1~n2": record}, "junctions": {}}).to_string()
    }

    fn open(storage: &Rc<MemoryStorage>, project: Option<&str>) -> (Rc<ShellVm>, Rc<RecordingAnnouncer>) {
        let (mut ports, _, _) = test_ports_with_page();
        let said = Rc::new(RecordingAnnouncer::default());
        ports.announcer = said.clone();
        ports.storage = storage.clone();
        crate::sync::hub::reset();
        let target = Rc::new(Bare::in_project(project.map(String::from)));
        (
            ShellVm::new_with(
                crate::shell_ports_over(&ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En)),
                ports,
                cityloom_util_text_model::word_testing::i18n_for(Locale::En),
                target,
                crate::shell::vm::Panels { details_word: "details-details", tabs: vec![], notes_default_open: true },
                false,
            ),
            said,
        )
    }

    fn storage_with(key: &str, doc: &str) -> Rc<MemoryStorage> {
        let (_, _, storage) = test_ports_with_page();
        storage.remember(key, doc);
        storage
    }

    fn streets_in(storage: &MemoryStorage, key: &str) -> usize {
        let v: serde_json::Value = serde_json::from_str(&storage.recall(key).unwrap()).unwrap();
        v["streets"].as_object().unwrap().len()
    }

    #[test]
    fn a_page_of_a_project_with_stale_edits_clears_them_and_says_so_once() {
        let storage = storage_with("cityloom-edits@p1", &edits_document(None));
        let (vm, said) = open(&storage, Some("p1"));
        assert!(vm.edits_cleared());
        assert_eq!(said.take(), vec![MESSAGE.to_string()]);
        assert_eq!(streets_in(&storage, "cityloom-edits@p1"), 0);
        let (again, said) = open(&storage, Some("p1"));
        assert!(!again.edits_cleared());
        assert!(said.take().is_empty());
    }

    #[test]
    fn a_project_without_stale_edits_shows_nothing() {
        let storage = storage_with("cityloom-edits@p1", &edits_document(Some(crate::city::edits::STALE_BEFORE_IMPORT)));
        let (vm, said) = open(&storage, Some("p1"));
        assert!(!vm.edits_cleared());
        assert!(said.take().is_empty());
        assert_eq!(streets_in(&storage, "cityloom-edits@p1"), 1);
    }

    /// A design opened read-only (`view=1`) is not changed, so its stale edits wait, never applied nor sent, until the
    /// project is next opened to edit, which clears them and says so.
    #[test]
    fn a_page_shown_read_only_discards_nothing_and_the_next_page_to_edit_does() {
        let storage = storage_with("cityloom-edits@p1", &edits_document(None));
        let (mut ports, page, _) = test_ports_with_page();
        let said = Rc::new(RecordingAnnouncer::default());
        ports.announcer = said.clone();
        ports.storage = storage.clone();
        *page.path.borrow_mut() = "/map.html?project=p1&view=1".into();
        crate::sync::hub::reset();
        let target = Rc::new(Bare::in_project(Some("p1".into())));
        let vm = ShellVm::new_with(
            crate::shell_ports_over(&ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En)),
            ports,
            cityloom_util_text_model::word_testing::i18n_for(Locale::En),
            target,
            crate::shell::vm::Panels { details_word: "details-details", tabs: vec![], notes_default_open: true },
            false,
        );
        assert!(vm.read_only());
        assert!(!vm.edits_cleared());
        assert!(said.take().is_empty());
        assert_eq!(streets_in(&storage, "cityloom-edits@p1"), 1, "the read-only page keeps the document as it is");
        let (vm, said) = open(&storage, Some("p1"));
        assert!(vm.edits_cleared());
        assert_eq!(said.take(), vec![MESSAGE.to_string()]);
        assert_eq!(streets_in(&storage, "cityloom-edits@p1"), 0);
    }

    #[test]
    fn a_page_in_no_project_discards_nothing() {
        let storage = storage_with("cityloom-edits", &edits_document(None));
        let (vm, _) = open(&storage, None);
        assert!(!vm.edits_cleared());
        assert_eq!(streets_in(&storage, "cityloom-edits"), 1);
    }

    #[test]
    fn dismissing_hides_the_notice() {
        let storage = storage_with("cityloom-edits@p1", &edits_document(None));
        let (vm, _) = open(&storage, Some("p1"));
        vm.dismiss_edits_cleared();
        assert!(!vm.edits_cleared());
    }

    #[test]
    fn the_notice_is_a_status_with_the_message_and_a_dismiss_button_in_both_languages() {
        use cityloom_util_view::testing::html;
        use leptos::prelude::*;
        for (locale, button) in [(Locale::En, "Dismiss"), (Locale::FrCa, "Fermer")] {
            let storage = storage_with("cityloom-edits@p1", &edits_document(None));
            let (mut ports, _, _) = test_ports_with_page();
            ports.storage = storage;
            crate::sync::hub::reset();
            let i18n = cityloom_util_text_model::word_testing::i18n_for(locale);
            let vm = ShellVm::new_with(
                crate::shell_ports_over(&ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En)),
                ports,
                i18n.clone(),
                Rc::new(Bare::in_project(Some("p1".into()))),
                crate::shell::vm::Panels { details_word: "details-details", tabs: vec![], notes_default_open: true },
                false,
            );
            let out = html({
                let vm = vm.clone();
                move || view! { <EditsClearedNotice vm=vm/> }.into_any()
            });
            let message = i18n.tr_now("shell-edits-cleared", &Args::new());
            assert!(out.contains(r#"role="status""#) && out.contains(r#"class="shell-notice""#), "{locale:?}: {out}");
            assert!(out.contains(&message) && out.contains(&format!(">{button}<")), "{locale:?}: {out}");
            assert!(out.contains(r#"type="button""#), "{out}");
            if locale == Locale::En {
                assert_eq!(message, MESSAGE);
            }
            vm.dismiss_edits_cleared();
            assert!(
                !html({
                    let vm = vm.clone();
                    move || view! { <EditsClearedNotice vm=vm/> }.into_any()
                })
                .contains("shell-notice")
            );
        }
    }
}

/// A photo the copy could not give the new project is said with the fork (CLM-125).
#[test]
fn a_fork_says_how_many_photos_it_did_not_receive() {
    let (vm, said, storage, copy) = shell_of_a_copy(Locale::En);
    let doc = r#"{"version":1,"title":"T","steps":[{"place":"w1","photos":["p-gone"]}]}"#;
    cityloom_util_ports_model::ports::Storage::remember(&*storage, &format!("cityloom-presentation@{copy}"), doc);
    vm.fork();
    let words = "1 photo of the shared design is not in your copy: the link did not carry it, or this browser could not keep it.";
    assert!(said.take().join(" ").contains(words));
    assert!(vm.fork_note().contains(words), "{}", vm.fork_note());
    crate::sync::hub::reset();
}
