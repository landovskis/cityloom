//! The frame of the page that compares two designs of a place (`compare.rs`): a menu for each side, the two columns
//! the street's or the junction's half draws, and the summary of what differs. Every control is a native one. A
//! refused pick is said under the menus; the view-model (`Compare::choose`) says it in the live region too, before the
//! headline.

use std::rc::Rc;

use leptos::prelude::*;

use crate::compare::{CompareHost, Pick};
use cityloom_util_text_model::i18n::Args;
use cityloom_util_text_model::said::{Arg, Said, say};

/// The option's value for the baseline.
const BASELINE: &str = "base";

/// What a menu's value picks: None for the baseline.
fn picked(value: &str) -> Option<u32> {
    if value == BASELINE { None } else { value.parse().ok() }
}

/// The menu value of a design (None: the baseline).
fn value_of(id: Option<u32>) -> String {
    id.map_or_else(|| BASELINE.to_string(), |id| id.to_string())
}

/// The comparison for the memo that draws a page's two columns (`Memo::new_with_compare`, whose `changed` answers
/// whether the new pair differs): always true. The memo runs again only when a side, the units or the language
/// change, and the pair is then new, so the columns must be told every time; answering false would keep the first
/// drawing whatever is picked.
pub fn columns_changed<T>(_: Option<&T>, _: Option<&T>) -> bool {
    true
}

