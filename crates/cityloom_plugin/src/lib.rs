//! What a plugin of the editor is, as every crate sees it: its id, its category and its words. A plugin crate declares
//! one `Plugin`, and `cityloom_editor` lists them. This crate depends on nothing, so that any crate may name these.

/// The mode of travel a plugin is about. A plugin may depend only on plugins of its own category (`bazel/slices.bzl`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    Streets,
    Transit,
    Cycling,
}

impl Category {
    /// The category's name in `PLUGINS` of `bazel/slices.bzl`.
    pub const fn id(self) -> &'static str {
        match self {
            Category::Streets => "streets",
            Category::Transit => "transit",
            Category::Cycling => "cycling",
        }
    }
}

/// One crate's messages, as the text of its two `.ftl` files.
#[derive(Clone, Copy)]
pub struct Words {
    pub en: &'static str,
    pub fr: &'static str,
}

/// A feature of the editor that the core does not know by name.
#[derive(Clone, Copy)]
pub struct Plugin {
    /// Its name in `PLUGINS` of `bazel/slices.bzl`.
    pub id: &'static str,
    pub category: Category,
    pub words: Words,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_category_is_named_as_the_build_names_it() {
        let ids = [Category::Streets, Category::Transit, Category::Cycling].map(Category::id);
        assert_eq!(ids, ["streets", "transit", "cycling"]);
    }
}
