//! The header's sign-in state: who is signed in, what the Sign in button offers, and what the address says happened
//! on the way back from a provider (`#account=<outcome>`). The view binds to this and decides nothing.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use leptos::prelude::*;

use crate::shared::i18n::{Args, I18n};
use crate::shared::ports::{AccountError, Ports, ProviderInfo};
use crate::sync::SyncVm;

#[derive(Clone, Debug, PartialEq)]
pub enum Session {
    Loading,
    SignedOut,
    Unavailable,
    SignedIn { name: String },
}

/// Where focus should go after the menu's button was hidden under it. The view-model cannot touch the page, so
/// the view moves focus when `SessionVm::focus_request` changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    None,
    /// The session button, which is showing.
    Button,
    /// The page's main landmark: the button is not shown.
    Page,
}

/// The outcomes the server puts in the address, and the message that says each.
const OUTCOMES: [(&str, &str); 7] = [
    ("new", "session-outcome-new"),
    ("signed-in", "session-outcome-signed-in"),
    ("linked", "session-outcome-linked"),
    ("already-linked", "session-outcome-already-linked"),
    ("conflict", "session-outcome-conflict"),
    ("cancelled", "session-outcome-cancelled"),
    ("failed", "session-outcome-failed"),
];

/// The message and the provider's name an address fragment such as `account=conflict&provider=google` means.
fn outcome_of(fragment: &str) -> Option<(&'static str, Option<&'static str>)> {
    let mut parts = fragment.split('&');
    let outcome = parts.next()?.strip_prefix("account=")?;
    let key = OUTCOMES.iter().find(|(o, _)| *o == outcome)?.1;
    let provider = parts.find_map(|p| p.strip_prefix("provider=")).and_then(provider_name);
    // The sentence names the provider; without a known one it would read "This  account", so the generic sentence is
    // said. A slug nobody knows is never read out: a crafted link must not put its own text in the app's voice.
    let key = if key == "session-outcome-conflict" && provider.is_none() { "session-outcome-conflict-any" } else { key };
    Some((key, provider))
}

/// The brand name of a provider the server offers, which is not translated; None for any other slug.
fn provider_name(slug: &str) -> Option<&'static str> {
    Some(match slug {
        "osm" => "OpenStreetMap",
        "google" => "Google",
        "microsoft" => "Microsoft",
        "apple" => "Apple",
        // The server's test providers (cityloom_server/src/fake_provider.rs).
        "fake" => "fake",
        "fake-apple" => "fake-apple",
        _ => return None,
    })
}

