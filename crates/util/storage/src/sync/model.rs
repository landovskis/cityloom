//! Cloud edits, the rules with no I/O: the document `cityloom-sync` that says which records wait to be sent and
//! the last revision the account's server copy was read up to, marking a record, deciding what a pulled record does,
//! and cutting a batch. The repository passes local changes here after the store has written them.

use cityloom_util_text_model::time::stamp;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use cityloom_util_ports_model::ports::{Storage, WorkPut, WorkRecord};
use cityloom_util_ports_model::project_id::{round_trips, wire_key};

/// Where the sync state is kept.
pub const SYNC_KEY: &str = "cityloom-sync";
/// Where a sync document that could not be read is copied before the first write replaces it.
pub const DAMAGED_KEY: &str = "cityloom-sync-damaged";
/// The shape of the document. Raised when the shape changes.
pub const VERSION: u32 = 1;
/// Records in one `PUT`.
pub const BATCH: usize = 100;
/// A browser lets a `keepalive` request carry 64 KiB; the batch of a page being left stays under this, envelope included.
pub const KEEPALIVE_BYTES: usize = 60_000;
/// The key of the one record of kind `Area`: the area the person chose.
pub const AREA_RECORD: &str = "current";
/// The record kinds a sync document written now accounts for, past the first six: 3 since `Kind::Presentation`,
/// `Kind::Photo` (CLM-125) and `Kind::Standards` (CLM-113); a document with no such field (any build before CLM-113)
/// accounts for none. Raised with each new kind an older build would step over.
pub const KINDS: u32 = 3;
/// The key of the one record of kind `Standards` in a project: the profile it is checked against.
pub const STANDARDS_RECORD: &str = "current";
/// What the sync document calls a photo's entry, in place of the kind's wire name `photo`: the build before photos were
/// kept shares the document, knows that kind, and would send each `photo/` entry as a removal, having no bytes for it.
/// It cannot read this name, so it leaves these entries alone and keeps them when it saves.
const PHOTO_ENTRY: &str = "picture";

/// A new kind goes in `ALL` and raises `KINDS` (a test holds the two together).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Street,
    Junction,
    Rule,
    Area,
    Project,
    /// A design milestone: a snapshot of a project's work (`timeline`).
    Milestone,
    /// A project's presentation: the one record, key `current` (`presentation`).
    Presentation,
    /// A photo of a presentation (`presentation`), kept in the photo store, one record each.
    Photo,
    /// The standards profile a project is checked against (`standards::per_project`).
    Standards,
}

impl Kind {
    pub const ALL: [Kind; 9] =
        [Kind::Street, Kind::Junction, Kind::Rule, Kind::Area, Kind::Project, Kind::Milestone, Kind::Presentation, Kind::Photo, Kind::Standards];

    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Street => "street",
            Kind::Junction => "junction",
            Kind::Rule => "rule",
            Kind::Area => "area",
            Kind::Project => "project",
            Kind::Milestone => "milestone",
            Kind::Presentation => "presentation",
            Kind::Photo => "photo",
            Kind::Standards => "standards",
        }
    }

    pub fn parse(s: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.as_str() == s)
    }

    /// A place, as the merge report counts them (a street, a junction, a rule, the area); a project's own record, a
    /// milestone, a presentation, a photo and a project's profile are not.
    pub fn is_place(self) -> bool {
        !matches!(self, Kind::Project | Kind::Milestone | Kind::Presentation | Kind::Photo | Kind::Standards)
    }
}

/// A record: its kind and its key (the place key, the rule's id, or `current`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Id {
    pub kind: Kind,
    pub key: String,
}

impl Id {
    pub fn new(kind: Kind, key: &str) -> Id {
        Id { kind, key: key.to_string() }
    }

    /// How the sync document names it: `kind/key` (a key never holds `/`), a photo's kind as `PHOTO_ENTRY`.
    pub fn name(&self) -> String {
        let kind = if self.kind == Kind::Photo { PHOTO_ENTRY } else { self.kind.as_str() };
        format!("{kind}/{}", self.key)
    }

    pub fn from_name(name: &str) -> Option<Id> {
        let (kind, key) = name.split_once('/')?;
        let kind = match kind {
            PHOTO_ENTRY => Kind::Photo,
            _ => Kind::parse(kind).filter(|kind| *kind != Kind::Photo)?,
        };
        Some(Id { kind, key: key.to_string() })
    }

    /// None for a kind this build does not know.
    pub fn of_record(r: &WorkRecord) -> Option<Id> {
        Some(Id { kind: Kind::parse(&r.kind)?, key: r.key.clone() })
    }
}

/// What the device knows of one record.
fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// When the edit was made on a device (`stamp`), or the server's time for the edit it holds.
    pub edited_at: String,
    /// Waiting to be sent.
    pub pending: bool,
    /// The edit is a removal.
    pub deleted: bool,
    /// The server's revision of the record this device last saw; 0 if it never did.
    pub rev: i64,
    /// The server refused this record for its size on its own: it stays on this device and is left out of batches
    /// until the person edits the place again, which marks it afresh.
    #[serde(default, skip_serializing_if = "is_false")]
    pub blocked: bool,
}

/// A version of a record sent to the server: its time, which with its parts tells it from any other.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sent {
    pub edited_at: String,
    pub parts: Parts,
}

/// The most versions of one record kept as sent and not answered for (`SyncDoc::sent`): one for each page closed, or
/// answer lost, with no sync since.
const MAX_SENT: usize = 8;

