//! What the keys do on the junction page, as decisions the components carry out.

/// A number a key can step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Bearing,
    Corner,
    Setback,
    Cycle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Select the next (1) or previous (-1) thing round the junction.
    Select(i32),
    /// Step the selected number up or down.
    Step(Step, i32),
    /// Take away the selected part.
    Remove,
    /// Select nothing.
    Deselect,
}

/// What a key does on the drawing, with whether the browser's own use of it is
/// to be stopped. `selected` is the kind of the thing selected, if any.
pub fn on_drawing(key: &str, shift: bool, selected: Option<&str>) -> Option<(Action, bool)> {
    let step = |dir: i32| {
        let what = match selected? {
            "arm" => Step::Bearing,
            "corner" => Step::Corner,
            "crossing" => Step::Setback,
            "cycle" => Step::Cycle,
            _ => return None,
        };
        Some((Action::Step(what, dir), true))
    };
    match key {
        "ArrowRight" | "ArrowLeft" => {
            let dir = if key == "ArrowRight" { 1 } else { -1 };
            // Shift turns the selected street instead of moving to the next thing.
            if shift && selected == Some("arm") { Some((Action::Step(Step::Bearing, dir), true)) } else { Some((Action::Select(dir), true)) }
        }
        "+" | "=" => step(1),
        "-" | "_" => step(-1),
        "Delete" | "Backspace" => Some((Action::Remove, true)),
        "Escape" => selected.map(|_| (Action::Deselect, false)),
        _ => None,
    }
}

// What the keys do in a radio group is the UI crate's.
#[cfg(test)]
pub use cityloom_ui::keys::{Press, radio_choice, radio_choice_from_none, radio_tab_stop};

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: &str) -> Press<'_> {
        Press { key, ctrl: false, meta: false, alt: false, repeat: false, composing: false, taken: false }
    }

    #[test]
    fn with_no_radio_to_start_from_the_arrows_go_to_the_ends() {
        assert_eq!(radio_choice_from_none(&press("ArrowDown"), 4), Some(0));
        assert_eq!(radio_choice_from_none(&press("ArrowRight"), 4), Some(0));
        assert_eq!(radio_choice_from_none(&press("ArrowUp"), 4), Some(3));
        assert_eq!(radio_choice_from_none(&press("ArrowLeft"), 4), Some(3));
        assert_eq!(radio_choice_from_none(&press("Home"), 4), Some(0));
        assert_eq!(radio_choice_from_none(&press("End"), 4), Some(3));
        assert_eq!(radio_choice_from_none(&press("a"), 4), None);
        assert_eq!(radio_choice_from_none(&press("ArrowDown"), 0), None);
    }

    #[test]
    fn the_arrows_move_the_selection_round_the_junction() {
        assert_eq!(on_drawing("ArrowRight", false, None), Some((Action::Select(1), true)));
        assert_eq!(on_drawing("ArrowLeft", false, Some("corner")), Some((Action::Select(-1), true)));
        assert_eq!(on_drawing("ArrowRight", true, Some("corner")), Some((Action::Select(1), true)));
    }

    #[test]
    fn shift_and_an_arrow_turn_the_selected_street() {
        assert_eq!(on_drawing("ArrowRight", true, Some("arm")), Some((Action::Step(Step::Bearing, 1), true)));
        assert_eq!(on_drawing("ArrowLeft", true, Some("arm")), Some((Action::Step(Step::Bearing, -1), true)));
    }

    #[test]
    fn plus_and_minus_step_what_is_selected_in_the_way_that_suits_it() {
        for (kind, step) in [("arm", Step::Bearing), ("corner", Step::Corner), ("crossing", Step::Setback), ("cycle", Step::Cycle)] {
            assert_eq!(on_drawing("+", false, Some(kind)), Some((Action::Step(step, 1), true)), "{kind}");
            assert_eq!(on_drawing("=", false, Some(kind)), Some((Action::Step(step, 1), true)));
            assert_eq!(on_drawing("-", false, Some(kind)), Some((Action::Step(step, -1), true)));
            assert_eq!(on_drawing("_", false, Some(kind)), Some((Action::Step(step, -1), true)));
        }
    }

    #[test]
    fn plus_and_minus_do_nothing_for_a_lane_a_bus_lane_or_when_nothing_is_selected() {
        for sel in [Some("lane"), Some("bus"), None] {
            assert_eq!(on_drawing("+", false, sel), None);
            assert_eq!(on_drawing("-", false, sel), None);
        }
    }

    #[test]
    fn delete_and_backspace_remove_and_the_browser_is_kept_from_going_back() {
        assert_eq!(on_drawing("Delete", false, Some("arm")), Some((Action::Remove, true)));
        assert_eq!(on_drawing("Backspace", false, None), Some((Action::Remove, true)));
    }

    #[test]
    fn escape_clears_a_selection_and_leaves_the_key_alone() {
        assert_eq!(on_drawing("Escape", false, Some("arm")), Some((Action::Deselect, false)));
        assert_eq!(on_drawing("Escape", false, None), None);
    }

    #[test]
    fn other_keys_are_not_ours() {
        assert_eq!(on_drawing("a", false, Some("arm")), None);
        assert_eq!(on_drawing("Tab", false, None), None);
    }

    #[test]
    fn the_arrows_choose_the_next_and_previous_radio_and_wrap() {
        assert_eq!(radio_choice(&press("ArrowDown"), 5, 1), Some(2));
        assert_eq!(radio_choice(&press("ArrowRight"), 5, 1), Some(2));
        assert_eq!(radio_choice(&press("ArrowUp"), 5, 1), Some(0));
        assert_eq!(radio_choice(&press("ArrowLeft"), 5, 1), Some(0));
        assert_eq!(radio_choice(&press("ArrowDown"), 5, 4), Some(0), "past the last is the first");
        assert_eq!(radio_choice(&press("ArrowUp"), 5, 0), Some(4), "before the first is the last");
        assert_eq!(radio_choice(&press("Home"), 5, 3), Some(0));
        assert_eq!(radio_choice(&press("End"), 5, 3), Some(4));
    }

    #[test]
    fn other_keys_and_pressed_modifiers_are_not_a_choice_of_a_radio() {
        assert_eq!(radio_choice(&press("a"), 5, 1), None);
        assert_eq!(radio_choice(&press("Tab"), 5, 1), None);
        assert_eq!(radio_choice(&press(" "), 5, 1), None);
        assert_eq!(radio_choice(&press("ArrowDown"), 0, 0), None, "no radios, no choice");
        for held in [
            Press { ctrl: true, ..press("ArrowDown") },
            Press { meta: true, ..press("ArrowDown") },
            Press { alt: true, ..press("ArrowDown") },
            Press { repeat: true, ..press("ArrowDown") },
            Press { composing: true, ..press("ArrowDown") },
            Press { taken: true, ..press("ArrowDown") },
        ] {
            assert_eq!(radio_choice(&held, 5, 1), None, "{held:?}");
        }
    }

    #[test]
    fn a_radio_group_has_one_tab_stop_the_chosen_radio_or_else_the_first() {
        let stops = |chosen| (0..4).filter(|i| radio_tab_stop(chosen, *i)).collect::<Vec<_>>();
        assert_eq!(stops(Some(2)), [2]);
        assert_eq!(stops(Some(0)), [0]);
        assert_eq!(stops(None), [0]);
    }
}
