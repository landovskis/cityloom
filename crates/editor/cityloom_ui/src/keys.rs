//! What the keys do on the controls, as decisions the components carry out.

/// A key pressed on the page, as far as the controls care.
#[derive(Clone, Copy, Debug)]
pub struct Press<'a> {
    pub key: &'a str,
    pub ctrl: bool,
    pub meta: bool,
    pub alt: bool,
    /// The key is held down and this is a repeat of it.
    pub repeat: bool,
    /// An input method is composing text.
    pub composing: bool,
    /// A field has the key (the person is typing) or another handler has taken it.
    pub taken: bool,
}

/// Which radio of a group of `count` a key pressed on the radio at `current` chooses, by the WAI-ARIA radio group
/// pattern: Down and Right the next, Up and Left the previous (both wrapping), Home the first, End the last. A key with
/// Ctrl, Cmd or Alt, a repeat, a composing input method or one another handler has taken is not ours.
pub fn radio_choice(p: &Press, count: usize, current: usize) -> Option<usize> {
    if count == 0 || p.ctrl || p.meta || p.alt || p.repeat || p.composing || p.taken {
        return None;
    }
    match p.key {
        "ArrowDown" | "ArrowRight" => Some((current + 1) % count),
        "ArrowUp" | "ArrowLeft" => Some((current + count - 1) % count),
        "Home" => Some(0),
        "End" => Some(count - 1),
        _ => None,
    }
}

/// Which radio a key chooses in a group where none is checked that can be chosen: Down, Right and Home the first, Up,
/// Left and End the last.
pub fn radio_choice_from_none(p: &Press, count: usize) -> Option<usize> {
    match p.key {
        "ArrowDown" | "ArrowRight" => radio_choice(p, count, count.wrapping_sub(1)),
        _ => radio_choice(p, count, 0),
    }
}

/// Whether the radio at `index` is the one a radio group stops the Tab key on: the one chosen, or the first when none is.
pub fn radio_tab_stop(chosen: Option<usize>, index: usize) -> bool {
    chosen.unwrap_or(0) == index
}

/// Where a key pressed on the option `focused` moves the focus and the choice, as an index among all the options shown,
/// of which `enabled` says those that can be chosen. A key held down keeps moving.
pub fn radio_move(p: &Press, enabled: &[bool], focused: usize) -> Option<usize> {
    let press = Press { repeat: false, ..*p };
    let open: Vec<usize> = (0..enabled.len()).filter(|&i| enabled[i]).collect();
    let to = match open.iter().position(|&i| i == focused) {
        Some(at) => radio_choice(&press, open.len(), at),
        None => radio_choice_from_none(&press, open.len()),
    };
    to.map(|to| open[to])
}

/// Whether a press on an option is a choice: one that can be chosen and is not chosen already.
pub fn radio_picks(chosen: bool, enabled: bool) -> bool {
    enabled && !chosen
}

/// The step an arrow key makes in a number field, as a number field would.
pub fn step_key(key: &str) -> Option<i32> {
    match key {
        "ArrowUp" => Some(1),
        "ArrowDown" => Some(-1),
        _ => None,
    }
}

/// How a key ends a number field: Enter keeps what was typed, Escape puts the value back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldEnd {
    Commit,
    Revert,
}

pub fn field_end(key: &str) -> Option<FieldEnd> {
    match key {
        "Enter" => Some(FieldEnd::Commit),
        "Escape" => Some(FieldEnd::Revert),
        _ => None,
    }
}

/// What a key pressed in a combobox's field does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComboAct {
    Open,
    /// The option of this index becomes the active one.
    Move(usize),
    Pick(usize),
    Close,
    /// Empties the field.
    Clear,
    /// Nothing changes, but the key is ours.
    Stay,
}

