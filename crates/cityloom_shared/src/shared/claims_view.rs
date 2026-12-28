//! The headline claims of the place a street or junction page edits (`claims.rs`, CLM-121): the claims chosen, in the
//! advocate's order, each with its words, a field for a line of their own and buttons to move it up or down or drop
//! it; how many chosen claims no longer hold and are hidden; and the other claims the design offers, each with a
//! button to choose it. Every control is a native one, so all of it works from the keyboard; each button's name says
//! which claim it acts on. The view-model says each command in the page's live region.

use std::rc::Rc;

use design_system_cityloom::{EmptyState, FormField, TextInput};
use leptos::prelude::*;

use crate::shared::claims::{Claim, ClaimKey, ClaimsHost, with_meets};
use crate::shared::focus::after_press_to;
use crate::shared::i18n::Args;
use crate::shared::locked::locked;
use crate::shared::said::say;

/// The claims section, for the tray's Headline numbers tab.
#[component]
pub fn ClaimsPanel(host: Rc<dyn ClaimsHost>) -> impl IntoView {
    let words = StoredValue::new_local(host.i18n());
    // shown read-only (#222), the claims can be read, and every control is offered locked
    let read_only = host.read_only();
    let host = StoredValue::new_local(host);
    let tr = move |key: &'static str| move || words.with_value(|i18n| i18n.tr(key, &Args::new()));
    let shown = move || host.with_value(|h| h.shown());
    let nothing = move || shown().chosen.is_empty() && shown().rest.is_empty();
    let hidden = move || {
        let count = shown().hidden.len();
        (count > 0).then(|| view! { <p class="claims-hidden">{words.with_value(|i18n| i18n.tr("claims-hidden", &Args::new().num("count", count as i64)))}</p> })
    };
    // The chosen list is drawn once and kept, hidden while empty: its items are keyed by claim, so a move or a word
    // typed redraws no other item, and a field keeps what is being typed in it.
    let none_chosen = move || shown().chosen.is_empty();
    let chosen_keys = move || shown().chosen.into_iter().map(|(c, _)| c.key).collect::<Vec<_>>();
    let chosen = view! {
        <div class="claims-chosen-part" hidden=none_chosen>
            <h3 id="claims-chosen-h" class="claims-sub">{tr("claims-chosen")}</h3>
            <ol class="claims-chosen" aria-labelledby="claims-chosen-h">
                <For each=chosen_keys key={|key: &ClaimKey| key.id()} let:key>
                    <ChosenClaim host=host key=key/>
                </For>
            </ol>
        </div>
    };
    let offered = move || {
        let rest = shown().rest;
        (!rest.is_empty()).then(|| {
            view! {
                <h3 id="claims-offered-h" class="claims-sub">{tr("claims-offered")}</h3>
                <ul class="claims-offered" aria-labelledby="claims-offered-h">
                    {rest.into_iter().map(|claim| view! { <OfferedClaim host=host claim=claim/> }).collect_view()}
                </ul>
            }
        })
    };
    view! {
        <section class="claims" aria-labelledby="claims-h">
            <h2 id="claims-h" class="note-h">{tr("claims-heading")}</h2>
            {move || nothing().then(|| view! { <EmptyState><p>{tr("claims-none-offered")}</p></EmptyState> })}
            {locked(read_only, view! { {chosen} {hidden} {offered} })}
        </section>
    }
}

/// What `key` says now, with the standard it meets, in the page's language and units; empty once it is shown no more.
fn words_of(host: StoredValue<Rc<dyn ClaimsHost>, LocalStorage>, key: ClaimKey) -> String {
    host.with_value(|h| {
        let claim = h.shown().chosen.into_iter().map(|(c, _)| c).chain(h.shown().rest).find(|c| c.key == key);
        claim.map(|c| say(&h.i18n(), h.units(), &with_meets(&c))).unwrap_or_default()
    })
}

/// A button's name: its message (`<key>-named`), naming the claim it acts on.
fn named(host: StoredValue<Rc<dyn ClaimsHost>, LocalStorage>, message: &'static str, key: ClaimKey) -> impl Fn() -> String + Copy + 'static {
    move || {
        let claim = words_of(host, key);
        host.with_value(|h| h.i18n().tr(message, &Args::new().str("claim", claim)))
    }
}

/// Which button of a claim moved by `by` takes the focus, the claim now at `at` of a list whose last place is `last`:
/// the one pressed, or the other where the claim reached an end of the list and the pressed one is disabled.
fn focus_after_move(by: i32, at: Option<usize>, last: usize) -> &'static str {
    let up = by < 0;
    let at_end = if up { at == Some(0) } else { at == Some(last) };
    if up != at_end { "up" } else { "down" }
}

