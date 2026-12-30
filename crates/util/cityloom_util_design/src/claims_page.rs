//! What the street's and the junction's view-models share to be the claims panel's host (CLM-121): a page gives the
//! claims its design shown offers and keeps a choice for that design (`ClaimsPage`); this holds the choice as kept, says
//! each command, and says once the edits have settled which chosen claims an edit hid or brought back. Every
//! `ClaimsPage` is a `ClaimsHost`. The choice is written beside the design, never through its editor, so choosing a
//! claim is no step of the history.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use leptos::prelude::*;

use cityloom_util_design_model::claims::{Choice, Claim, ClaimKey, Shown, shown, with_meets};
use cityloom_util_design_model::place_facts::TransitCopy;
use cityloom_util_ports_model::ports::Scheduler;
use cityloom_util_text_model::i18n::{Args, I18n};
use cityloom_util_text_model::said::{Arg, Said, say_now};
use cityloom_util_text_model::units::Units;

/// What the claims panel (`claims_view::ClaimsPanel`) asks of the page it is on: the street's and the junction's
/// view-models implement it over the design shown. Every command says what it did in the page's live region and
/// keeps the choice; on a page shown read-only it is refused as every edit is.
pub trait ClaimsHost {
    fn i18n(&self) -> Rc<I18n>;
    fn units(&self) -> Units;
    fn read_only(&self) -> bool;
    /// Tracked: the claims of the design shown, against Before.
    fn shown(&self) -> Shown;
    /// Chooses `key`, last. Whether it was chosen.
    fn choose(&self, key: ClaimKey) -> bool;
    /// No longer chooses `key`. Whether it was dropped.
    fn drop_claim(&self, key: ClaimKey) -> bool;
    /// Moves `key` one place earlier (`by` < 0) or later. Whether it moved.
    fn move_claim(&self, key: ClaimKey, by: i32) -> bool;
    /// Sets the advocate's words on `key`. Whether they were kept (unchanged words are kept too).
    fn set_note(&self, key: ClaimKey, text: &str) -> bool;
    /// Tracked: why the words last typed for `key` were refused, until words are taken for it or the choice is reloaded.
    fn note_refused(&self, key: ClaimKey) -> Option<Said>;
    /// Tracked: where the design keeps timetable figures and the schedule they came from has been replaced, the oldest
    /// date only they have, then the oldest only the current facts have (`TransitCopy::replaced_by`). `None` while
    /// facts are unavailable.
    fn replaced(&self) -> Option<(Option<String>, Option<String>)>;
    /// Takes the current figures in place of the ones kept, where they were replaced. Whether they were taken.
    fn update_figures(&self) -> bool;
    /// Tracked: for the view to call whenever the facts change, so that the claims they hide or bring back are not
    /// said as an edit's doing.
    fn follow_facts(&self);
}

/// How long after the last edit the claims it hid or brought back are said, in milliseconds: the street's summary of
/// a change waits as long. Said at once, they would take the place of the edit's own words in the live region, which
/// keeps only the last thing said.
pub const SETTLE_MS: u32 = 600;

/// A page's choice of claims for the design shown, as kept; the chosen claims hidden when last said; the timer that
/// says a change in them.
#[derive(Default)]
pub struct ClaimsState {
    choice: ArcRwSignal<Option<Choice>>,
    /// The claim whose words were last refused, and why; its field says so.
    refused: ArcRwSignal<Option<(ClaimKey, Said)>>,
    hidden: RefCell<Vec<ClaimKey>>,
    /// What was hidden when last looked at, and the facts then, so that what new facts change is told from what an
    /// edit still waiting to be said did.
    latest: RefCell<Vec<ClaimKey>>,
    seen: RefCell<Option<TransitCopy>>,
    timer: Cell<Option<u32>>,
}

