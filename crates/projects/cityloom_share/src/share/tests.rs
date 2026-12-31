use std::rc::Rc;

use serde_json::{Value, json};

use super::model::{self, ShareError, compose, parse_and_validate};
use super::vm::{Account, Context, Focus, OpenVm, Opening, ShareVm};
use crate::city::edits::EDITS_KEY;
const PRESENTATION_KEY: &str = "cityloom-presentation";
use crate::restriction::store::RESTRICTIONS_KEY;
use cityloom_util_place_model::area::default_area;
use cityloom_util_ports_model::ports::{
    FAKE_ORIGIN, MemoryStorage, Photo, PhotoError, PhotoStore, ShareCall, ShareFailure, ShareMade, ShareReply, Storage, TestPorts, test_ports_full,
};
use cityloom_util_text_model::i18n::Locale;
use cityloom_util_text_model::word_testing::{en, fr};

const TOKEN: &str = "AbCdEfGhIjKlMnOpQrStUvWxYz0123456789-_abcde";

fn ring() -> Value {
    json!([[-73.6, 45.52], [-73.59, 45.52], [-73.59, 45.53], [-73.6, 45.52]])
}

fn edits() -> Value {
    // Stamped by a current importer (`city::edits::STALE_BEFORE_IMPORT`): an unstamped record is stale, never applied.
    let import = crate::city::edits::STALE_BEFORE_IMPORT;
    json!({"version": 5, "streets": {"w1~n2~n3": {"ways": [1], "import": import, "street": {"name": "Rue Rachel", "row_mm": 20000}, "future": [1]}}, "junctions": {}})
}

fn rules() -> Value {
    json!({"version": 1, "restrictions": {"r-1": {"name": "Car-free", "rule": {"kind": "car_free"}, "ring": ring()}}})
}

/// A project's storage holding a street edit and an area rule.
fn project_storage() -> (Rc<MemoryStorage>, Rc<dyn Storage>) {
    let memory = Rc::new(MemoryStorage::default());
    memory.remember(EDITS_KEY, &edits().to_string());
    memory.remember(RESTRICTIONS_KEY, &rules().to_string());
    memory.set_now(1_800_000_000_000);
    (memory.clone(), memory)
}

fn share_text() -> String {
    let (_, storage) = project_storage();
    compose(&storage, "Plateau", &default_area().to_query(), "0.97.0", "2027-01-15T08:00:00.000Z", &[], &crate::project::model::FakeDocument).unwrap().text
}

fn with(change: &dyn Fn(&mut Value)) -> String {
    let mut v: Value = serde_json::from_str(&share_text()).unwrap();
    change(&mut v);
    v.to_string()
}

// ---- the format ----

#[test]
fn a_share_holds_the_project_as_it_is_and_reads_back_whole() {
    let text = share_text();
    let v: Value = serde_json::from_str(&text).unwrap();
    let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort();
    assert_eq!(keys, ["app_version", "created_at", "edits", "format_version", "kind", "project", "restrictions"], "no milestones, nothing of the account");
    assert_eq!((v["kind"].as_str(), v["format_version"].as_u64()), (Some("cityloom-share"), Some(1)));
    assert_eq!(v["edits"], edits(), "the store's own document, a newer build's field too");
    assert_eq!(v["restrictions"], rules(), "the area rules");
    let shared = parse_and_validate(&text, &crate::project::model::FakeDocument).unwrap();
    assert_eq!((shared.name.as_str(), shared.area.clone(), shared.streets, shared.junctions, shared.rules), ("Plateau", default_area().to_query(), 1, 0, 1));
    let docs = shared.documents(&crate::project::model::FakeDocument);
    assert_eq!(docs.iter().map(|(k, _)| *k).collect::<Vec<_>>(), [EDITS_KEY, RESTRICTIONS_KEY]);
    assert_eq!(serde_json::from_str::<Value>(&docs[0].1).unwrap(), edits());
}

#[test]
fn claims_ride_a_share_link_untouched() {
    let import = crate::city::edits::STALE_BEFORE_IMPORT;
    let claims = json!({"chosen": [{"key": {"kind": "walking"}, "note": "Twice as wide"}]});
    let version = crate::city::edits::CLAIMS_VERSION;
    let doc = json!({"version": version, "streets": {"w1~n2~n3": {"ways": [1], "import": import, "street": {}, "claims": claims}}, "junctions": {}});
    let memory = Rc::new(MemoryStorage::default());
    memory.remember(EDITS_KEY, &doc.to_string());
    let storage: Rc<dyn Storage> = memory;
    let text =
        compose(&storage, "Plateau", &default_area().to_query(), "0.97.0", "2027-01-15T08:00:00.000Z", &[], &crate::project::model::FakeDocument).unwrap().text;
    let shared = parse_and_validate(&text, &crate::project::model::FakeDocument).unwrap();
    let kept: Value = serde_json::from_str(&shared.documents(&crate::project::model::FakeDocument)[0].1).unwrap();
    assert_eq!(kept["streets"]["w1~n2~n3"]["claims"], claims, "the copy shows the claims chosen");
    assert_eq!(kept["version"], json!(crate::city::edits::CLAIMS_VERSION));
}

#[test]
fn every_document_a_share_holds_is_one_a_fork_of_its_copy_takes() {
    // A document the share format gains and `project::copies::forked_keys` lacks would be shown read-only, then
    // quietly left out of the project "Edit a copy" makes (#223).
    let shared = parse_and_validate(&share_text(), &crate::project::model::FakeDocument).unwrap();
    for (key, _) in shared.documents(&crate::project::model::FakeDocument) {
        assert!(crate::project::copies::forked_keys(&crate::project::model::FakeDocument).contains(&key), "{key} is shared but a fork leaves it out");
    }
}

#[test]
fn a_project_with_no_work_shares_its_area_alone_and_unknown_fields_are_ignored() {
    let empty: Rc<dyn Storage> = Rc::new(MemoryStorage::default());
    let text = compose(&empty, "Empty", &default_area().to_query(), "0.97.0", "x", &[], &crate::project::model::FakeDocument).unwrap().text;
    let v: Value = serde_json::from_str(&text).unwrap();
    assert!(v.get("edits").is_none() && v.get("restrictions").is_none());
    assert!(parse_and_validate(&text, &crate::project::model::FakeDocument).unwrap().documents(&crate::project::model::FakeDocument).is_empty());
    assert!(parse_and_validate(&with(&|v| v["notes"] = json!({"later": true})), &crate::project::model::FakeDocument).is_ok());
}

#[test]
fn what_is_not_a_whole_share_is_refused_as_damaged_or_newer() {
    let cases: Vec<(&str, String, ShareError)> = vec![
        ("not JSON", "{".into(), ShareError::Damaged),
        ("not an object", "[1]".into(), ShareError::Damaged),
        ("another kind", with(&|v| v["kind"] = json!("cityloom-design")), ShareError::Damaged),
        ("no version", with(&|v| drop(v.as_object_mut().unwrap().remove("format_version"))), ShareError::Damaged),
        ("version 0", with(&|v| v["format_version"] = json!(0)), ShareError::Damaged),
        ("a newer format", with(&|v| v["format_version"] = json!(2)), ShareError::Newer),
        ("newer edits", with(&|v| v["edits"]["version"] = json!(99)), ShareError::Newer),
        ("newer rules", with(&|v| v["restrictions"]["version"] = json!(2)), ShareError::Newer),
        ("no project", with(&|v| drop(v.as_object_mut().unwrap().remove("project"))), ShareError::Damaged),
        ("no name", with(&|v| v["project"]["name"] = json!("  ")), ShareError::Damaged),
        ("an area that is no area", with(&|v| v["project"]["area"] = json!("nowhere")), ShareError::Damaged),
        ("edits that are not a document", with(&|v| v["edits"] = json!("x")), ShareError::Damaged),
        ("a rule that is not an object", with(&|v| v["restrictions"]["restrictions"] = json!({"r1": 1})), ShareError::Damaged),
        ("a header field of the wrong type", with(&|v| v["app_version"] = json!(7)), ShareError::Damaged),
        ("over a megabyte", format!("{{\"pad\":\"{}\"}}", " ".repeat(model::MAX_BYTES)), ShareError::Damaged),
    ];
    for (name, text, want) in cases {
        assert_eq!(parse_and_validate(&text, &crate::project::model::FakeDocument), Err(want), "{name}");
    }
}

#[test]
fn a_project_whose_work_cannot_be_read_or_is_too_large_is_not_shared() {
    let (memory, storage) = project_storage();
    memory.remember(EDITS_KEY, "{not json");
    assert_eq!(compose(&storage, "P", "q", "v", "t", &[], &crate::project::model::FakeDocument), Err(ShareError::Unusable));
    memory.remember(EDITS_KEY, "{\"version\":99,\"streets\":{}}");
    assert_eq!(compose(&storage, "P", "q", "v", "t", &[], &crate::project::model::FakeDocument), Err(ShareError::Unusable), "a newer build's");
    memory.remember(EDITS_KEY, &edits().to_string());
    let big = json!({"version": 5, "streets": {"w1": {"pad": " ".repeat(model::MAX_BYTES)}}, "junctions": {}});
    memory.remember(EDITS_KEY, &big.to_string());
    assert_eq!(compose(&storage, "P", "q", "v", "t", &[], &crate::project::model::FakeDocument), Err(ShareError::TooLarge));
}

#[test]
fn a_token_is_43_characters_of_base64url_and_its_link_carries_it_in_the_fragment() {
    assert!(model::valid_token(TOKEN));
    for bad in ["", "short", &TOKEN[..42], &format!("{TOKEN}a"), &format!("{}+", &TOKEN[..42]), "account=signed-in"] {
        assert!(!model::valid_token(bad), "{bad}");
    }
    assert_eq!(model::link("https://cityloom.example", TOKEN), format!("https://cityloom.example/share.html#{TOKEN}"));
}

