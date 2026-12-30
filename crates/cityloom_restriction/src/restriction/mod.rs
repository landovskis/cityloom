//! Area restrictions: a traffic rule over an outline the resident draws on the map, kept in its own document, and
//! the streets inside checked against it. The model, the drawing and the document live here; the map page's tab
//! is the map slice's (`map::vm::areas`), and the street page is given its area checks (`on_street`).

pub mod draw;
pub mod on_street;

#[cfg(any(test, feature = "testing"))]
pub use cityloom_restriction_model::restriction::fixtures;
pub use cityloom_restriction_model::restriction::{RESOURCES, model, records, store};

#[cfg(test)]
mod tests {
    use cityloom_util_text_model::word_testing::parity_problems;

    #[test]
    fn the_restriction_ftl_files_have_the_same_messages_and_variables() {
        assert_eq!(parity_problems(super::RESOURCES.en, super::RESOURCES.fr), Vec::<String>::new());
    }
}