/// What a page gives to host the claims panel.
pub trait ClaimsPage: Sized + 'static {
    fn i18n(&self) -> Rc<I18n>;
    /// Tracked.
    fn units(&self) -> Units;
    fn units_now(&self) -> Units;
    fn read_only(&self) -> bool;
    /// Says so, and is true, where the page is shown read-only.
    fn refuse_read_only(&self) -> bool;
    /// Tracked: the claims of the design shown against Before, in the fixed order; none where there is no Before.
    fn offered_claims(&self) -> Vec<Claim>;
    fn claims_state(&self) -> &ClaimsState;
    /// Keeps `choice` for the design shown, after what waits to be kept of the design itself. Whether it was kept.
    fn keep_choice(&self, choice: &Choice) -> bool;
    fn announce(&self, text: &str);
    fn scheduler(&self) -> Rc<dyn Scheduler>;
    fn me(&self) -> Weak<Self>;
    /// Tracked: the facts of the place as they are now (`PlaceTransit::current`).
    fn current_transit(&self) -> Option<TransitCopy>;
    /// Tracked: whether the server has answered for them (`PlaceTransit::confirmed`).
    fn transit_confirmed(&self) -> bool;

    /// Tracked: the facts the claims of the design shown are made from: the copy its choice keeps, else the current ones.
    fn facts(&self) -> Option<TransitCopy> {
        let kept = self.claims_state().choice.with(|choice| choice.as_ref().and_then(|c| c.transit.clone()));
        kept.or_else(|| self.current_transit())
    }
}

/// Takes `choice` as the one kept for the design shown (when the page opens, shows another design, or the sync brings
/// its record); what is hidden then is not news.
pub fn reload<P: ClaimsPage>(page: &P, choice: Option<Choice>) {
    page.claims_state().choice.set(choice);
    page.claims_state().refused.set(None);
    settle(page);
}

/// After an edit: says, once the edits have settled, which chosen claims it hid or brought back. Nothing is written.
pub fn watch<P: ClaimsPage>(page: &P) {
    let state = page.claims_state();
    cancel(page);
    *state.latest.borrow_mut() = shown_now(page).hidden;
    let me = page.me();
    let id = page.scheduler().after(
        SETTLE_MS,
        Box::new(move || {
            if let Some(page) = me.upgrade() {
                page.claims_state().timer.set(None);
                say_hidden_change(&*page);
            }
        }),
    );
    state.timer.set(Some(id));
}

fn cancel<P: ClaimsPage>(page: &P) {
    if let Some(id) = page.claims_state().timer.take() {
        page.scheduler().cancel(id);
    }
}

/// Takes what is hidden now as said, and drops a change waiting to be said.
fn settle<P: ClaimsPage>(page: &P) {
    cancel(page);
    let (state, hidden) = (page.claims_state(), shown_now(page).hidden);
    state.latest.borrow_mut().clone_from(&hidden);
    *state.hidden.borrow_mut() = hidden;
    *state.seen.borrow_mut() = untrack(|| page.current_transit());
}

fn shown_now<P: ClaimsPage>(page: &P) -> Shown {
    untrack(|| {
        let offered = page.offered_claims();
        page.claims_state().choice.with(|choice| shown(&offered, choice.as_ref()))
    })
}

fn say<P: ClaimsPage>(page: &P, said: &Said) {
    page.announce(&say_now(&page.i18n(), page.units_now(), said));
}

/// Says how many chosen claims no longer hold since last said, and how many hold again, in one go.
fn say_hidden_change<P: ClaimsPage>(page: &P) {
    let now = shown_now(page).hidden;
    let before = std::mem::replace(&mut *page.claims_state().hidden.borrow_mut(), now.clone());
    let dropped = now.iter().filter(|k| !before.contains(k)).count();
    let back = before.iter().filter(|k| !now.contains(k)).count();
    let i18n = page.i18n();
    let parts: Vec<String> = [("claims-dropped", dropped), ("claims-back", back)]
        .into_iter()
        .filter(|&(_, n)| n > 0)
        .map(|(key, n)| i18n.tr_now(key, &Args::new().num("count", n as i64)))
        .collect();
    if !parts.is_empty() {
        page.announce(&parts.join(" "));
    }
}