/// What a key does in a combobox whose list is `open` or not, with the option `active` among `count`: the WAI-ARIA
/// combobox pattern with a list and manual selection. The list is shown while it is open and has options. Down opens it,
/// then moves down, Up moves up, both wrapping; Enter picks the active option, and with none is the form's, but a held Enter does nothing; Escape closes a
/// shown list, and otherwise clears the field; Tab closes. Home and End are the text field's. Arrows may be held down.
pub fn combobox_key(p: &Press, open: bool, active: Option<usize>, count: usize) -> Option<ComboAct> {
    if p.ctrl || p.meta || p.alt || p.composing || p.taken {
        return None;
    }
    let shown = open && count > 0;
    let active = active.filter(|&i| shown && i < count);
    match p.key {
        "ArrowDown" if !shown => Some(ComboAct::Open),
        "ArrowDown" => Some(ComboAct::Move(active.map_or(0, |i| (i + 1) % count))),
        "ArrowUp" if shown => Some(ComboAct::Move((active.unwrap_or(0) + count - 1) % count)),
        "Enter" if p.repeat => Some(ComboAct::Stay),
        "Enter" => active.map(ComboAct::Pick),
        "Escape" if p.repeat => None,
        "Escape" if shown => Some(ComboAct::Close),
        "Escape" => Some(ComboAct::Clear),
        "Tab" if open => Some(ComboAct::Close),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const THREE: &[bool] = &[true, true, true];

    fn press(key: &str) -> Press<'_> {
        Press { key, ctrl: false, meta: false, alt: false, repeat: false, composing: false, taken: false }
    }

    #[test]
    fn the_arrows_move_from_the_focused_option_and_wrap_and_home_and_end_go_to_the_ends() {
        for next in ["ArrowDown", "ArrowRight"] {
            assert_eq!(radio_move(&press(next), THREE, 0), Some(1), "{next}");
            assert_eq!(radio_move(&press(next), THREE, 2), Some(0), "{next}: past the last is the first");
        }
        for previous in ["ArrowUp", "ArrowLeft"] {
            assert_eq!(radio_move(&press(previous), THREE, 0), Some(2), "{previous}: before the first is the last");
        }
        assert_eq!(radio_move(&press("Home"), THREE, 1), Some(0));
        assert_eq!(radio_move(&press("End"), THREE, 1), Some(2));
        assert_eq!(radio_move(&press("a"), THREE, 1), None);
    }

    #[test]
    fn a_key_held_down_keeps_moving() {
        assert_eq!(radio_move(&Press { repeat: true, ..press("ArrowDown") }, THREE, 0), Some(1));
    }

    #[test]
    fn a_modifier_a_composition_or_a_taken_key_moves_nothing() {
        for held in [
            Press { ctrl: true, ..press("ArrowDown") },
            Press { meta: true, ..press("ArrowDown") },
            Press { alt: true, ..press("ArrowDown") },
            Press { composing: true, ..press("ArrowDown") },
            Press { taken: true, ..press("ArrowDown") },
        ] {
            assert_eq!(radio_move(&held, THREE, 0), None, "{held:?}");
        }
        assert_eq!(radio_move(&press("ArrowDown"), &[], 0), None, "no options, nowhere to move");
    }

    #[test]
    fn from_an_option_that_cannot_be_chosen_the_keys_go_to_the_ends_and_never_to_it() {
        let custom = &[false, true, true, true];
        for (key, to) in [("ArrowDown", 1), ("Home", 1), ("ArrowUp", 3), ("End", 3)] {
            assert_eq!(radio_move(&press(key), custom, 0), Some(to), "{key}");
        }
        assert_eq!(radio_move(&press("ArrowDown"), custom, 3), Some(1));
        assert_eq!(radio_move(&press("ArrowUp"), custom, 1), Some(3));
        for key in ["ArrowDown", "ArrowUp", "Home", "End"] {
            assert_eq!(radio_move(&press(key), &[false, false, false], 0), None, "{key}: none can be chosen");
        }
    }

    #[test]
    fn choosing_the_option_already_chosen_or_one_that_cannot_be_is_no_choice() {
        assert!(radio_picks(false, true));
        for (chosen, enabled) in [(true, true), (false, false), (true, false)] {
            assert!(!radio_picks(chosen, enabled), "chosen {chosen}, enabled {enabled}");
        }
        let stops = |chosen| (0..4).filter(|i| radio_tab_stop(chosen, *i)).collect::<Vec<_>>();
        assert_eq!(stops(Some(2)), [2]);
        assert_eq!(stops(None), [0]);
    }

    #[test]
    fn the_arrow_keys_step_a_number_and_enter_and_escape_end_it() {
        assert_eq!((step_key("ArrowUp"), step_key("ArrowDown"), step_key("Enter")), (Some(1), Some(-1), None));
        assert_eq!(field_end("Enter"), Some(FieldEnd::Commit));
        assert_eq!(field_end("Escape"), Some(FieldEnd::Revert));
        assert_eq!(field_end("ArrowUp"), None);
    }

    #[test]
    fn down_opens_a_combobox_s_list_then_moves_down_it_and_wraps() {
        let down = |open, active, count| combobox_key(&press("ArrowDown"), open, active, count);
        assert_eq!(down(false, None, 3), Some(ComboAct::Open));
        assert_eq!(down(true, None, 3), Some(ComboAct::Move(0)));
        assert_eq!(down(true, Some(0), 3), Some(ComboAct::Move(1)));
        assert_eq!(down(true, Some(2), 3), Some(ComboAct::Move(0)));
        assert_eq!(down(true, None, 0), Some(ComboAct::Open), "with nothing shown, the list is asked for again");
    }

    #[test]
    fn up_moves_up_the_list_from_none_to_the_last() {
        let up = |open, active| combobox_key(&press("ArrowUp"), open, active, 3);
        assert_eq!(up(true, None), Some(ComboAct::Move(2)));
        assert_eq!(up(true, Some(2)), Some(ComboAct::Move(1)));
        assert_eq!(up(true, Some(0)), Some(ComboAct::Move(2)));
        assert_eq!(up(false, None), None, "the text field's");
    }

    #[test]
    fn enter_picks_the_active_option_and_is_the_form_s_with_none() {
        let enter = |open, active, count| combobox_key(&press("Enter"), open, active, count);
        assert_eq!(enter(true, Some(1), 3), Some(ComboAct::Pick(1)));
        assert_eq!(enter(true, None, 3), None);
        assert_eq!(enter(false, Some(1), 3), None, "a closed list has no active option");
        assert_eq!(enter(true, Some(3), 3), None);
        assert_eq!(enter(true, Some(0), 0), None);
    }

    /// The repeats of the Enter that picked would otherwise submit the form, the list being closed by then.
    #[test]
    fn a_held_enter_does_nothing_and_a_first_one_with_none_active_is_the_form_s() {
        let held = |open, active| combobox_key(&Press { repeat: true, ..press("Enter") }, open, active, 3);
        assert_eq!(held(false, None), Some(ComboAct::Stay), "the list closed by the pick");
        assert_eq!(held(true, None), Some(ComboAct::Stay));
        assert_eq!(held(true, Some(1)), Some(ComboAct::Stay), "it does not pick again");
        assert_eq!(combobox_key(&press("Enter"), false, None, 3), None);
        assert_eq!(combobox_key(&press("Enter"), true, None, 3), None);
    }

    #[test]
    fn escape_closes_the_list_and_clears_the_field_when_none_is_shown() {
        let escape = |open, count| combobox_key(&press("Escape"), open, None, count);
        assert_eq!(escape(true, 3), Some(ComboAct::Close));
        assert_eq!(escape(false, 3), Some(ComboAct::Clear));
        assert_eq!(escape(true, 0), Some(ComboAct::Clear));
        assert_eq!(combobox_key(&Press { repeat: true, ..press("Escape") }, false, None, 3), None, "held down, it does not go on to clear");
    }

    #[test]
    fn tab_closes_an_open_list_and_home_and_end_stay_the_text_field_s() {
        assert_eq!(combobox_key(&press("Tab"), true, Some(1), 3), Some(ComboAct::Close));
        assert_eq!(combobox_key(&press("Tab"), false, None, 3), None);
        for key in ["Home", "End", "a", "ArrowLeft"] {
            assert_eq!(combobox_key(&press(key), true, Some(1), 3), None, "{key}");
        }
    }

    #[test]
    fn a_combobox_leaves_a_modified_composing_or_taken_key_alone_and_keeps_moving_on_a_held_arrow() {
        for held in [
            Press { ctrl: true, ..press("ArrowDown") },
            Press { meta: true, ..press("ArrowDown") },
            Press { alt: true, ..press("ArrowDown") },
            Press { composing: true, ..press("Enter") },
            Press { taken: true, ..press("Enter") },
        ] {
            assert_eq!(combobox_key(&held, true, Some(0), 3), None, "{held:?}");
        }
        assert_eq!(combobox_key(&Press { repeat: true, ..press("ArrowDown") }, true, Some(0), 3), Some(ComboAct::Move(1)));
    }
}
