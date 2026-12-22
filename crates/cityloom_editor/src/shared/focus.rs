//! The keyboard's focus given to an element once the page has drawn what a press changed, as the details' paths do
//! (the map's, the street's and the junction's current step), without taking it from a control the person has moved
//! on to before that frame.

/// Gives the focus to the element `id` on the next animation frame, once the page has drawn what a press changed. Not
/// if the person has moved the focus on to another control in between (typed in the search, say): only while it is
/// still where it was when this was called, or has fallen to the page with the control pressed.
pub fn after_press(id: impl Into<std::borrow::Cow<'static, str>>) {
    let id = id.into();
    #[cfg(target_arch = "wasm32")]
    {
        use leptos::prelude::{document, request_animation_frame};
        use leptos::wasm_bindgen::JsCast;

        let pressed = document().active_element();
        request_animation_frame(move || {
            let doc = document();
            if moved_on(doc.active_element().as_ref(), pressed.as_ref(), |el| el.tag_name() == "BODY") {
                return;
            }
            if let Some(el) = doc.get_element_by_id(&id).and_then(|el| el.dyn_into::<leptos::web_sys::HtmlElement>().ok()) {
                let _ = el.focus();
            }
        });
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = id;
}

/// `after_press` for an element whose id is made at run time.
pub fn after_press_to(id: String) {
    after_press(id);
}

/// Whether the person has moved the focus on: it is now on an element (`now`) that is neither the page (`is_page`) nor
/// the element that had it at the press (`pressed`).
#[cfg(any(target_arch = "wasm32", test))]
fn moved_on<E: PartialEq>(now: Option<&E>, pressed: Option<&E>, is_page: impl Fn(&E) -> bool) -> bool {
    now.is_some_and(|el| !is_page(el) && Some(el) != pressed)
}

#[cfg(test)]
mod tests {
    use super::moved_on;

    fn moved(now: Option<&str>, pressed: Option<&str>) -> bool {
        moved_on(now.as_ref(), pressed.as_ref(), |el| *el == "BODY")
    }

    #[test]
    fn the_focus_still_where_the_press_left_it_has_not_moved_on() {
        assert!(!moved(Some("map-go-areas"), Some("map-go-areas")));
        // a press that does not focus its button (Safari) leaves it on the page
        assert!(!moved(Some("BODY"), Some("BODY")));
    }

    #[test]
    fn the_focus_fallen_to_the_page_or_to_nothing_has_not_moved_on() {
        // the control pressed went with the level it was in
        assert!(!moved(Some("BODY"), Some("map-go-areas")));
        assert!(!moved(None, Some("map-go-areas")));
    }

    #[test]
    fn the_focus_on_another_control_has_moved_on() {
        assert!(moved(Some("search"), Some("map-go-areas")));
        assert!(moved(Some("search"), Some("BODY")));
        assert!(moved(Some("search"), None));
    }
}
