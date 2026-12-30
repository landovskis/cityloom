//! The home page with what is put over the project slice: the share links of a later slice, and `lib.rs`.

use std::rc::Rc;

use crate::project::vm::ProjectsVm;
use cityloom_util_ports_model::ports::test_ports_full;
use cityloom_util_text_model::i18n::Locale;

/// Makes the project `name` in Montréal, the first of the places offered before anything is typed.
fn create(vm: &ProjectsVm, name: &str) -> bool {
    vm.pick_place("0");
    vm.create(name)
}

fn names(vm: &ProjectsVm) -> Vec<String> {
    vm.rows().into_iter().map(|r| r.name).collect()
}

fn id_of(vm: &ProjectsVm, name: &str) -> String {
    vm.rows().into_iter().find(|r| r.name == name).unwrap().id
}

/// A link this device's clock says has expired may still work on the server (the clock may be wrong): it is sent
/// to the server before the project goes all the same, though the question does not count it.
#[test]
fn a_link_expired_by_this_device_s_clock_is_still_sent_before_the_project_goes() {
    let t = test_ports_full();
    t.storage.set_now(1_800_000_000_000); // 2027-01-15T08:00:00Z
    let links = Rc::new(crate::share::links::ProjectShares::new(t.ports.clone()));
    let vm = ProjectsVm::new_with(t.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), links, crate::presentation_document());
    create(&vm, "Plateau");
    let id = id_of(&vm, "Plateau");
    let store = crate::share::store::ShareStore::new(Rc::new(cityloom_util_ports_model::scoped::ScopedStorage::new(t.ports.storage.clone(), &id)));
    store.add(crate::share::store::Made {
        token: "late".into(),
        created_at: "2026-10-17T08:00:00.000Z".into(),
        expires_at: "2027-01-15T07:00:00.000Z".into(),
        presentation: false,
    });
    vm.ask_delete(&id);
    assert_eq!(vm.delete_question().as_deref(), Some("Delete Plateau and everything in it? This cannot be undone."), "none still works by this clock");
    assert!(!vm.confirm_delete());
    assert_eq!(t.share.calls(), [cityloom_util_ports_model::ports::ShareCall::Delete("late".into())], "sent all the same");
    assert_eq!(names(&vm), ["Plateau"]);
    assert!(t.share.answer(cityloom_util_ports_model::ports::ShareReply::Deleted(Ok(()))));
    assert_eq!(names(&vm), Vec::<String>::new());
}

#[test]
fn the_project_slice_uses_no_other_slice_s_page_the_home_page_is_put_together_in_lib_rs() {
    let sources = [
        ("mod.rs", include_str!("../../../../projects/cityloom_project/src/project/mod.rs")),
        ("vm.rs", include_str!("../../../../projects/cityloom_project/src/project/vm.rs")),
        ("view.rs", include_str!("../../../../projects/cityloom_project/src/project/view.rs")),
        ("text.rs", include_str!("../../../../projects/cityloom_project/src/project/text.rs")),
        ("context.rs", include_str!("../../../../projects/cityloom_project/src/project/context.rs")),
        ("store.rs", include_str!("../../../../projects/cityloom_project/src/project/store.rs")),
        ("migrate.rs", include_str!("../../../../projects/cityloom_project/src/project/migrate.rs")),
        ("model.rs", include_str!("../../../../projects/cityloom_project/src/project/model.rs")),
    ];
    for (file, src) in sources {
        for slice in ["map", "street", "junction", "shell", "account", "archive"] {
            assert!(!src.contains(&format!("crate::{slice}::")), "project/{file} uses the {slice} slice");
        }
    }
    let lib = include_str!("../lib.rs");
    assert!(lib.contains("project::mount_list("), "lib.rs puts the home page together");
    assert!(lib.contains("map::mount_about("), "lib.rs puts the About page together");
}
