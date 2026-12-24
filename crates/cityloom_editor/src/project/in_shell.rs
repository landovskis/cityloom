//! The projects as the shell reaches them (`shell::ports::OpenProject`). Takes the root storage.

use std::rc::Rc;

use crate::project::{context, copies};
use crate::shared::ports::Storage;
use crate::shell::ports::{Forked, OpenProject, Unforked};

pub struct ShellProjects(Rc<dyn Storage>);

impl ShellProjects {
    pub fn new(storage: Rc<dyn Storage>) -> ShellProjects {
        ShellProjects(storage)
    }
}

impl OpenProject for ShellProjects {
    fn read_only(&self, id: Option<&str>, search: &str) -> bool {
        context::read_only(&*self.0, id, search)
    }

    fn is_copy(&self, id: &str) -> bool {
        copies::is_copy(&*self.0, id)
    }

    fn fork(&self, copy: &str) -> Result<Forked, Unforked> {
        match copies::fork(&self.0, copy) {
            Ok(project) => Ok(Forked { id: project.id, name: project.name }),
            Err(copies::Unforked::Gone) => Err(Unforked::Gone),
            Err(copies::Unforked::NotKept) => Err(Unforked::NotKept),
            Err(copies::Unforked::Newer) => Err(Unforked::Newer),
        }
    }
}
