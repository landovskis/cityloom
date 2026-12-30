//! The projects as the sync carries them (`sync::source`): each one's own record is its entry in the list
//! (`ProjectStore`), and the list says which projects there are and what each holds. The work from before projects is
//! theirs too: while it waits to be moved, the sync leaves its records alone.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use crate::city::edits::{self, Document, Draft, EDITS_KEY, JUNCTIONS, STREETS};
use crate::city::store::AREA_KEY;
use crate::project::migrate::{area_moved, legacy_kept, legacy_waiting};
use crate::project::model::Document as Travelling;
use crate::project::model::Project;
use crate::project::store::{self, ProjectStore};
use crate::restriction::store::RestrictionStore;
use crate::sync::model::{Id, Kind};
use crate::sync::source::{Holds, ProjectSet, Shared};
use cityloom_util_place_model::area::Area;
use cityloom_util_ports_model::ports::PhotoStore;
use cityloom_util_ports_model::project_id::{FIRST, split_key, valid};
use cityloom_util_ports_model::scoped::ScopedStorage;

pub struct ProjectRecords(pub Travelling);

fn list(root: &Shared) -> ProjectStore {
    ProjectStore::new(root.clone())
}

fn scoped(root: &Shared, project: &str) -> Shared {
    std::rc::Rc::new(ScopedStorage::new(root.clone(), project))
}

impl ProjectSet for ProjectRecords {
    fn usable(&self, root: &Shared) -> bool {
        list(root).is_usable()
    }

    fn ids(&self, root: &Shared) -> Vec<String> {
        let mut out = vec![FIRST.to_string()];
        out.extend(list(root).list().into_iter().map(|p| p.id).filter(|id| id != FIRST));
        out
    }

    fn records(&self, root: &Shared, project: &str) -> Vec<(Kind, String)> {
        store::records(root, project, &*self.0)
    }

    fn synced(&self, root: &Shared) -> Vec<String> {
        list(root).list().into_iter().filter(|p| !p.placeholder).map(|p| p.id).collect()
    }

    fn read(&self, root: &Shared, id: &str) -> Option<Value> {
        let listed = list(root).list().into_iter().find(|p| p.id == id);
        listed.filter(|p| !p.placeholder).and_then(|p| serde_json::to_value(p).ok())
    }

    fn write(&self, root: &Shared, id: &str, body: &Value) -> bool {
        // The key names the project, whatever the body says.
        let mut body = body.clone();
        let Some(fields) = body.as_object_mut() else { return false };
        fields.insert("id".into(), json!(id));
        let Ok(project) = serde_json::from_value::<Project>(body) else { return false };
        let project = Project { placeholder: false, ..project };
        valid(&project.id) && Area::from_query(&project.area).is_some() && list(root).put_raw(project)
    }

    fn remove(&self, root: &Shared, id: &str) -> bool {
        list(root).remove_raw(id)
    }

    fn listed(&self, root: &Shared, id: &str) -> bool {
        list(root).get(id).is_some()
    }

    fn ensure(&self, root: &Shared, id: &str) -> bool {
        list(root).ensure(id)
    }

    fn forget_photos(&self, photos: &std::rc::Rc<dyn PhotoStore>, project: &str) {
        store::remove_photos(photos, project);
    }

    fn legacy_waiting(&self, root: &Shared) -> bool {
        legacy_waiting(root)
    }

    fn legacy_hold(&self, root: &Shared) -> Option<Holds> {
        let hold = LegacyHold::read(root)?;
        Some(Box::new(move |id| hold.holds(id)))
    }

    fn rename_rules(&self, root: &Shared) -> Vec<(String, String, String)> {
        let mut renamed = Vec::new();
        for project in self.ids(root) {
            let rules = RestrictionStore::new(scoped(root, &project));
            if !rules.is_usable() {
                continue;
            }
            for (old, new) in rules.rename_numbered(&mut || root.random_hex()) {
                renamed.push((project.clone(), old, new));
            }
        }
        renamed
    }
}

/// The keys a document kept from before projects holds, or all of them where it cannot be read (damaged, or a newer
/// build's): what it holds is not known, so nothing of its kinds may go up as a removal.
enum Held {
    Keys(BTreeSet<String>),
    All,
}

impl Held {
    fn has(&self, key: &str) -> bool {
        match self {
            Held::Keys(keys) => keys.contains(key),
            Held::All => true,
        }
    }
}

/// What an unfinished move still holds under the bare keys and `first`'s documents do not.
struct LegacyHold {
    streets: Held,
    junctions: Held,
    rules: Held,
    /// A Montreal area the move would take is kept under the bare key.
    area: bool,
    first_streets: BTreeSet<String>,
    first_junctions: BTreeSet<String>,
    first_rules: BTreeSet<String>,
    first_area: bool,
}

impl LegacyHold {
    /// Read while a move from before projects is unfinished (`migrate::legacy_kept`); None where none is. Takes the
    /// root storage, over which the stores read the bare keys: the documents from before projects.
    fn read(storage: &Shared) -> Option<LegacyHold> {
        if !legacy_kept(storage) {
            return None;
        }
        let keys = |draft: &Draft, section: &str| draft.raw_keys(section).into_iter().collect::<BTreeSet<_>>();
        let (streets, junctions) = match edits::draft(storage.recall(EDITS_KEY).as_deref()) {
            Ok(draft) => (Held::Keys(keys(&draft, STREETS)), Held::Keys(keys(&draft, JUNCTIONS))),
            Err(Document::Empty) => (Held::Keys(BTreeSet::new()), Held::Keys(BTreeSet::new())),
            Err(_) => (Held::All, Held::All),
        };
        let old_rules = RestrictionStore::new(storage.clone());
        let rules = if old_rules.is_usable() { Held::Keys(old_rules.raw_ids().into_iter().collect()) } else { Held::All };
        let first = scoped(storage, FIRST);
        let first_draft = edits::draft(first.recall(EDITS_KEY).as_deref()).unwrap_or_else(|_| Draft::new());
        Some(LegacyHold {
            streets,
            junctions,
            rules,
            area: storage.recall(AREA_KEY).is_some_and(|query| area_moved(&query)),
            first_streets: keys(&first_draft, STREETS),
            first_junctions: keys(&first_draft, JUNCTIONS),
            first_rules: RestrictionStore::new(first.clone()).raw_ids().into_iter().collect(),
            first_area: first.recall(AREA_KEY).is_some_and(|query| Area::from_query(&query).is_some()),
        })
    }

    /// Whether the record is a first-project one the old documents still hold and `first`'s do not.
    fn holds(&self, id: &Id) -> bool {
        let (project, key) = split_key(&id.key);
        if project != FIRST {
            return false;
        }
        match id.kind {
            Kind::Street => !self.first_streets.contains(key) && self.streets.has(key),
            Kind::Junction => !self.first_junctions.contains(key) && self.junctions.has(key),
            Kind::Rule => !self.first_rules.contains(key) && self.rules.has(key),
            Kind::Area => !self.first_area && self.area,
            // Milestones began with projects: no document from before them holds any.
            Kind::Project | Kind::Milestone | Kind::Presentation | Kind::Photo | Kind::Standards => false,
        }
    }
}
