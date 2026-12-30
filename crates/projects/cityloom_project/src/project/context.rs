//! Which project a page is opened in. The map and the editors work inside one project: its id comes in the page's
//! address (`?project=<id>`), else it is the project opened last; a page whose project is not here (a bad link, a
//! project deleted elsewhere) goes to the list of projects, which says so, and never opens on an empty city.

use std::rc::Rc;

use crate::project::model::Project;
use crate::project::store::ProjectStore;
use crate::sync::hub;
use crate::sync::model::{Change, Kind};
use cityloom_util_place_model::area::Area;
use cityloom_util_ports_model::ports::{Ports, Storage};
use cityloom_util_ports_model::scoped::ScopedStorage;

/// Where a page goes when its project is not here: the list, which says that project is no longer here.
pub const MISSING_HREF: &str = "index.html?missing=1";

/// The project a page is opened in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resolved {
    Project(String),
    /// The address names a project that is not here, or names none and none was opened before.
    Missing,
}

/// The project a page may open as `id`: one of the person's (`store::find`), or a copy of a shared design this browser
/// keeps (`copies::find`, #221). The person's list itself (`ProjectStore`) knows only theirs. Only reads, so it takes
/// any storage.
pub fn find(storage: &dyn Storage, id: &str) -> Option<Project> {
    crate::project::store::find(storage, id).or_else(|| crate::project::copies::find(storage, id))
}

/// The project of a page whose query string is `search` (with or without its `?`): the one `project=` names when it
/// is listed; with no `project=`, the one opened last when it is still listed. A `project=` naming a project that is
/// not listed is `Missing`: the page does not open another project in its place. Takes the root storage.
pub fn resolve(storage: &Rc<dyn Storage>, search: &str) -> Resolved {
    let store = ProjectStore::new(storage.clone());
    let id = match cityloom_util_ports_model::project_id::named_project(search) {
        Some(id) => find(&**storage, id).map(|p| p.id),
        None => store.last_opened(),
    };
    id.map_or(Resolved::Missing, Resolved::Project)
}

/// The query string of the page `ports.page` is.
fn search_of(ports: &Ports) -> String {
    ports.page.path().split_once('?').map(|(_, search)| search.to_string()).unwrap_or_default()
}

/// A page's storage for project `id` over the root `storage`: it keeps nothing once the project is no longer listed (a
/// tab deleted it; no sync need say so), so an editor still open cannot bring the project back. On a page whose address
/// opens the project read-only (`search` holds `project_id::VIEW`) it keeps none of the design and marks nothing
/// (`ScopedStorage::only_to_read`); the person's caches and preferences are still kept.
fn page_storage(storage: &Rc<dyn Storage>, id: &str, search: &str) -> Rc<ScopedStorage> {
    let (root, project) = (storage.clone(), id.to_string());
    let scoped = ScopedStorage::guarded(storage.clone(), id, move || find(&*root, &project).is_some());
    Rc::new(if read_only(&**storage, Some(id), search) { scoped.only_to_read() } else { scoped })
}

/// Whether a page whose query string is `search` shows its project `id` only to read: its address says so
/// (`project_id::viewing`), or the project is a copy of a shared design (#221), which is only ever looked at whatever
/// the address says: it is no one's work on this device. The one question the page's storage (`page_storage`) and the
/// shell's top bar ask. Takes any storage.
pub fn read_only(storage: &dyn Storage, id: Option<&str>, search: &str) -> bool {
    cityloom_util_ports_model::project_id::viewing(search) || id.is_some_and(|id| crate::project::copies::is_copy(storage, id))
}

/// `enter`, keeping the project's storage so that it can be shut.
fn enter_scoped(ports: Ports) -> Option<(Ports, Rc<ScopedStorage>)> {
    let search = search_of(&ports);
    match resolve(&ports.storage, &search) {
        Resolved::Project(id) => {
            // A copy of a shared design is not one of the person's projects (`open` refuses it): the one opened last
            // stays theirs.
            ProjectStore::new(ports.storage.clone()).open(&id);
            let scoped = page_storage(&ports.storage, &id, &search);
            let storage: Rc<dyn Storage> = scoped.clone();
            Some((Ports { storage, ..ports }, scoped))
        }
        Resolved::Missing => {
            ports.navigator.replace(MISSING_HREF);
            None
        }
    }
}

/// The ports of the project the page is opened in, from the page's own (root storage): its storage is the project's
/// and the project is remembered as the one opened last. Where the project is not here, the page is sent to the list
/// (`MISSING_HREF`) and there is none: nothing of the project is read or written.
pub fn enter(ports: Ports) -> Option<Ports> {
    enter_scoped(ports).map(|(ports, _)| ports)
}

/// The area the record of `storage`'s project names (`Storage::project`; the list is read through the scoped storage,
/// which passes its key to the root). None over the root storage, or where the project is not listed, its record is a
/// placeholder the sync made before the real one came, or its area cannot be read: the caller then falls back.
pub fn area_of(storage: &dyn Storage) -> Option<Area> {
    let project = find(storage, &storage.project()?)?;
    if project.placeholder { None } else { Area::from_query(&project.area) }
}

/// The ports of the project the page is opened in, without sending the page away or remembering the project (the
/// roads to get ahead of the mount, the archive, the home page). None where no project resolves: there is then no
/// project to write into, and what would write stays inert rather than write the root storage.
pub fn peek(ports: Ports) -> Option<Ports> {
    let search = search_of(&ports);
    match resolve(&ports.storage, &search) {
        Resolved::Project(id) => {
            let storage: Rc<dyn Storage> = page_storage(&ports.storage, &id, &search);
            Some(Ports { storage, ..ports })
        }
        Resolved::Missing => None,
    }
}

/// `enter`, for the one call that opens a page's map or editor: should a sync remove its project (deleted on another
/// device), the page also goes to the list and its storage is shut.
pub fn open_page(ports: Ports) -> Option<Ports> {
    let root = ports.clone();
    let (ports, scoped) = enter_scoped(ports)?;
    leave_when_removed(&root, &scoped);
    Some(ports)
}

/// When a sync changes the record of `scoped`'s project and the project is no longer listed, shuts `scoped` (nothing
/// more is written or marked through it: an editor's last flush cannot bring the work back) and sends the page to the
/// list (`MISSING_HREF`). `ports` has the root storage.
pub fn leave_when_removed(ports: &Ports, scoped: &Rc<ScopedStorage>) {
    let (storage, navigator, scoped) = (ports.storage.clone(), ports.navigator.clone(), scoped.clone());
    let Some(id) = scoped.project() else { return };
    hub::register(
        || {},
        move |changes: &[Change]| {
            let about = changes.iter().any(|c| c.id.kind == Kind::Project && c.id.key == id);
            if about && find(&*storage, &id).is_none() {
                scoped.close();
                navigator.replace(MISSING_HREF);
            }
        },
    );
}
