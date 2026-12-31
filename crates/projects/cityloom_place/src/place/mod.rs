//! A place and the roads in it: what is asked of the metro tiles, and how their answers are read. Pure, so it is
//! tested without a network.

pub mod gazetteer;
pub mod loader;
#[cfg(any(test, feature = "testing"))]
pub mod view;
// only `show_loading` mounts it, in the browser
#[cfg(all(target_arch = "wasm32", not(any(test, feature = "testing"))))]
mod view;

#[cfg(target_arch = "wasm32")]
use std::rc::Rc;

use cityloom_util_text_model::i18n::{I18n, Resources};
use cityloom_util_text_model::said::Said;
use cityloom_util_text_model::units::Units;

/// What the slice says, in both languages.
pub const RESOURCES: Resources = Resources { en: include_str!("i18n/en.ftl"), fr: include_str!("i18n/fr.ftl") };

/// A place's message in words, for a command: nothing is watched. Nothing a place says has a length in it, so the
/// units do not matter.
pub fn say_now(i18n: &I18n, said: &Said) -> String {
    cityloom_util_text_model::said::say_now(i18n, Units::Metres, said)
}

/// What a load went wrong with, in words; the empty string when it went well.
pub fn problem_in_words(i18n: &I18n, result: Result<(), Said>) -> String {
    result.err().map(|why| say_now(i18n, &why)).unwrap_or_default()
}

/// Why the roads of this page's area could not be had, as the page's load last said (`set_why_no_roads`); none when
/// they were.
pub fn why_no_roads() -> Option<Said> {
    WHY_NO_ROADS.with_borrow(Option::clone)
}

/// Keeps what the page's load found: why the area's roads could not be had, or none when they were.
pub fn set_why_no_roads(why: Option<Said>) {
    WHY_NO_ROADS.set(why);
}

thread_local! {
    /// What `why_no_roads` gives: a page is one thread, and loads its area's roads once, before it opens the city.
    static WHY_NO_ROADS: std::cell::RefCell<Option<Said>> = const { std::cell::RefCell::new(None) };
}

/// Says in the page's `view::SLOT`, where it has one, that the roads are being got, until what this gives is dropped.
#[cfg(target_arch = "wasm32")]
pub fn show_loading(i18n: Rc<I18n>) -> Option<impl Drop> {
    use leptos::wasm_bindgen::JsCast;
    let slot = leptos::prelude::document().get_element_by_id(view::SLOT);
    slot.map(|slot| leptos::mount::mount_to(slot.unchecked_into(), move || leptos::view! { <view::CityLoading i18n=i18n/> }))
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    static HELD_LOADER: std::cell::RefCell<Option<Box<dyn std::any::Any>>> = const { std::cell::RefCell::new(None) };
}

/// Keeps what `show_loading` gave past the load of the roads, for a page that has more to wait for.
#[cfg(target_arch = "wasm32")]
pub fn hold_loading(loader: impl std::any::Any) {
    HELD_LOADER.set(Some(Box::new(loader)));
}

/// Takes down the loader `hold_loading` kept; nothing when none is kept.
#[cfg(target_arch = "wasm32")]
pub fn end_loading() {
    drop(HELD_LOADER.take());
}

/// Draws the loader `hold_loading` kept again, in the words of `i18n`; nothing when none is kept.
#[cfg(target_arch = "wasm32")]
pub fn reword_loading(i18n: Rc<I18n>) {
    if HELD_LOADER.take().is_some()
        && let Some(loader) = show_loading(i18n)
    {
        hold_loading(loader);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_place_ftl_files_have_the_same_messages_and_variables() {
        use cityloom_util_text_model::word_testing::parity_problems;
        assert_eq!(parity_problems(RESOURCES.en, RESOURCES.fr), Vec::<String>::new());
    }

    #[test]
    fn the_words_of_the_place_search_are_gone_with_it() {
        // A project's area is fixed when it is made: nothing searches for a place any more.
        let gone = [
            "place-search-label",
            "place-search-placeholder",
            "place-results",
            "place-find",
            "place-open",
            "place-searching",
            "place-found",
            "place-nothing",
            "place-loading",
            "place-search-unexpected",
            "place-area-not-kept",
            "place-problem",
        ];
        for ftl in [RESOURCES.en, RESOURCES.fr] {
            let held: Vec<&str> = ftl.lines().filter_map(|l| l.split_once(" =").map(|(id, _)| id.trim())).filter(|id| gone.contains(id)).collect();
            assert_eq!(held, Vec::<&str>::new());
        }
    }

    #[test]
    fn a_load_failure_is_worded_in_the_language_the_page_starts_in() {
        use cityloom_util_ports_model::ports::test_ports_with_page;
        use cityloom_util_text_model::i18n::{Locale, detect};
        let (ports, page, _) = test_ports_with_page();
        *page.languages.borrow_mut() = vec!["fr-CA".into()];
        let failure = || Err(Said::new("place-roads-not-kept"));
        let words = |locale| problem_in_words(&cityloom_util_text_model::word_testing::i18n_for(locale), failure());
        assert_eq!(detect(&ports), Locale::FrCa);
        assert_eq!(words(detect(&ports)), "Les rues n’ont pas pu être conservées\u{a0}: le stockage est bloqué ou plein");
        assert_eq!(words(Locale::En), "The roads could not be kept: storage is blocked or full");
        assert_eq!(problem_in_words(&cityloom_util_text_model::word_testing::i18n_for(detect(&ports)), Ok(())), "");
    }
}
