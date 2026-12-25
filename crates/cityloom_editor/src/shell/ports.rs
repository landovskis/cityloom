//! What the shell needs of features it may not name: the project a page is opened in, the edits its city no longer
//! fits, the export of the page's design, and the records the sync carries. The composition root (`lib.rs`) hands it the real ones.

use std::rc::Rc;

use crate::sync::source::Sources;

/// The project a copy of a shared design was made into.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Forked {
    pub id: String,
    pub name: String,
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
    /// Makes the copy `copy` one of the person's projects, to edit.
    fn fork(&self, copy: &str) -> Result<Forked, Unforked>;
}

/// The edits made against a network from before the importer changed.
pub trait Stale {
    /// Clears those of `project`, and says how many there were.
    fn discard(&self, project: &str) -> usize;
}

/// The design archive of the page's project.
pub trait Export {
    /// Offers the design work as a file.
    fn export(&self);
}

/// The ports the composition root hands the shell.
#[derive(Clone)]
pub struct ShellPorts {
    pub project: Rc<dyn OpenProject>,
    pub stale: Rc<dyn Stale>,
    pub export: Rc<dyn Export>,
    /// Where the sync, which the shell builds, reads and writes each kind of record.
    pub records: Rc<Sources>,
}
