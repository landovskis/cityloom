//! Getting the roads of the area a page works in, before the page opens its city.

#[cfg(target_arch = "wasm32")]
use std::rc::Rc;

use crate::city::store::CityStore;
use crate::place::loader::{Loader, Next, Problem};
use cityloom_util_ports_model::ports::Ports;
#[cfg(target_arch = "wasm32")]
use cityloom_util_text_model::i18n::I18n;

/// Gets the roads of the area of the page whose ports these are (`Loader::load`), and keeps why they could not be had
/// (`place::set_why_no_roads`). A project whose data is gone is noted (`project::getting`), so that the home page,
/// where the current streets are offered, offers them, though the project was made on another device. A project the
/// home page does not list (a shared design's copy) is offered nothing there, and is told only that the data is gone.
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
        crate::place::set_why_no_roads(result.as_ref().err().map(|problem| problem.said.clone()));
        done(result);
    });
}

/// Gets the roads of the area the person is working in, from where they come from, unless they are already kept. `ports`
/// are those of the page's project (`project::context::peek`) and `i18n` the words in the language the page starts in.
/// Resolves with the empty string when the city is ready, or with what went wrong, in words; the city is then the
/// sample, so the page still works. With `keep_loader` the loader stays up, for the page to take down
/// (`place::end_loading`).
#[cfg(target_arch = "wasm32")]
pub fn prepare_city(ports: Ports, i18n: Rc<I18n>, keep_loader: bool) -> js_sys::Promise {
    js_sys::Promise::new(&mut |resolve, _| {
        let (ports, i18n) = (ports.clone(), i18n.clone());
        let announcer = ports.announcer.clone();
        let _ = any_spawner::Executor::init_wasm_bindgen();
        let waiting = crate::place::show_loading(i18n.clone());
        load_for_page(ports, move |result| {
            match waiting {
                Some(loader) if keep_loader => crate::place::hold_loading(loader),
                waiting => drop(waiting),
            }
            let problem = crate::place::problem_in_words(&i18n, result.map_err(|problem| problem.said));
            if !problem.is_empty() {
                announcer.say(&problem);
            }
            let _ = resolve.call1(&leptos::wasm_bindgen::JsValue::NULL, &leptos::wasm_bindgen::JsValue::from_str(&problem));
        });
    })
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;
    use crate::project::getting::tests::{GONE, NEWER, again, asked, gone, list_of, rimouski_area, rimouski_streets};
    use crate::project::getting::{GETTING_KEY, Streets};
    use crate::project::model::Project;
    use crate::project::store::ProjectStore;
    use crate::project::tests::page::{DATE, Home, home, home_over};
    use cityloom_util_ports_model::ports::{AreaFailure, AreaStreets, Storage, test_ports_full};
    use cityloom_util_text_model::i18n::Locale;
    use cityloom_util_text_model::said::say_now;
    use cityloom_util_text_model::units::Units;

    /// A project that came from another device (never made here), whose map page is opened: what that page's load
    /// gives.
    fn map_page_of(h: &Home, id: &str, answer: Result<AreaStreets, AreaFailure>) -> Result<(), Problem> {
        let ports = cityloom_util_ports_model::scoped::in_project(h.t.ports.clone(), id);
        let result = Rc::new(RefCell::new(None));
        let told = result.clone();
        load_for_page(ports, move |r| *told.borrow_mut() = Some(r));
        assert!(h.t.areas.answer(answer));
        result.borrow_mut().take().expect("the load is done")
    }

    /// A home page over a browser that pulled the project `p9` in Rimouski from the server.
    fn with_a_pulled_project() -> Home {
        let t = test_ports_full();
        let pulled = Project {
            id: "p9".into(),
            name: "Elsewhere".into(),
            area: rimouski_area().to_query(),
            created_at: cityloom_util_text_model::time::stamp(0),
            placeholder: false,
        };
        assert!(ProjectStore::new(t.ports.storage.clone()).put_raw(pulled));
        home_over(Locale::En, t)
    }

    #[test]
    fn data_gone_on_the_map_page_is_offered_on_the_home_page() {
        let h = with_a_pulled_project();
        assert_eq!(h.vm.streets("p9"), Streets::Settled);
        assert!(h.t.areas.calls().is_empty(), "a project from another device is not fetched here");
        let problem = map_page_of(&h, "p9", gone()).unwrap_err();
        assert_eq!(problem.next, Next::UseCurrent(NEWER.to_string()));
        assert_eq!(problem.said.key, "place-area-gone", "the home page lists it, so the map sends there");
        assert_eq!(list_of(&h.t.storage), ["p9"]);
        let h = again(h);
        assert_eq!(h.t.areas.calls(), asked(DATE));
        assert!(h.t.areas.answer(gone()));
        assert_eq!(h.vm.streets("p9"), Streets::Failed { why: GONE.to_string(), next: Next::UseCurrent(NEWER.to_string()) });
    }

    #[test]
    fn the_page_s_load_keeps_why_there_are_no_roads_until_one_goes_well() {
        let h = with_a_pulled_project();
        assert_eq!(crate::place::why_no_roads(), None);
        let problem = map_page_of(&h, "p9", gone()).unwrap_err();
        assert_eq!(crate::place::why_no_roads(), Some(problem.said));
        map_page_of(&h, "p9", Ok(rimouski_streets())).unwrap();
        assert_eq!(crate::place::why_no_roads(), None);
    }

    #[test]
    fn a_shared_design_s_copy_whose_data_is_gone_leaves_no_id_behind_and_is_not_sent_to_projects() {
        let h = home();
        let copy = crate::project::copies::keep(&h.t.ports.storage, "tok", "Shared", &rimouski_area().to_query(), &[]).unwrap();
        let problem = map_page_of(&h, &copy, gone()).unwrap_err();
        assert_eq!(problem.next, Next::UseCurrent(NEWER.to_string()));
        assert_eq!(h.t.storage.recall(GETTING_KEY), None);
        // Projects does not list the copy, so there is nothing to do there: the message says only what is so.
        for (locale, said) in [
            (Locale::En, "The streets of Rimouski as they were when this project was made are no longer available."),
            (Locale::FrCa, "Les rues de Rimouski telles qu’elles étaient à la création de ce projet ne sont plus disponibles."),
        ] {
            let words = say_now(&cityloom_util_text_model::word_testing::i18n_for(locale), Units::Metres, &problem.said);
            assert_eq!(words.replace(['\u{2068}', '\u{2069}'], ""), said);
        }
        assert_eq!(crate::place::why_no_roads(), Some(problem.said), "the map says the same");
    }

    #[test]
    fn the_map_page_adds_only_a_project_whose_data_is_gone() {
        for answer in [Ok(rimouski_streets()), Err(AreaFailure::Busy), Err(AreaFailure::NoRoads)] {
            let h = with_a_pulled_project();
            let _ = map_page_of(&h, "p9", answer);
            assert_eq!(h.t.storage.recall(GETTING_KEY), None);
        }
        // and a page in no project adds none
        let h = with_a_pulled_project();
        let root = h.t.ports.clone();
        CityStore::choose(&*root.storage, &rimouski_area());
        let told = Rc::new(RefCell::new(None));
        let said = told.clone();
        load_for_page(root, move |r| *said.borrow_mut() = r.err().map(|problem| problem.said.key));
        assert!(h.t.areas.answer(gone()));
        assert_eq!(h.t.storage.recall(GETTING_KEY), None);
        assert_eq!(*told.borrow(), Some("place-area-gone-unlisted".into()));
    }
}
