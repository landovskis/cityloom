//! The projects as the shell reaches them (`shell::ports::OpenProject`). Takes the root storage.

use std::rc::Rc;

use crate::project::model::Document;
use crate::project::{context, copies};
use crate::shell::ports::{Forked, OpenProject, Overtaken, Unforked};
use cityloom_util_ports_model::ports::{PhotoStore, Storage};

pub struct ShellProjects(Rc<dyn Storage>, Document);

impl ShellProjects {
    /// `document` is what a fork carries with the design.
    pub fn new(storage: Rc<dyn Storage>, document: Document) -> ShellProjects {
        ShellProjects(storage, document)
    }
}

impl OpenProject for ShellProjects {
    fn read_only(&self, id: Option<&str>, search: &str) -> bool {
        context::read_only(&*self.0, id, search)
    }

    fn is_copy(&self, id: &str) -> bool {
        copies::is_copy(&*self.0, id)
    }

    fn fork(&self, photos: &Rc<dyn PhotoStore>, copy: &str, done: Box<dyn FnOnce(Result<Forked, Unforked>)>) {
        copies::fork(&self.0, photos, &self.1, copy, Box::new(move |forked| done(forked.map(as_the_shell_reads).map_err(refused))));
    }
}

fn as_the_shell_reads(forked: copies::Forked) -> Forked {
    let meanwhile = forked.meanwhile.map(|meanwhile| match meanwhile {
        copies::Overtaken::Changed => Overtaken::Changed,
        copies::Overtaken::Deleted => Overtaken::Deleted,
    });
    Forked { id: forked.project.id, name: forked.project.name, photos_lost: forked.photos_lost, meanwhile }
}

fn refused(refused: copies::Unforked) -> Unforked {
    match refused {
        copies::Unforked::Gone => Unforked::Gone,
        copies::Unforked::NotKept => Unforked::NotKept,
        copies::Unforked::Newer => Unforked::Newer,
    }
}