/// One chosen claim: its words, a field for a line of the advocate's own, and the buttons that move and drop it. The
/// item is a group named by the claim's words, so the field and each button are heard with the claim they belong to.
#[component]
fn ChosenClaim(host: StoredValue<Rc<dyn ClaimsHost>, LocalStorage>, key: ClaimKey) -> impl IntoView {
    let id = key.id();
    let tr = move |message: &'static str| move || host.with_value(|h| h.i18n().tr(message, &Args::new()));
    let at = move || host.with_value(|h| h.shown().chosen.iter().position(|(c, _)| c.key == key));
    let last = move || host.with_value(|h| h.shown().chosen.len().saturating_sub(1));
    let note = move || host.with_value(|h| h.shown().chosen.into_iter().find(|(c, _)| c.key == key).map(|(_, note)| note).unwrap_or_default());
    // After a move the item is drawn in its new place, which takes the focus from the button pressed: it goes back to
    // the same button, or to the other one where the claim reached an end of the list and the pressed one is disabled.
    let move_by = {
        let id = id.clone();
        move |by: i32| {
            let id = id.clone();
            move |_| {
                if !host.with_value(|h| h.move_claim(key, by)) {
                    return;
                }
                after_press_to(format!("claim-{}-{id}", focus_after_move(by, at(), last())));
            }
        }
    };
    let drop = move |_| {
        if host.with_value(|h| h.drop_claim(key)) {
            after_press_to(format!("claim-choose-{}", key.id()));
        }
    };
    let refused = Signal::derive(move || host.with_value(|h| h.note_refused(key).map(|why| say(&h.i18n(), h.units(), &why))));
    let (words_id, group_name) = (format!("claim-{id}"), format!("claim-{id}"));
    view! {
        <li class="claim">
            <div role="group" aria-labelledby=group_name>
                <p class="claim-words" id=words_id>{move || words_of(host, key)}</p>
                <FormField id=format!("claim-note-{id}") label=Signal::derive(tr("claims-note-label")) error=refused>
                    <TextInput {..}
                        autocomplete="off"
                        prop:value=note
                        on:change=move |ev| {
                            host.with_value(|h| h.set_note(key, &event_target_value(&ev)));
                        }
                    />
                </FormField>
                <div class="claim-actions">
                    <button type="button" class="btn btn--outline" id=format!("claim-up-{id}") aria-label=named(host, "claims-up-named", key) disabled=move || at() == Some(0) on:click=move_by(-1)>
                        {tr("claims-up")}
                    </button>
                    <button type="button" class="btn btn--outline" id=format!("claim-down-{id}") aria-label=named(host, "claims-down-named", key) disabled=move || at() == Some(last()) on:click=move_by(1)>
                        {tr("claims-down")}
                    </button>
                    <button type="button" class="btn btn--outline" id=format!("claim-drop-{id}") aria-label=named(host, "claims-drop-named", key) on:click=drop>
                        {tr("claims-drop")}
                    </button>
                </div>
            </div>
        </li>
    }
}