/// The share page opens a link only for a whole token, or for a fragment where no project is named; a project's page
/// keeps its own anchors (the skip link's `#sharing-heading`, after a reload) and the account's sign-in fragment.
#[test]
fn the_page_opens_a_link_only_for_a_whole_token_or_where_it_names_no_project() {
    let opens = |hash: &str, search: &str| model::opens_a_link(hash, search);
    assert!(opens(TOKEN, "") && opens(TOKEN, "?project=p1"), "a whole token is a link, whatever else the address says");
    assert!(opens("short", "") && opens("sharing-heading", ""), "no project named: a fragment is a link, said not whole");
    assert!(!opens("sharing-heading", "?project=p1") && !opens("short", "project=p1&view=1"), "a project's page keeps its anchors");
    assert!(!opens("account=signed-in", "") && !opens("account=signed-in", "?project=p1"), "the sign-in's fragment");
    assert!(!opens("", "") && !opens("", "?project=p1"), "no fragment: the project's page (the one opened last where none is named)");
}

#[test]
fn every_failure_is_said_in_english_and_in_french() {
    use ShareError::*;
    let all = [
        BadLink,
        NotFound,
        Expired,
        Deleted,
        Newer,
        Damaged,
        Network,
        Unavailable,
        Storage,
        SignedOut,
        ReadOnly,
        Unusable,
        TooLarge,
        Full,
        TooManyToday,
        NotYours,
        Refused,
    ];
    let mut seen = std::collections::BTreeSet::new();
    for e in all {
        let (english, french) = (en(&e.said()), fr(&e.said()));
        assert!(!english.is_empty() && !french.is_empty() && english != french, "{e:?}: {english} / {french}");
        assert!(!english.contains('{') && !french.contains('{'), "{e:?} left a placeable: {english} / {french}");
        assert!(seen.insert(english.clone()), "{e:?} says what another says: {english}");
    }
    assert_eq!(
        en(&Expired.said()),
        "This shared design has expired: a share link works for 90 days. Ask the person who shared it for a new link. Nothing was kept on this device."
    );
    assert!(fr(&Expired.said()).starts_with("Cet aménagement partagé a expiré"), "{}", fr(&Expired.said()));
    assert!(en(&NotFound.said()).starts_with("No shared design has this link."));
    assert!(fr(&NotFound.said()).starts_with("Aucun aménagement partagé n’a ce lien."));
    assert!(en(&Full.said()).contains("50 share links"));
    assert_eq!(en(&TooManyToday.said()), "You have made 100 share links in the last 24 hours, as many as an account may. Try again later.");
    assert!(en(&TooLarge.said()).contains("1 MB"));
}

/// Whatever stops a link from opening, the page says that nothing was kept on this device; a failure to make or delete
/// a link does not say so (a link it could not delete is still kept).
#[test]
fn every_failure_to_open_a_link_ends_saying_nothing_was_kept() {
    use ShareError::*;
    for e in [BadLink, NotFound, Expired, Deleted, Newer, Damaged, Network, Unavailable, Storage, Refused] {
        let (english, french) = (en(&e.said_opening()), fr(&e.said_opening()));
        assert!(english.ends_with(" Nothing was kept on this device."), "{e:?}: {english}");
        assert!(french.ends_with(" Rien n’a été conservé sur cet appareil."), "{e:?}: {french}");
    }
    for e in [Network, Unavailable, Refused] {
        assert!(!en(&e.said()).contains("Nothing was kept"), "{e:?} when making or deleting a link: {}", en(&e.said()));
    }
    assert_eq!(en(&Network.said_opening()), "The server could not be reached. Check your connection and try again. Nothing was kept on this device.");
}

#[test]
fn the_server_s_refusals_become_the_slice_s_errors() {
    let pairs = [
        (ShareFailure::SignedOut, ShareError::SignedOut),
        (ShareFailure::NotFound, ShareError::NotFound),
        (ShareFailure::Expired, ShareError::Expired),
        (ShareFailure::Deleted, ShareError::Deleted),
        (ShareFailure::NotYours, ShareError::NotYours),
        (ShareFailure::Full, ShareError::Full),
        (ShareFailure::TooManyToday, ShareError::TooManyToday),
        (ShareFailure::Busy, ShareError::Unavailable),
        (ShareFailure::TooLarge, ShareError::TooLarge),
        (ShareFailure::Newer, ShareError::Newer),
        (ShareFailure::Network, ShareError::Network),
        (ShareFailure::Unavailable, ShareError::Unavailable),
        (ShareFailure::Refused, ShareError::Refused),
    ];
    for (failure, error) in pairs {
        assert_eq!(ShareError::from(failure), error);
    }
}

#[test]
fn the_messages_are_the_same_in_both_languages() {
    let problems = cityloom_util_text_model::word_testing::parity_problems(include_str!("i18n/en.ftl"), include_str!("i18n/fr.ftl"));
    assert!(problems.is_empty(), "{problems:?}");
}

// ---- opening a link ----

fn opening(locale: Locale, hash: &str) -> (Rc<OpenVm>, TestPorts) {
    let t = test_ports_full();
    *t.page.fragment.borrow_mut() = Some(hash.to_string());
    t.storage.set_now(1_800_000_000_000);
    (OpenVm::new(t.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(locale), crate::project::model::FakeDocument::handed()), t)
}

fn everything(storage: &MemoryStorage) -> Vec<(String, Option<String>)> {
    let mut keys = storage.keys();
    keys.sort();
    keys.into_iter().map(|k| (k.clone(), storage.recall(&k))).collect()
}

#[test]
fn a_link_opens_its_design_as_a_copy_and_goes_to_its_map_read_only() {
    let (vm, t) = opening(Locale::En, TOKEN);
    vm.start();
    assert_eq!(t.share.calls(), [ShareCall::Open(TOKEN.into())], "no account needed: only the link is asked for");
    assert_eq!((vm.state(), vm.message()), (Opening::Working, "Opening the shared design…".to_string()));
    assert!(t.share.answer(ShareReply::Opened(Ok(share_text()))));
    assert_eq!(t.navigator.take_replaced(), ["map.html?project=s1&view=1"]);
    assert_eq!(t.storage.recall("cityloom-edits@s1").map(|t| serde_json::from_str::<Value>(&t).unwrap()), Some(edits()));
    assert_eq!(t.storage.recall("cityloom-restrictions@s1").map(|t| serde_json::from_str::<Value>(&t).unwrap()), Some(rules()));
    let project = crate::project::context::find(&*t.storage, "s1").unwrap();
    assert_eq!((project.name.as_str(), project.area), ("Plateau", default_area().to_query()));
    assert!(crate::project::ProjectStore::new(t.ports.storage.clone()).list().is_empty(), "not one of the person's projects");
    assert_eq!(t.storage.recall(cityloom_storage::sync::model::SYNC_KEY), None, "nothing marked for the sync");
    // The same link again replaces its copy.
    let again = OpenVm::new(t.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), crate::project::model::FakeDocument::handed());
    again.start();
    assert!(t.share.answer(ShareReply::Opened(Ok(share_text()))));
    assert_eq!(t.navigator.take_replaced(), ["map.html?project=s1&view=1"]);
    assert_eq!(crate::project::copies::list(&*t.storage).len(), 1);
}

#[test]
fn every_failure_to_open_a_link_is_said_and_keeps_nothing() {
    let newer = with(&|v| v["format_version"] = json!(2));
    let cases: Vec<(&str, Option<Result<String, ShareFailure>>, &str, &str)> = vec![
        ("a made-up link", Some(Err(ShareFailure::NotFound)), "No shared design has this link.", "Aucun aménagement partagé n’a ce lien."),
        ("an expired link", Some(Err(ShareFailure::Expired)), "This shared design has expired", "Cet aménagement partagé a expiré"),
        (
            "a deleted link",
            Some(Err(ShareFailure::Deleted)),
            "The person who shared this design deleted it.",
            "La personne qui a partagé cet aménagement l’a supprimé.",
        ),
        ("no network", Some(Err(ShareFailure::Network)), "The server could not be reached.", "Le serveur n’a pas pu être joint."),
        (
            "a server that cannot answer",
            Some(Err(ShareFailure::Unavailable)),
            "The server that keeps shared designs cannot answer now.",
            "Le serveur qui conserve",
        ),
        (
            "a newer format",
            Some(Ok(newer)),
            "This shared design was made with a newer CityLoom",
            "Cet aménagement partagé a été créé avec une version de CityLoom plus récente",
        ),
        ("a damaged body", Some(Ok("{\"kind\":\"cityloom-share\"".into())), "This shared design is damaged", "Cet aménagement partagé est endommagé"),
    ];
    for (name, answer, english, french) in cases {
        for (locale, words) in [(Locale::En, english), (Locale::FrCa, french)] {
            let (vm, t) = opening(locale, TOKEN);
            let before = everything(&t.storage);
            vm.start();
            assert!(t.share.answer(ShareReply::Opened(answer.clone().unwrap())), "{name}");
            assert!(matches!(vm.state(), Opening::Failed(_)), "{name}");
            assert!(vm.message().starts_with(words), "{name} ({locale:?}): {}", vm.message());
            assert_eq!(everything(&t.storage), before, "{name}: nothing kept");
            assert!(t.navigator.take_replaced().is_empty() && t.navigator.take().is_empty(), "{name}: the page stays");
        }
    }
}

#[test]
fn a_link_that_holds_no_whole_token_asks_the_server_nothing() {
    for hash in ["", "abc", &TOKEN[..40]] {
        let (vm, t) = opening(Locale::FrCa, hash);
        vm.start();
        assert!(t.share.calls().is_empty(), "{hash:?}");
        assert_eq!(vm.state(), Opening::Failed(ShareError::BadLink));
        assert!(vm.message().starts_with("Ce n’est pas un lien de partage complet."), "{}", vm.message());
    }
}

#[test]
fn a_copy_the_browser_cannot_keep_is_said_and_leaves_nothing() {
    let (vm, t) = opening(Locale::En, TOKEN);
    t.storage.refuse("cityloom-shared-copies");
    vm.start();
    assert!(t.share.answer(ShareReply::Opened(Ok(share_text()))));
    assert_eq!(vm.state(), Opening::Failed(ShareError::Storage));
    assert!(crate::project::copies::list(&*t.storage).is_empty());
    assert_eq!(t.storage.recall("cityloom-edits@s1").as_deref(), Some(""));
    assert!(t.navigator.take_replaced().is_empty());
}

// ---- making a project's links ----

fn sharing(locale: Locale) -> (Rc<ShareVm>, TestPorts) {
    let t = test_ports_full();
    t.storage.remember(EDITS_KEY, &edits().to_string());
    t.storage.remember(RESTRICTIONS_KEY, &rules().to_string());
    t.storage.set_now(1_800_000_000_000); // 2027-01-15T08:00:00Z
    let context = Context { project_name: "Plateau".into(), project_area: default_area().to_query(), app_version: "0.97.0".into() };
    (ShareVm::new(t.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(locale), context, crate::project::model::FakeDocument::handed()), t)
}

