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

#[cfg(test)]
mod tests {
    use super::*;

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
}
