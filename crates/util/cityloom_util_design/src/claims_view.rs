//! The headline claims of the place a street or junction page edits (`claims.rs`, CLM-121): the claims chosen, in the
//! advocate's order, each with its words, a field for a line of their own and buttons to move it up or down or drop
//! it; how many chosen claims no longer hold and are hidden; and the other claims the design offers, each with a
//! button to choose it. Every control is a native one, so all of it works from the keyboard; each button's name says
//! which claim it acts on. The view-model says each command in the page's live region.

use std::rc::Rc;

use design_system_cityloom::{EmptyState, FormField, Notice, NoticeTone, TextInput};
use leptos::prelude::*;

use crate::claims_page::ClaimsHost;
use cityloom_util_design_model::claims::{Claim, ClaimKey, with_meets};
use cityloom_util_text_model::i18n::Args;
use cityloom_util_text_model::said::say;
use cityloom_util_view::focus::after_press_to;
use cityloom_util_view::locked::locked;

/// What the panel's replaced notice says (`ClaimsHost::replaced`).
/// A memo, so that a command on a claim does not draw the notice again: its button would be replaced under the press
/// that ends a field's editing, and its words read out anew.
fn replaced_of(host: StoredValue<Rc<dyn ClaimsHost>, LocalStorage>) -> Memo<Option<(Option<String>, Option<String>)>> {
    Memo::new(move |_| host.with_value(|h| h.replaced()))
}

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
    // the claims the facts hide or bring back, when they arrive or change, are not said as an edit's doing
    #[cfg(target_arch = "wasm32")]
    Effect::new(move |_| host.with_value(|h| h.follow_facts()));
    let update = move |_| {
        if host.with_value(|h| h.update_figures()) {
            // the notice goes, with the button pressed: the focus goes to the section's heading
            after_press_to("claims-h".to_string());
        }
    };
    let replacement = replaced_of(host);
    let replaced = move || {
        replacement.get().map(|(old, new)| {
            let message = match (&old, &new) {
                // two versions fetched the same day: their dates would tell nothing apart
                (Some(old), Some(new)) if old == new => "claims-replaced",
                (Some(_), Some(_)) => "claims-replaced-both",
                (None, Some(_)) => "claims-replaced-added",
                (Some(_), None) => "claims-replaced-gone",
                (None, None) => "claims-replaced",
            };
            let args = Args::new().str("old", old.unwrap_or_default()).str("new", new.unwrap_or_default());
            let says = view! { <p>{move || words.with_value(|i18n| i18n.tr(message, &args))}</p> };
            if read_only {
                view! { <Notice tone=NoticeTone::Warning>{says}</Notice> }.into_any()
            } else {
                let actions =
                    move || view! { <button type="button" class="btn btn--outline" id="claims-update" on:click=update>{tr("claims-update")}</button> };
                view! { <Notice tone=NoticeTone::Warning actions=actions>{says}</Notice> }.into_any()
            }
        })
    };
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
            <h2 id="claims-h" class="note-h" tabindex="-1">{tr("claims-heading")}</h2>
            {replaced}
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

