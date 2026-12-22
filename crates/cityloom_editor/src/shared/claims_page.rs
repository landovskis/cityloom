//! What the street's and the junction's view-models share to be the claims panel's host (CLM-121): a page gives the
//! claims its design shown offers and keeps a choice for that design (`ClaimsPage`); this holds the choice as kept, says
//! each command, and says once the edits have settled which chosen claims an edit hid or brought back. Every
//! `ClaimsPage` is a `ClaimsHost`. The choice is written beside the design, never through its editor, so choosing a
//! claim is no step of the history.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use leptos::prelude::*;

use crate::shared::claims::{Choice, Claim, ClaimKey, ClaimsHost, Shown, shown, with_meets};
use crate::shared::i18n::{Args, I18n};
use crate::shared::ports::Scheduler;
use crate::shared::said::{Arg, Said, say_now};
use crate::shared::units::Units;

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
    *page.claims_state().hidden.borrow_mut() = shown_now(page).hidden;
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
}