fn signed_in(vm: &Rc<ShareVm>, t: &TestPorts, yes: bool) {
    vm.load_account();
    let me = cityloom_util_ports_model::ports::Me { id: "u1".into(), display_name: "Ada".into(), store_on_server: None, identities: vec![] };
    let answer = if yes { Ok(me) } else { Err(cityloom_util_ports_model::ports::AccountError::SignedOut) };
    assert!(t.account.answer(cityloom_util_ports_model::ports::AccountReply::Me(answer)));
}

#[test]
fn signed_out_a_link_is_not_made_and_the_page_says_why() {
    let (vm, t) = sharing(Locale::En);
    assert_eq!(vm.account(), Account::Unknown);
    signed_in(&vm, &t, false);
    assert_eq!(vm.account(), Account::SignedOut);
    assert_eq!(vm.blocked().as_deref(), Some("Sign in to share this project: the server keeps shared copies for your account."));
    vm.create();
    assert!(t.share.calls().is_empty());
    assert_eq!(t.announcer.take(), ["Sign in to share this project: the server keeps shared copies for your account."]);
    let (vm, t) = sharing(Locale::FrCa);
    signed_in(&vm, &t, false);
    assert!(vm.blocked().unwrap().starts_with("Connectez-vous pour partager ce projet"));
}

/// Only a server that says nobody is signed in makes the page say to sign in; one that could not answer (down, no
/// network) lets a link be asked for, and the server's answer to that is said.
#[test]
fn a_server_that_cannot_say_who_is_signed_in_does_not_make_the_page_say_signed_out() {
    for failure in [cityloom_util_ports_model::ports::AccountError::Unavailable, cityloom_util_ports_model::ports::AccountError::Refused] {
        let (vm, t) = sharing(Locale::En);
        vm.load_account();
        assert!(t.account.answer(cityloom_util_ports_model::ports::AccountReply::Me(Err(failure))));
        assert_eq!(vm.account(), Account::Unchecked, "{failure:?}");
        assert_eq!(vm.blocked(), None, "{failure:?}");
        vm.create();
        assert!(matches!(t.share.calls().as_slice(), [ShareCall::Create(_)]), "{failure:?}: the server decides");
        t.share.answer(ShareReply::Made(Err(ShareFailure::SignedOut)));
        assert_eq!(vm.account(), Account::SignedOut);
        assert!(vm.blocked().is_some());
    }
}

#[test]
fn signed_in_a_link_is_made_of_the_project_kept_here_said_and_focused() {
    let (vm, t) = sharing(Locale::En);
    signed_in(&vm, &t, true);
    assert_eq!(vm.heading(), "Share Plateau");
    assert!(vm.blocked().is_none() && vm.links().is_empty());
    vm.create();
    assert!(vm.busy());
    let calls = t.share.calls();
    let [ShareCall::Create(body)] = calls.as_slice() else { panic!("{calls:?}") };
    let shared = parse_and_validate(body, &crate::project::model::FakeDocument).expect("the server is sent a whole share");
    assert_eq!((shared.name.as_str(), shared.streets, shared.rules), ("Plateau", 1, 1));
    assert!(t.share.answer(ShareReply::Made(Ok(ShareMade { token: TOKEN.into(), expires_at: "2027-04-15T08:00:00.000Z".into() }))));
    assert!(!vm.busy());
    assert_eq!(t.announcer.take(), ["Share link created. It works until April 15, 2027."]);
    assert_eq!(vm.outcome(), Some(("Share link created. It works until April 15, 2027.".to_string(), false)));
    let links = vm.links();
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].link, format!("{FAKE_ORIGIN}/share.html#{TOKEN}"));
    assert_eq!((links[0].expiry.as_str(), links[0].expired), ("Works until April 15, 2027", false));
    assert_eq!(vm.focus_request().1, Focus::Link(TOKEN.into()));
    // A later page of the project lists it, from this device's storage.
    let again = ShareVm::new(
        t.ports.clone(),
        cityloom_util_text_model::word_testing::i18n_for(Locale::FrCa),
        Context { project_name: "P".into(), project_area: String::new(), app_version: String::new() },
        crate::project::model::FakeDocument::handed(),
    );
    assert_eq!(again.links()[0].expiry, "Fonctionne jusqu’au 15 avril 2027");
    t.storage.set_now(1_800_000_000_000 + 91 * 86_400_000);
    assert_eq!((again.links()[0].expiry.as_str(), again.links()[0].expired), ("A expiré le 15 avril 2027", true));
}

#[test]
fn a_link_is_deleted_and_the_server_s_refusals_are_said() {
    let (vm, t) = sharing(Locale::En);
    signed_in(&vm, &t, true);
    vm.create();
    t.share.answer(ShareReply::Made(Ok(ShareMade { token: TOKEN.into(), expires_at: "2027-04-15T08:00:00.000Z".into() })));
    t.announcer.take();
    vm.ask_delete(TOKEN);
    vm.confirm_delete();
    assert_eq!(t.share.calls(), [ShareCall::Delete(TOKEN.into())]);
    assert!(t.share.answer(ShareReply::Deleted(Err(ShareFailure::NotYours))));
    assert_eq!(vm.links().len(), 1, "kept: the server did not delete it");
    assert_eq!(vm.outcome().map(|(_, error)| error), Some(true));
    vm.ask_delete(TOKEN);
    vm.confirm_delete();
    assert!(t.share.answer(ShareReply::Deleted(Err(ShareFailure::Network))));
    assert_eq!(vm.outcome().map(|(text, _)| text), Some("The server could not be reached. Check your connection and try again.".into()));
    vm.ask_delete(TOKEN);
    vm.confirm_delete();
    assert!(t.share.answer(ShareReply::Deleted(Ok(()))));
    assert!(vm.links().is_empty());
    assert_eq!(t.announcer.take().last().map(String::as_str), Some("Share link deleted. Anyone who opens it is told it was deleted."));
    assert_eq!(vm.focus_request().1, Focus::Create);
}

/// A link is deleted only once its maker has said yes: the question names it by its expiry, says that whoever has it
/// loses the design, and starts on its safe answer; cancelling goes back to the row's Delete button.
#[test]
fn deleting_a_link_is_asked_first_and_starts_on_the_safe_answer() {
    let (vm, t) = sharing(Locale::En);
    signed_in(&vm, &t, true);
    vm.create();
    t.share.answer(ShareReply::Made(Ok(ShareMade { token: TOKEN.into(), expires_at: "2027-04-15T08:00:00.000Z".into() })));
    t.announcer.take();
    assert_eq!((vm.deleting(), vm.delete_question()), (None, None));
    vm.ask_delete(TOKEN);
    assert_eq!(vm.deleting().as_deref(), Some(TOKEN));
    assert_eq!(
        vm.delete_question().as_deref(),
        Some("Delete the share link that works until April 15, 2027? Anyone who has it will no longer be able to open the design. This cannot be undone.")
    );
    assert_eq!(vm.focus_request().1, Focus::DeleteSafe);
    assert!(t.share.calls().is_empty(), "nothing is deleted while asking");
    vm.cancel_delete();
    assert_eq!(vm.deleting(), None);
    assert_eq!(vm.focus_request().1, Focus::DeleteButton(TOKEN.into()));
    assert!(t.share.calls().is_empty() && vm.links().len() == 1);
    assert!(!vm.confirm_delete(), "nothing asked: nothing deleted");
    assert!(t.share.calls().is_empty());
    vm.ask_delete("not-a-link-made-here");
    assert_eq!(vm.deleting(), None, "only a link listed here");
    vm.ask_delete(TOKEN);
    assert!(vm.confirm_delete());
    assert_eq!(vm.deleting(), None);
    assert_eq!(t.share.calls(), [ShareCall::Delete(TOKEN.into())]);
    let (fr_vm, fr_t) = sharing(Locale::FrCa);
    signed_in(&fr_vm, &fr_t, true);
    fr_vm.create();
    fr_t.share.answer(ShareReply::Made(Ok(ShareMade { token: TOKEN.into(), expires_at: "2027-04-15T08:00:00.000Z".into() })));
    fr_t.storage.set_now(1_800_000_000_000 + 91 * 86_400_000);
    fr_vm.ask_delete(TOKEN);
    assert_eq!(
        fr_vm.delete_question().as_deref(),
        Some(
            "Supprimer le lien de partage qui a expiré le 15 avril 2027? Il n’ouvre déjà plus l’aménagement; il sera retiré de cette liste. Cette action est irréversible."
        )
    );
}

/// Each row's field and buttons are named by when its link stops (or stopped) working, so a list of several can be
/// told apart by ear; each name holds the words the control shows.
#[test]
fn each_link_s_field_and_buttons_are_named_by_its_expiry() {
    let (vm, t) = sharing(Locale::En);
    signed_in(&vm, &t, true);
    vm.create();
    t.share.answer(ShareReply::Made(Ok(ShareMade { token: TOKEN.into(), expires_at: "2027-04-15T08:00:00.000Z".into() })));
    let row = &vm.links()[0];
    assert_eq!(
        (row.field_name.as_str(), row.copy_name.as_str(), row.delete_name.as_str()),
        ("Share link that works until April 15, 2027", "Copy link that works until April 15, 2027", "Delete link that works until April 15, 2027")
    );
    t.storage.set_now(1_800_000_000_000 + 91 * 86_400_000);
    let row = &vm.links()[0];
    assert_eq!(row.delete_name, "Delete link that expired on April 15, 2027");
    let (vm, t) = sharing(Locale::FrCa);
    signed_in(&vm, &t, true);
    vm.create();
    t.share.answer(ShareReply::Made(Ok(ShareMade { token: TOKEN.into(), expires_at: "2027-04-15T08:00:00.000Z".into() })));
    let row = &vm.links()[0];
    assert_eq!(
        (row.field_name.as_str(), row.copy_name.as_str(), row.delete_name.as_str()),
        (
            "Lien de partage qui fonctionne jusqu’au 15 avril 2027",
            "Copier le lien qui fonctionne jusqu’au 15 avril 2027",
            "Supprimer le lien qui fonctionne jusqu’au 15 avril 2027"
        )
    );
}