/// What a command did to the choice.
enum Changed {
    /// Refused shown read-only, or it changed nothing; nothing written.
    No,
    /// Not kept, and said so.
    NotKept,
    /// Kept: the claims offered when it was made.
    Kept(Vec<Claim>),
}

/// Changes the choice of the design shown by `f` (given the keys of the claims offered, in order) and keeps it.
fn change<P: ClaimsPage>(page: &P, f: impl FnOnce(&mut Choice, &[ClaimKey]) -> bool) -> Changed {
    if page.refuse_read_only() {
        return Changed::No;
    }
    let claims = untrack(|| page.offered_claims());
    let state = page.claims_state();
    let mut choice = state.choice.with_untracked(|kept| kept.clone().unwrap_or_else(|| Choice::from_shown(&shown(&claims, None))));
    let keys: Vec<ClaimKey> = claims.iter().map(|c| c.key).collect();
    if !f(&mut choice, &keys) {
        return Changed::No;
    }
    // the first change made with a feed's figures keeps them, so the claims chosen do not move under the advocate
    if choice.transit.is_none() {
        choice.transit = figures_now(page);
    }
    if !page.keep_choice(&choice) {
        say(page, &Said::new("not-kept"));
        return Changed::NotKept;
    }
    // a refusal stays under its field while that claim is chosen: another claim's command is no answer to it
    state.refused.update(|r| {
        if r.as_ref().is_some_and(|(k, _)| !choice.chosen.iter().any(|c| c.key == *k)) {
            *r = None;
        }
    });
    state.choice.set(Some(choice));
    settle(page);
    Changed::Kept(claims)
}

/// The current facts, where they hold figures worth keeping with a design: a feed's.
fn figures_now<P: ClaimsPage>(page: &P) -> Option<TransitCopy> {
    untrack(|| page.current_transit()).filter(TransitCopy::has_feed_figures)
}

/// Takes away the refusal shown under `key`'s field, if it is that claim's: its words were taken.
fn clear_refused<P: ClaimsPage>(page: &P, key: ClaimKey) {
    page.claims_state().refused.update(|r| {
        if r.as_ref().is_some_and(|(k, _)| *k == key) {
            *r = None;
        }
    });
}

/// Says `message` of `key`, the claim as offered in `claims`, with what `more` adds.
fn tell<P: ClaimsPage>(page: &P, claims: &[Claim], message: &'static str, key: ClaimKey, more: impl FnOnce(Said) -> Said) {
    let Some(claim) = claims.iter().find(|c| c.key == key) else { return };
    say(page, &more(Said::new(message).with("claim", Arg::Said(Box::new(with_meets(claim))))));
}

impl<P: ClaimsPage> ClaimsHost for P {
    fn i18n(&self) -> Rc<I18n> {
        ClaimsPage::i18n(self)
    }

    fn units(&self) -> Units {
        ClaimsPage::units(self)
    }

    fn read_only(&self) -> bool {
        ClaimsPage::read_only(self)
    }

    fn shown(&self) -> Shown {
        let offered = self.offered_claims();
        self.claims_state().choice.with(|choice| shown(&offered, choice.as_ref()))
    }

    fn choose(&self, key: ClaimKey) -> bool {
        let Changed::Kept(claims) = change(self, |choice, _| choice.choose(key)) else { return false };
        tell(self, &claims, "claims-told-chosen", key, |s| s);
        true
    }

    fn drop_claim(&self, key: ClaimKey) -> bool {
        let Changed::Kept(claims) = change(self, |choice, _| choice.drop_claim(key)) else { return false };
        tell(self, &claims, "claims-told-dropped", key, |s| s);
        true
    }

