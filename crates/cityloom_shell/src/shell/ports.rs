//! What the shell needs of features it may not name: the project a page is opened in, the edits its city no longer
//! fits, the export of the page's design, and the records the sync carries. The composition root (`lib.rs`) hands it the real ones.

use std::rc::Rc;

use crate::sync::source::Sources;
use cityloom_util_ports_model::ports::PhotoStore;

/// The Share menu's item of an output plugin, which the composition root names: the plugin listens for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShareItem {
    /// The button's id.
    pub id: &'static str,
    /// The message naming it, the plugin's.
    pub label: &'static str,
    /// The `d` of its 16 by 16 icon.
    pub icon: &'static str,
}

/// The project a copy of a shared design was made into.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Forked {
    pub id: String,
    pub name: String,
    /// How many photos the copy's presentation names that the new project did not receive.
    pub photos_lost: usize,
    /// What happened to the new project while its photos were copied, which cost it every one of them.
    pub meanwhile: Option<Overtaken>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overtaken {
    /// Its presentation was changed.
    Changed,
    Deleted,
}

/// Why a copy of a shared design was not made one of the person's projects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unforked {
    /// No such copy: never kept, or gone since.
    Gone,
    /// The project or its design was not kept: the browser's storage refused it.
    NotKept,
    /// The list of projects is a newer CityLoom's, which this build may not change.
    Newer,
}

/// The projects, as the shell asks about the page's own.
pub trait OpenProject {
    /// Whether a page whose query string is `search` shows its project `id` only to read.
    fn read_only(&self, id: Option<&str>, search: &str) -> bool;
    /// Whether `id` is a copy of a shared design.
    fn is_copy(&self, id: &str) -> bool;
    /// Makes the copy `copy` one of the person's projects, to edit, its photos copied within `photos`, which answers
    /// later: `done` is told once, with the project made or why there is none.
    fn fork(&self, photos: &Rc<dyn PhotoStore>, copy: &str, done: Box<dyn FnOnce(Result<Forked, Unforked>)>);
}

/// The edits made against a network from before the importer changed.
pub trait Stale {
    /// Clears those of `project`, and says how many there were.
    fn discard(&self, project: &str) -> usize;
}

/// The design archive of the page's project.
pub trait Export {
    /// Offers the design work as a file, once the photo store has answered for its photos.
    fn export(self: Rc<Self>);
}

/// The ports the composition root hands the shell.
#[derive(Clone)]
pub struct ShellPorts {
    /// What the Share menu offers on a page whose `#share-slot` says `data-share=\"output\"`.
    pub share_item: ShareItem,
    pub project: Rc<dyn OpenProject>,
    pub stale: Rc<dyn Stale>,
    pub export: Rc<dyn Export>,
    /// Where the sync, which the shell builds, reads and writes each kind of record.
    pub records: Rc<Sources>,
    /// The product's version, as the footer says it. A slice's own crate version is not the product's.
    pub version: &'static str,
}