/// Where the figures of `key` come from, in the page's language; none for a claim that rests on no such source.
fn source_of(host: StoredValue<Rc<dyn ClaimsHost>, LocalStorage>, key: ClaimKey) -> Option<String> {
    host.with_value(|h| {
        let claim = h.shown().chosen.into_iter().map(|(c, _)| c).chain(h.shown().rest).find(|c| c.key == key);
        claim.and_then(|c| c.source).map(|source| say(&h.i18n(), h.units(), &source))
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
                {move || source_of(host, key).map(|source| view! { <p class="claim-source">{source}</p> })}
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
            {move || source_of(host, key).map(|source| view! { <span class="claim-source">{source}</span> })}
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
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use cityloom_util_design_model::claims::source_line;
    use cityloom_util_design_model::claims::{Choice, Chosen, ClaimKind, Shown, shown};
    use cityloom_util_design_model::place_facts::FeedDate;
    use cityloom_util_text_model::i18n::{I18n, Locale};
    use cityloom_util_text_model::said::{Arg, Said};
    use cityloom_util_text_model::units::Units;
    use cityloom_util_text_model::word_testing::count;
    use cityloom_util_view::testing::html;

    struct FakeHost {
        locale: Locale,
        read_only: bool,
        offered: Vec<Claim>,
        choice: RefCell<Choice>,
        refused: Option<ClaimKey>,
        replaced: Option<(Option<String>, Option<String>)>,
        /// What `replaced` reads, as a page's reads its choice.
        read_with: Option<ArcRwSignal<i32>>,
    }

    fn claim(kind: ClaimKind, text: &str) -> Claim {
        Claim {
            key: ClaimKey::of(kind),
            said: Said::new("claim-text").with("text", Arg::Text(text.into())),
            rules: Vec::new(),
            meets: None,
            source: None,
            feeds: Vec::new(),
        }
    }

    fn chosen(kinds: &[ClaimKind]) -> Choice {
        Choice { chosen: kinds.iter().map(|k| Chosen { key: ClaimKey::of(*k), note: String::new() }).collect(), transit: None }
    }

    fn host(offered: Vec<Claim>, choice: Choice) -> FakeHost {
        FakeHost { locale: Locale::En, read_only: false, offered, choice: RefCell::new(choice), refused: None, replaced: None, read_with: None }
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
            cityloom_util_text_model::word_testing::i18n_for(self.locale)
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
        fn replaced(&self) -> Option<(Option<String>, Option<String>)> {
            if let Some(choice) = &self.read_with {
                choice.track();
            }
            self.replaced.clone()
        }
        fn update_figures(&self) -> bool {
            true
        }
        fn follow_facts(&self) {}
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
        let up = cityloom_util_text_model::word_testing::button_tag(list, "claim-up-walking");
        assert!(up.contains("disabled"), "{up}");
        let down = cityloom_util_text_model::word_testing::button_tag(list, "claim-down-cycling");
        assert!(down.contains("disabled"), "{down}");
        assert!(!cityloom_util_text_model::word_testing::button_tag(list, "claim-down-walking").contains("disabled"));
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
        let up = cityloom_util_text_model::word_testing::button_tag(&out, "claim-up-speed");
        let down = cityloom_util_text_model::word_testing::button_tag(&out, "claim-down-speed");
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

    /// The claims of `four`, the first with the line that says where its figures come from.
    fn sourced() -> Vec<Claim> {
        let mut claims = four();
        let feed = FeedDate { feed: "f-a".into(), version: "v1".into(), date: "2026-12-21".into() };
        claims[0].source = Some(source_line(&["STM".to_string()], &[feed]));
        claims[1].source = Some(source_line(&[], &[]));
        claims
    }

    #[test]
    fn the_panel_shows_each_claims_source_line() {
        // one chosen and one offered
        let out = drawn(host(sourced(), chosen(&[ClaimKind::Speed])));
        let list = &out[out.find("<ol").unwrap()..out.find("</ol>").unwrap()];
        assert!(list.contains(r#"<p class="claim-source">STM, schedule of 2026-12-21</p>"#), "{list}");
        let offered = &out[out.find("<ul").unwrap()..];
        assert!(offered.contains(r#"<span class="claim-source">Routes from OpenStreetMap</span>"#), "{offered}");
        assert_eq!(count(&out, r#"class="claim-source""#), 2, "a claim with no source has no line: {out}");

        let mut h = host(sourced(), chosen(&[ClaimKind::Speed]));
        h.locale = Locale::FrCa;
        let out = drawn(h);
        assert!(out.contains("STM, horaire du 2026-12-21") && out.contains("Lignes tirées d’OpenStreetMap"), "{out}");
    }

    fn replaced_notice(locale: Locale, old: Option<&str>, new: Option<&str>) -> String {
        let mut h = host(four(), chosen(&[ClaimKind::Speed]));
        h.locale = locale;
        h.replaced = Some((old.map(str::to_string), new.map(str::to_string)));
        let out = drawn(h);
        let at = out.find("notice notice--warning").expect("a notice");
        out[at..].to_string()
    }

    #[test]
    fn a_replaced_schedule_has_a_notice_with_its_button() {
        let (old, new) = (Some("2026-09-01"), Some("2026-12-21"));
        for (locale, old, new, words) in [
            (Locale::En, old, new, "The schedule has been replaced. These figures use the schedule of 2026-09-01; the current one is of 2026-12-21."),
            (Locale::En, None, new, "A schedule of 2026-12-21 has been added since these figures were kept."),
            (Locale::En, new, new, "The schedule has been replaced since these figures were kept."),
            (Locale::FrCa, new, new, "L’horaire a été remplacé depuis que ces chiffres ont été conservés."),
            (Locale::En, old, None, "The schedule has been replaced. The schedule of 2026-09-01, which these figures use, is no longer current."),
            (Locale::En, None, None, "The schedule has been replaced since these figures were kept."),
            (Locale::FrCa, old, new, "L’horaire a été remplacé. Ces chiffres viennent de l’horaire du 2026-09-01; l’horaire actuel est celui du 2026-12-21."),
            (Locale::FrCa, None, new, "Un horaire du 2026-12-21 s’est ajouté depuis que ces chiffres ont été conservés."),
            (Locale::FrCa, old, None, "L’horaire a été remplacé. L’horaire du 2026-09-01, d’où viennent ces chiffres, n’est plus en vigueur."),
            (Locale::FrCa, None, None, "L’horaire a été remplacé depuis que ces chiffres ont été conservés."),
        ] {
            let notice = replaced_notice(locale, old, new);
            assert!(notice.contains(&format!("<p>{words}</p>")), "{words}: {notice}");
            let button = cityloom_util_text_model::word_testing::button_tag(&notice, "claims-update");
            assert!(button.contains(r#"class="btn btn--outline""#), "{button}");
            let update = if locale == Locale::En { ">Update figures<" } else { ">Mettre à jour les chiffres<" };
            assert!(notice.contains(update), "{notice}");
        }
        assert!(!drawn(host(four(), chosen(&[ClaimKind::Speed]))).contains("notice"), "none where nothing was replaced");
    }

    #[test]
    fn a_read_only_page_has_the_notice_without_its_button() {
        let mut h = host(four(), chosen(&[ClaimKind::Speed]));
        h.read_only = true;
        h.replaced = Some((Some("2026-09-01".into()), Some("2026-12-21".into())));
        let out = drawn(h);
        assert!(out.contains("The schedule has been replaced."), "{out}");
        assert!(!out.contains(r#"id="claims-update""#), "{out}");
    }

    #[test]
    fn the_notice_is_drawn_again_only_when_what_it_says_changes() {
        let owner = Owner::new();
        owner.set();
        let choice = ArcRwSignal::new(0);
        let mut h = host(four(), chosen(&[ClaimKind::Speed]));
        h.replaced = Some((Some("2026-09-01".into()), None));
        h.read_with = Some(choice.clone());
        let host: StoredValue<Rc<dyn ClaimsHost>, LocalStorage> = StoredValue::new_local(Rc::new(h));
        let replaced = replaced_of(host);
        let draws = Arc::new(AtomicUsize::new(0));
        let count = draws.clone();
        let notice = Memo::new(move |_| {
            replaced.track();
            count.fetch_add(1, Ordering::SeqCst)
        });
        notice.get_untracked();
        // a command on a claim: the choice is written, and the schedule is as replaced as before
        choice.set(1);
        notice.get_untracked();
        assert_eq!(draws.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn words_follow_the_language() {
        let mut h = host(four(), chosen(&[ClaimKind::Speed]));
        h.locale = Locale::FrCa;
        let out = drawn(h);
        assert!(out.contains("Vos propres mots"), "{out}");
    }
}