/// A mark of each part of a record, by the part's name (`source::RecordSource::parts`).
pub type Parts = BTreeMap<String, String>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SyncDoc {
    pub version: u32,
    /// The account this state belongs to; another account starts over (`switch_user`).
    pub user: Option<String>,
    /// The copy of the account's work the revisions below belong to (the server's `epoch`); None before a first pull.
    #[serde(default)]
    pub epoch: Option<String>,
    /// The account's revision pulled up to.
    pub rev: i64,
    /// By `Id::name`.
    pub records: BTreeMap<String, Entry>,
    /// By `Id::name`, the parts of the server's record this device last had (at its entry's `rev`), or of the place as
    /// imported where its first record was made here and none was had, for the kinds that are merged: what tells which
    /// device changed what. None for a record that is not known so, which a merge takes as changed on both. A build from
    /// before this drops them.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub bases: BTreeMap<String, Parts>,
    /// By `Id::name`, the parts of the versions sent since that the server has not answered for, the latest last: it may
    /// have taken any of them (the connection dropped, or the page closed), and then has this device's own work.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sent: BTreeMap<String, Vec<Sent>>,
    /// Set where this document replaced a damaged one: the records of the stores that have no entry were synced before
    /// and their times are lost, so they count as edited then (`stamp(0)`) and not now. The server's copy wins over
    /// them, and they go up only where the server has nothing. Cleared once every store has been usable and claimed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unmarked_at: Option<String>,
    /// The record kinds this document's revision accounts for (`KINDS`). A build older than a kind moves the revision
    /// past records of it without keeping them; a document below `KINDS` is therefore pulled from 0 once (`vm.rs`).
    #[serde(default)]
    pub kinds: u32,
}

impl Default for SyncDoc {
    fn default() -> Self {
        SyncDoc::new()
    }
}

impl SyncDoc {
    pub fn new() -> SyncDoc {
        SyncDoc {
            version: VERSION,
            user: None,
            epoch: None,
            rev: 0,
            records: BTreeMap::new(),
            bases: BTreeMap::new(),
            sent: BTreeMap::new(),
            unmarked_at: None,
            kinds: KINDS,
        }
    }

    /// The document that replaces a damaged one: empty, and its unmarked records count as edited long ago.
    fn recovered() -> SyncDoc {
        SyncDoc { unmarked_at: Some(stamp(0)), ..SyncDoc::new() }
    }

    pub fn entry(&self, id: &Id) -> Option<&Entry> {
        self.records.get(&id.name())
    }

    /// Another account signed in on this browser: its server copy has its own revisions, so nothing of the last one's
    /// counts. What waits to be sent stays (with its time, as a place the new account has never seen); what was
    /// already synced to the other account is dropped, and is claimed again from the stores as never marked.
    pub fn switch_user(&mut self, user: &str) {
        self.user = Some(user.to_string());
        self.epoch = None;
        self.rev = 0;
        self.records.retain(|_, e| e.pending);
        self.forget_server_bases();
        for e in self.records.values_mut() {
            e.rev = 0;
            e.blocked = false;
        }
    }

    /// The server's copy is a new one (storage was turned off and on again while this device was away): none of its
    /// revisions are this device's. Every record the device holds waits to be sent again with its own time, to compete
    /// with whatever the new copy holds as a record made before storage was turned on does, and nothing is dropped: what
    /// the last copy had says nothing of what the new one was made from.
    pub fn restart(&mut self) {
        self.forget_server_bases();
        self.epoch = None;
        self.rev = 0;
        for e in self.records.values_mut() {
            e.rev = 0;
            e.pending = true;
            e.blocked = false;
        }
    }

    /// Drops the parts of the records a server had: another account's, or a new copy's, are not made from them. Those of
    /// a place no server had yet, as it was imported, stay. To be called while the entries still hold their revisions.
    fn forget_server_bases(&mut self) {
        self.sent.clear();
        let records = &self.records;
        self.bases.retain(|name, _| records.get(name).is_some_and(|e| e.rev == 0));
    }

    pub fn forget(&mut self, id: &Id) {
        self.records.remove(&id.name());
        self.bases.remove(&id.name());
        self.sent.remove(&id.name());
    }

    /// Notes the parts of the server's record this device now has, or that they are not known.
    pub fn set_base(&mut self, id: &Id, parts: Option<Parts>) {
        self.sent.remove(&id.name());
        match parts {
            Some(parts) => self.bases.insert(id.name(), parts),
            None => self.bases.remove(&id.name()),
        };
    }

    /// Notes that `version` is being sent. True where that was not known.
    pub fn note_sent(&mut self, id: &Id, version: Sent) -> bool {
        let sent = self.sent.entry(id.name()).or_default();
        if sent.last() == Some(&version) {
            return false;
        }
        sent.push(version);
        if sent.len() > MAX_SENT {
            // forgotten, but the server may have taken it: what it had changed is no longer known
            let oldest = sent.remove(0);
            if let Some(base) = self.bases.get_mut(&id.name()) {
                base.retain(|part, mark| oldest.parts.get(part) == Some(mark));
            }
        }
        true
    }

    /// What this device's copy and the server's record, `theirs`, were both made from. A record that is a version this
    /// device sent (`sent`) is that itself. Any other may have been made over one of those or over the record this
    /// device last had, so only the parts all of them agree on are known: the rest is kept twice rather than lost.
    pub fn base_with(&self, id: &Id, theirs: &Sent) -> Option<Parts> {
        let sent = self.sent.get(&id.name()).map(Vec::as_slice).unwrap_or_default();
        if sent.contains(theirs) {
            return Some(theirs.parts.clone());
        }
        let mut base = self.bases.get(&id.name())?.clone();
        base.retain(|part, mark| sent.iter().all(|version| version.parts.get(part) == Some(mark)));
        (!base.is_empty()).then_some(base)
    }

    /// Whether the removal of `id` still has to reach a server: what a removal leaves behind (a photo's bytes) is kept
    /// until it has, since a later presentation may name the photo again (`withdraw_removal`). Never where no account is
    /// synced (nothing was ever chosen, or storage was turned off): there is no server to wait for.
    pub fn removal_waits(&self, id: &Id) -> bool {
        self.user.is_some() && self.entry(id).is_some_and(|e| e.pending && e.deleted)
    }

    /// Takes back a removal that waits to be sent: the record is kept after all. One the server never had is sent.
    pub fn withdraw_removal(&mut self, id: &Id) {
        if let Some(e) = self.records.get_mut(&id.name()).filter(|e| e.pending && e.deleted) {
            (e.pending, e.deleted) = (e.rev == 0, false);
        }
    }

    /// Whether anything of a usable kind waits to be sent.
    pub fn has_pending(&self, usable: &dyn Fn(Kind) -> bool) -> bool {
        self.records.iter().any(|(name, e)| e.pending && Id::from_name(name).is_some_and(|id| usable(id.kind)))
    }
}

