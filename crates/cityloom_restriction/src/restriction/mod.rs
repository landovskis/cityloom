//! Area restrictions: a traffic rule over an outline the resident draws on the map, kept in its own document, and
//! the streets inside checked against it. The model, the drawing and the document live here; the map page's tab
//! is the map slice's (`map::vm::areas`), and the street page is given its area checks (`on_street`).

pub mod draw;
#[cfg(any(test, feature = "testing"))]
pub mod fixtures;
pub mod model;
pub mod on_street;
pub mod records;
pub mod store;

use crate::shared::i18n::Resources;

/// What an area restriction says, in both languages.
pub const RESOURCES: Resources = Resources { en: include_str!("i18n/en.ftl"), fr: include_str!("i18n/fr.ftl") };

#[cfg(test)]
mod tests {
    use crate::shared::testing::parity_problems;

    #[test]
    fn the_restriction_ftl_files_have_the_same_messages_and_variables() {
        assert_eq!(parity_problems(super::RESOURCES.en, super::RESOURCES.fr), Vec::<String>::new());
    }
}
