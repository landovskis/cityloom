//! What the keys do on the controls, as decisions the components carry out.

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arrow_keys_step_a_number_and_enter_and_escape_end_it() {
        assert_eq!((step_key("ArrowUp"), step_key("ArrowDown"), step_key("Enter")), (Some(1), Some(-1), None));
        assert_eq!(field_end("Enter"), Some(FieldEnd::Commit));
        assert_eq!(field_end("Escape"), Some(FieldEnd::Revert));
        assert_eq!(field_end("ArrowUp"), None);
    }
}