pub fn encode_component(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Whether the button is shown: not while unknown, and signed out only when there is a provider to offer.
fn shown(state: &Session, has_providers: bool) -> bool {
    match state {
        Session::Loading => false,
        Session::SignedOut => has_providers,
        Session::Unavailable | Session::SignedIn { .. } => true,
    }
}

pub struct SessionVm {
    ports: Ports,
    i18n: Rc<I18n>,
    state: ArcRwSignal<Session>,
    providers: ArcRwSignal<Vec<ProviderInfo>>,
    started: Cell<bool>,
    /// `/api/me` has been asked and not answered.
    asking: Cell<bool>,
    /// How many times focus was asked for, and where to.
    focus: ArcRwSignal<(u32, Focus)>,
    sync: RefCell<Option<Rc<SyncVm>>>,
}

impl SessionVm {
    pub fn new(ports: Ports, i18n: Rc<I18n>) -> Rc<SessionVm> {
        Rc::new(SessionVm {
            ports,
            i18n,
            state: ArcRwSignal::new(Session::Loading),
            providers: ArcRwSignal::new(Vec::new()),
            started: Cell::new(false),
            asking: Cell::new(false),
            focus: ArcRwSignal::new((0, Focus::None)),
            sync: RefCell::new(None),
        })
    }

    /// The page's sync: told who is signed in and whether their work is stored on the server, and stopped on sign-out.
    pub fn set_sync(self: &Rc<Self>, sync: Rc<SyncVm>) {
        // The server answers for the cookie's account: when that is not the one this page believes in, ask again.
        let weak = Rc::downgrade(self);
        sync.on_account_changed(Box::new(move || {
            if let Some(vm) = weak.upgrade() {
                vm.ask_me();
            }
        }));
        *self.sync.borrow_mut() = Some(sync);
    }

    /// What the menu says of the sync ("Synced", "Not synced yet"), None while nothing is synced. Tracked.
    pub fn sync_status(&self) -> Option<String> {
        self.sync.borrow().as_ref().and_then(|s| s.status_text())
    }

    fn say(&self, key: &str) {
        self.ports.announcer.say(&self.i18n.tr_now(key, &Args::new()));
    }

    pub fn start(self: &Rc<Self>) {
        if self.started.replace(true) {
            return;
        }
        if let Some((key, provider)) = self.ports.page.take_fragment().as_deref().and_then(outcome_of) {
            let args = Args::new().str("provider", provider.unwrap_or_default());
            self.ports.announcer.say(&self.i18n.tr_now(key, &args));
        }
        self.ask_me();
    }

    /// Asks who is signed in, and tells the sync. One question at a time.
    fn ask_me(self: &Rc<Self>) {
        if self.asking.replace(true) {
            return;
        }
        let vm = self.clone();
        self.ports.account.me(Box::new(move |me| {
            vm.asking.set(false);
            match me {
                Ok(me) => {
                    vm.state.set(Session::SignedIn { name: me.display_name.clone() });
                    let sync = vm.sync.borrow().clone();
                    if let Some(sync) = sync {
                        sync.known(&me);
                    }
                }
                Err(AccountError::SignedOut) => {
                    let sync = vm.sync.borrow().clone();
                    if let Some(sync) = sync {
                        sync.stop();
                    }
                    vm.load_providers(false);
                }
                Err(_) => vm.state.set(Session::Unavailable),
            }
        }));
    }

    /// The network returned or the tab shows again: a page that could not learn who is signed in (it was opened
    /// offline) asks again, and the sync starts when the answer is a person who stores their work on the server.
    pub fn recheck(self: &Rc<Self>) {
        if self.state.get_untracked() == Session::Unavailable {
            self.ask_me();
        }
    }

    /// Asks for the providers; with `refocus`, focus then goes to where the person's menu was.
    fn load_providers(self: &Rc<Self>, refocus: bool) {
        let vm = self.clone();
        self.ports.account.providers(Box::new(move |list| {
            match list {
                Ok(list) => {
                    vm.providers.set(list);
                    vm.state.set(Session::SignedOut);
                }
                Err(_) => vm.state.set(Session::Unavailable),
            }
            if refocus {
                vm.ask_focus(if vm.visible_now() { Focus::Button } else { Focus::Page });
            }
        }));
    }

    fn ask_focus(&self, to: Focus) {
        self.focus.update(|f| *f = (f.0 + 1, to));
    }

    /// Where focus is asked to go, with a count so that asking twice for the same place is seen; tracked.
    pub fn focus_request(&self) -> (u32, Focus) {
        self.focus.get()
    }

    fn visible_now(&self) -> bool {
        shown(&self.state.get_untracked(), !self.providers.get_untracked().is_empty())
    }

    pub fn state(&self) -> Session {
        self.state.get()
    }

    pub fn providers(&self) -> Vec<ProviderInfo> {
        self.providers.get()
    }

    pub fn visible(&self) -> bool {
        shown(&self.state.get(), !self.providers.get().is_empty())
    }

    /// Whether the box keeps its place in the header without being seen: while it is not known whether there is
    /// anything to sign in to, so that Settings, Help and Share do not move when the answer comes.
    pub fn pending(&self) -> bool {
        self.state.get() == Session::Loading
    }

    pub fn label(&self) -> String {
        match self.state.get() {
            Session::SignedIn { name } => name,
            _ => self.i18n.tr("session-sign-in", &Args::new()),
        }
    }

    pub fn title(&self) -> String {
        match self.state.get() {
            Session::Unavailable => self.i18n.tr("session-unavailable", &Args::new()),
            _ => String::new(),
        }
    }

    pub fn i18n(&self) -> Rc<I18n> {
        self.i18n.clone()
    }

    pub fn sign_in(&self, slug: &str) {
        self.ports.navigator.go(&format!("/auth/{slug}/start?return={}", encode_component(&self.ports.page.path())));
    }

    pub fn sign_out(self: &Rc<Self>) {
        let vm = self.clone();
        self.ports.account.sign_out(Box::new(move |done| match done {
            // A session that was already over (another tab signed out) is the outcome the person asked for.
            Ok(()) | Err(AccountError::SignedOut) => {
                if let Some(sync) = vm.sync.borrow().clone() {
                    sync.stop();
                }
                vm.state.set(Session::SignedOut);
                vm.say("session-signed-out");
                // The Account page has nothing to show a signed-out person: leave it for the home page.
                if vm.ports.page.path().starts_with("/account.html") {
                    vm.ports.navigator.go("/index.html");
                } else {
                    vm.load_providers(true);
                }
            }
            Err(_) => {
                vm.say("session-sign-out-failed");
                vm.ask_focus(Focus::Button);
            }
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::i18n::Locale;
    use crate::shared::ports::{AccountCall, AccountError, AccountReply, LinkedIdentity, Me, TestPorts, test_ports_full};

    fn vm(locale: Locale) -> (Rc<SessionVm>, TestPorts) {
        let t = test_ports_full();
        (SessionVm::new(t.ports.clone(), crate::shared::testing::i18n_for(locale)), t)
    }

    fn me(name: &str) -> Me {
        Me {
            id: "u".into(),
            display_name: name.into(),
            store_on_server: None,
            identities: vec![LinkedIdentity { id: "ab".into(), provider: "google".into(), label: None, created_at: String::new() }],
        }
    }

    fn providers(slugs: &[&str]) -> Vec<ProviderInfo> {
        slugs.iter().map(|s| ProviderInfo { slug: s.to_string(), name: s.to_uppercase() }).collect()
    }

    #[test]
    fn a_person_who_stores_their_work_on_the_server_starts_the_sync_and_signing_out_stops_it() {
        use crate::shared::ports::{WorkAsk, WorkCall, WorkPage, WorkReply};
        crate::sync::hub::reset();
        let (vm, t) = vm(Locale::En);
        vm.set_sync(crate::sync::SyncVm::new(t.ports.clone(), crate::shared::testing::i18n_for(Locale::En), std::rc::Rc::new(crate::record_sources())));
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
        use crate::shared::ports::{WorkAsk, WorkCall, WorkPage, WorkReply};
        crate::sync::hub::reset();
        let (vm, t) = vm(Locale::En);
        vm.set_sync(crate::sync::SyncVm::new(t.ports.clone(), crate::shared::testing::i18n_for(Locale::En), std::rc::Rc::new(crate::record_sources())));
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
            vm.set_sync(crate::sync::SyncVm::new(t.ports.clone(), crate::shared::testing::i18n_for(Locale::En), std::rc::Rc::new(crate::record_sources())));
            vm.start();
            t.account.answer(AccountReply::Me(Ok(Me { store_on_server: choice, ..me("Ada") })));
            assert_eq!((t.work.calls(), vm.sync_status()), (vec![], None), "{choice:?}");
        }
    }

    #[test]
    fn it_asks_who_is_signed_in_once_and_is_hidden_until_it_knows() {
        let (vm, t) = vm(Locale::En);
        assert_eq!((vm.state(), vm.visible()), (Session::Loading, false));
        vm.start();
        vm.start();
        assert_eq!(t.account.calls(), [AccountCall::Me], "once, however often it is started");
        assert!(!vm.visible());
    }

    #[test]
    fn it_keeps_its_place_in_the_header_only_while_it_is_loading() {
        let (vm, t) = vm(Locale::En);
        assert_eq!((vm.pending(), vm.visible(), vm.label()), (true, false, "Sign in".to_string()));
        vm.start();
        t.account.answer(AccountReply::Me(Err(AccountError::SignedOut)));
        t.account.answer(AccountReply::Providers(Ok(vec![])));
        assert_eq!((vm.state(), vm.pending(), vm.visible()), (Session::SignedOut, false, false), "nothing to offer: no place kept");
    }

    #[test]
    fn a_signed_in_person_sees_their_name_and_no_provider_list_is_asked() {
        let (vm, t) = vm(Locale::En);
        vm.start();
        t.account.answer(AccountReply::Me(Ok(me("Ada"))));
        assert_eq!((vm.state(), vm.label(), vm.visible(), vm.title()), (Session::SignedIn { name: "Ada".into() }, "Ada".into(), true, String::new()));
        assert!(t.account.calls().is_empty());
    }

    #[test]
    fn a_signed_out_person_is_offered_the_providers_the_server_lists() {
        let (vm, t) = vm(Locale::En);
        vm.start();
        t.account.answer(AccountReply::Me(Err(AccountError::SignedOut)));
        assert_eq!(t.account.calls(), [AccountCall::Providers]);
        assert!(!vm.visible(), "not until the providers are known");
        t.account.answer(AccountReply::Providers(Ok(providers(&["google", "osm"]))));
        assert_eq!((vm.state(), vm.visible(), vm.label()), (Session::SignedOut, true, "Sign in".into()));
        assert_eq!(vm.providers().iter().map(|p| p.slug.as_str()).collect::<Vec<_>>(), ["google", "osm"]);
    }

    #[test]
    fn with_no_provider_to_offer_there_is_no_button() {
        let (vm, t) = vm(Locale::En);
        vm.start();
        t.account.answer(AccountReply::Me(Err(AccountError::SignedOut)));
        t.account.answer(AccountReply::Providers(Ok(vec![])));
        assert_eq!((vm.state(), vm.visible()), (Session::SignedOut, false));
    }

    #[test]
    fn a_server_that_cannot_answer_marks_the_account_unavailable_without_a_word_said() {
        for failure in [AccountError::Unavailable, AccountError::Refused, AccountError::NotFound] {
            let (vm, t) = vm(Locale::En);
            vm.start();
            t.account.answer(AccountReply::Me(Err(failure)));
            assert_eq!((vm.state(), vm.visible()), (Session::Unavailable, true), "{failure:?}");
            assert_eq!(vm.title(), "Sign-in is not available right now.");
            assert!(t.announcer.take().is_empty(), "nothing interrupts the person");
            assert!(t.account.calls().is_empty());
        }
        let (vm, t) = vm(Locale::En);
        vm.start();
        t.account.answer(AccountReply::Me(Err(AccountError::SignedOut)));
        t.account.answer(AccountReply::Providers(Err(AccountError::Unavailable)));
        assert_eq!(vm.state(), Session::Unavailable);
    }

    #[test]
    fn choosing_a_provider_goes_to_its_start_with_the_page_to_come_back_to() {
        let (vm, t) = vm(Locale::En);
        *t.page.path.borrow_mut() = "/street.html?street=7".into();
        vm.sign_in("google");
        assert_eq!(t.navigator.take(), ["/auth/google/start?return=%2Fstreet.html%3Fstreet%3D7"]);
    }

    #[test]
    fn encoding_leaves_only_the_unreserved_characters() {
        assert_eq!(encode_component("/a b?c=d&e#é"), "%2Fa%20b%3Fc%3Dd%26e%23%C3%A9");
        assert_eq!(encode_component("AZaz09-_.~"), "AZaz09-_.~");
    }

    #[test]
    fn every_outcome_in_the_address_is_announced_once_in_the_language_of_the_page_and_removed() {
        let cases = [
            ("account=new", "Signed in. Choose where your work is kept.", "Votre session est ouverte. Choisissez où votre travail est conservé."),
            ("account=signed-in", "Signed in.", "Votre session est ouverte."),
            ("account=linked", "Account linked.", "Compte associé."),
            ("account=already-linked", "That account is already linked to yours.", "Ce compte est déjà associé au vôtre."),
            (
                "account=conflict&provider=google",
                "This Google account is already linked to another CityLoom account.",
                "Ce compte Google est déjà associé à un autre compte CityLoom.",
            ),
            (
                "account=conflict&provider=fake",
                "This fake account is already linked to another CityLoom account.",
                "Ce compte fake est déjà associé à un autre compte CityLoom.",
            ),
            // A slug the app does not know is never read out.
            (
                "account=conflict&provider=evil%20text",
                "This account is already linked to another CityLoom account.",
                "Ce compte est déjà associé à un autre compte CityLoom.",
            ),
            (
                "account=conflict&provider=Google",
                "This account is already linked to another CityLoom account.",
                "Ce compte est déjà associé à un autre compte CityLoom.",
            ),
            // An address with no provider in it (an older server, a hand-edited link) gets the generic sentence, not "This  account".
            ("account=conflict", "This account is already linked to another CityLoom account.", "Ce compte est déjà associé à un autre compte CityLoom."),
            (
                "account=conflict&provider=",
                "This account is already linked to another CityLoom account.",
                "Ce compte est déjà associé à un autre compte CityLoom.",
            ),
            ("account=cancelled", "Sign-in cancelled.", "Connexion annulée."),
            ("account=failed", "Sign-in failed. Try again.", "La connexion a échoué. Réessayez."),
        ];
        for (fragment, en, fr) in cases {
            for (locale, expected) in [(Locale::En, en), (Locale::FrCa, fr)] {
                let (vm, t) = vm(locale);
                *t.page.fragment.borrow_mut() = Some(fragment.into());
                vm.start();
                assert_eq!(t.announcer.take(), [expected], "{fragment} in {locale:?}");
                assert_eq!(t.page.fragment.borrow().clone(), None, "the fragment is removed");
            }
        }
    }

    #[test]
    fn a_fragment_that_is_not_an_outcome_is_left_unsaid() {
        for fragment in ["account=surprise", "street=7", "account", "", "account=&provider=x"] {
            let (vm, t) = vm(Locale::En);
            *t.page.fragment.borrow_mut() = Some(fragment.into());
            vm.start();
            assert!(t.announcer.take().is_empty(), "{fragment:?}");
        }
    }

    #[test]
    fn the_outcome_is_announced_even_when_the_server_does_not_answer() {
        let (vm, t) = vm(Locale::En);
        *t.page.fragment.borrow_mut() = Some("account=cancelled".into());
        vm.start();
        t.account.answer(AccountReply::Me(Err(AccountError::Unavailable)));
        assert_eq!(t.announcer.take(), ["Sign-in cancelled."]);
    }

    #[test]
    fn signing_out_ends_the_session_and_says_so_and_a_failure_keeps_the_person_signed_in() {
        let (vm, t) = vm(Locale::En);
        vm.start();
        t.account.answer(AccountReply::Me(Ok(me("Ada"))));
        vm.sign_out();
        assert_eq!(t.account.calls(), [AccountCall::SignOut]);
        t.account.answer(AccountReply::Done(Err(AccountError::Unavailable)));
        assert_eq!(vm.state(), Session::SignedIn { name: "Ada".into() });
        assert_eq!(t.announcer.take(), ["Sign-out failed. Try again."]);
        vm.sign_out();
        t.account.answer(AccountReply::Done(Ok(())));
        assert_eq!(vm.state(), Session::SignedOut);
        assert_eq!(t.announcer.take(), ["Signed out."]);
        assert_eq!(t.account.calls(), [AccountCall::Providers], "the providers to sign in with are asked for");
    }

    #[test]
    fn signing_out_on_the_account_page_leaves_it_for_the_home_page() {
        let (vm, t) = vm(Locale::En);
        *t.page.path.borrow_mut() = "/account.html".into();
        vm.start();
        t.account.answer(AccountReply::Me(Ok(me("Ada"))));
        vm.sign_out();
        t.account.answer(AccountReply::Done(Ok(())));
        assert_eq!(t.navigator.take(), ["/index.html"]);
        assert!(t.account.calls().is_empty(), "no providers are asked for on the way out");
    }

    #[test]
    fn a_sign_out_that_finds_the_session_already_over_ends_signed_out() {
        let (vm, t) = vm(Locale::En);
        vm.start();
        t.account.answer(AccountReply::Me(Ok(me("Ada"))));
        vm.sign_out();
        t.account.answer(AccountReply::Done(Err(AccountError::SignedOut)));
        assert_eq!(vm.state(), Session::SignedOut);
        assert_eq!(t.announcer.take(), ["Signed out."]);
        assert_eq!(t.account.calls(), [AccountCall::Providers]);
    }

    #[test]
    fn focus_goes_back_to_the_button_after_a_failed_sign_out_and_after_a_sign_out_that_leaves_it_showing() {
        let (vm, t) = vm(Locale::En);
        vm.start();
        t.account.answer(AccountReply::Me(Ok(me("Ada"))));
        assert_eq!(vm.focus_request(), (0, Focus::None));
        vm.sign_out();
        t.account.answer(AccountReply::Done(Err(AccountError::Unavailable)));
        assert_eq!(vm.focus_request(), (1, Focus::Button));
        vm.sign_out();
        t.account.answer(AccountReply::Done(Ok(())));
        assert_eq!(vm.focus_request(), (1, Focus::Button), "not before the providers are known");
        t.account.answer(AccountReply::Providers(Ok(providers(&["google"]))));
        assert_eq!(vm.focus_request(), (2, Focus::Button));
    }

    #[test]
    fn focus_goes_to_the_page_when_signing_out_leaves_no_button() {
        let (vm, t) = vm(Locale::En);
        vm.start();
        t.account.answer(AccountReply::Me(Ok(me("Ada"))));
        vm.sign_out();
        t.account.answer(AccountReply::Done(Ok(())));
        t.account.answer(AccountReply::Providers(Ok(vec![])));
        assert_eq!(vm.focus_request(), (1, Focus::Page));
    }

    #[test]
    fn the_words_follow_the_language() {
        let (vm, _) = vm(Locale::FrCa);
        assert_eq!(vm.label(), "Se connecter");
    }
}
