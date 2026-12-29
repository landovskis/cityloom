//! What a plugin of the editor is, as every crate sees it: its id, its kind, its words and its page. A plugin crate
//! implements `Plugin` once, and `cityloom_editor` puts them in a `PluginRegistry`. This crate depends on nothing, so that any crate may name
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
pub trait Plugin {
    /// Its name in `PLUGINS` of `bazel/slices.bzl`.
    fn id(&self) -> &'static str;

    fn kind(&self) -> PluginKind;

    /// What it says, in both languages.
    fn words(&self) -> Words {
        Words::NONE
    }

    /// The page it provides, if it has one.
    fn page(&self) -> Option<Page> {
        None
    }
}

/// The plugins an editor is built with, in the order they were registered. No two share an id.
#[derive(Clone, Default)]
pub struct PluginRegistry<'a> {
    plugins: Vec<&'a dyn Plugin>,
}

impl<'a> PluginRegistry<'a> {
    pub fn new(plugins: &[&'a dyn Plugin]) -> Self {
        let mut registry = Self::default();
        for plugin in plugins {
            registry.register(*plugin);
        }
        registry
    }

    /// Adds `plugin` after those registered. Panics where one has its id already.
    pub fn register(&mut self, plugin: &'a dyn Plugin) {
        let id = plugin.id();
        assert!(self.iter().all(|held| held.id() != id), "two plugins declare the id {id}");
        self.plugins.push(plugin);
    }

    pub fn iter(&self) -> impl Iterator<Item = &'a dyn Plugin> + '_ {
        self.plugins.iter().copied()
    }

    /// Each plugin's messages.
    pub fn words(&self) -> impl Iterator<Item = Words> + '_ {
        self.iter().map(|plugin| plugin.words())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Plain(&'static str);

    impl Plugin for Plain {
        fn id(&self) -> &'static str {
            self.0
        }
        fn kind(&self) -> PluginKind {
            PluginKind::Output
        }
    }

    struct Worded;

    impl Plugin for Worded {
        fn id(&self) -> &'static str {
            "worded"
        }
        fn kind(&self) -> PluginKind {
            PluginKind::Standard
        }
        fn words(&self) -> Words {
            Words { en: "a = A", fr: "a = À" }
        }
    }

    #[test]
    fn a_plugin_says_nothing_and_has_no_page_unless_it_says_so() {
        assert_eq!((Plain("plain").words().en, Plain("plain").words().fr, Plain("plain").page()), ("", "", None));
    }

    #[test]
    fn a_registry_gives_its_plugins_and_their_words_in_the_order_registered() {
        let first = Plain("first");
        let mut registry = PluginRegistry::new(&[&first]);
        registry.register(&Worded);
        assert_eq!(registry.iter().map(|p| p.id()).collect::<Vec<_>>(), ["first", "worded"]);
        assert_eq!(registry.words().map(|words| words.en).collect::<Vec<_>>(), ["", "a = A"]);
    }

    #[test]
    #[should_panic(expected = "two plugins declare the id twice")]
    fn a_registry_refuses_a_second_plugin_of_an_id() {
        PluginRegistry::new(&[&Plain("twice"), &Plain("twice")]);
    }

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
