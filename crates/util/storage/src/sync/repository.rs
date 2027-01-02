//! Coordinates local edits and records pulled from the server. The slice owns the document format.

use cityloom_util_ports_model::ports::{Storage, WorkPut, WorkRecord};
use cityloom_util_text_model::said::Said;
use serde_json::Value;

use crate::sync::model::{self, Decision, Id, Kind, Marked, Origin, Parts, Sent, SyncDoc};
use crate::sync::source::{MergedRecord, Shared, Sources, Versions};
use crate::sync::{hub, local};

/// A change to one record in a project document. The key is local to the project.
pub enum Edit {
    Put(Id),
    /// The first record of a place, with the parts of what it was made from (`RecordSource::parts`).
    First(Id, Parts),
    Remove(Id),
    Unchanged,
}

impl Edit {
    pub fn put_if(changed: bool, kind: Kind, key: &str) -> Self {
        if changed { Self::Put(Id::new(kind, key)) } else { Self::Unchanged }
    }

    fn change(self) -> Option<Marked> {
        match self {
            Self::Put(id) => Some(Marked { id, deleted: false, from: None }),
            Self::First(id, parts) => Some(Marked { id, deleted: false, from: Some(parts) }),
            Self::Remove(id) => Some(Marked { id, deleted: true, from: None }),
            Self::Unchanged => None,
        }
    }
}

/// A successful local save. A refused sync mark leaves the edit in the browser.
pub struct Saved<T> {
    pub value: T,
    pub mark_failed: bool,
}

/// Only a successful document write can queue an edit. An unchanged record keeps its original timestamp.
pub fn save_edit<T>(storage: &dyn Storage, write: impl FnOnce() -> Option<(Edit, T)>) -> Option<Saved<T>> {
    let (edit, value) = write()?;
    let mark_failed = !queue_for_editor(storage, [edit]);
    Some(Saved { value, mark_failed })
}

/// Queue the records of a completed write, including asynchronous and multi-document writes.
/// The page's sync reports a refused mark separately from a refused local write.
pub fn queue(storage: &dyn Storage, edits: impl IntoIterator<Item = Edit>) {
    queue_changes(storage, edits, hub::Mark::Refused);
}

/// The editor displays the result itself, including after asynchronous cleanup.
pub fn queue_for_editor(storage: &dyn Storage, edits: impl IntoIterator<Item = Edit>) -> bool {
    queue_changes(storage, edits, hub::Mark::RefusedInEditor)
}

fn queue_changes(storage: &dyn Storage, edits: impl IntoIterator<Item = Edit>, refusal: hub::Mark) -> bool {
    let failed = model::mark_changes(storage, edits.into_iter().filter_map(Edit::change));
    if failed.is_empty() {
        return true;
    }
    hub::marked(storage.identity(), &failed, refusal);
    false
}

/// Keep the store's own error and return value. Only a successful write can produce an edit.
pub fn save<T, E>(storage: &dyn Storage, write: impl FnOnce() -> Result<(Edit, T), E>) -> Result<T, E> {
    let (edit, value) = write()?;
    queue(storage, [edit]);
    Ok(value)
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

/// Notes the versions of `batch`, about to be sent (`SyncDoc::sent`).
pub fn sending(sources: &Sources, storage: &dyn Storage, batch: &[WorkPut]) {
    let Some(mut doc) = model::open(storage) else { return };
    let mut noted = false;
    for put in batch {
        let Some(kind) = Kind::parse(&put.kind) else { continue };
        let id = Id::new(kind, &put.key);
        let parts = match &put.body {
            Some(body) => sources.of(kind).and_then(|source| source.parts(body)),
            // a removal has none, so that nothing is known of what is there after it
            None => doc.bases.contains_key(&id.name()).then(Parts::new),
        };
        let Some(parts) = parts else { continue };
        noted |= doc.note_sent(&id, Sent { edited_at: put.edited_at.clone(), parts });
    }
    if noted {
        model::save(storage, &doc);
    }
}

/// The server took `put` as its record `rev`: it is what later changes, here and elsewhere, are made from.
pub fn accepted(sources: &Sources, doc: &mut SyncDoc, put: &WorkPut, rev: i64) {
    model::accepted(doc, put, rev);
    let Some(kind) = Kind::parse(&put.kind) else { return };
    let parts = put.body.as_ref().and_then(|body| sources.of(kind)?.parts(body));
    doc.set_base(&Id::new(kind, &put.key), parts);
}

/// What a record from the server did to the device's copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Not read (the server could not open it): left as it is.
    Skipped,
    /// The device's copy is as it was, or waits to replace the server's.
    Unchanged,
    /// The device's copy changed, and how.
    Changed(Origin),
}

