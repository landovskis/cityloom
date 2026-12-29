//! What a plugin of the editor is, as every crate sees it: its id, its kind, its words and its page. A plugin crate
//! declares one `Plugin`, and `cityloom_editor` lists them. This crate depends on nothing, so that any crate may name
//! these.

/// A mode of travel. A travel plugin may depend only on plugins of its own category (`bazel/slices.bzl`).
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

/// What a plugin is to the others.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginKind {
    /// The tools of one mode of travel.
    Travel(Category),
    /// What is made of the design for others to see: it may use the core and any travel plugin, and only
    /// `cityloom_editor` may use it.
    Output,
    /// A plugin of an output plugin, the one of this id: it may use what an output plugin may and its host, and only
    /// `cityloom_editor` may use it.
    Extension(&'static str),
    /// A design standard: figures the standards slice lists. It may use the core and no plugin, and only
    /// `cityloom_editor` may use it.
    Standard,
}

impl PluginKind {
    /// The kind's name in `PLUGINS` of `bazel/slices.bzl`.
    pub const fn id(self) -> &'static str {
        match self {
            PluginKind::Travel(category) => category.id(),
            PluginKind::Output => "output",
            PluginKind::Extension(_) => "extension",
            PluginKind::Standard => "standard",
        }
    }

    /// What `PLUGINS` of `bazel/slices.bzl` holds for it: its `id`, with an extension's host.
    pub fn listed(self) -> String {
        match self {
            PluginKind::Extension(host) => format!("{}:{host}", self.id()),
            _ => self.id().to_string(),
        }
    }
}

/// One crate's messages, as the text of its two `.ftl` files.
#[derive(Clone, Copy)]
pub struct Words {
    pub en: &'static str,
    pub fr: &'static str,
}

impl Words {
    /// Of a plugin that says nothing of its own.
    pub const NONE: Words = Words { en: "", fr: "" };
}

/// The goals and network checks a map page takes, by their ids.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MapTools {
    pub goals: &'static [&'static str],
    pub checks: &'static [&'static str],
    /// The message of the page's window title.
    pub title: &'static str,
}

/// A page a plugin provides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Page {
    /// Its file in web/.
    pub file: &'static str,
    /// `Some` for a map page, which is its category's rail item.
    pub map: Option<MapTools>,
}

/// A feature of the editor that the core does not know by name.
#[derive(Clone, Copy)]
pub struct Plugin {
    /// Its name in `PLUGINS` of `bazel/slices.bzl`.
    pub id: &'static str,
    pub kind: PluginKind,
    pub words: Words,
    /// The page it provides, if it has one.
    pub page: Option<Page>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_category_is_named_as_the_build_names_it() {
        let ids = [Category::Streets, Category::Transit, Category::Cycling].map(Category::id);
        assert_eq!(ids, ["streets", "transit", "cycling"]);
    }

    #[test]
    fn a_kind_is_named_as_the_build_names_it() {
        let ids = [PluginKind::Travel(Category::Streets), PluginKind::Output, PluginKind::Standard].map(PluginKind::id);
        assert_eq!(ids, ["streets", "output", "standard"]);
    }

    #[test]
    fn a_kind_is_listed_with_its_host() {
        let kinds = [PluginKind::Travel(Category::Transit), PluginKind::Output, PluginKind::Extension("presentation")];
        assert_eq!(kinds.map(PluginKind::listed), ["transit", "output", "extension:presentation"]);
        assert_eq!(PluginKind::Extension("presentation").id(), "extension");
    }
}