/// What the store held.
#[derive(Debug)]
pub enum Loaded {
    Absent,
    Current(SyncDoc),
    /// Written by a newer build: not read, and never written over.
    Future,
    /// Not a document of this version; the text is kept so it can be copied aside.
    Damaged(String),
}

pub fn load(storage: &dyn Storage) -> Loaded {
    let Some(raw) = storage.recall(SYNC_KEY).filter(|s| !s.trim().is_empty()) else { return Loaded::Absent };
    let Ok(value) = serde_json::from_str::<Value>(&raw) else { return Loaded::Damaged(raw) };
    match value.get("version").and_then(Value::as_u64) {
        Some(v) if v > u64::from(VERSION) => Loaded::Future,
        Some(v) if v == u64::from(VERSION) => match serde_json::from_value::<SyncDoc>(value) {
            Ok(doc) => Loaded::Current(doc),
            Err(_) => Loaded::Damaged(raw),
        },
        _ => Loaded::Damaged(raw),
    }
}

/// The document to work on: the one kept, a new one where none is (a damaged one is copied aside first, unless a
/// copy is already kept, and is replaced by one whose unmarked records count as edited long ago, so that the server's
/// copy wins), None where it is a newer build's or cannot be copied aside.
pub fn open(storage: &dyn Storage) -> Option<SyncDoc> {
    match load(storage) {
        Loaded::Absent => Some(SyncDoc::new()),
        Loaded::Current(doc) => Some(doc),
        Loaded::Future => None,
        Loaded::Damaged(raw) => {
            if storage.recall(DAMAGED_KEY).is_none() && !storage.remember(DAMAGED_KEY, &raw) {
                return None;
            }
            Some(SyncDoc::recovered())
        }
    }
}

pub fn save(storage: &dyn Storage, doc: &SyncDoc) -> bool {
    storage.remember(SYNC_KEY, &serde_json::to_string(doc).expect("the sync document serialises"))
}

/// The rule the server applies to a key: 1 to 200 characters of `[A-Za-z0-9~_.:-]`. A record whose key fails it would
/// make the server refuse the whole batch it travels in, so it is never marked.
pub fn valid_key(key: &str) -> bool {
    !key.is_empty() && key.len() <= 200 && key.bytes().all(|b| b.is_ascii_alphanumeric() || b"~_.:-".contains(&b))
}

/// A store wrote a record (or removed it, with `deleted`): it waits to be sent, edited now. Signed in or not. Says
/// whether the mark was kept (not where the sync document is a newer build's); an edit is never held up by it.
/// Through a project's storage the key is the project's own and the record travels under its wire key; a wire key the
/// server would refuse is not marked (the edit stays on this device).
pub fn mark(storage: &dyn Storage, kind: Kind, key: &str, deleted: bool) -> bool {
    mark_changes(storage, [Marked { id: Id::new(kind, key), deleted, from: None }]).is_empty()
}

/// `mark` for several records with one read and one write of the document. True if any could be queued.
pub fn mark_all(storage: &dyn Storage, records: &[(Kind, String)], deleted: bool) -> bool {
    mark_changes(storage, records.iter().map(|(kind, key)| Marked { id: Id::new(*kind, key), deleted, from: None })).len() < records.len()
}

/// A refused local key can look like another project's wire key. Keep the two identities separate.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum MarkId {
    Wire(Id),
    Invalid { project: Option<String>, id: Id },
}

/// One record a store wrote or removed.
pub(crate) struct Marked {
    pub id: Id,
    pub deleted: bool,
    /// The parts of what the record was made from, where it is the place's first here.
    pub from: Option<Parts>,
}

/// Put the changes from one local write in the same sync document. Return the records that could not be queued.
pub(crate) fn mark_changes(storage: &dyn Storage, changes: impl IntoIterator<Item = Marked>) -> Vec<MarkId> {
    let project = storage.project();
    let mut failed = Vec::new();
    let mut valid = Vec::new();
    for Marked { mut id, deleted, from } in changes {
        if !valid_key(&id.key) || project.as_deref().is_some_and(|project| !round_trips(project, &id.key)) {
            failed.push(MarkId::Invalid { project: project.clone(), id });
            continue;
        }
        if let Some(project) = &project {
            id.key = wire_key(project, &id.key);
        }
        if valid_key(&id.key) {
            valid.push((id, deleted, from));
        } else {
            failed.push(MarkId::Wire(id));
        }
    }
    if valid.is_empty() {
        return failed;
    }
    let Some(mut doc) = open(storage) else {
        failed.extend(valid.into_iter().map(|(id, ..)| MarkId::Wire(id)));
        return failed;
    };
    let edited_at = stamp(storage.now_ms());
    for (id, deleted, from) in &valid {
        let rev = doc.entry(id).map_or(0, |e| e.rev);
        doc.records.insert(id.name(), Entry { edited_at: edited_at.clone(), pending: true, deleted: *deleted, rev, blocked: false });
        if let Some(from) = from {
            doc.bases.entry(id.name()).or_insert_with(|| from.clone());
        }
    }
    let ids: Vec<_> = valid.into_iter().map(|(id, ..)| MarkId::Wire(id)).collect();
    if save(storage, &doc) {
        crate::sync::hub::marked(storage.identity(), &ids, crate::sync::hub::Mark::Queued);
    } else {
        failed.extend(ids);
    }
    failed
}

/// `SyncDoc::removal_waits` for the record `key` of `storage`'s project; false where the sync document cannot be read.
pub fn removal_waits(storage: &dyn Storage, kind: Kind, key: &str) -> bool {
    let wire = storage.project().map_or_else(|| key.to_string(), |project| wire_key(&project, key));
    matches!(load(storage), Loaded::Current(doc) if doc.removal_waits(&Id::new(kind, &wire)))
}