/// Merge a record from the remote source into the local source. The caller handles photos, stale records and
/// unusable documents before this point. A refused write leaves the revision alone for the next pull. `say` words what a
/// merge names (`RecordSource::merge`).
pub fn merge(sources: &Sources, storage: &Shared, doc: &mut SyncDoc, id: &Id, remote: &WorkRecord, say: &dyn Fn(&Said) -> String) -> Option<Outcome> {
    let here = local::read(sources, storage, id);
    let theirs = remote.body.as_ref().filter(|_| !remote.deleted && remote.error.is_none());
    let base = theirs.and_then(|body| sources.of(id.kind)?.parts(body));
    if let Some((merged, ours)) = both(sources, doc, id, remote, here.as_ref(), theirs, say) {
        let changed = merged.body != *ours;
        if changed && !local::write(sources, storage, id, &merged.body) {
            return None;
        }
        let ours_later = later(doc, id, remote);
        if Some(&merged.body) == theirs {
            model::adopted(doc, id, remote);
        } else {
            model::merged(doc, id, remote.rev, &remote.edited_at);
        }
        doc.set_base(id, base);
        return Some(match (merged.copies.is_empty(), changed) {
            (false, _) if ours_later => Outcome::Changed(Origin::OtherKept(merged.copies)),
            (false, _) => Outcome::Changed(Origin::OursKept(merged.copies)),
            (true, _) if merged.lost => Outcome::Changed(if ours_later { Origin::OtherReplaced } else { Origin::Replaced }),
            (true, true) => Outcome::Changed(Origin::Remote),
            (true, false) => Outcome::Unchanged,
        });
    }
    let outcome = match model::decide(doc.entry(id), remote, here.as_ref()) {
        Decision::Skip => return Some(Outcome::Skipped),
        Decision::KeepLocal => {
            model::kept_local(doc, id, remote.rev);
            Outcome::Unchanged
        }
        Decision::Apply { changed, replaced } => {
            if changed {
                let kept = match theirs {
                    Some(body) => local::write(sources, storage, id, body),
                    None => local::remove(sources, storage, id),
                };
                if !kept {
                    return None;
                }
            }
            model::adopted(doc, id, remote);
            match (changed, replaced) {
                (false, _) => Outcome::Unchanged,
                (true, false) => Outcome::Changed(Origin::Remote),
                (true, true) => Outcome::Changed(Origin::Replaced),
            }
        }
    };
    doc.set_base(id, base);
    Some(outcome)
}

/// Whether the device's copy waits with a later time than the server's record.
fn later(doc: &SyncDoc, id: &Id, remote: &WorkRecord) -> bool {
    doc.entry(id).is_some_and(|e| e.edited_at > remote.edited_at)
}

/// The device's copy, which waits to be sent, made one with the server's record, where the kind can be; and that copy.
fn both<'a>(
    sources: &Sources,
    doc: &SyncDoc,
    id: &Id,
    remote: &WorkRecord,
    here: Option<&'a Value>,
    theirs: Option<&Value>,
    say: &dyn Fn(&Said) -> String,
) -> Option<(MergedRecord, &'a Value)> {
    doc.entry(id).filter(|e| e.pending && !e.deleted)?;
    let (ours, theirs) = (here?, theirs?);
    // a record of the revision this device last saw is itself what the copy here was made from
    let seen = sources.of(id.kind)?.parts(theirs)?;
    let base = if doc.entry(id).is_some_and(|e| e.rev == remote.rev) {
        Some(seen)
    } else {
        doc.base_with(id, &Sent { edited_at: remote.edited_at.clone(), parts: seen })
    };
    let versions = Versions { base: base.as_ref(), ours, theirs, ours_later: later(doc, id, remote) };
    Some((sources.of(id.kind)?.merge(&versions, say)?, ours))
}