/// A button stays where it is while its request is on its way (it says it waits, it is not taken out of the page), and
/// when the request fails focus is on it again, so the keyboard is not sent back to the top of the page.
#[test]
fn focus_stays_on_the_button_used_when_making_or_deleting_a_link_fails() {
    let (vm, t) = sharing(Locale::En);
    vm.create();
    assert!(t.share.calls().is_empty(), "who is signed in is not known yet: nothing is asked");
    signed_in(&vm, &t, true);
    vm.create();
    t.share.answer(ShareReply::Made(Err(ShareFailure::Network)));
    let (count, to) = vm.focus_request();
    assert_eq!(to, Focus::Create);
    vm.create();
    t.share.answer(ShareReply::Made(Err(ShareFailure::SignedOut)));
    assert_eq!(vm.focus_request(), (count + 1, Focus::Create), "signed out since: the button waits, focus on it");
    let (vm, t) = sharing(Locale::En);
    signed_in(&vm, &t, true);
    vm.create();
    t.share.answer(ShareReply::Made(Ok(ShareMade { token: TOKEN.into(), expires_at: "2027-04-15T08:00:00.000Z".into() })));
    vm.ask_delete(TOKEN);
    vm.confirm_delete();
    assert_eq!(vm.focus_request().1, Focus::DeleteButton(TOKEN.into()), "the question has gone: focus on the row's button, which waits");
    vm.ask_delete(TOKEN);
    assert_eq!(vm.deleting(), None, "no second question while the first answer is on its way");
    let (count, _) = vm.focus_request();
    t.share.answer(ShareReply::Deleted(Err(ShareFailure::Unavailable)));
    assert_eq!(vm.focus_request(), (count + 1, Focus::DeleteButton(TOKEN.into())));
}

/// A link made while the question before deleting another is open keeps that question open: saying yes waits until
/// the first request is answered, rather than closing the question and deleting nothing.
#[test]
fn saying_yes_while_a_link_is_being_made_keeps_the_question_open() {
    let (vm, t) = sharing(Locale::En);
    signed_in(&vm, &t, true);
    vm.create();
    t.share.answer(ShareReply::Made(Ok(ShareMade { token: TOKEN.into(), expires_at: "2027-04-15T08:00:00.000Z".into() })));
    vm.ask_delete(TOKEN);
    vm.create();
    assert!(vm.busy());
    assert!(!vm.confirm_delete());
    assert_eq!(vm.deleting().as_deref(), Some(TOKEN), "still asked");
    assert!(matches!(t.share.calls().as_slice(), [ShareCall::Create(_)]), "nothing deleted");
    t.share.answer(ShareReply::Made(Ok(ShareMade { token: "other".into(), expires_at: "2027-04-15T08:00:00.000Z".into() })));
    assert!(vm.confirm_delete());
    assert_eq!(t.share.calls(), [ShareCall::Delete(TOKEN.into())]);
}

#[test]
fn a_link_the_server_no_longer_has_is_forgotten_when_deleted() {
    for gone in [ShareFailure::NotFound, ShareFailure::Expired, ShareFailure::Deleted] {
        let (vm, t) = sharing(Locale::En);
        signed_in(&vm, &t, true);
        vm.create();
        t.share.answer(ShareReply::Made(Ok(ShareMade { token: TOKEN.into(), expires_at: "2027-04-15T08:00:00.000Z".into() })));
        vm.ask_delete(TOKEN);
        vm.confirm_delete();
        t.share.answer(ShareReply::Deleted(Err(gone)));
        assert!(vm.links().is_empty(), "{gone:?}");
    }
}

#[test]
fn the_server_s_refusals_of_a_new_link_are_said_and_nothing_is_kept() {
    for (failure, words) in [
        (ShareFailure::Full, "You have 50 share links already. Delete one before making another."),
        (ShareFailure::TooLarge, "This project is too large to share: a share holds at most 1 MB."),
        (ShareFailure::Unavailable, "The server that keeps shared designs cannot answer now. Try again later."),
        (ShareFailure::SignedOut, "Sign in to share this project: the server keeps shared copies for your account."),
    ] {
        let (vm, t) = sharing(Locale::En);
        signed_in(&vm, &t, true);
        vm.create();
        t.share.answer(ShareReply::Made(Err(failure)));
        assert_eq!(vm.outcome(), Some((words.to_string(), true)), "{failure:?}");
        assert!(vm.links().is_empty());
        assert_eq!(t.storage.recall(super::store::SHARES_KEY), None);
    }
}

#[test]
fn a_design_shown_read_only_is_not_shared_from_its_page() {
    let t = test_ports_full();
    let storage: Rc<dyn Storage> = Rc::new(cityloom_util_ports_model::scoped::ScopedStorage::new(t.ports.storage.clone(), "p1").only_to_read());
    let ports = cityloom_util_ports_model::ports::Ports { storage, ..t.ports.clone() };
    let context = Context { project_name: "P".into(), project_area: default_area().to_query(), app_version: "v".into() };
    let vm = ShareVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En), context, crate::project::model::FakeDocument::handed());
    signed_in(&vm, &t, true);
    assert_eq!(vm.blocked().as_deref(), Some("This design is open read-only: it cannot be shared from here."));
    vm.create();
    assert!(t.share.calls().is_empty());
}

#[test]
fn a_project_whose_work_cannot_be_read_is_not_sent() {
    let (vm, t) = sharing(Locale::En);
    signed_in(&vm, &t, true);
    t.storage.remember(EDITS_KEY, "{damaged");
    vm.create();
    assert!(t.share.calls().is_empty());
    assert_eq!(vm.outcome(), Some(("This project's work cannot be read, so it cannot be shared.".to_string(), true)));
}

// ---- a project's links, ended before it goes ----

/// A browser whose project `p1` has links made here: two that still work and one expired.
fn project_links() -> (TestPorts, super::links::ProjectShares) {
    let t = test_ports_full();
    t.storage.set_now(1_800_000_000_000); // 2027-01-15T08:00:00Z
    let store = super::store::ShareStore::new(Rc::new(cityloom_util_ports_model::scoped::ScopedStorage::new(t.ports.storage.clone(), "p1")));
    // "stale" expired well past any clock's error, "old" an hour ago by this device's clock.
    for (token, expires_at) in
        [("stale", "2026-12-01T00:00:00.000Z"), ("old", "2027-01-15T07:00:00.000Z"), ("one", "2027-04-15T08:00:00.000Z"), ("two", "2027-04-16T08:00:00.000Z")]
    {
        store.add(super::store::Made {
            token: token.into(),
            created_at: "2026-09-01T00:00:00.000Z".into(),
            expires_at: expires_at.into(),
            presentation: false,
        });
    }
    let links = super::links::ProjectShares::new(t.ports.clone());
    (t, links)
}

fn kept_links(t: &TestPorts) -> Vec<String> {
    super::store::ShareStore::new(Rc::new(cityloom_util_ports_model::scoped::ScopedStorage::new(t.ports.storage.clone(), "p1")))
        .list()
        .into_iter()
        .map(|m| m.token)
        .collect()
}

#[test]
fn a_project_s_links_that_still_work_are_deleted_on_the_server_one_after_the_other() {
    use crate::project::model::ProjectLinks;
    let (t, links) = project_links();
    assert_eq!((links.live("p1"), links.live("p2")), (2, 0), "the question counts the links that still work here");
    assert_eq!(links.listed("p1"), 3, "a link expired a day and more ago is not asked about: no clock is that wrong");
    let got = Rc::new(std::cell::RefCell::new(None));
    let g = got.clone();
    links.end("p1", Box::new(|_| {}), Box::new(move |r| *g.borrow_mut() = Some(r)));
    // Every link listed is asked, whatever this device's clock says: the server decides whether it has expired.
    assert_eq!(t.share.calls(), [ShareCall::Delete("old".into())]);
    assert!(t.share.answer(ShareReply::Deleted(Err(ShareFailure::Expired))), "one the server has let expire counts as done");
    assert_eq!(t.share.calls(), [ShareCall::Delete("one".into())]);
    assert!(t.share.answer(ShareReply::Deleted(Ok(()))));
    assert_eq!(t.share.calls(), [ShareCall::Delete("two".into())], "then the next");
    assert!(got.borrow().is_none());
    assert!(t.share.answer(ShareReply::Deleted(Err(ShareFailure::Deleted))), "one the server has deleted already counts as done");
    assert_eq!(*got.borrow(), Some(Ok(())));
    assert!(kept_links(&t).is_empty());
    let got = Rc::new(std::cell::RefCell::new(None));
    let g = got.clone();
    links.end("p2", Box::new(|_| {}), Box::new(move |r| *g.borrow_mut() = Some(r)));
    assert_eq!(*got.borrow(), Some(Ok(())), "none to delete");
}

#[test]
fn a_link_that_could_not_be_deleted_stops_the_rest_and_says_why() {
    use crate::project::model::ProjectLinks;
    for (failure, english) in [
        (ShareFailure::SignedOut, "Sign in with the account that made them to delete them, or wait until they expire."),
        (ShareFailure::Network, "The server could not be reached. Check your connection and try again."),
        (ShareFailure::NotYours, "Another account made this link: only the account that made it can delete it."),
    ] {
        let (t, links) = project_links();
        let got = Rc::new(std::cell::RefCell::new(None));
        let g = got.clone();
        links.end("p1", Box::new(|_| {}), Box::new(move |r| *g.borrow_mut() = Some(r)));
        assert!(t.share.answer(ShareReply::Deleted(Ok(()))));
        assert!(t.share.answer(ShareReply::Deleted(Ok(()))));
        assert!(t.share.answer(ShareReply::Deleted(Err(failure))));
        let said = got.borrow_mut().take().unwrap().unwrap_err();
        assert_eq!(en(&said), english, "{failure:?}");
        assert!(t.share.calls().is_empty());
        assert_eq!(kept_links(&t), ["two"], "{failure:?}: those deleted are forgotten, the other kept");
    }
    assert!(fr(&cityloom_util_text_model::said::Said::new("share-error-end-signed-out")).starts_with("Connectez-vous avec le compte qui les a créés"));
}