/// Gives the record `kind`/`key` (the key as it travels) an entry waiting to be sent, edited at `at`, where it has none;
/// an entry already there is left as it is. For a record that exists from the start, as the first project's does: edited
/// at `stamp(0)`, so any real edit of it, here or elsewhere, is later. Says whether the record has an entry afterwards.
pub fn claim_at(storage: &dyn Storage, kind: Kind, key: &str, at: &str) -> bool {
    let id = Id::new(kind, key);
    let Some(mut doc) = open(storage) else { return false };
    if doc.entry(&id).is_some() {
        return true;
    }
    doc.records.insert(id.name(), Entry { edited_at: at.to_string(), pending: true, deleted: false, rev: 0, blocked: false });
    let kept = save(storage, &doc);
    if kept {
        crate::sync::hub::marked(storage.identity(), &[MarkId::Wire(id)], crate::sync::hub::Mark::Queued);
    }
    kept
}

/// Marks every record of the stores that has no entry as edited at `at`: work made before anything was marked (while
/// signed out, with storage off or on an older build) counts as edited when storage is turned on. Where the document
/// replaced a damaged one (`unmarked_at`), that time stands instead of `at`, and it is cleared only once every kind
/// has been usable (`all_usable`): the records of a kind that was paused at the first claim are listed later and must
/// not count as new work then. Says how many.
pub fn claim_unmarked(doc: &mut SyncDoc, local: &[Id], at: &str, all_usable: bool) -> usize {
    let at = if all_usable { doc.unmarked_at.take() } else { doc.unmarked_at.clone() }.unwrap_or_else(|| at.to_string());
    let mut claimed = 0;
    for id in local {
        if doc.entry(id).is_none() {
            doc.records.insert(id.name(), Entry { edited_at: at.clone(), pending: true, deleted: false, rev: 0, blocked: false });
            claimed += 1;
        }
    }
    claimed
}

/// What a pulled record does to the device's copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    /// Not read (the server could not open it): left as it is.
    Skip,
    /// The local copy waits with a later time: it stays, and is sent on top of the server's revision.
    KeepLocal,
    /// The server's record replaces the local copy. `changed`: the copy was different; `replaced`: it was waiting to
    /// be sent, so the person's own change lost.
    Apply { changed: bool, replaced: bool },
}

pub fn decide(entry: Option<&Entry>, remote: &WorkRecord, local: Option<&Value>) -> Decision {
    if remote.error.is_some() {
        return Decision::Skip;
    }
    if entry.is_some_and(|e| e.pending && e.edited_at > remote.edited_at) {
        return Decision::KeepLocal;
    }
    let changed = if remote.deleted { local.is_some() } else { local != remote.body.as_ref() };
    Decision::Apply { changed, replaced: changed && entry.is_some_and(|e| e.pending) }
}

/// The entry now says the server's record is what the device has.
pub fn adopted(doc: &mut SyncDoc, id: &Id, remote: &WorkRecord) {
    doc.records.insert(id.name(), Entry { edited_at: remote.edited_at.clone(), pending: false, deleted: remote.deleted, rev: remote.rev, blocked: false });
}

/// The local copy stays; it is sent on top of the revision the server has now.
pub fn kept_local(doc: &mut SyncDoc, id: &Id, rev: i64) {
    if let Some(e) = doc.records.get_mut(&id.name()) {
        e.rev = rev;
    }
}

/// This device's copy, made one with the server's record of revision `rev`, edited `at`, waits to replace it there.
pub fn merged(doc: &mut SyncDoc, id: &Id, rev: i64, at: &str) {
    if let Some(e) = doc.records.get_mut(&id.name()) {
        e.rev = rev;
        if e.edited_at.as_str() < at {
            e.edited_at = at.to_string();
        }
    }
}

/// The server took `put` as its record `rev`: the place stops waiting, unless it was edited again since `put` was cut.
pub fn accepted(doc: &mut SyncDoc, put: &WorkPut, rev: i64) {
    let Some(id) = Kind::parse(&put.kind).map(|kind| Id::new(kind, &put.key)) else { return };
    if let Some(e) = doc.records.get_mut(&id.name()) {
        e.rev = rev;
        if e.edited_at == put.edited_at {
            e.pending = false;
        }
    }
}

/// The server refused `put` for its size when it was sent alone: the record stays on this device and is left out of
/// later batches (`next_batch`), unless the person edited the place again since `put` was cut.
pub fn block(doc: &mut SyncDoc, put: &WorkPut) {
    let Some(id) = Kind::parse(&put.kind).map(|kind| Id::new(kind, &put.key)) else { return };
    if let Some(e) = doc.records.get_mut(&id.name())
        && e.edited_at == put.edited_at
    {
        e.blocked = true;
    }
}

/// The records that wait to be sent, up to a batch: with their bodies read by `body_of`, or as removals (a record
/// whose place has gone from the store is sent as a removal). `usable` says which kinds may be sent (a kind whose
/// document is damaged or newer is not). A `keepalive` batch stops where the browser's 64 KiB would be passed; a
/// record too big for that waits for the next page, and no photo goes in one. A blocked record is left out. Places
/// come first, then milestones, then photos, each milestone and each photo alone.
///
/// A photo's bytes come from a store that answers later, so a photo with no body is not a removal: unless its own entry
/// says it was removed, it is left out and waits.
pub fn next_batch(doc: &SyncDoc, body_of: &dyn Fn(&Id) -> Option<Value>, usable: &dyn Fn(Kind) -> bool, keepalive: bool) -> Vec<WorkPut> {
    let mut out = Vec::new();
    let mut bytes = 0;
    // Places first: a milestone is a whole snapshot and a photo is large, so each goes in a batch of its own, and a full
    // account or an oversized request holds back history and pictures, never the work they describe.
    let mut waiting: Vec<(&String, &Entry)> = doc.records.iter().filter(|(_, e)| e.pending && !e.blocked).collect();
    waiting.sort_by_cached_key(|(name, _)| {
        let kind = Id::from_name(name).map(|id| id.kind);
        (kind == Some(Kind::Photo), kind == Some(Kind::Milestone))
    });
    for (name, e) in waiting {
        let Some(id) = Id::from_name(name).filter(|id| usable(id.kind)) else { continue };
        let photo = id.kind == Kind::Photo;
        if photo && keepalive {
            continue;
        }
        let body = if e.deleted { None } else { body_of(&id) };
        if photo && !e.deleted && body.is_none() {
            continue;
        }
        let alone = photo || id.kind == Kind::Milestone;
        if alone && !out.is_empty() {
            break;
        }
        let put = WorkPut { kind: id.kind.as_str().into(), key: id.key, base_rev: e.rev, edited_at: e.edited_at.clone(), deleted: body.is_none(), body };
        if keepalive {
            let size = serde_json::to_string(&put).map_or(usize::MAX, |s| s.len()) + 1;
            if bytes + size > KEEPALIVE_BYTES {
                break;
            }
            bytes += size;
        }
        out.push(put);
        if alone || out.len() == BATCH {
            break;
        }
    }
    out
}

