//! A place and the roads in it: what is asked of the metro tiles, and how their answers are read. Pure, so it is
//! tested without a network.

pub mod gazetteer;
pub mod loader;
pub mod tiles;
pub mod view;

use crate::city::store::CityStore;
use crate::place::loader::{Loader, Next, Problem};
use crate::shared::i18n::{I18n, Resources};
use crate::shared::ports::Ports;
use crate::shared::said::Said;
use crate::shared::units::Units;

/// What the slice says, in both languages.
pub const RESOURCES: Resources = Resources { en: include_str!("i18n/en.ftl"), fr: include_str!("i18n/fr.ftl") };

/// A place's message in words, for a command: nothing is watched. Nothing a place says has a length in it, so the
/// units do not matter.
pub fn say_now(i18n: &I18n, said: &Said) -> String {
    crate::shared::said::say_now(i18n, Units::Metres, said)
}

/// What a load went wrong with, in words; the empty string when it went well.
pub fn problem_in_words(i18n: &I18n, result: Result<(), Said>) -> String {
    result.err().map(|why| say_now(i18n, &why)).unwrap_or_default()
}

/// Why the roads of this page's area could not be had, as the last `load_for_page` found it; none when they were.
pub fn why_no_roads() -> Option<Said> {
    WHY_NO_ROADS.with_borrow(Option::clone)
}

thread_local! {
    /// What `why_no_roads` gives: a page is one thread, and loads its area's roads once, before it opens the city.
    static WHY_NO_ROADS: std::cell::RefCell<Option<Said>> = const { std::cell::RefCell::new(None) };
}

/// Gets the roads of the area of the page whose ports these are (`Loader::load`). A project whose data is gone is
/// noted (`project::getting`), so that the home page, where the current streets are offered, offers them, though the
/// project was made on another device. A project the home page does not list (a shared design's copy) is offered
/// nothing there, and is told only that the data is gone.
pub fn load_for_page(ports: Ports, done: impl FnOnce(Result<(), Problem>) + 'static) {
    let storage = ports.storage.clone();
    let store = CityStore::current(storage.clone(), crate::project::context::area_of(&*storage));
    Loader::new(ports).load(&store, move |mut result| {
        if let Err(Problem { next: Next::UseCurrent(_), said }) = &mut result {
            match storage.project().filter(|id| crate::project::store::find(&*storage, id).is_some()) {
                Some(project) => crate::project::getting::add(&*storage, &project),
                None => said.key = "place-area-gone-unlisted",
            }
        }
        WHY_NO_ROADS.set(result.as_ref().err().map(|problem| problem.said.clone()));
        done(result);
    });
}

/// Gets the roads of the area the person is working in (the area of the page's project, `project::context::peek`),
/// from where they come from, unless they are already kept. The pages call this before they open the city. Resolves
/// with the empty string when the city is ready, or with what went wrong, in words; the city is then the sample, so
/// the page still works.
///
/// What went wrong is worded in the language the page starts in: the stored choice, else the browser's
/// (`detect`, which only reads; the page sets `<html lang>` itself later).
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn prepare_city() -> js_sys::Promise {
    use crate::shared::platform::browser_ports;
    js_sys::Promise::new(&mut |resolve, _| {
        // With no project the default area's roads are got: only the roads are kept (shared by every project), no
        // project's work.
        let root = browser_ports();
        let ports = crate::project::context::peek(root.clone()).unwrap_or(root);
        let announcer = ports.announcer.clone();
        let i18n = crate::i18n_for(crate::shared::i18n::detect(&ports));
        let _ = any_spawner::Executor::init_wasm_bindgen();
        let slot = leptos::prelude::document().get_element_by_id(view::SLOT);
        let waiting = slot.map(|slot| {
            use wasm_bindgen::JsCast;
            let i18n = i18n.clone();
            leptos::mount::mount_to(slot.unchecked_into(), move || leptos::view! { <view::CityLoading i18n=i18n/> })
        });
        load_for_page(ports, move |result| {
            drop(waiting);
            let problem = problem_in_words(&i18n, result.map_err(|problem| problem.said));
            if !problem.is_empty() {
                announcer.say(&problem);
            }
            let _ = resolve.call1(&wasm_bindgen::JsValue::NULL, &wasm_bindgen::JsValue::from_str(&problem));
        });
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_place_ftl_files_have_the_same_messages_and_variables() {
        use crate::shared::i18n::tests::parity_problems;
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
        use crate::shared::i18n::{Locale, detect};
        use crate::shared::ports::test_ports_with_page;
        let (ports, page, _) = test_ports_with_page();
        *page.languages.borrow_mut() = vec!["fr-CA".into()];
        let failure = || Err(Said::new("place-roads-not-kept"));
        let words = |locale| problem_in_words(&crate::i18n_for(locale), failure());
        assert_eq!(detect(&ports), Locale::FrCa);
        assert_eq!(words(detect(&ports)), "Les rues n’ont pas pu être conservées\u{a0}: le stockage est bloqué ou plein");
        assert_eq!(words(Locale::En), "The roads could not be kept: storage is blocked or full");
        assert_eq!(problem_in_words(&crate::i18n_for(detect(&ports)), Ok(())), "");
    }
}
