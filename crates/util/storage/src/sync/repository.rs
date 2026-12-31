//! Coordinates local edits and records pulled from the server. The slice owns the document format.

use cityloom_util_ports_model::ports::{Storage, WorkPut, WorkRecord};

use crate::sync::local;
use crate::sync::model::{self, Decision, Id, Kind, SyncDoc};
use crate::sync::source::{Shared, Sources};

/// A change to one record in a project document. The key is local to the project.
pub enum Edit {
    Put(Id),
    Remove(Id),
    Unchanged,
}

/// A successful local save. A refused sync mark leaves the edit in the browser.
pub struct Saved<T> {
    pub value: T,
    pub mark_failed: bool,
}

/// Only a successful document write can queue an edit. An unchanged record keeps its original timestamp.
pub fn save_edit<T>(storage: &dyn Storage, write: impl FnOnce() -> Option<(Edit, T)>) -> Option<Saved<T>> {
    let (edit, value) = write()?;
    let marked = match edit {
        Edit::Put(id) => model::mark(storage, id.kind, &id.key, false),
        Edit::Remove(id) => model::mark(storage, id.kind, &id.key, true),
        Edit::Unchanged => true,
    };
    Some(Saved { value, mark_failed: !marked })
}

/// Read the pending records from the local sources for a push. A page closing has no photo store to wait for.
pub fn next_batch(sources: &Sources, storage: &Shared, mut sendable: SyncDoc, photos: Option<&local::Photos>) -> Vec<WorkPut> {
    // Before the migration to projects finishes, a bare legacy record can still be absent from its project.
    // Leave it pending in the stored document instead of sending a removal.
    if let Some(hold) = local::legacy_hold(sources, storage) {
        for (name, entry) in sendable.records.iter_mut().filter(|(_, e)| e.pending) {
            if Id::from_name(name).is_some_and(|id| hold.holds(&id)) {
                entry.pending = false;
            }
        }
    }
    let body_of = |id: &Id| match id.kind {
        Kind::Photo => photos.and_then(|store| store.read(&id.key)),
        _ => local::read(sources, storage, id),
    };
    let usable = |kind| local::usable(sources, storage, kind);
    model::next_batch(&sendable, &body_of, &usable, photos.is_none())
}

/// Merge a record from the remote source into the local source. The caller handles photos, stale records and
/// unusable documents before this point. A refused write leaves the revision alone for the next pull.
pub fn merge(sources: &Sources, storage: &Shared, doc: &mut SyncDoc, id: &Id, remote: &WorkRecord) -> Option<Decision> {
    let here = local::read(sources, storage, id);
    let decision = model::decide(doc.entry(id), remote, here.as_ref());
    match decision {
        Decision::Skip => {}
        Decision::KeepLocal => model::kept_local(doc, id, remote.rev),
        Decision::Apply { changed, .. } => {
            if changed {
                let kept = match &remote.body {
                    Some(body) if !remote.deleted => local::write(sources, storage, id, body),
                    _ => local::remove(sources, storage, id),
                };
                if !kept {
                    return None;
                }
            }
            model::adopted(doc, id, remote);
        }
    }
    Some(decision)
}
