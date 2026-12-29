//! What the keys do in a presentation: the steps move on and back, the first and last step are one key away, and Escape
//! leaves. A clicker's keys (Page Down, Page Up) are the arrows' and Page Down / Page Up's own.

// What the keys do in a presentation is decided here; the press itself is the UI crate's.
pub use cityloom_ui::keys::Press;

/// Where a key of the presentation goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Go {
    Next,
    Previous,
    First,
    Last,
    /// Leave the presentation for the page it came from.
    Leave,
}

/// Where a key pressed during a presentation goes, with whether the browser's own use of it is to be stopped. Escape is
/// the only key left to the browser. A key held with Ctrl, Cmd or Alt, a repeat, a composing input method or a key another
/// handler has taken is not ours.
pub fn on_key(press: &Press) -> Option<(Go, bool)> {
    if press.ctrl || press.meta || press.alt || press.repeat || press.composing || press.taken {
        return None;
    }
    match press.key {
        "ArrowRight" | "ArrowDown" | "PageDown" | " " | "Enter" => Some((Go::Next, true)),
        "ArrowLeft" | "ArrowUp" | "PageUp" | "Backspace" => Some((Go::Previous, true)),
        "Home" => Some((Go::First, true)),
        "End" => Some((Go::Last, true)),
        "Escape" => Some((Go::Leave, false)),
        _ => None,
    }
}

/// What has the focus when a key is pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focused {
    Page,
    /// A button or a link.
    Pressable,
    Field,
}

/// Whether a key is already somebody's (`Press::taken`): another handler took it, a field has the focus, or it is one
/// that presses the focused button or link. The arrows and Escape go on working from a button.
pub fn taken(key: &str, focused: Focused, handled: bool) -> bool {
    handled || focused == Focused::Field || (focused == Focused::Pressable && matches!(key, "Enter" | " "))
}

/// Whether Enter held down is about to press the focused button or link again, which the page stops: repeats are
/// ignored, for a control as for the page. Space needs no stopping: a button acts on it as it is let go.
pub fn held_press(key: &str, focused: Focused, repeat: bool) -> bool {
    repeat && focused == Focused::Pressable && key == "Enter"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: &str) -> Press<'_> {
        Press { key, ctrl: false, meta: false, alt: false, repeat: false, composing: false, taken: false }
    }

    #[test]
    fn each_next_key_goes_next() {
        for key in ["ArrowRight", "ArrowDown", "PageDown", " ", "Enter"] {
            assert_eq!(on_key(&press(key)), Some((Go::Next, true)), "{key:?}");
        }
    }

    #[test]
    fn each_previous_key_goes_back() {
        for key in ["ArrowLeft", "ArrowUp", "PageUp", "Backspace"] {
            assert_eq!(on_key(&press(key)), Some((Go::Previous, true)), "{key:?}");
        }
    }

    #[test]
    fn home_and_end() {
        assert_eq!(on_key(&press("Home")), Some((Go::First, true)));
        assert_eq!(on_key(&press("End")), Some((Go::Last, true)));
    }

    #[test]
    fn escape_leaves_without_preventing() {
        assert_eq!(on_key(&press("Escape")), Some((Go::Leave, false)));
    }

    #[test]
    fn modifiers_repeats_and_composing_are_ignored() {
        for held in [
            Press { ctrl: true, ..press("ArrowRight") },
            Press { meta: true, ..press("ArrowRight") },
            Press { alt: true, ..press("ArrowRight") },
            Press { repeat: true, ..press("ArrowRight") },
            Press { composing: true, ..press("ArrowRight") },
            Press { taken: true, ..press("ArrowRight") },
            Press { ctrl: true, ..press("Escape") },
            Press { meta: true, ..press("Home") },
        ] {
            assert_eq!(on_key(&held), None, "{held:?}");
        }
        assert_eq!(on_key(&press("a")), None, "other keys are not ours");
        assert_eq!(on_key(&press("Tab")), None, "other keys are not ours");
    }

    #[test]
    fn a_focused_control_keeps_the_keys_that_press_it() {
        for key in ["Enter", " "] {
            assert!(taken(key, Focused::Pressable, false), "{key:?} presses the button or follows the link");
            assert!(!taken(key, Focused::Page, false), "{key:?}");
        }
        assert!(!taken("ArrowRight", Focused::Pressable, false), "the arrows still move");
        assert!(!taken("Escape", Focused::Pressable, false), "Escape still leaves");
        assert!(taken("ArrowRight", Focused::Field, false), "a field keeps every key");
        assert!(taken("ArrowRight", Focused::Page, true), "another handler took it");
    }

    #[test]
    fn page_down_and_page_up_work_as_a_clicker_sends_them() {
        assert_eq!(on_key(&press("PageDown")), Some((Go::Next, true)));
        assert_eq!(on_key(&press("PageUp")), Some((Go::Previous, true)));
    }

    #[test]
    fn a_held_enter_presses_a_focused_control_once() {
        assert!(held_press("Enter", Focused::Pressable, true));
        assert!(!held_press("Enter", Focused::Pressable, false), "the press itself");
        assert!(!held_press("Enter", Focused::Page, true) && !held_press("Enter", Focused::Field, true), "no control's");
        // a button acts on Space as it is let go, so holding it presses once by itself
        assert!(!held_press(" ", Focused::Pressable, true));
        assert!(!held_press("ArrowRight", Focused::Pressable, true), "not a key that presses");
    }
}