/// What one sync did: whether it got to the end, and how many places went each way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub ok: bool,
    pub sent: usize,
    pub received: usize,
}

/// Where a record changed on this device, for whoever shows the person: the server's record replaced the copy
/// (`Remote`), or the person's own waiting change lost to a later one (`Replaced`). Where both had changed one design and
/// the record keeps the two (`source::RecordSource::merge`), whose versions the scenarios named are, one for each such
/// design: the person's own (`OursKept`) or the server's (`OtherKept`). Where both had changed one thing of which a record
/// holds only one, and the person's was the later, the server's gave way (`OtherReplaced`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    Remote,
    Replaced,
    OursKept(Vec<String>),
    OtherKept(Vec<String>),
    OtherReplaced,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub id: Id,
    pub origin: Origin,
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;
    use cityloom_util_ports_model::ports::{MemoryStorage, test_ports};
    use serde_json::json;

    #[test]
    fn another_account_never_starts_from_what_the_last_ones_server_had() {
        let parts = |mark: &str| Parts::from([("design".to_string(), mark.to_string())]);
        let (synced, first) = (Id::new(Kind::Street, "w1"), Id::new(Kind::Street, "w2"));
        let mut doc = SyncDoc::new();
        for (id, rev, of) in [(&synced, 4, "ada's"), (&first, 0, "imported")] {
            doc.records.insert(id.name(), Entry { edited_at: stamp(1), pending: true, deleted: false, rev, blocked: false });
            doc.bases.insert(id.name(), parts(of));
        }
        // the server's copy was a new one, and the pull that follows never came
        doc.restart();
        doc.switch_user("bob");
        assert_eq!(doc.bases, BTreeMap::from([(first.name(), parts("imported"))]));
    }

    #[test]
    fn the_design_keys_a_page_only_to_read_refuses_name_the_sync_document() {
        use cityloom_util_ports_model::scoped::DESIGN_KEYS;
        assert!(DESIGN_KEYS.contains(&SYNC_KEY) && DESIGN_KEYS.contains(&DAMAGED_KEY));
    }

    fn storage() -> Rc<MemoryStorage> {
        let (_, _, s) = test_ports();
        s.set_now(1_800_000_000_000);
        s
    }

    fn id(kind: Kind, key: &str) -> Id {
        Id::new(kind, key)
    }

    fn remote(kind: &str, key: &str, rev: i64, at: &str, body: Option<serde_json::Value>) -> WorkRecord {
        WorkRecord { kind: kind.into(), key: key.into(), rev, edited_at: at.into(), deleted: body.is_none(), body, error: None }
    }

    fn entry(at: &str, pending: bool, deleted: bool, rev: i64) -> Entry {
        Entry { edited_at: at.into(), pending, deleted, rev, blocked: false }
    }

    const T1: &str = "2027-01-15T08:00:00.000Z";
    const T2: &str = "2027-01-15T08:00:01.000Z";
    const T3: &str = "2027-01-15T08:00:02.000Z";

    #[test]
    fn times_are_written_as_the_server_writes_them() {
        assert_eq!(stamp(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(stamp(1_800_000_000_000), "2027-01-15T08:00:00.000Z");
        assert_eq!(stamp(951_782_400_000 + 43_200_000 + 7), "2000-02-29T12:00:00.007Z");
        assert!(stamp(1_800_000_000_999) > stamp(1_800_000_000_000), "they compare as text");
    }

    /// The build before this one (Part A, live while this one deploys) shares the sync document through local storage.
    /// It knows the kind `photo` but has no photo store, so a `photo/` entry it could read would go up as a removal.
    #[test]
    fn a_photo_s_entry_is_named_so_that_the_build_before_cannot_read_it() {
        let s = storage();
        assert!(mark(&*s, Kind::Photo, "p-1", false));
        assert!(mark(&*s, Kind::Photo, "p1:p-2", false));
        let kept: Value = serde_json::from_str(&s.recall(SYNC_KEY).unwrap()).unwrap();
        let names: Vec<&String> = kept["records"].as_object().unwrap().keys().collect();
        assert_eq!(names, ["picture/p-1", "picture/p1:p-2"], "the stored names");
        // Part A's `Id::from_name`: the part before `/` is a kind's wire name
        let part_a = |name: &str| name.split_once('/').and_then(|(kind, _)| Kind::parse(kind));
        assert!(names.iter().all(|name| part_a(name).is_none()));
        assert_eq!(Id::from_name("picture/p1:p-2"), Some(id(Kind::Photo, "p1:p-2")));
        assert_eq!(Id::from_name("photo/p-1"), None, "no entry goes by the wire kind");
        assert_eq!(Kind::Photo.as_str(), "photo", "the server's kind is unchanged");
    }

    #[test]
    fn a_keepalive_batch_takes_no_photo_even_with_its_body_at_hand() {
        let mut doc = SyncDoc::new();
        for name in [id(Kind::Photo, "p-1").name(), id(Kind::Rule, "r-1").name()] {
            doc.records.insert(name, entry(T1, true, false, 0));
        }
        let kinds = |keepalive| next_batch(&doc, &|_| Some(json!({})), &|_| true, keepalive).into_iter().map(|p| p.kind).collect::<Vec<_>>();
        assert_eq!(kinds(true), ["rule"]);
        assert_eq!(kinds(false), ["rule"], "and in an ordinary one it goes alone, after the rest");
        doc.records.get_mut("rule/r-1").unwrap().pending = false;
        assert!(next_batch(&doc, &|_| Some(json!({})), &|_| true, true).is_empty());
        assert_eq!(next_batch(&doc, &|_| Some(json!({})), &|_| true, false).len(), 1);
    }

    #[test]
    fn an_id_round_trips_through_its_name() {
        let i = id(Kind::Street, "w1~n2~x~e");
        assert_eq!(i.name(), "street/w1~n2~x~e");
        assert_eq!(Id::from_name(&i.name()), Some(i));
        assert_eq!(Id::from_name("shape/k"), None);
        assert_eq!(Id::from_name("nonsense"), None);
        assert_eq!(Id::of_record(&remote("rule", "r-1", 1, T1, None)), Some(id(Kind::Rule, "r-1")));
        assert_eq!(Id::of_record(&remote("shape", "k", 1, T1, None)), None, "a kind this build does not know is left alone");
    }

    #[test]
    fn marking_a_record_stamps_it_with_the_time_and_keeps_the_revision_last_seen() {
        let s = storage();
        assert!(mark(&*s, Kind::Street, "w1", false));
        let mut doc = open(&*s).unwrap();
        assert_eq!(doc.entry(&id(Kind::Street, "w1")), Some(&entry("2027-01-15T08:00:00.000Z", true, false, 0)));
        doc.records.get_mut("street/w1").unwrap().rev = 9;
        doc.records.get_mut("street/w1").unwrap().pending = false;
        save(&*s, &doc);
        s.tick(2_000);
        assert!(mark(&*s, Kind::Street, "w1", true));
        assert_eq!(open(&*s).unwrap().entry(&id(Kind::Street, "w1")), Some(&entry("2027-01-15T08:00:02.000Z", true, true, 9)));
    }

    #[test]
    fn a_sync_document_from_a_newer_build_is_not_written_and_a_damaged_one_is_copied_aside_once() {
        let s = storage();
        s.remember(SYNC_KEY, r#"{"version":99,"user":"x"}"#);
        assert!(!mark(&*s, Kind::Area, AREA_RECORD, false));
        assert_eq!(open(&*s), None);
        assert_eq!(s.recall(SYNC_KEY).as_deref(), Some(r#"{"version":99,"user":"x"}"#), "left alone");
        s.remember(SYNC_KEY, "{broken");
        assert!(mark(&*s, Kind::Area, AREA_RECORD, false));
        assert_eq!(s.recall(DAMAGED_KEY).as_deref(), Some("{broken"));
        s.remember(SYNC_KEY, "{broken again");
        assert!(mark(&*s, Kind::Area, AREA_RECORD, false));
        assert_eq!(s.recall(DAMAGED_KEY).as_deref(), Some("{broken"), "the first copy is kept");
    }

    #[test]
    fn switching_account_forgets_the_old_revisions_keeps_what_waits_and_drops_what_was_synced() {
        // switching_account_... : Review Focus 1
        let mut doc = SyncDoc::new();
        doc.user = Some("ada".into());
        doc.epoch = Some("e1".into());
        doc.rev = 40;
        doc.records.insert("street/a".into(), entry(T1, false, false, 12)); // synced to Ada's account
        doc.records.insert("street/b".into(), entry(T2, true, false, 30)); // waiting, made after Ada's last sync
        doc.records.insert("rule/c".into(), entry(T2, false, true, 31)); // a deletion Ada's account already knows
        doc.switch_user("bob");
        assert_eq!((doc.user.as_deref(), doc.rev, doc.epoch.as_deref()), (Some("bob"), 0, None), "Ada's copy is not Bob's");
        assert_eq!(doc.records.keys().collect::<Vec<_>>(), ["street/b"]);
        assert_eq!(doc.records["street/b"], entry(T2, true, false, 0), "it keeps its time and is a new place to Bob's account");
    }

    #[test]
    fn a_local_record_never_marked_is_claimed_at_the_given_time_and_a_marked_one_is_left() {
        let mut doc = SyncDoc::new();
        doc.records.insert("street/old".into(), entry(T1, false, false, 3));
        let n = claim_unmarked(&mut doc, &[id(Kind::Street, "old"), id(Kind::Street, "new"), id(Kind::Rule, "r-1")], T3, true);
        assert_eq!(n, 2);
        assert_eq!(doc.records["street/new"], entry(T3, true, false, 0));
        assert_eq!(doc.records["street/old"], entry(T1, false, false, 3));
    }

    #[test]
    fn a_document_that_replaced_a_damaged_one_claims_the_unmarked_records_at_the_epoch_once() {
        let s = storage();
        s.remember(SYNC_KEY, "{broken");
        let mut doc = open(&*s).unwrap();
        assert_eq!(doc.unmarked_at.as_deref(), Some("1970-01-01T00:00:00.000Z"));
        claim_unmarked(&mut doc, &[id(Kind::Street, "a")], T3, false);
        assert_eq!(doc.records["street/a"], entry("1970-01-01T00:00:00.000Z", true, false, 0));
        assert!(doc.unmarked_at.is_some(), "a kind was paused: the epoch stands for what it lists later");
        claim_unmarked(&mut doc, &[id(Kind::Street, "a"), id(Kind::Rule, "r")], T3, true);
        assert_eq!(doc.records["rule/r"].edited_at, "1970-01-01T00:00:00.000Z");
        assert_eq!(doc.unmarked_at, None, "once");
        claim_unmarked(&mut doc, &[id(Kind::Street, "b")], T3, true);
        assert_eq!(doc.records["street/b"].edited_at, T3);
    }

    #[test]
    fn a_pulled_record_is_applied_unless_the_local_one_waits_with_a_later_time() {
        let theirs = remote("street", "k", 5, T2, Some(json!({"w": 1})));
        let mine = json!({"w": 2});
        assert_eq!(decide(None, &theirs, None), Decision::Apply { changed: true, replaced: false });
        assert_eq!(decide(Some(&entry(T1, false, false, 4)), &theirs, Some(&mine)), Decision::Apply { changed: true, replaced: false });
        assert_eq!(decide(Some(&entry(T3, true, false, 4)), &theirs, Some(&mine)), Decision::KeepLocal, "mine is later");
        assert_eq!(
            decide(Some(&entry(T1, true, false, 4)), &theirs, Some(&mine)),
            Decision::Apply { changed: true, replaced: true },
            "mine was earlier: replaced"
        );
        assert_eq!(
            decide(Some(&entry(T2, true, false, 4)), &theirs, Some(&mine)),
            Decision::Apply { changed: true, replaced: true },
            "a tie goes to the server"
        );
    }

    #[test]
    fn the_echo_of_ones_own_record_is_applied_without_a_change() {
        // the_echo_of_ones_own_record_...: Review Focus 5
        let body = json!({"w": 1});
        let theirs = remote("street", "k", 5, T2, Some(body.clone()));
        assert_eq!(decide(Some(&entry(T2, false, false, 5)), &theirs, Some(&body)), Decision::Apply { changed: false, replaced: false });
        assert_eq!(
            decide(Some(&entry(T2, true, false, 4)), &theirs, Some(&body)),
            Decision::Apply { changed: false, replaced: false },
            "a push whose answer was lost"
        );
    }

    #[test]
    fn a_pulled_deletion_changes_a_place_that_exists_and_nothing_that_does_not() {
        let gone = remote("rule", "r-1", 6, T2, None);
        assert_eq!(decide(Some(&entry(T1, false, false, 5)), &gone, Some(&json!({}))), Decision::Apply { changed: true, replaced: false });
        assert_eq!(decide(None, &gone, None), Decision::Apply { changed: false, replaced: false });
        assert_eq!(decide(Some(&entry(T3, true, false, 5)), &gone, Some(&json!({}))), Decision::KeepLocal, "re-made later than the deletion");
    }

    #[test]
    fn a_record_the_server_could_not_open_is_left_alone() {
        let mut broken = remote("street", "k", 5, T2, None);
        broken.deleted = false;
        broken.error = Some("corrupt".into());
        assert_eq!(decide(Some(&entry(T1, false, false, 4)), &broken, Some(&json!({}))), Decision::Skip);
    }

    fn doc_with(pending: &[(&str, &str, bool)]) -> SyncDoc {
        let mut doc = SyncDoc::new();
        for (name, at, deleted) in pending {
            doc.records.insert(name.to_string(), entry(at, true, *deleted, 2));
        }
        doc
    }

    #[test]
    fn a_batch_takes_what_waits_with_its_body_or_as_a_deletion() {
        let doc = doc_with(&[("street/a", T1, false), ("rule/r-1", T2, true), ("street/gone", T3, false)]);
        let batch = next_batch(&doc, &|i| (i.key == "a").then(|| json!({"a": 1})), &|_| true, false);
        let shape: Vec<_> = batch.iter().map(|p| (p.kind.as_str(), p.key.as_str(), p.deleted, p.body.is_some(), p.base_rev)).collect();
        assert_eq!(shape, [("rule", "r-1", true, false, 2), ("street", "a", false, true, 2), ("street", "gone", true, false, 2)]);
        assert_eq!(batch[1].edited_at, T1);
    }

    #[test]
    fn a_milestone_waits_behind_the_places_and_goes_in_a_batch_of_its_own() {
        // A milestone is a whole snapshot, up to 1 MiB: beside places it could refuse them with it (the account's
        // bytes, the request's size), so history never holds back the work it describes.
        let mut doc = doc_with(&[("milestone/m1", T1, false), ("street/a", T1, false), ("milestone/m2", T1, false), ("rule/r-1", T1, false)]);
        let names = |doc: &SyncDoc| next_batch(doc, &|_| Some(json!({})), &|_| true, false).iter().map(|p| format!("{}/{}", p.kind, p.key)).collect::<Vec<_>>();
        assert_eq!(names(&doc), ["rule/r-1", "street/a"], "the places first, without a milestone");
        for name in ["rule/r-1", "street/a"] {
            doc.records.get_mut(name).unwrap().pending = false;
        }
        assert_eq!(names(&doc), ["milestone/m1"], "then one milestone at a time");
        assert_eq!(next_batch(&doc, &|_| Some(json!({})), &|_| true, true).len(), 1, "a keepalive batch the same");
    }

    #[test]
    fn a_batch_holds_at_most_100_and_skips_what_is_not_usable_or_not_waiting() {
        let mut doc = SyncDoc::new();
        for i in 0..150 {
            doc.records.insert(format!("street/k{i:03}"), entry(T1, true, false, 0));
        }
        doc.records.insert("rule/r-1".into(), entry(T1, true, false, 0));
        doc.records.insert("street/synced".into(), entry(T1, false, false, 1));
        let batch = next_batch(&doc, &|_| Some(json!({})), &|k| k != Kind::Rule, false);
        assert_eq!(batch.len(), BATCH);
        assert!(batch.iter().all(|p| p.kind == "street" && p.key != "synced"));
    }

    #[test]
    fn a_keepalive_batch_is_cut_to_fit_and_the_rest_waits_for_the_next_page() {
        // a_keepalive_batch_...: Review Focus 5
        let mut doc = SyncDoc::new();
        for i in 0..5 {
            doc.records.insert(format!("street/k{i}"), entry(T1, true, false, 0));
        }
        let big = json!({"pad": "x".repeat(20_000)});
        let batch = next_batch(&doc, &|_| Some(big.clone()), &|_| true, true);
        assert_eq!(batch.len(), 2, "three of 20 KB would pass the 60,000 bytes the browser allows a keepalive body");
        let total: usize = batch.iter().map(|p| serde_json::to_string(p).unwrap().len()).sum();
        assert!(total <= KEEPALIVE_BYTES);
        let alone = next_batch(&doc, &|_| Some(json!({"pad": "x".repeat(70_000)})), &|_| true, true);
        assert!(alone.is_empty(), "one record too big for a keepalive request waits for the next open");
    }

    #[test]
    fn what_the_server_took_stops_waiting_unless_the_person_changed_the_place_meanwhile() {
        let mut doc = doc_with(&[("street/a", T1, false), ("street/b", T1, false)]);
        let put =
            |key: &str, at: &str| WorkPut { kind: "street".into(), key: key.into(), base_rev: 2, edited_at: at.into(), deleted: false, body: Some(json!({})) };
        accepted(&mut doc, &put("a", T1), 7);
        assert_eq!(doc.records["street/a"], entry(T1, false, false, 7));
        doc.records.get_mut("street/b").unwrap().edited_at = T3.into(); // edited again while the request was out
        accepted(&mut doc, &put("b", T1), 8);
        assert_eq!(doc.records["street/b"], entry(T3, true, false, 8), "still waiting, on top of the server's revision");
    }

    #[test]
    fn adopting_the_servers_record_and_keeping_ones_own_set_the_entry() {
        let mut doc = doc_with(&[("street/a", T1, false)]);
        adopted(&mut doc, &id(Kind::Street, "a"), &remote("street", "a", 9, T2, Some(json!({}))));
        assert_eq!(doc.records["street/a"], entry(T2, false, false, 9));
        adopted(&mut doc, &id(Kind::Rule, "r-1"), &remote("rule", "r-1", 10, T3, None));
        assert_eq!(doc.records["rule/r-1"], entry(T3, false, true, 10));
        doc.records.insert("street/m".into(), entry(T3, true, false, 1));
        kept_local(&mut doc, &id(Kind::Street, "m"), 12);
        assert_eq!(doc.records["street/m"], entry(T3, true, false, 12));
    }

    #[test]
    fn forgetting_a_record_and_asking_about_what_waits() {
        let mut doc = doc_with(&[("street/a", T1, false), ("rule/r-1", T1, false)]);
        assert!(doc.has_pending(&|_| true));
        assert!(doc.has_pending(&|k| k == Kind::Rule));
        assert!(!doc.has_pending(&|k| k == Kind::Junction));
        doc.forget(&id(Kind::Rule, "r-1"));
        assert!(!doc.has_pending(&|k| k == Kind::Rule));
    }

    #[test]
    fn a_record_the_server_refused_for_its_size_is_left_out_of_batches_until_the_place_is_edited_again() {
        let mut doc = doc_with(&[("street/big", T1, false), ("street/small", T1, false)]);
        let put =
            |key: &str, at: &str| WorkPut { kind: "street".into(), key: key.into(), base_rev: 2, edited_at: at.into(), deleted: false, body: Some(json!({})) };
        block(&mut doc, &put("big", T1));
        assert!(doc.records["street/big"].blocked);
        let batch = next_batch(&doc, &|_| Some(json!({})), &|_| true, false);
        assert_eq!(batch.iter().map(|p| p.key.as_str()).collect::<Vec<_>>(), ["small"]);
        assert!(doc.has_pending(&|_| true), "it is not synced, and the menu still says so");
        // an edit made since the request was cut is not blocked
        doc.records.get_mut("street/small").unwrap().edited_at = T3.into();
        block(&mut doc, &put("small", T1));
        assert!(!doc.records["street/small"].blocked);
        // the person edits the place again: it is marked afresh, and tried again
        let s = storage();
        assert!(mark(&*s, Kind::Street, "big", false));
        let mut doc = open(&*s).unwrap();
        let edited = doc.records["street/big"].edited_at.clone();
        block(&mut doc, &put("big", &edited));
        assert!(save(&*s, &doc) && open(&*s).unwrap().records["street/big"].blocked);
        s.tick(1_000);
        assert!(mark(&*s, Kind::Street, "big", false));
        assert!(!open(&*s).unwrap().records["street/big"].blocked);
        assert!(!s.recall(SYNC_KEY).unwrap().contains("blocked"), "an ordinary record does not carry the flag");
    }

    #[test]
    fn a_new_server_copy_makes_every_record_wait_again_with_its_own_time_and_forgets_its_revisions() {
        let mut doc = SyncDoc::new();
        doc.rev = 40;
        doc.epoch = Some("e1".into());
        doc.records.insert("street/a".into(), entry(T1, false, false, 12));
        doc.records.insert("rule/c".into(), entry(T2, false, true, 31));
        let mut refused = entry(T3, true, false, 5);
        refused.blocked = true;
        doc.records.insert("street/b".into(), refused);
        doc.restart();
        assert_eq!((doc.rev, doc.epoch.clone()), (0, None));
        assert_eq!(doc.records["street/a"], entry(T1, true, false, 0), "still edited when it was");
        assert_eq!(doc.records["rule/c"], entry(T2, true, true, 0), "a removal competes with what the new copy holds too");
        assert_eq!(doc.records["street/b"], entry(T3, true, false, 0), "and a refusal is forgotten: the new copy has its own limits");
    }

    #[test]
    fn a_key_the_server_would_refuse_is_never_marked() {
        let s = storage();
        for key in ["", "has space", "a/b", "../x", &"k".repeat(201)] {
            assert!(!valid_key(key), "{key:?}");
            assert!(!mark(&*s, Kind::Street, key, false), "{key:?}");
        }
        assert!(valid_key("w1~n2~x~e") && valid_key("r-0123456789abcdef0123456789abcdef") && valid_key("current"));
        assert_eq!(s.recall(SYNC_KEY), None);
    }

    #[test]
    fn only_what_every_version_sent_left_alone_is_known_of_a_record_changed_elsewhere() {
        let parts = |design: &str| Parts::from([("design".to_string(), design.to_string()), ("claims".to_string(), "c".to_string())]);
        let version = |design: &str, at: usize| Sent { edited_at: at.to_string(), parts: parts(design) };
        let id = Id::new(Kind::Street, "w1");
        let mut doc = SyncDoc::new();
        doc.set_base(&id, Some(parts("old")));
        assert_eq!(doc.base_with(&id, &version("other", 9)), Some(parts("old")), "nothing sent");
        assert!(doc.note_sent(&id, version("mine", 1)));
        assert!(!doc.note_sent(&id, version("mine", 1)));
        assert_eq!(doc.base_with(&id, &version("mine", 1)), Some(parts("mine")), "the version sent");
        let known = Some(Parts::from([("claims".to_string(), "c".to_string())]));
        assert_eq!(doc.base_with(&id, &version("mine", 9)), known, "as sent, but saved elsewhere since");
        for at in 2..=MAX_SENT + 1 {
            assert!(doc.note_sent(&id, version("old", at)));
        }
        assert_eq!(doc.sent[&id.name()].len(), MAX_SENT);
        assert_eq!(doc.base_with(&id, &version("old", 99)), known, "a version no longer listed still counts");
    }
}