/// The server answers a burst of requests from one address with 429 (its rate limit): a project with many links has
/// each refused one asked again after a wait that doubles, and gives up only after `MAX_TRIES`.
#[test]
fn a_link_refused_by_the_rate_limit_is_asked_again_after_a_growing_wait() {
    use crate::project::model::ProjectLinks;
    let (t, links) = project_links();
    let got = Rc::new(std::cell::RefCell::new(None));
    let g = got.clone();
    links.end("p1", Box::new(|_| {}), Box::new(move |r| *g.borrow_mut() = Some(r)));
    assert!(t.share.answer(ShareReply::Deleted(Ok(()))));
    assert!(t.share.answer(ShareReply::Deleted(Err(ShareFailure::Busy))));
    assert!(t.share.calls().is_empty(), "it waits");
    t.scheduler.advance(999);
    assert!(t.share.calls().is_empty());
    t.scheduler.advance(1);
    assert_eq!(t.share.calls(), [ShareCall::Delete("one".into())], "a second later, the same link again");
    assert!(t.share.answer(ShareReply::Deleted(Err(ShareFailure::Busy))));
    t.scheduler.advance(1999);
    assert!(t.share.calls().is_empty(), "then two seconds");
    t.scheduler.advance(1);
    assert!(t.share.answer(ShareReply::Deleted(Ok(()))));
    assert_eq!(t.share.calls(), [ShareCall::Delete("two".into())], "the next at once");
    // Every wait, pinned: 1, 2, 4, 8 and 16 seconds, each to the millisecond, then the sixth refusal gives up.
    for (n, wait) in [1_000u32, 2_000, 4_000, 8_000, 16_000].into_iter().enumerate() {
        assert!(t.share.answer(ShareReply::Deleted(Err(ShareFailure::Busy))), "try {n}");
        assert!(got.borrow().is_none(), "try {n}: not given up yet");
        t.scheduler.advance(wait - 1);
        assert!(t.share.calls().is_empty(), "try {n}: still waiting at {} ms", wait - 1);
        t.scheduler.advance(1);
        assert_eq!(t.share.calls(), [ShareCall::Delete("two".into())], "try {n}: asked again after {wait} ms");
    }
    assert_eq!(super::links::MAX_TRIES, 6);
    assert!(t.share.answer(ShareReply::Deleted(Err(ShareFailure::Busy))));
    t.scheduler.advance(120_000);
    assert!(t.share.calls().is_empty(), "no seventh try");
    let said = got.borrow_mut().take().expect("it gave up").unwrap_err();
    assert_eq!(en(&said), "The server that keeps shared designs cannot answer now. Try again later.");
    assert_eq!(kept_links(&t), ["two"]);
}

/// Each step of ending a project's links is told: a link ended, or a wait the server asked for.
#[test]
fn each_step_of_ending_a_project_s_links_is_told() {
    use crate::project::model::{Ending, ProjectLinks};
    let (t, links) = project_links();
    let steps = Rc::new(std::cell::RefCell::new(Vec::new()));
    let s = steps.clone();
    links.end("p1", Box::new(move |step| s.borrow_mut().push(step)), Box::new(|_| {}));
    assert!(t.share.answer(ShareReply::Deleted(Ok(()))));
    assert!(t.share.answer(ShareReply::Deleted(Err(ShareFailure::Busy))));
    t.scheduler.advance(1000);
    assert!(t.share.answer(ShareReply::Deleted(Ok(()))));
    assert_eq!(*steps.borrow(), [Ending::Going, Ending::Waiting, Ending::Going]);
}

// ---- the views ----

mod page {
    use super::*;
    use crate::share::view::{OpenView, ShareView};
    use cityloom_util_view::testing::html;
    use leptos::prelude::*;

