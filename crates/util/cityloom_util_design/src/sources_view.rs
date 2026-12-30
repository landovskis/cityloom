//! The sources of a rule, drawn under it as a disclosure: the summary says whether the rule is a placeholder, has
//! named sources, is verified against them or is set by the profile, and opening it shows where the rule applies, the
//! figures checked (or set by the profile) and the references. A reference opens in a new tab, so
//! the person keeps the editing context they were in.

use leptos::prelude::*;

use cityloom_util_design_model::sources::{Confidence, Note, note};
use cityloom_util_text_model::i18n::{Args, I18n};
use cityloom_util_text_model::units::Units;

/// The disclosure of the rule `rule`, worded in the page's language.
/// `check` is the words of the check the note sits under; it names the summary for a screen reader, since every
/// summary would otherwise read alike.
pub fn source_note(rule: &'static str, check: &str, i18n: &I18n, units: Units) -> impl IntoView + use<> {
    source_note_under(rule, &[], check, i18n, units)
}

/// The same, on a page with a standards profile in force that sets the figures `overridden` (ids) of the rule.
pub fn source_note_under(rule: &'static str, overridden: &[&'static str], check: &str, i18n: &I18n, units: Units) -> impl IntoView + use<> {
    let n = note(rule, overridden, i18n, units);
    let name = i18n.tr("src-summary-for", &Args::new().str("summary", n.summary.clone()).str("check", check));
    let figures_label = i18n.tr(if n.confidence == Confidence::Profile { "src-figures-profile" } else { "src-figures-verified" }, &Args::new());
    disclosure(n, name, i18n.tr("src-open", &Args::new()), figures_label)
}

/// The disclosure of a note already worded: `name` is the summary's name for a screen reader, `open` the words of a link,
/// `figures_label` the name of the list of figures, which tells it from the list of references.
fn disclosure(n: Note, name: String, open: String, figures_label: String) -> impl IntoView + use<> {
    let placeholder = n.confidence == Confidence::Placeholder;
    let figures = (!n.figures.is_empty()).then(|| {
        let lines = n.figures.into_iter().map(|line| view! { <li>{line}</li> }).collect_view();
        view! { <ul class="src-figures" aria-label=figures_label>{lines}</ul> }
    });
    let sources = n
        .sources
        .into_iter()
        .map(|s| {
            let link = s.url.map(|href| view! { " " <a href=href target="_blank" rel="noopener noreferrer" aria-label=s.open.clone()>{open.clone()}</a> });
            view! { <li>{s.text}{link}</li> }
        })
        .collect_view();
    view! {
        <details class="src" class:placeholder=placeholder>
            <summary aria-label=name>{n.summary}</summary>
            <p>{n.applies}</p>
            {figures}
            <ul>{sources}</ul>
        </details>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cityloom_util_text_model::i18n::Locale;
    use cityloom_util_view::testing::html;

    #[test]
    fn a_placeholder_rule_is_marked_and_lists_no_reference() {
        let h = html(|| source_note("green-spacing", "Check", &cityloom_util_text_model::word_testing::i18n_for(Locale::En), Units::Metres).into_any());
        assert!(
            h.contains("class=\"src placeholder\"")
                && h.contains("Source: placeholder, no source")
                && h.contains("aria-label=\"Source: placeholder, no source (Check)\"")
        );
        assert!(!h.contains("<a "));
    }

    #[test]
    fn a_cited_rule_says_its_status_and_names_its_references() {
        let h = html(|| source_note("transition-room", "Check", &cityloom_util_text_model::word_testing::i18n_for(Locale::En), Units::Metres).into_any());
        assert!(h.contains("class=\"src\"") && h.contains("Source: named, figures not checked"));
        assert!(h.contains("Regional Municipality of York"));
    }

    #[test]
    fn a_reference_with_a_link_opens_in_a_new_tab_and_the_name_says_so() {
        use cityloom_util_design_model::sources::NoteSource;
        let note = Note {
            confidence: Confidence::Unchecked,
            summary: "Source: named".into(),
            applies: "Applies here.".into(),
            figures: Vec::new(),
            sources: vec![NoteSource {
                text: "Publisher, Title".into(),
                url: Some("https://example.org/doc"),
                open: "Open reference: Title (opens in a new tab)".into(),
            }],
        };
        let h = html(|| disclosure(note, "Source: named (Check)".into(), "Open reference".into(), String::new()).into_any());
        assert!(h.contains("href=\"https://example.org/doc\"") && h.contains("target=\"_blank\"") && h.contains("rel=\"noopener noreferrer\""));
        assert!(h.contains(">Open reference<") && h.contains("aria-label=\"Open reference: Title (opens in a new tab)\""));
    }

    #[test]
    fn a_verified_rule_lists_its_checked_figures_apart_from_its_references() {
        let note = Note {
            confidence: Confidence::Verified,
            summary: "Source: verified".into(),
            applies: "Applies here.".into(),
            figures: vec!["Door buffer: 0.5 m".into()],
            sources: Vec::new(),
        };
        let h = html(|| disclosure(note, "Source: verified (Check)".into(), "Open reference".into(), "Figures verified".into()).into_any());
        assert!(h.contains("<ul aria-label=\"Figures verified\" class=\"src-figures\"><li>Door buffer: 0.5 m</li>"), "{h}");
        assert!(!h.contains("placeholder"));
    }

    #[test]
    fn a_rule_the_profile_sets_says_so_and_names_the_figure() {
        let h = html(|| {
            source_note_under("green-spacing", &["tree-spacing-s"], "Check", &cityloom_util_text_model::word_testing::i18n_for(Locale::En), Units::Metres)
                .into_any()
        });
        assert!(h.contains("class=\"src\"") && h.contains("set by the standards profile"), "{h}");
        assert!(h.contains("<ul aria-label=\"Figures the profile sets\" class=\"src-figures\">"), "{h}");
    }

    /// The words of a cited rule compare CityLoom's own figure with its source; under a profile they must say so.
    #[test]
    fn a_cited_rule_the_profile_sets_says_that_its_words_are_about_the_built_in_figure() {
        for (locale, lead) in [
            (
                Locale::En,
                "The standards profile in force sets figures of this rule. What follows is about CityLoom's built-in figures, not the profile's. Parking beside",
            ),
            (
                Locale::FrCa,
                "Le profil de normes en vigueur fixe des chiffres de cette règle. Ce qui suit porte sur les chiffres de base de CityLoom, et non sur ceux du profil. ",
            ),
        ] {
            let i18n = cityloom_util_text_model::word_testing::i18n_for(locale);
            let under = note("curb-bike", &["door-buffer"], &i18n, Units::Metres).applies;
            assert!(under.starts_with(lead), "{under}");
            assert!(under.ends_with(&note("curb-bike", &[], &i18n, Units::Metres).applies), "{under}");
        }
    }

    #[test]
    fn a_rule_with_nothing_checked_and_no_profile_has_no_list_of_figures() {
        let h = html(|| source_note("curb-sidewalk", "Check", &cityloom_util_text_model::word_testing::i18n_for(Locale::En), Units::Metres).into_any());
        assert!(!h.contains("src-figures"));
    }
}