    fn move_claim(&self, key: ClaimKey, by: i32) -> bool {
        let Changed::Kept(claims) = change(self, |choice, offered| choice.move_claim(key, by, offered)) else { return false };
        let chosen = shown_now(self).chosen;
        let at = chosen.iter().position(|(c, _)| c.key == key).map_or(0, |i| i + 1);
        let count = chosen.len();
        tell(self, &claims, "claims-moved", key, |s| s.with("position", Arg::Num(at as i64)).with("count", Arg::Num(count as i64)));
        true
    }

    fn note_refused(&self, key: ClaimKey) -> Option<Said> {
        self.claims_state().refused.with(|r| r.as_ref().filter(|(k, _)| *k == key).map(|(_, why)| why.clone()))
    }

    fn set_note(&self, key: ClaimKey, text: &str) -> bool {
        let mut outcome = Ok(false);
        let changed = change(self, |choice, _| {
            outcome = choice.set_note(key, text);
            outcome == Ok(true)
        });
        match (outcome, changed) {
            // under its field, whose error is a live region of its own: not said in the page's too
            (Err(why), _) => {
                self.claims_state().refused.set(Some((key, why.said())));
                false
            }
            (Ok(true), changed) => {
                clear_refused(self, key);
                matches!(changed, Changed::Kept(_))
            }
            // the same words again, or a claim not chosen: nothing to write (refused read-only was said)
            (Ok(false), _) => {
                clear_refused(self, key);
                !ClaimsPage::read_only(self) && shown_now(self).chosen.iter().any(|(c, _)| c.key == key)
            }
        }
    }

    fn replaced(&self) -> Option<(Option<String>, Option<String>)> {
        // read first, so that the caller follows the facts even while the choice keeps no copy
        let (confirmed, current) = (self.transit_confirmed(), self.current_transit());
        // facts kept on the device from an earlier visit say nothing of what the schedule is now
        let current = current.filter(|_| confirmed)?;
        self.claims_state().choice.with(|choice| choice.as_ref()?.transit.as_ref()?.replaced_by(&current))
    }

    fn update_figures(&self) -> bool {
        // what was last said, so that a claim an edit hid and not yet said is counted too
        let before = self.claims_state().hidden.borrow().clone();
        let changed = change(self, |choice, _| {
            if untrack(|| self.replaced()).is_none() {
                return false;
            }
            choice.transit = figures_now(self);
            true
        });
        let Changed::Kept(_) = changed else { return false };
        // one announcement: the live region keeps only the last thing said
        let i18n = ClaimsPage::i18n(self);
        let mut said = i18n.tr_now("claims-updated", &Args::new());
        let dropped = shown_now(self).hidden.iter().filter(|k| !before.contains(k)).count();
        if dropped > 0 {
            said.push(' ');
            said.push_str(&i18n.tr_now("claims-dropped", &Args::new().num("count", dropped as i64)));
        }
        self.announce(&said);
        true
    }