    #[test]
    fn the_sharing_page_says_what_a_share_is_and_lists_the_links_made_here() {
        let (vm, t) = sharing(Locale::En);
        signed_in(&vm, &t, true);
        let shown = vm.clone();
        let out = html(move || view! { <ShareView vm=shown/> }.into_any());
        assert!(out.contains(r#"id="sharing-heading""#) && out.contains("Share Plateau"), "{out}");
        assert!(out.contains("read-only and with no account") && out.contains("for 90 days"), "{out}");
        assert!(out.contains(r#"id="sharing-create""#) && out.contains("Create a share link"));
        assert!(out.contains("No share link has been made on this device for this project yet."));
        vm.create();
        t.share.answer(ShareReply::Made(Ok(ShareMade { token: TOKEN.into(), expires_at: "2027-04-15T08:00:00.000Z".into() })));
        let shown = vm.clone();
        let out = html(move || view! { <ShareView vm=shown/> }.into_any());
        assert!(out.contains(&format!(r#"id="sharing-link-{TOKEN}""#)) && out.contains(&format!("{FAKE_ORIGIN}/share.html#{TOKEN}")), "{out}");
        assert!(out.contains(&format!(r#"for="sharing-link-{TOKEN}""#)), "the field is labelled");
        assert!(out.contains("Works until April 15, 2027") && out.contains("Copy link") && out.contains("Delete link"));
        for (id, name) in [("link", "Share link that works until April 15, 2027"), ("delete", "Delete link that works until April 15, 2027")] {
            let at = out.find(&format!(r#"id="sharing-{id}-{TOKEN}""#)).unwrap();
            let tag = &out[out[..at].rfind('<').unwrap()..at + out[at..].find('>').unwrap()];
            assert!(tag.contains(&format!(r#"aria-label="{name}""#)), "{tag}");
        }
        assert!(out.contains("Share link created."), "{out}");
    }

    #[test]
    fn the_question_before_deleting_a_link_is_in_its_row_with_a_safe_and_a_danger_answer() {
        let (vm, t) = sharing(Locale::En);
        signed_in(&vm, &t, true);
        vm.create();
        t.share.answer(ShareReply::Made(Ok(ShareMade { token: TOKEN.into(), expires_at: "2027-04-15T08:00:00.000Z".into() })));
        vm.ask_delete(TOKEN);
        let shown = vm.clone();
        let out = html(move || view! { <ShareView vm=shown/> }.into_any());
        let row = out.split(r#"class="record""#).nth(1).expect("the row");
        assert!(row.contains(r#"role="group""#) && row.contains(r#"aria-labelledby="sharing-delete-question""#), "{row}");
        assert!(row.contains("Anyone who has it will no longer be able to open the design."), "{row}");
        let safe = cityloom_util_text_model::word_testing::button_tag(&out, "sharing-delete-safe");
        assert!(safe.contains(r#"class="btn btn--outline""#), "{safe}");
        let yes = cityloom_util_text_model::word_testing::button_tag(&out, "sharing-delete-yes");
        assert!(yes.contains(r#"class="btn btn--danger""#), "{yes}");
        assert!(out.contains("Cancel") && out.contains("Delete the link"), "{out}");
    }

    /// The words of the outcome and the clipboard are the design system's, exercised in `share.spec.ts`.
    #[test]
    fn a_link_that_works_has_a_copy_button_named_for_it_and_an_expired_one_has_none() {
        let (vm, t) = sharing(Locale::En);
        signed_in(&vm, &t, true);
        vm.create();
        t.share.answer(ShareReply::Made(Ok(ShareMade { token: TOKEN.into(), expires_at: "2027-04-15T08:00:00.000Z".into() })));
        let shown = vm.clone();
        let out = html(move || view! { <ShareView vm=shown/> }.into_any());
        let button = &out[out.find(r#"class="copy-button""#).expect("a copy button")..];
        assert!(
            button.contains(r#"aria-label="Copy link that works until April 15, 2027""#) && button.contains(r#"role="status" class="copy-button__outcome""#),
            "{button}"
        );
        t.storage.set_now(1_800_000_000_000 + 91 * 86_400_000);
        let out = html(move || view! { <ShareView vm=vm/> }.into_any());
        assert!(!out.contains("copy-button") && out.contains("Expired on"), "{out}");
    }

    #[test]
    fn while_a_request_is_on_its_way_the_buttons_say_they_wait_and_stay_focusable() {
        let (vm, t) = sharing(Locale::En);
        signed_in(&vm, &t, true);
        vm.create();
        t.share.answer(ShareReply::Made(Ok(ShareMade { token: TOKEN.into(), expires_at: "2027-04-15T08:00:00.000Z".into() })));
        let shown = vm.clone();
        let out = html(move || view! { <ShareView vm=shown/> }.into_any());
        assert!(cityloom_util_text_model::word_testing::button_tag(&out, "sharing-create").contains(r#"aria-disabled="false""#));
        vm.ask_delete(TOKEN);
        vm.confirm_delete();
        let shown = vm.clone();
        let out = html(move || view! { <ShareView vm=shown/> }.into_any());
        for id in ["sharing-create".to_string(), format!("sharing-delete-{TOKEN}")] {
            let button = cityloom_util_text_model::word_testing::button_tag(&out, &id);
            assert!(button.contains(r#"aria-disabled="true""#) && !button.contains(" disabled"), "{button}");
        }
    }

    #[test]
    fn the_question_s_yes_waits_while_another_request_is_on_its_way() {
        let (vm, t) = sharing(Locale::En);
        signed_in(&vm, &t, true);
        vm.create();
        t.share.answer(ShareReply::Made(Ok(ShareMade { token: TOKEN.into(), expires_at: "2027-04-15T08:00:00.000Z".into() })));
        vm.ask_delete(TOKEN);
        let shown = vm.clone();
        let out = html(move || view! { <ShareView vm=shown/> }.into_any());
        assert!(cityloom_util_text_model::word_testing::button_tag(&out, "sharing-delete-yes").contains(r#"aria-disabled="false""#));
        vm.create();
        let shown = vm.clone();
        let out = html(move || view! { <ShareView vm=shown/> }.into_any());
        let yes = cityloom_util_text_model::word_testing::button_tag(&out, "sharing-delete-yes");
        assert!(yes.contains(r#"aria-disabled="true""#) && !yes.contains(" disabled"), "{yes}");
    }

    #[test]
    fn signed_out_the_button_waits_and_the_reason_is_shown() {
        let (vm, t) = sharing(Locale::FrCa);
        signed_in(&vm, &t, false);
        let shown = vm.clone();
        let out = html(move || view! { <ShareView vm=shown/> }.into_any());
        let button = cityloom_util_text_model::word_testing::button_tag(&out, "sharing-create");
        assert!(button.contains(r#"aria-disabled="true""#) && !button.contains(" disabled"), "it waits and keeps focus: {button}");
        assert!(out.contains("Connectez-vous pour partager ce projet"), "{out}");
    }

    #[test]
    fn the_opening_page_has_a_status_while_it_works_and_an_alert_when_it_cannot() {
        let (vm, t) = opening(Locale::FrCa, TOKEN);
        vm.start();
        let shown = vm.clone();
        let out = html(move || view! { <OpenView vm=shown/> }.into_any());
        assert!(out.contains(r#"role="status""#) && out.contains("Ouverture de l’aménagement partagé…"), "{out}");
        t.share.answer(ShareReply::Opened(Err(ShareFailure::NotFound)));
        let shown = vm.clone();
        let out = html(move || view! { <OpenView vm=shown/> }.into_any());
        let alert = out.split(r#"role="alert""#).nth(1).expect("an alert");
        assert!(alert.contains("Aucun aménagement partagé n’a ce lien."), "{out}");
        assert!(out.contains(r#"href="index.html""#) && out.contains("Aller à vos projets"));
    }

    #[test]
    fn an_opened_share_that_lost_photos_says_so_in_a_warning_notice_and_sends_focus_to_the_link() {
        let (vm, t) = opening(Locale::En, TOKEN);
        assert_eq!(vm.focus_target(), None);
        t.photos.set_full(true);
        vm.start();
        t.share.answer(ShareReply::Opened(Ok(pictured_share(&five(10)).text)));
        assert_eq!(vm.focus_target(), Some("sharing-open-copy"));
        let shown = vm.clone();
        let out = html(move || view! { <OpenView vm=shown/> }.into_any());
        let notice = &out[..out.find("id=\"sharing-open-copy\"").unwrap_or_else(|| panic!("{out}"))];
        assert!(notice.contains("id=\"sharing-open-lost\"") && notice.contains("notice--warning") && notice.contains("notice__body"), "{out}");
        assert!(out.contains("aria-describedby=\"sharing-open-lost\""), "the link says why the page stayed: {out}");
        cityloom_storage::sync::hub::reset();
    }
}

// ---- a project's standards profile travels with it (CLM-113) ----

mod profile {
    use std::rc::Rc;

    use serde_json::{Value, json};

    use super::{project_storage, share_text, with};
    use crate::share::model::{ShareError, compose, parse_and_validate};
    use crate::standards::model::{self, Standards};
    use crate::standards::per_project::{KEY, Kept, OwnCopy, keep};
    use cityloom_util_place_model::area::default_area;
    use cityloom_util_ports_model::ports::{MemoryStorage, Storage};

    fn shared_with(kept: &Kept) -> String {
        let (_, storage) = project_storage();
        keep(&*storage, kept).unwrap();
        compose(&storage, "Plateau", &default_area().to_query(), "0.97.0", "2027-01-15T08:00:00.000Z", &[], &crate::project::model::FakeDocument).unwrap().text
    }

    #[test]
    fn a_share_carries_the_project_profile() {
        let text = shared_with(&Kept::Shipped("qc-mtq".into()));
        let shared = parse_and_validate(&text, &crate::project::model::FakeDocument).unwrap();
        assert_eq!(shared.standards, Some(Kept::Shipped("qc-mtq".into())));
        let docs = shared.documents(&crate::project::model::FakeDocument);
        let (_, doc) = docs.iter().find(|(k, _)| *k == KEY).expect("a copy keeps the profile");
        assert_eq!(serde_json::from_str::<Value>(doc).unwrap(), json!({"version": 1, "profile": {"shipped": "qc-mtq"}}));
    }

    #[test]
    fn an_own_profile_travels_without_its_source() {
        let copy = OwnCopy { uid: "u1".into(), name: "Mine".into(), standards: Standards::default(), source: Some("b1:s1".into()) };
        let text = shared_with(&Kept::Own(Box::new(copy.clone())));
        let v: Value = serde_json::from_str(&text).unwrap();
        assert!(v["standards"]["profile"]["own"].get("source").is_none(), "{v}");
        assert_eq!(
            parse_and_validate(&text, &crate::project::model::FakeDocument).unwrap().standards,
            Some(Kept::Own(Box::new(OwnCopy { source: None, ..copy })))
        );
    }

    #[test]
    fn a_shared_profile_is_one_a_fork_of_its_copy_takes() {
        let shared = parse_and_validate(&shared_with(&Kept::Builtin), &crate::project::model::FakeDocument).unwrap();
        for (key, _) in shared.documents(&crate::project::model::FakeDocument) {
            assert!(crate::project::copies::forked_keys(&crate::project::model::FakeDocument).contains(&key), "{key} is shared but a fork leaves it out");
        }
    }

    #[test]
    fn a_profile_this_build_cannot_read_back_is_not_shared() {
        for text in ["{damaged", r#"{"version": 9, "profile": "builtin"}"#] {
            let (_, storage) = project_storage();
            storage.remember(KEY, text);
            assert_eq!(
                compose(&storage, "Plateau", &default_area().to_query(), "0.97.0", "x", &[], &crate::project::model::FakeDocument),
                Err(ShareError::Unusable),
                "{text}"
            );
        }
    }

    #[test]
    fn an_older_share_has_no_profile() {
        let shared = parse_and_validate(&share_text(), &crate::project::model::FakeDocument).unwrap();
        assert_eq!(shared.standards, None);
        assert!(shared.documents(&crate::project::model::FakeDocument).iter().all(|(k, _)| *k != KEY));
    }

    #[test]
    fn a_damaged_profile_is_a_damaged_share() {
        assert_eq!(
            parse_and_validate(&with(&|v| v["standards"] = json!({"version": 1, "profile": 7})), &crate::project::model::FakeDocument),
            Err(ShareError::Damaged)
        );
        assert_eq!(
            parse_and_validate(&with(&|v| v["standards"] = json!({"version": 9, "profile": "builtin"})), &crate::project::model::FakeDocument),
            Err(ShareError::Newer)
        );
    }

    #[test]
    fn an_opened_copy_checks_with_the_sharers_profile() {
        let _r = model::activate_for_test("", Standards::default());
        let shared = parse_and_validate(&shared_with(&Kept::Shipped("qc-mtq".into())), &crate::project::model::FakeDocument).unwrap();
        let root: Rc<dyn Storage> = Rc::new(MemoryStorage::default());
        let docs = shared.documents(&crate::project::model::FakeDocument);
        let docs: Vec<(&str, &str)> = docs.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let id = crate::project::copies::keep(&root, super::TOKEN, &shared.name, &shared.area, &docs).unwrap();
        crate::standards::store::activate(Rc::new(cityloom_util_ports_model::scoped::ScopedStorage::new(root, &id)));
        assert_eq!(model::active_name(), Some(cityloom_util_text_model::said::Arg::Msg("standards-profile-qc-mtq")));
    }
}

// ---- the presentation (CLM-125) ----

fn presentation() -> Value {
    json!({"version": 1, "language": "fr", "title": "Rachel", "presenter": "A", "closing": "Merci", "after": null,
        "steps": [{"place": "w1", "title": "t", "line": "l", "photos": [], "later_in_step": 1}], "later": true})
}

#[test]
fn a_share_carries_the_presentation_and_a_copy_keeps_it() {
    let (memory, storage) = project_storage();
    memory.remember(PRESENTATION_KEY, &presentation().to_string());
    let text = compose(&storage, "Plateau", &default_area().to_query(), "0.97.0", "x", &[], &crate::project::model::FakeDocument).unwrap().text;
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["presentation"], presentation(), "the store's own document, a newer build's fields too");
    assert_eq!(v["format_version"], 1);
    let shared = parse_and_validate(&text, &crate::project::model::FakeDocument).unwrap();
    let docs = shared.documents(&crate::project::model::FakeDocument);
    assert_eq!(docs.iter().map(|(k, _)| *k).collect::<Vec<_>>(), [EDITS_KEY, RESTRICTIONS_KEY, PRESENTATION_KEY]);
    for (key, _) in &docs {
        assert!(crate::project::copies::forked_keys(&crate::project::model::FakeDocument).contains(key), "{key} is shared but a fork leaves it out");
    }
    let docs: Vec<(&str, &str)> = docs.iter().map(|(key, text)| (*key, text.as_str())).collect();
    let device: Rc<MemoryStorage> = Rc::new(MemoryStorage::default());
    let root: Rc<dyn Storage> = device.clone();
    let id = crate::project::copies::keep(&root, TOKEN, &shared.name, &shared.area, &docs).unwrap();
    let kept: Value = serde_json::from_str(&device.recall(&format!("{PRESENTATION_KEY}@{id}")).unwrap()).unwrap();
    assert_eq!(kept, presentation());
}

#[test]
fn a_share_without_one_has_no_presentation_field() {
    let (memory, storage) = project_storage();
    let area = default_area().to_query();
    // The bytes a share had before presentations.
    let before = json!({"kind": "cityloom-share", "format_version": 1, "app_version": "0.97.0", "created_at": "x",
        "project": {"name": "Plateau", "area": area}, "edits": edits(), "restrictions": rules()})
    .to_string();
    assert_eq!(compose(&storage, "Plateau", &area, "0.97.0", "x", &[], &crate::project::model::FakeDocument).unwrap().text, before);
    // A removed presentation leaves a blank document, which is none.
    memory.remember(PRESENTATION_KEY, &presentation().to_string());
    assert!(storage.remember(PRESENTATION_KEY, ""));
    assert_eq!(compose(&storage, "Plateau", &area, "0.97.0", "x", &[], &crate::project::model::FakeDocument).unwrap().text, before);
}

#[test]
fn a_share_refuses_a_presentation_it_cannot_carry_whole() {
    let (memory, storage) = project_storage();
    for unreadable in ["{not json", "{\"version\":2}"] {
        memory.remember(PRESENTATION_KEY, unreadable);
        assert_eq!(
            compose(&storage, "P", "q", "v", "t", &[], &crate::project::model::FakeDocument),
            Err(ShareError::Unusable),
            "{unreadable}: never shared without it"
        );
    }
    let mut big = presentation();
    big["pad"] = " ".repeat(model::MAX_BYTES).into();
    memory.remember(PRESENTATION_KEY, &big.to_string());
    assert_eq!(
        compose(&storage, "P", "q", "v", "t", &[], &crate::project::model::FakeDocument),
        Err(ShareError::TooLarge),
        "the limit holds with it, never cut"
    );
    assert_eq!(parse_and_validate(&with(&|v| v["presentation"] = json!("x")), &crate::project::model::FakeDocument), Err(ShareError::Damaged));
    assert!(
        parse_and_validate(&with(&|v| v["presentation"] = Value::Null), &crate::project::model::FakeDocument)
            .unwrap()
            .documents(&crate::project::model::FakeDocument)
            .iter()
            .all(|(k, _)| *k != PRESENTATION_KEY)
    );
}

// ---- a link that opens the presentation (CLM-128) ----

fn presentation_share() -> String {
    with(&|v| v["presentation"] = presentation())
}

/// Opens the link whose address has the query `search`, over the share `text`; where the page went.
fn opened_with(search: &str, text: String) -> Vec<String> {
    let t = test_ports_full();
    *t.page.path.borrow_mut() = format!("/share.html{search}");
    opened(&t, TOKEN, text);
    t.navigator.take_replaced()
}

#[test]
fn the_presentation_link_keeps_the_token_in_the_fragment() {
    let link = model::presentation_link("https://cityloom.example", TOKEN);
    assert_eq!(link, format!("https://cityloom.example/share.html?present=1#{TOKEN}"));
    assert!(model::opens_a_link(TOKEN, "?present=1") && model::opens_a_link("short", "?present=1"), "it is a share link as any other");
    assert!(model::opens_a_link("", "?present=1") && !model::opens_a_link("", "?project=p1&present=1"), "cut before its token, it is said not whole");
    assert!(!model::opens_a_link("account=signed-in", "?present=1"), "the sign-in's fragment");
    assert!(model::opens_presentation("?present=1") && model::opens_presentation("a=b&present=1"));
    for other in ["", "?", "?present=0", "?present", "?represent=1", "?present=10", "?project=p1"] {
        assert!(!model::opens_presentation(other), "{other}");
    }
}

#[test]
fn a_presentation_link_opens_the_present_page_read_only() {
    assert_eq!(opened_with("?present=1", presentation_share()), ["present.html?project=s1&view=1"]);
    assert_eq!(opened_with("", presentation_share()), ["map.html?project=s1&view=1"], "the design's own link still opens its map");
}

#[test]
fn a_presentation_link_to_a_share_without_one_opens_the_map() {
    assert_eq!(opened_with("?present=1", share_text()), ["map.html?project=s1&view=1"]);
}

#[test]
fn a_presentation_link_whose_photos_were_lost_leads_on_to_the_presentation() {
    let t = test_ports_full();
    *t.page.path.borrow_mut() = "/share.html?present=1".into();
    t.photos.set_full(true);
    let vm = opened(&t, TOKEN, pictured_share(&five(10)).text);
    assert!(t.navigator.take_replaced().is_empty(), "the page stays to say it");
    assert_eq!(vm.copy_href().as_deref(), Some("present.html?project=s1&view=1"));
    assert_eq!(vm.word(vm.copy_label()), "Open the presentation");

    let t = test_ports_full();
    t.photos.set_full(true);
    let vm = opened(&t, TOKEN, pictured_share(&five(10)).text);
    assert_eq!(vm.copy_href().as_deref(), Some("map.html?project=s1&view=1"));
    assert_eq!(vm.word(vm.copy_label()), "Open the shared design");
}

/// Makes a link of the project `vm` shares, which the server gives `token`.
fn make(vm: &Rc<ShareVm>, t: &TestPorts, token: &str) {
    vm.create();
    assert!(t.share.answer(ShareReply::Made(Ok(ShareMade { token: token.into(), expires_at: "2027-04-15T08:00:00.000Z".into() }))));
}

#[test]
fn deleting_a_link_with_a_presentation_says_that_both_links_end() {
    let (vm, t) = sharing(Locale::En);
    signed_in(&vm, &t, true);
    make(&vm, &t, TOKEN);
    vm.ask_delete(TOKEN);
    assert!(!vm.delete_question().unwrap().contains("presentation"));
    vm.cancel_delete();
    t.storage.remember(PRESENTATION_KEY, &presentation().to_string());
    make(&vm, &t, "presents");
    vm.ask_delete("presents");
    assert!(vm.delete_question().unwrap().contains("and its presentation link?"));
    t.storage.set_now(1_800_000_000_000 + 91 * 86_400_000);
    vm.cancel_delete();
    vm.ask_delete("presents");
    assert!(vm.delete_question().unwrap().starts_with("Delete the share link that expired on"), "neither opens any more");
}

#[test]
fn a_project_without_a_presentation_offers_no_presentation_link() {
    let (vm, t) = sharing(Locale::En);
    signed_in(&vm, &t, true);
    make(&vm, &t, TOKEN);
    assert_eq!(vm.links()[0].presentation, None);
}

/// A share is a snapshot: what its link can open is what it carried, whatever the project holds since.
#[test]
fn a_link_offers_the_presentation_its_share_carries_not_the_project_s_as_it_is_now() {
    let (vm, t) = sharing(Locale::En);
    signed_in(&vm, &t, true);
    make(&vm, &t, "before");
    t.storage.remember(PRESENTATION_KEY, &presentation().to_string());
    assert!(vm.links()[0].presentation.is_none(), "made before there was one: it would open the map");
    make(&vm, &t, TOKEN);
    assert!(t.ports.storage.remember(PRESENTATION_KEY, ""));
    make(&vm, &t, "after");
    let links = vm.links();
    assert_eq!(links.iter().map(|row| row.presentation.is_some()).collect::<Vec<_>>(), [false, true, false], "newest first");
    let row = links[1].presentation.as_ref().unwrap();
    assert_eq!(row.link, format!("{FAKE_ORIGIN}/share.html?present=1#{TOKEN}"));
    assert_eq!(
        (row.field_name.as_str(), row.copy_name.as_str()),
        ("Presentation link that works until April 15, 2027", "Copy presentation link that works until April 15, 2027")
    );
    t.storage.set_now(1_800_000_000_000 + 91 * 86_400_000);
    assert!(vm.links().iter().all(|row| row.presentation.is_none()), "an expired link opens nothing");
}

#[test]
fn the_presentation_link_is_a_labelled_field_and_a_copy_button_beside_the_design_s() {
    use leptos::prelude::*;
    for (locale, label, copy, name, hint) in [
        (
            Locale::En,
            "Presentation link",
            "Copy presentation link",
            "Presentation link that works until April 15, 2027",
            "Opens straight into the presentation, in its own language.",
        ),
        (
            Locale::FrCa,
            "Lien vers la présentation",
            "Copier le lien vers la présentation",
            "Lien vers la présentation, qui fonctionne jusqu’au 15 avril 2027",
            "Ouvre directement la présentation, dans sa propre langue.",
        ),
    ] {
        let (vm, t) = sharing(locale);
        t.storage.remember(PRESENTATION_KEY, &presentation().to_string());
        signed_in(&vm, &t, true);
        make(&vm, &t, TOKEN);
        let out = cityloom_util_view::testing::html(move || view! { <crate::share::view::ShareView vm=vm/> }.into_any());
        let id = format!("sharing-present-{TOKEN}");
        assert!(out.contains(&format!(r#"for="{id}""#)) && out.contains(&format!(r#"id="{id}""#)), "{out}");
        assert!(out.contains(&format!("{FAKE_ORIGIN}/share.html?present=1#{TOKEN}")), "{out}");
        assert!(out.contains(&format!(r#"id="sharing-link-{TOKEN}""#)), "beside the design's own link: {out}");
        assert_eq!(out.matches(r#"class="copy-button""#).count(), 2, "{out}");
        for words in [label, copy, hint, &format!(r#"aria-label="{name}""#)] {
            assert!(out.contains(words), "{words}: {out}");
        }
    }
}

// ---- the presentation's photos (CLM-125) ----

fn picture(id: &str, size: usize) -> Photo {
    Photo { id: id.into(), alt: format!("Photo {id}"), mime: "image/jpeg".into(), bytes: vec![7; size] }
}

/// A presentation whose two steps name `p-1`, `p-2`, `p-3` and then `p-4`, `p-5`.
fn pictured() -> Value {
    json!({"version": 1, "language": "en", "title": "Rachel", "presenter": "", "closing": "", "after": null, "steps": [
        {"place": "w1", "title": "", "line": "", "photos": ["p-1", "p-2", "p-3"]},
        {"place": "w2", "title": "", "line": "", "photos": ["p-4", "p-5"]}]})
}

fn five(size: usize) -> Vec<(String, Photo)> {
    // Out of order on purpose: the steps say the order.
    ["p-5", "p-4", "p-3", "p-2", "p-1"].iter().map(|id| (id.to_string(), picture(id, size))).collect()
}

fn pictured_share(photos: &[(String, Photo)]) -> model::Composed {
    let (memory, storage) = project_storage();
    memory.remember(PRESENTATION_KEY, &pictured().to_string());
    compose(&storage, "Plateau", &default_area().to_query(), "0.97.0", "x", photos, &crate::project::model::FakeDocument).unwrap()
}

fn carried(text: &str) -> Vec<String> {
    let v: Value = serde_json::from_str(text).unwrap();
    v["photos"].as_object().map(|photos| photos.keys().cloned().collect()).unwrap_or_default()
}

fn step_photos(document: &str) -> Vec<Vec<String>> {
    let v: Value = serde_json::from_str(document).unwrap();
    v["steps"].as_array().unwrap().iter().map(|step| serde_json::from_value(step["photos"].clone()).unwrap()).collect()
}

#[test]
fn a_share_with_photos_is_never_refused_for_photos_alone() {
    let (memory, storage) = project_storage();
    let mut big = pictured();
    big["pad"] = " ".repeat(model::MAX_BYTES - 100_000).into();
    memory.remember(PRESENTATION_KEY, &big.to_string());
    let area = default_area().to_query();
    let composed = compose(&storage, "Plateau", &area, "0.97.0", "x", &five(200_000), &crate::project::model::FakeDocument).expect("shared without them");
    assert_eq!((carried(&composed.text), composed.photos_left_out), (Vec::<String>::new(), 5));
    assert_eq!(
        composed.text,
        compose(&storage, "Plateau", &area, "0.97.0", "x", &[], &crate::project::model::FakeDocument).unwrap().text,
        "no empty `photos` field"
    );
    // One this device does not have counts as left out too.
    assert_eq!(pictured_share(&five(10)[..3]).photos_left_out, 2);
}

fn held(t: &TestPorts, prefix: &str) -> Vec<String> {
    let out = Rc::new(std::cell::RefCell::new(Vec::new()));
    let answer = out.clone();
    t.ports.photos.keys(prefix, Box::new(move |keys| *answer.borrow_mut() = keys));
    out.take()
}

fn opened(t: &TestPorts, token: &str, text: String) -> Rc<OpenVm> {
    *t.page.fragment.borrow_mut() = Some(token.to_string());
    let vm = OpenVm::new(t.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), crate::project::model::FakeDocument::handed());
    vm.start();
    assert!(t.share.answer(ShareReply::Opened(Ok(text))));
    vm
}

#[test]
fn opening_a_share_keeps_its_photos_under_the_copy() {
    let t = test_ports_full();
    opened(&t, TOKEN, pictured_share(&five(10)[2..]).text);
    assert_eq!(t.navigator.take_replaced(), ["map.html?project=s1&view=1"]);
    assert_eq!(held(&t, ""), ["s1:p-1", "s1:p-2", "s1:p-3"]);
    let kept = t.storage.recall("cityloom-presentation@s1").unwrap();
    assert_eq!(step_photos(&kept), [vec!["p-1", "p-2", "p-3"], vec!["p-4", "p-5"]], "what the link did not carry keeps its place");
}

#[test]
fn a_photo_the_browser_cannot_keep_is_said_and_its_reference_dropped() {
    let t = test_ports_full();
    t.photos.set_full(true);
    let vm = opened(&t, TOKEN, pictured_share(&five(10)).text);
    assert!(t.navigator.take_replaced().is_empty(), "the page stays to say it");
    assert_eq!(vm.message(), "The shared design is open, but this browser could not keep 5 of its photos.");
    assert_eq!(vm.copy_href().as_deref(), Some("map.html?project=s1&view=1"));
    assert_eq!(step_photos(&t.storage.recall("cityloom-presentation@s1").unwrap()), [Vec::<String>::new(), Vec::new()]);
}

#[test]
fn a_replaced_or_evicted_copy_takes_its_photos_with_it() {
    let t = test_ports_full();
    opened(&t, TOKEN, pictured_share(&five(10)).text);
    opened(&t, TOKEN, pictured_share(&five(10)[3..]).text);
    assert_eq!(held(&t, ""), ["s1:p-1", "s1:p-2"], "the same link again: only what it carries now");
    for n in 0..crate::project::copies::MAX_COPIES {
        opened(&t, &format!("{n}{}", &TOKEN[1..]), share_text());
    }
    assert_eq!(held(&t, ""), Vec::<String>::new(), "the oldest copy made room, photos and all");
}

#[test]
fn a_copy_that_is_not_kept_leaves_no_photo() {
    let t = test_ports_full();
    t.storage.refuse("cityloom-shared-copies");
    let vm = opened(&t, TOKEN, pictured_share(&five(10)).text);
    assert_eq!(vm.state(), Opening::Failed(ShareError::Storage));
    assert_eq!(held(&t, ""), Vec::<String>::new());
}

#[test]
fn the_share_page_carries_the_photos_and_says_how_many_it_left_out() {
    for (locale, one, many) in [
        (Locale::En, "Share link created. It works until April 15, 2027. 1 photo is not in this link.", "3 photos are not in this link."),
        (Locale::FrCa, "1 photo n’est pas dans ce lien.", "3 photos ne sont pas dans ce lien."),
    ] {
        for (kept, expected) in [(4, one), (2, many)] {
            let (vm, t) = sharing(locale);
            t.storage.remember(PRESENTATION_KEY, &pictured().to_string());
            for n in 1..=kept {
                t.ports.photos.put(&format!("first:p-{n}"), picture(&format!("p-{n}"), 10), Box::new(|_| {}));
            }
            signed_in(&vm, &t, true);
            vm.create();
            let calls = t.share.calls();
            let [ShareCall::Create(body)] = calls.as_slice() else { panic!("{calls:?}") };
            assert_eq!(carried(body).len(), kept);
            assert!(t.share.answer(ShareReply::Made(Ok(ShareMade { token: TOKEN.into(), expires_at: "2027-04-15T08:00:00.000Z".into() }))));
            let said = t.announcer.take().join(" ");
            assert!(said.contains(expected), "{said}");
            assert!(vm.outcome().unwrap().0.contains(expected));
        }
    }
}

#[test]
fn photos_left_under_a_copy_that_was_never_listed_are_swept() {
    let t = test_ports_full();
    for key in ["s-dead:p-9", "s7:p-9", "first:p-own", "p1:p-own"] {
        t.ports.photos.put(key, picture("p-9", 3), Box::new(|_| {}));
    }
    opened(&t, TOKEN, pictured_share(&five(10)[3..]).text);
    assert_eq!(held(&t, ""), ["first:p-own", "p1:p-own", "s1:p-1", "s1:p-2"]);
}

#[test]
fn a_replaced_copy_does_not_keep_the_old_picture_of_one_it_could_not_put() {
    let t = test_ports_full();
    opened(&t, TOKEN, pictured_share(&five(10)).text);
    t.photos.set_full(true);
    opened(&t, TOKEN, pictured_share(&five(20)).text);
    assert_eq!(held(&t, ""), Vec::<String>::new());
}

/// A photo store that lists its keys only when the test says.
#[derive(Default)]
struct LateKeys {
    kept: std::rc::Rc<cityloom_util_ports_model::ports::MemoryPhotos>,
    waiting: std::cell::RefCell<Vec<Box<dyn FnOnce()>>>,
}

impl PhotoStore for LateKeys {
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
        self.kept.remove(key, done);
    }
    fn keys(&self, prefix: &str, done: Box<dyn FnOnce(Vec<String>)>) {
        let (kept, prefix) = (self.kept.clone(), prefix.to_string());
        self.waiting.borrow_mut().push(Box::new(move || kept.keys(&prefix, done)));
    }
}

/// Another tab lists a copy of its own while this one waits for the store's keys: that copy keeps its photos.
#[test]
fn a_copy_listed_while_the_sweep_waits_keeps_its_photos() {
    let t = test_ports_full();
    let store = Rc::new(LateKeys::default());
    let mut ports = t.ports.clone();
    ports.photos = store.clone();
    *t.page.fragment.borrow_mut() = Some(TOKEN.to_string());
    let vm = OpenVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En), crate::project::model::FakeDocument::handed());
    vm.start();
    assert!(t.share.answer(ShareReply::Opened(Ok(pictured_share(&five(10)[3..]).text))));
    let storage: Rc<dyn Storage> = t.storage.clone();
    let other = crate::project::copies::keep(&storage, "another", "B", &default_area().to_query(), &[]).unwrap();
    store.put(&format!("{other}:p-theirs"), picture("p-theirs", 3), Box::new(|_| {}));
    for answer in store.waiting.take() {
        answer();
    }
    let kept = Rc::new(std::cell::RefCell::new(Vec::new()));
    let answer = kept.clone();
    store.kept.keys("", Box::new(move |keys| *answer.borrow_mut() = keys));
    assert_eq!(kept.take(), ["s1:p-1", "s1:p-2", &format!("{other}:p-theirs")]);
    assert_eq!(t.navigator.take_replaced(), ["map.html?project=s1&view=1"]);
}

/// The standards profile (CLM-113) counts against the share's limit as the rest does: a photo that would fit without it
/// is left out, the profile travels whole, and what opens the link gets the profile and the photos carried.
#[test]
fn a_share_counts_the_profile_against_the_limit_and_drops_only_photos() {
    use crate::standards::per_project::{self, Kept, OwnCopy, Read};

    let profile = Kept::Own(Box::new(OwnCopy { uid: "u1".into(), name: "n".repeat(60), standards: Default::default(), source: None }));
    let photos = [("p-1".to_string(), picture("p-1", 1_000)), ("p-2".to_string(), picture("p-2", 100_000))];
    let area = default_area().to_query();
    let composed = |kept: Option<&Kept>, pad: usize| {
        let (memory, storage) = project_storage();
        let mut doc = pictured();
        doc["steps"] = json!([{"place": "w1", "title": "", "line": "", "photos": ["p-1", "p-2"]}]);
        doc["pad"] = " ".repeat(pad).into();
        memory.remember(PRESENTATION_KEY, &doc.to_string());
        if let Some(kept) = kept {
            per_project::keep(&*storage, kept).unwrap();
        }
        compose(&storage, "Plateau", &area, "0.97.0", "x", &photos, &crate::project::model::FakeDocument).unwrap()
    };
    // Padded so that, with no profile, both photos fit with 10 bytes to spare.
    let pad = model::MAX_BYTES - composed(None, 0).text.len() - 10;
    let without = composed(None, pad);
    assert_eq!((without.text.len(), without.photos_left_out), (model::MAX_BYTES - 10, 0), "the premise");

    let with_profile = composed(Some(&profile), pad);
    assert!(with_profile.text.len() <= model::MAX_BYTES);
    assert_eq!((carried(&with_profile.text), with_profile.photos_left_out), (vec!["p-1".to_string()], 1));
    let v: Value = serde_json::from_str(&with_profile.text).unwrap();
    assert_eq!(v["standards"], per_project::document(&profile), "the profile is whole");

    let t = test_ports_full();
    opened(&t, TOKEN, with_profile.text);
    let root: Rc<dyn Storage> = t.storage.clone();
    let read = |id: &str| per_project::read(&cityloom_util_ports_model::scoped::ScopedStorage::new(root.clone(), id));
    assert_eq!(read("s1"), Read::Kept(profile.clone()), "the opened copy");
    assert_eq!(held(&t, ""), ["s1:p-1"]);

    let out = Rc::new(std::cell::RefCell::new(None));
    let answer = out.clone();
    crate::project::copies::fork(
        &root,
        &t.ports.photos,
        &crate::project::model::FakeDocument::handed(),
        "s1",
        Box::new(move |forked| *answer.borrow_mut() = Some(forked)),
    );
    let forked = out.take().expect("answered").expect("forked");
    let id = forked.project.id;
    assert_eq!(read(&id), Read::Kept(profile), "the forked copy");
    assert_eq!(forked.photos_lost, 1, "the one the link did not carry");
    assert_eq!(held(&t, &id), [format!("{id}:p-1")]);
}