/// The comparison page: `column_a` and `column_b` are the two halves' columns.
#[component]
pub fn CompareFrame<H: CompareHost + 'static>(
    host: Rc<H>,
    column_a: impl Fn() -> AnyView + 'static,
    column_b: impl Fn() -> AnyView + 'static,
    /// The two designs at eye level, under the columns.
    #[prop(optional)]
    eye_level: Option<AnyView>,
) -> impl IntoView {
    let words = StoredValue::new_local(host.i18n());
    let host = StoredValue::new_local(host);
    // The columns are not `Send`: held locally, so each is drawn in a closure that runs again when what it reads changes.
    let (column_a, column_b) = (StoredValue::new_local(column_a), StoredValue::new_local(column_b));
    let tr = move |key: &'static str| move || words.with_value(|i18n| i18n.tr(key, &Args::new()));
    // In the units the page shows, watched: what is said is said again when the person chooses others.
    let said = move |what: &Said| words.with_value(|i18n| say(i18n, host.with_value(|h| h.units()), what));
    let title = move || {
        let place = said(&host.with_value(|h| h.place_name()));
        words.with_value(|i18n| i18n.tr("cmp-title", &Args::new().str("place", place)))
    };
    let state = move || host.with_value(|h| h.compare_state().clone());
    let name_of = move |side: Pick| {
        let baseline = words.with_value(|i18n| i18n.tr("cmp-baseline", &Args::new()));
        let state = state();
        state.name_of(state.pick(side), &baseline)
    };
    let heading = move |at: usize| move || host.with_value(|h| h.headings()[at].clone());
    let menu = move |side: Pick, id: &'static str, label: &'static str| {
        let options = move || {
            state()
                .items()
                .into_iter()
                .map(|item| {
                    let this = item.id;
                    view! { <option value=this.to_string() prop:selected=move || state().pick(side) == Some(this)>{item.name}</option> }
                })
                .collect_view()
        };
        let select = NodeRef::<leptos::html::Select>::new();
        // A refused pick changes no signal, so the menu would go on showing it: put it back to the design kept.
        let change = move |ev: leptos::ev::Event| {
            let id = picked(&event_target_value(&ev));
            host.with_value(|h| h.choose(side, id));
            if let Some(select) = select.get_untracked() {
                select.set_value(&value_of(state().pick_now(side)));
            }
        };
        view! {
            <div class="compare-pick">
                <label for=id>{tr(label)}</label>
                <select node_ref=select id=id on:change=change>
                    <option value=BASELINE prop:selected=move || state().pick(side).is_none()>{tr("cmp-baseline")}</option>
                    {options}
                </select>
            </div>
        }
    };
    let refusal = move || state().refusal().map(|why| said(&why));
    let summary = move || {
        let summary = host.with_value(|h| h.summary());
        let headline = said(&summary.headline(&name_of(Pick::A), &name_of(Pick::B)));
        if summary.is_same() {
            return view! { <p class="compare-same">{headline}</p> }.into_any();
        }
        let groups = summary
            .groups
            .into_iter()
            .filter(|g| !g.lines.is_empty())
            .map(|g| {
                let lines = g.lines.iter().map(|line| view! { <li>{said(line)}</li> }).collect_view();
                view! {
                    <h3>{tr(g.heading)}</h3>
                    <ul>{lines}</ul>
                }
            })
            .collect_view();
        // the other things that differ, joined as the junction joins its lists
        let also = summary
            .also
            .into_iter()
            .reduce(|head, tail| Said::new("jn-list-comma").with("head", Arg::Said(Box::new(head))).with("tail", Arg::Said(Box::new(tail))))
            .map(|list| {
                let text = said(&Said::new("cmp-also").with("list", Arg::Said(Box::new(list))));
                view! { <p class="compare-also">{text}</p> }
            });
        view! {
            <p class="compare-headline">{headline}</p>
            {groups}
            {also}
        }
        .into_any()
    };
    view! {
        <h1 id="compare-h">{title}</h1>
        <a id="compare-back" href=move || host.with_value(|h| h.back_href())>
            {move || host.with_value(|h| tr(h.back_key())())}
        </a>
        <div class="compare-picks">
            {menu(Pick::A, "compare-a", "cmp-pick-a")} {menu(Pick::B, "compare-b", "cmp-pick-b")}
        </div>
        <p id="compare-refusal" class="compare-refusal">
            {refusal}
        </p>
        <div class="compare-cols">
            <section class="compare-col" aria-labelledby="compare-a-h">
                <h2 id="compare-a-h">{heading(0)}</h2>
                {move || column_a.with_value(|column| column())}
            </section>
            <section class="compare-col" aria-labelledby="compare-b-h">
                <h2 id="compare-b-h">{heading(1)}</h2>
                {move || column_b.with_value(|column| column())}
            </section>
        </div>
        {eye_level.map(|pictures| {
            view! {
                <section id="compare-eye" aria-labelledby="compare-eye-h">
                    <h2 id="compare-eye-h">{tr("cmp-eye-h")}</h2>
                    {pictures}
                </section>
            }
        })}
        <section id="compare-summary" aria-labelledby="compare-summary-h">
            <h2 id="compare-summary-h">{tr("cmp-summary-h")}</h2>
            {summary}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;

    #[test]
    fn the_columns_memo_always_reports_a_change_so_the_drawings_follow_every_pick() {
        assert!(columns_changed(Some(&1), Some(&1)), "an equal pair is still drawn again");
        assert!(columns_changed::<u8>(None, None));
    }
    use crate::compare::{CompareHost, CompareState, DiffGroup, Pick, Summary};
    use cityloom_util_text_model::i18n::Locale;
    use cityloom_util_text_model::said::{Arg, Said};
    use cityloom_util_text_model::units::Units;
    use cityloom_util_view::testing::html;

    struct Fake {
        i18n: Rc<cityloom_util_text_model::i18n::I18n>,
        state: CompareState,
        summary: Summary,
        units: leptos::prelude::ArcRwSignal<Units>,
    }

    impl CompareHost for Fake {
        fn i18n(&self) -> Rc<cityloom_util_text_model::i18n::I18n> {
            self.i18n.clone()
        }
        fn compare_state(&self) -> &CompareState {
            &self.state
        }
        fn choose(&self, side: Pick, id: Option<u32>) {
            self.state.set(side, id);
        }
        fn summary(&self) -> Summary {
            self.summary.clone()
        }
        fn back_href(&self) -> String {
            "street.html?street=7".into()
        }
        fn back_key(&self) -> &'static str {
            "cmp-back-street"
        }
        fn place_name(&self) -> Said {
            Said::new("city-the-edge-of-the-map")
        }
        fn units(&self) -> Units {
            self.units.get()
        }
        fn set_units(&self, units: Units) {
            self.units.set(units);
        }
    }

    fn fake(locale: Locale, summary: Summary) -> Rc<Fake> {
        let state = CompareState::default();
        state.list(vec![(1, "Wider".into()), (2, "Greener".into())]);
        state.set(Pick::B, Some(1));
        Rc::new(Fake {
            i18n: cityloom_util_text_model::word_testing::i18n_for(locale),
            state,
            summary,
            units: leptos::prelude::ArcRwSignal::new(Units::Metres),
        })
    }

    fn one_group() -> Summary {
        Summary { groups: vec![DiffGroup { heading: "cmp-h-space", lines: vec![Said::new("scenario-missing")] }], also: vec![Said::new("cmp-other-speed")] }
    }

    fn render(host: Rc<Fake>) -> String {
        html(move || {
            view! { <CompareFrame host=host column_a=|| view! { <p>"col a"</p> }.into_any() column_b=|| view! { <p>"col b"</p> }.into_any()/> }.into_any()
        })
    }

    #[test]
    fn two_pickers_list_the_baseline_first_then_each_design() {
        let out = render(fake(Locale::En, one_group()));
        for id in ["compare-a", "compare-b"] {
            let at = out.find(&format!("id=\"{id}\"")).unwrap();
            let rest = &out[at..out[at..].find("</select>").unwrap() + at];
            let base = rest.find("<option value=\"base\"").unwrap();
            let one = rest.find("<option value=\"1\"").unwrap();
            let two = rest.find("<option value=\"2\"").unwrap();
            assert!(base < one && one < two, "{id}: {rest}");
        }
        assert!(out.contains("<label for=\"compare-a\">Design A</label>"), "{out}");
        assert!(out.contains("<label for=\"compare-b\">Design B</label>"));
        assert!(out.contains("id=\"compare-h\""));
        assert!(out.contains("id=\"compare-back\""));
        assert!(out.contains("Back to the street"));
        assert!(out.contains("href=\"street.html?street=7\""));
        assert!(out.contains("id=\"compare-refusal\""));
    }

    #[test]
    fn the_columns_are_labelled_by_their_headings_with_the_design_names() {
        let out = render(fake(Locale::En, one_group()));
        assert!(out.contains("aria-labelledby=\"compare-a-h\""), "{out}");
        assert!(out.contains("aria-labelledby=\"compare-b-h\""));
        assert!(out.contains("A: Baseline"), "{out}");
        assert!(out.contains("B: Wider"));
        assert!(out.contains("col a") && out.contains("col b"));
    }

    #[test]
    fn the_summary_lists_groups_lines_and_what_else_differs() {
        let out = render(fake(Locale::En, one_group()));
        assert!(out.contains("What differs in B"), "{out}");
        assert!(out.contains("<h3>Space</h3>"), "{out}");
        assert!(out.contains("That scenario is no longer here."));
        assert!(out.contains("Also differs in: speed limits"), "{out}");
        assert!(out.contains("differs from Baseline in 2 ways"), "{out}");
    }

    #[test]
    fn several_other_things_are_joined_with_commas() {
        let mut summary = one_group();
        summary.also.push(Said::new("cmp-other-stops").with("x", Arg::Num(1)));
        let out = render(fake(Locale::En, summary));
        assert!(out.contains("Also differs in: speed limits, stops"), "{out}");
    }

    #[test]
    fn an_empty_summary_says_the_designs_are_the_same() {
        let out = render(fake(Locale::En, Summary { groups: vec![DiffGroup { heading: "cmp-h-space", lines: vec![] }], also: vec![] }));
        assert!(out.contains("Wider and Baseline are the same."), "{out}");
        assert!(!out.contains("compare-also"));
        assert!(!out.contains("<h3"));
    }

    #[test]
    fn it_is_drawn_in_french_with_a_no_break_space_before_the_colon() {
        let out = render(fake(Locale::FrCa, one_group()));
        assert!(out.contains(">Conception A</label>"), "{out}");
        assert!(out.contains("Diffère aussi par\u{a0}: les limites de vitesse"), "{out}");
    }

    #[test]
    fn the_summary_speaks_the_glossarys_french() {
        use cityloom_util_text_model::word_testing::{en, fr};
        let check = |key| Said::new(key).with("check", Arg::Text("Trottoir assez large".into()));
        assert_eq!(fr(&check("cmp-only-passes")), "Réussite seulement dans B\u{a0}: Trottoir assez large");
        assert_eq!(fr(&check("cmp-only-fails")), "Échec seulement dans B\u{a0}: Trottoir assez large");
        let piece = |key| Said::new(key).with("kind", Arg::KindLower("travel")).with("width", Arg::Length(3_000));
        assert!(fr(&piece("cmp-piece-added")).starts_with("Ajout\u{a0}: "), "{}", fr(&piece("cmp-piece-added")));
        assert!(fr(&piece("cmp-piece-removed")).starts_with("Retrait\u{a0}: "), "{}", fr(&piece("cmp-piece-removed")));
        assert_eq!(fr(&Said::new("cmp-other-arm-details")), "les détails des rues à la jonction");
        assert_eq!((en(&Said::new("cmp-other-raised")), fr(&Said::new("cmp-other-raised"))), ("the raised table".into(), "le carrefour surélevé".into()));
        assert_eq!((en(&Said::new("cmp-h-arms")), fr(&Said::new("cmp-h-arms"))), ("Streets".into(), "Rues".into()));
    }

    #[test]
    fn a_refusal_is_said_under_the_pickers() {
        let host = fake(Locale::En, one_group());
        host.state.refuse(Said::new("scenario-missing"));
        let out = render(host);
        let at = out.find("id=\"compare-refusal\"").unwrap();
        let paragraph = &out[at..];
        let text = &paragraph[paragraph.find('>').unwrap() + 1..paragraph.find("</p>").unwrap()];
        assert_eq!(text, "That scenario is no longer here.", "{out}");
    }

    #[test]
    fn lengths_are_said_in_the_units_the_page_shows() {
        let width = Said::new("cmp-piece-added").with("kind", Arg::KindLower("travel")).with("width", Arg::Length(3_048));
        let summary = Summary { groups: vec![DiffGroup { heading: "cmp-h-pieces", lines: vec![width] }], also: vec![] };
        let host = fake(Locale::En, summary);
        host.set_units(Units::Feet);
        let out = render(host);
        assert!(out.contains(", 10.0 ft</li>"), "{out}");
    }

    #[test]
    fn a_menu_value_is_the_baseline_or_an_id() {
        assert_eq!(picked("base"), None);
        assert_eq!(picked("3"), Some(3));
        // not a design of the menu: taken as the baseline, which the menu always holds
        assert_eq!(picked("x"), None);
        assert_eq!(value_of(None), "base");
        assert_eq!(value_of(Some(3)), "3");
    }
}