    fn follow_facts(&self) {
        let current = self.current_transit();
        let state = self.claims_state();
        if *state.seen.borrow() == current {
            return;
        }
        *state.seen.borrow_mut() = current;
        // what the facts hid or brought back is taken as said: it is no edit's doing
        let now = shown_now(self).hidden;
        let before = std::mem::replace(&mut *state.latest.borrow_mut(), now.clone());
        let mut said = state.hidden.borrow_mut();
        said.retain(|k| now.contains(k) || !before.contains(k));
        let news: Vec<ClaimKey> = now.into_iter().filter(|k| !before.contains(k) && !said.contains(k)).collect();
        said.extend(news);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cityloom_util_design_model::claims::{Chosen, ClaimKind, source_line};
    use cityloom_util_design_model::place_facts::{FakeTransit, FeedDate, PlaceRoute, PlaceTransit, StreetPlaceFacts};
    use cityloom_util_ports_model::ports::{Announcer, ManualScheduler, RecordingAnnouncer, test_ports_with_time};
    use cityloom_util_text_model::i18n::Locale;

    /// A page whose design offers a bus-lane claim naming the routes of its facts, where they have one, and always the
    /// speed limit and walking claims.
    struct Page {
        me: Weak<Page>,
        said: Rc<RecordingAnnouncer>,
        time: Rc<ManualScheduler>,
        state: ClaimsState,
        transit: FakeTransit,
        kept: RefCell<Option<Choice>>,
        read_only: bool,
        keeps: Cell<bool>,
        /// Set by a test as an edit of the design would: the walking claim no longer holds.
        no_walking: Cell<bool>,
    }

    impl ClaimsPage for Page {
        fn i18n(&self) -> Rc<I18n> {
            cityloom_util_text_model::word_testing::i18n_for(Locale::En)
        }
        fn units(&self) -> Units {
            Units::Metres
        }
        fn units_now(&self) -> Units {
            Units::Metres
        }
        fn read_only(&self) -> bool {
            self.read_only
        }
        fn refuse_read_only(&self) -> bool {
            if self.read_only {
                self.said.say("refused");
            }
            self.read_only
        }
        fn offered_claims(&self) -> Vec<Claim> {
            let claim = |kind, text: String, source| Claim {
                feeds: Vec::new(),
                key: ClaimKey::of(kind),
                said: Said::new("claim-text").with("text", Arg::Text(text)),
                rules: Vec::new(),
                meets: None,
                source,
            };
            let facts = self.facts().and_then(|f| f.street).filter(|f| !f.routes.is_empty());
            let bus = facts.map(|f| {
                let routes: Vec<&str> = f.routes.iter().map(|r| r.reference.as_str()).collect();
                claim(ClaimKind::BusLane, format!("Bus lane: {}", routes.join(", ")), Some(source_line(&[], &f.sources)))
            });
            let rest = [(ClaimKind::Speed, "Speed"), (ClaimKind::Walking, "Walking")];
            let rest = rest.into_iter().filter(|(kind, _)| *kind != ClaimKind::Walking || !self.no_walking.get());
            bus.into_iter().chain(rest.map(|(kind, text)| claim(kind, text.to_string(), None))).collect()
        }
        fn claims_state(&self) -> &ClaimsState {
            &self.state
        }
        fn keep_choice(&self, choice: &Choice) -> bool {
            if self.keeps.get() {
                *self.kept.borrow_mut() = Some(choice.clone());
            }
            self.keeps.get()
        }
        fn announce(&self, text: &str) {
            self.said.say(text);
        }
        fn scheduler(&self) -> Rc<dyn Scheduler> {
            self.time.clone()
        }
        fn me(&self) -> Weak<Self> {
            self.me.clone()
        }
        fn current_transit(&self) -> Option<TransitCopy> {
            self.transit.current()
        }
        fn transit_confirmed(&self) -> bool {
            self.transit.confirmed()
        }
    }

    fn opened(facts: Option<TransitCopy>, choice: Option<Choice>, read_only: bool) -> Rc<Page> {
        let (_, said, _, time) = test_ports_with_time();
        let page = Rc::new_cyclic(|me| Page {
            me: me.clone(),
            said,
            time,
            state: ClaimsState::default(),
            transit: FakeTransit::holding(facts),
            kept: RefCell::new(choice.clone()),
            read_only,
            keeps: Cell::new(true),
            no_walking: Cell::new(false),
        });
        reload(&*page, choice);
        page
    }

    fn page(facts: Option<TransitCopy>) -> Rc<Page> {
        opened(facts, None, false)
    }

    /// Facts of one feed, fetched on `date`, with route `reference`; OpenStreetMap's route where `version` is empty.
    fn facts(version: &str, date: &str, reference: &str) -> TransitCopy {
        let feed = (!version.is_empty()).then(|| FeedDate { feed: "f-a".into(), version: version.into(), date: date.into() });
        let route = PlaceRoute { reference: reference.into(), feed: feed.as_ref().map(|f| f.feed.clone()), ..Default::default() };
        let street = StreetPlaceFacts { sources: feed.into_iter().collect(), routes: vec![route], stops: Vec::new() };
        TransitCopy { street: Some(street), junction: None }
    }

    fn old() -> TransitCopy {
        facts("v1", "2026-09-01", "24")
    }

    fn new() -> TransitCopy {
        facts("v2", "2026-12-21", "80")
    }

    fn gone() -> TransitCopy {
        TransitCopy { street: Some(StreetPlaceFacts::default()), junction: None }
    }

    fn words(page: &Page) -> Vec<String> {
        page.shown().chosen.iter().map(|(c, _)| say_now(&ClaimsPage::i18n(page), Units::Metres, &c.said)).collect()
    }

    fn kept_copy(page: &Page) -> Option<TransitCopy> {
        page.kept.borrow().as_ref().and_then(|c| c.transit.clone())
    }

    fn key(kind: ClaimKind) -> ClaimKey {
        ClaimKey::of(kind)
    }

    #[test]
    fn the_first_change_keeps_a_copy_and_later_facts_do_not_move_the_claims() {
        type Change = fn(&Page) -> bool;
        let changes: [Change; 3] =
            [|p| p.drop_claim(key(ClaimKind::Walking)), |p| p.move_claim(key(ClaimKind::Speed), -1), |p| p.set_note(key(ClaimKind::Speed), "Here")];
        for change in changes {
            let p = page(Some(old()));
            assert_eq!(kept_copy(&p), None, "none before a change");
            assert!(change(&p));
            assert_eq!(kept_copy(&p), Some(old()));
            p.transit.set(Some(new()));
            assert!(words(&p).contains(&"Bus lane: 24".to_string()), "{:?}", words(&p));
            assert_eq!(p.facts(), Some(old()));
            // a later change keeps the copy made first
            assert!(p.drop_claim(key(ClaimKind::BusLane)));
            assert!(p.choose(key(ClaimKind::BusLane)));
            assert_eq!(kept_copy(&p), Some(old()));
        }
        let p = opened(Some(old()), Some(Choice { chosen: Vec::new(), transit: None }), false);
        assert!(p.choose(key(ClaimKind::Speed)));
        assert_eq!(kept_copy(&p), Some(old()), "a choice kept with no copy takes one at its next change");
    }

    #[test]
    fn a_change_that_changes_nothing_keeps_no_copy() {
        let p = page(Some(old()));
        assert!(!p.choose(key(ClaimKind::Speed)), "already chosen by default");
        assert!(p.set_note(key(ClaimKind::Speed), ""));
        assert_eq!(*p.kept.borrow(), None);
    }

    #[test]
    fn no_copy_is_kept_from_openstreetmap_or_no_facts() {
        for current in [None, Some(facts("", "", "24")), Some(gone())] {
            let p = page(current.clone());
            assert!(p.drop_claim(key(ClaimKind::Walking)), "{current:?}");
            assert_eq!(kept_copy(&p), None, "{current:?}");
            // so the claims go on following the facts, until a change finds a feed's figures
            p.transit.set(Some(new()));
            assert_eq!(p.facts(), Some(new()));
            assert!(p.choose(key(ClaimKind::Walking)));
            assert_eq!(kept_copy(&p), Some(new()));
        }
    }

    #[test]
    fn a_replaced_schedule_is_said_with_both_dates_and_update_takes_it() {
        let p = page(Some(old()));
        assert_eq!(p.replaced(), None, "no copy, nothing replaced");
        assert!(p.set_note(key(ClaimKind::BusLane), "School side"));
        assert_eq!(p.replaced(), None);
        p.transit.set(Some(new()));
        assert_eq!(p.replaced(), Some((Some("2026-09-01".to_string()), Some("2026-12-21".to_string()))));
        p.said.take();

        assert!(p.update_figures());
        assert_eq!(kept_copy(&p), Some(new()));
        assert_eq!(p.kept.borrow().as_ref().unwrap().chosen[0], Chosen { key: key(ClaimKind::BusLane), note: "School side".into() });
        assert_eq!(p.replaced(), None);
        assert!(words(&p).contains(&"Bus lane: 80".to_string()));
        p.time.advance(SETTLE_MS);
        assert_eq!(p.said.take(), vec!["The figures have been updated."]);
        assert!(!p.update_figures(), "nothing replaced, nothing to update");
        assert_eq!(p.said.take(), Vec::<String>::new());
    }

    // A device with September's facts opens a design whose copy is of December.
    #[test]
    fn an_older_schedule_neither_replaces_nor_updates_a_newer_copy() {
        let choice = Choice { chosen: vec![Chosen { key: key(ClaimKind::BusLane), note: String::new() }], transit: Some(new()) };
        let p = opened(Some(old()), Some(choice.clone()), false);
        for confirmed in [false, true] {
            p.transit.confirm(confirmed);
            assert_eq!(p.replaced(), None, "confirmed: {confirmed}");
            assert!(!p.update_figures(), "confirmed: {confirmed}");
        }
        assert_eq!(*p.kept.borrow(), Some(choice), "nothing written");
        assert!(words(&p).contains(&"Bus lane: 80".to_string()));
    }

    #[test]
    fn facts_the_server_has_not_answered_for_replace_nothing() {
        let choice = Choice { chosen: vec![Chosen { key: key(ClaimKind::BusLane), note: String::new() }], transit: Some(old()) };
        let p = opened(Some(new()), Some(choice.clone()), false);
        p.transit.confirm(false);
        assert_eq!(p.replaced(), None);
        assert!(!p.update_figures());
        assert_eq!(*p.kept.borrow(), Some(choice));
        p.transit.confirm(true);
        assert!(p.replaced().is_some());
        assert!(p.update_figures());
        assert_eq!(kept_copy(&p), Some(new()));
    }

    #[test]
    fn facts_kept_on_the_device_fill_a_design_with_no_copy() {
        let p = page(Some(old()));
        p.transit.confirm(false);
        assert!(words(&p).contains(&"Bus lane: 24".to_string()));
        assert!(p.set_note(key(ClaimKind::BusLane), "School side"));
        assert_eq!(kept_copy(&p), Some(old()));
    }

    #[test]
    fn a_claim_gone_after_the_update_is_hidden() {
        let p = page(Some(old()));
        assert!(p.set_note(key(ClaimKind::BusLane), "School side"));
        p.transit.set(Some(gone()));
        assert_eq!(p.replaced(), Some((Some("2026-09-01".to_string()), None)));
        assert!(words(&p).contains(&"Bus lane: 24".to_string()), "the copy still holds it");
        p.said.take();
        assert!(p.update_figures());
        assert_eq!(kept_copy(&p), None, "no feed covers the place any more");
        assert_eq!(p.shown().hidden, [key(ClaimKind::BusLane)]);
        assert_eq!(p.kept.borrow().as_ref().unwrap().chosen.len(), 3, "it stays chosen, with its words");
        p.time.advance(SETTLE_MS);
        assert_eq!(p.said.take(), vec!["The figures have been updated. A chosen claim no longer holds and is hidden."]);
    }

    #[test]
    fn nothing_is_replaced_while_facts_are_unavailable() {
        let p = page(Some(old()));
        assert!(p.set_note(key(ClaimKind::Speed), "Here"));
        p.transit.set(None);
        p.said.take();
        assert_eq!(p.replaced(), None);
        assert!(!p.update_figures());
        assert_eq!(kept_copy(&p), Some(old()));
        assert!(words(&p).contains(&"Bus lane: 24".to_string()));
        assert_eq!(p.said.take(), Vec::<String>::new());
    }

    #[test]
    fn read_only_shows_the_notice_and_refuses() {
        let choice = Choice { chosen: vec![Chosen { key: key(ClaimKind::BusLane), note: String::new() }], transit: Some(old()) };
        let p = opened(Some(new()), Some(choice.clone()), true);
        assert!(p.replaced().is_some());
        assert!(!p.update_figures());
        assert_eq!(p.said.take(), vec!["refused"]);
        assert_eq!(*p.kept.borrow(), Some(choice));
        assert_eq!(p.facts(), Some(old()));
    }

    #[test]
    fn an_update_that_cannot_be_kept_says_so_and_changes_nothing() {
        let p = page(Some(old()));
        assert!(p.set_note(key(ClaimKind::Speed), "Here"));
        p.transit.set(Some(new()));
        p.keeps.set(false);
        p.said.take();
        assert!(!p.update_figures());
        assert_eq!(p.facts(), Some(old()));
        assert!(p.replaced().is_some());
        assert_eq!(p.said.take().len(), 1);
    }

    #[test]
    fn facts_arriving_late_are_not_announced() {
        let chosen = |kind| Chosen { key: key(kind), note: "Kept".into() };
        let choice = Choice { chosen: vec![chosen(ClaimKind::BusLane), chosen(ClaimKind::Speed)], transit: None };
        let p = opened(None, Some(choice.clone()), false);
        assert_eq!(p.shown().hidden, [key(ClaimKind::BusLane)]);
        p.transit.set(Some(old()));
        p.follow_facts();
        p.time.advance(SETTLE_MS);
        assert_eq!(p.said.take(), Vec::<String>::new());
        assert!(p.shown().hidden.is_empty(), "the chosen claim is shown, with its words");
        assert_eq!(*p.kept.borrow(), Some(choice), "nothing written");
        // an edit after they arrived is not told that they brought the claim back
        watch(&*p);
        p.time.advance(SETTLE_MS);
        assert_eq!(p.said.take(), Vec::<String>::new());
        // and one that hides it again is told
        p.transit.set(Some(gone()));
        watch(&*p);
        p.time.advance(SETTLE_MS);
        assert_eq!(p.said.take(), vec!["A chosen claim no longer holds and is hidden."]);
    }

    /// A page whose kept choice has no copy of the figures, so its claims follow the facts.
    fn following(facts: TransitCopy) -> Rc<Page> {
        let chosen = [ClaimKind::BusLane, ClaimKind::Speed, ClaimKind::Walking].map(|kind| Chosen { key: key(kind), note: String::new() });
        opened(Some(facts), Some(Choice { chosen: chosen.to_vec(), transit: None }), false)
    }

    #[test]
    fn facts_that_have_not_changed_leave_an_edit_waiting_to_be_said() {
        let p = following(old());
        p.no_walking.set(true);
        watch(&*p);
        p.follow_facts();
        p.transit.set(Some(old()));
        p.follow_facts();
        p.time.advance(SETTLE_MS);
        assert_eq!(p.said.take(), vec!["A chosen claim no longer holds and is hidden."]);
    }

    #[test]
    fn facts_that_change_leave_what_an_edit_hid_to_be_said_and_say_nothing_of_their_own() {
        let p = following(old());
        p.no_walking.set(true);
        watch(&*p);
        p.transit.set(Some(gone()));
        p.follow_facts();
        p.time.advance(SETTLE_MS);
        assert_eq!(p.said.take(), vec!["A chosen claim no longer holds and is hidden."], "walking, not the bus lane");
        // nor is what the facts bring back said with the next edit
        p.transit.set(Some(old()));
        p.follow_facts();
        watch(&*p);
        p.time.advance(SETTLE_MS);
        assert_eq!(p.said.take(), Vec::<String>::new());
    }
}