/// A claim the design offers and the advocate has not chosen, with the button that chooses it. Once chosen the focus
/// goes to its field among the chosen claims, where the advocate can add their own words.
#[component]
fn OfferedClaim(host: StoredValue<Rc<dyn ClaimsHost>, LocalStorage>, claim: Claim) -> impl IntoView {
    let key = claim.key;
    let id = key.id();
    let choose = move |_| {
        if host.with_value(|h| h.choose(key)) {
            after_press_to(format!("claim-note-{}", key.id()));
        }
    };
    view! {
        <li class="claim">
            <span class="claim-words">{move || words_of(host, key)}</span>
            <button type="button" class="btn btn--outline" id=format!("claim-choose-{id}") aria-label=named(host, "claims-choose-named", key) on:click=choose>
                {move || host.with_value(|h| h.i18n().tr("claims-choose", &Args::new()))}
            </button>
        </li>
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::shared::claims::{Choice, Chosen, ClaimKind, Shown, shown};
    use crate::shared::i18n::{I18n, Locale};
    use crate::shared::said::{Arg, Said};
    use crate::shared::testing::{count, html};
    use crate::shared::units::Units;

    struct FakeHost {
        locale: Locale,
        read_only: bool,
        offered: Vec<Claim>,
        choice: RefCell<Choice>,
        refused: Option<ClaimKey>,
    }

    fn claim(kind: ClaimKind, text: &str) -> Claim {
        Claim { key: ClaimKey::of(kind), said: Said::new("claim-text").with("text", Arg::Text(text.into())), rules: Vec::new(), meets: None, source: None }
    }

    fn chosen(kinds: &[ClaimKind]) -> Choice {
        Choice { chosen: kinds.iter().map(|k| Chosen { key: ClaimKey::of(*k), note: String::new() }).collect(), transit: None }
    }

    fn host(offered: Vec<Claim>, choice: Choice) -> FakeHost {
        FakeHost { locale: Locale::En, read_only: false, offered, choice: RefCell::new(choice), refused: None }
    }

    fn four() -> Vec<Claim> {
        vec![
            claim(ClaimKind::Speed, "Speed limit 50 to 30 km/h"),
            claim(ClaimKind::Walking, "Walking space 3.0 to 6.0 m"),
            claim(ClaimKind::Cycling, "Cycling space 0 to 3.0 m"),
            claim(ClaimKind::Planting, "Trees and planting 0 to 2.0 m"),
        ]
    }

    impl ClaimsHost for FakeHost {
        fn i18n(&self) -> Rc<I18n> {
            crate::shared::testing::i18n_for(self.locale)
        }
        fn units(&self) -> Units {
            Units::Metres
        }
        fn read_only(&self) -> bool {
            self.read_only
        }
        fn shown(&self) -> Shown {
            shown(&self.offered, Some(&self.choice.borrow()))
        }
        fn choose(&self, key: ClaimKey) -> bool {
            self.choice.borrow_mut().choose(key)
        }
        fn drop_claim(&self, key: ClaimKey) -> bool {
            self.choice.borrow_mut().drop_claim(key)
        }
        fn move_claim(&self, key: ClaimKey, by: i32) -> bool {
            let offered: Vec<ClaimKey> = self.offered.iter().map(|c| c.key).collect();
            self.choice.borrow_mut().move_claim(key, by, &offered)
        }
        fn set_note(&self, key: ClaimKey, text: &str) -> bool {
            self.choice.borrow_mut().set_note(key, text).is_ok()
        }
        fn note_refused(&self, key: ClaimKey) -> Option<Said> {
            self.refused.filter(|&k| k == key).map(|_| Said::new("claim-note-too-long").with("max", Arg::Num(140)))
        }
    }

    fn drawn(host: FakeHost) -> String {
        let host: Rc<dyn ClaimsHost> = Rc::new(host);
        html(move || view! { <ClaimsPanel host=host/> }.into_any())
    }

    #[test]
    fn chosen_claims_are_an_ordered_list_with_their_controls() {
        let out = drawn(host(four(), chosen(&[ClaimKind::Walking, ClaimKind::Speed, ClaimKind::Cycling])));
        let list = &out[out.find("<ol").unwrap()..out.find("</ol>").unwrap()];
        assert_eq!(count(list, "<li"), 3, "{list}");
        let order: Vec<usize> = ["Walking space", "Speed limit", "Cycling space"].iter().map(|t| list.find(t).unwrap()).collect();
        assert!(order.windows(2).all(|w| w[0] < w[1]), "in the advocate's order: {list}");
        assert!(list.contains(r#"aria-label="Up: Walking space 3.0 to 6.0 m""#), "{list}");
        assert!(list.contains(r#"aria-label="Down: Speed limit 50 to 30 km/h""#), "{list}");
        assert!(list.contains(r#"aria-label="Drop: Cycling space 0 to 3.0 m""#), "{list}");
        let label = &list[list.find("<label").unwrap()..list.find("</label>").unwrap()];
        assert!(label.contains(r#"for="claim-note-walking""#) && label.ends_with(">Your own words"), "{label}");
        assert!(!list.contains("maxlength"), "longer words are refused with a message, never cut by the browser: {list}");
        // the first cannot go up, the last cannot go down
        let up = crate::shared::testing::button_tag(list, "claim-up-walking");
        assert!(up.contains("disabled"), "{up}");
        let down = crate::shared::testing::button_tag(list, "claim-down-cycling");
        assert!(down.contains("disabled"), "{down}");
        assert!(!crate::shared::testing::button_tag(list, "claim-down-walking").contains("disabled"));
    }

    #[test]
    fn words_refused_are_said_under_their_field() {
        let mut h = host(four(), chosen(&[ClaimKind::Walking, ClaimKind::Speed]));
        h.refused = Some(ClaimKey::of(ClaimKind::Speed));
        let out = drawn(h);
        let speed = &out[out.find("claim-note-speed").unwrap()..];
        let error = &speed[speed.find(r#"id="claim-note-speed-error""#).unwrap()..];
        assert!(error[..error.find("</p>").unwrap()].ends_with(">Your own words can be at most 140 characters long."), "{error}");
        let input = &out[out.find(r#"id="claim-note-speed""#).unwrap()..];
        assert!(input[..input.find('>').unwrap()].contains(r#"aria-invalid="true""#), "{input}");
        let walking = &out[out.find(r#"id="claim-note-walking""#).unwrap()..];
        assert!(!walking[..walking.find('>').unwrap()].contains("aria-invalid"), "only the field refused");
    }

    #[test]
    fn a_move_gives_the_focus_back_to_the_button_pressed_unless_it_reached_the_end() {
        assert_eq!(focus_after_move(-1, Some(1), 3), "up");
        assert_eq!(focus_after_move(-1, Some(0), 3), "down", "at the top, Up is disabled");
        assert_eq!(focus_after_move(1, Some(2), 3), "down");
        assert_eq!(focus_after_move(1, Some(3), 3), "up", "at the bottom, Down is disabled");
    }

    #[test]
    fn each_chosen_claim_is_a_group_named_by_its_words() {
        let out = drawn(host(four(), chosen(&[ClaimKind::Speed])));
        assert!(
            out.contains(r#"<div role="group" aria-labelledby="claim-speed"><p id="claim-speed" class="claim-words">Speed limit 50 to 30 km/h</p>"#),
            "{out}"
        );
        let up = crate::shared::testing::button_tag(&out, "claim-up-speed");
        let down = crate::shared::testing::button_tag(&out, "claim-down-speed");
        assert!(up.contains("disabled") && down.contains("disabled"), "a lone claim moves nowhere: {up} {down}");
    }

    #[test]
    fn a_design_that_offers_nothing_still_counts_the_chosen_claims_it_hides() {
        let out = drawn(host(Vec::new(), chosen(&[ClaimKind::Speed])));
        assert!(out.contains("nothing to claim"), "{out}");
        assert!(out.contains("1 chosen claim no longer holds and is hidden until it does."), "{out}");
    }

    #[test]
    fn offered_claims_can_be_chosen() {
        let out = drawn(host(four(), chosen(&[ClaimKind::Speed])));
        let list = &out[out.find("<ul").unwrap()..];
        assert!(list.starts_with("<ul") && list[..list.find('>').unwrap()].contains(r#"class="claims-offered""#), "{list}");
        assert_eq!(count(&list[..list.find("</ul>").unwrap()], "<li"), 3);
        assert!(list.contains(r#"aria-label="Choose: Trees and planting 0 to 2.0 m""#), "{list}");
        assert!(!list.contains("Speed limit"), "a chosen claim is not offered again");
    }

    #[test]
    fn hidden_claims_are_counted() {
        let mut choice = chosen(&[ClaimKind::Speed, ClaimKind::Corners, ClaimKind::Control]);
        choice.chosen[1].note = "Kept for when it holds again".into();
        let out = drawn(host(four(), choice));
        assert!(out.contains("2 chosen claims no longer hold and are hidden until they do."), "{out}");
        assert!(!out.contains("Kept for when it holds again"), "a hidden claim's words are not shown");
        let none = drawn(host(four(), chosen(&[ClaimKind::Speed])));
        assert!(!none.contains("claims-hidden"), "{none}");
    }

    #[test]
    fn nothing_offered_shows_the_empty_state() {
        let out = drawn(host(Vec::new(), Choice::default()));
        assert!(out.contains("Nothing here has changed yet, so there is nothing to claim."), "{out}");
        assert!(!out.contains("<li") && !out.contains("<ul"), "no claim and no list of offered claims: {out}");
        assert!(out.contains(r#"<div hidden class="claims-chosen-part""#), "the empty chosen list is hidden: {out}");
        assert!(!drawn(host(four(), Choice::default())).contains("nothing to claim"));
    }

    #[test]
    fn read_only_locks_every_control() {
        let mut h = host(four(), chosen(&[ClaimKind::Speed]));
        h.read_only = true;
        let out = drawn(h);
        let at = out.find("<fieldset").expect("a locked fieldset");
        let fieldset = &out[at..out[at..].find('>').unwrap() + at];
        assert!(fieldset.contains(r#"class="read-only-controls""#) && fieldset.contains("disabled"), "{fieldset}");
        let inside = &out[at..out.rfind("</fieldset>").unwrap()];
        assert_eq!(count(inside, "<button"), count(&out, "<button"), "every button is inside it");
        assert_eq!(count(inside, "<input"), count(&out, "<input"), "every field is inside it");
    }

    #[test]
    fn words_follow_the_language() {
        let mut h = host(four(), chosen(&[ClaimKind::Speed]));
        h.locale = Locale::FrCa;
        let out = drawn(h);
        assert!(out.contains("Vos propres mots"), "{out}");
    }
}
