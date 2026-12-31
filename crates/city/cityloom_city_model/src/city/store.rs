//! The city the street, junction and map pages share, as it is kept between
//! visits. A page opens it, takes out what it edits, and writes back what it
//! made, against the city as it is in storage now so that a change made in
//! another tab is not written over.

use std::rc::Rc;

use cityloom_streetsmodel::{Network, SourceWay};

use crate::city::edits::{self, DAMAGED_KEY, Document, Draft, EDITS_KEY, Edits, JUNCTIONS, JunctionRecord, STREETS, StreetRecord};
use crate::city::model::{City, Layout};
use crate::city::records::parts_of;
use crate::city::scenario::Scenarios;
use crate::junction::model::State;
use crate::street::model::Street;
use crate::sync::model::{AREA_RECORD, Id, Kind};
use crate::sync::repository::{self, Edit};
use cityloom_util_design_model::claims::Choice;
use cityloom_util_design_model::scenario_terms::{Kept, Refusal, Say, ScenarioFailure};
use cityloom_util_place_model::area::{Area, default_area};
use cityloom_util_ports_model::ports::Storage;

/// The area the person is working in, which every page opens its city from.
pub const AREA_KEY: &str = "cityloom-area";
/// The street network of an area, as the importer of `cityloom_streetmodel_builder` made it; the area's key follows.
pub const NETWORK_KEY: &str = "cityloom-network";
/// The checksum of the metro tile an area's network was made from, where it was; the area's key follows.
pub const CHECKSUM_KEY: &str = "cityloom-checksum";
/// The roads around an area, outside its box, that the map draws as context, with the checksum of the roads they were
/// made with; the area's key follows. The person's cache, like the network: one per area, never synced.
pub const CONTEXT_KEY: &str = "cityloom-context";
use cityloom_util_ports_model::keys::REGION_KEY;

/// The roads around an area as kept under `CONTEXT_KEY`, with the checksum of the roads they were made with.
#[derive(serde::Serialize, serde::Deserialize)]
struct KeptContext {
    checksum: Option<String>,
    lines: Vec<Vec<[f64; 2]>>,
}

/// The design of a record's baseline (`scenario` None) or of a scenario; none where it has no such scenario.
fn design_of<'a, T: Clone>(baseline: &'a T, scenarios: &'a Scenarios<T>, scenario: Option<u32>) -> Option<&'a T> {
    match scenario {
        None => Some(baseline),
        Some(id) => scenarios.get(id).map(|s| &s.design),
    }
}

/// The name (none for the baseline) and the claims of the design `scenario`, the baseline's claims being `claims`.
fn name_and_claims<T: Clone>(scenarios: &Scenarios<T>, scenario: Option<u32>, claims: &Option<Choice>) -> (Option<String>, Option<Choice>) {
    match scenario.and_then(|id| scenarios.get(id)) {
        Some(s) => (Some(s.name.clone()), s.claims.clone()),
        None => (None, claims.clone()),
    }
}

#[derive(Clone)]
pub struct CityStore {
    storage: Rc<dyn Storage>,
    /// The part of the world the city is made from.
    area: Area,
    /// In the tests: the hand-made city they are written against, kept under the keys of no area.
    #[cfg(any(test, feature = "testing"))]
    sample: bool,
    /// In the tests: the hand-made city with none of the OpenStreetMap ids its places are made from.
    #[cfg(any(test, feature = "testing"))]
    keyless: bool,
}

impl CityStore {
    /// The store of the hand-made city the tests use. It is not part of the app.
    #[cfg(any(test, feature = "testing"))]
    pub fn sample(storage: Rc<dyn Storage>) -> CityStore {
        CityStore { storage, area: default_area(), sample: true, keyless: false }
    }

    /// The same, with every place stripped of the OpenStreetMap ids its key is made from, so that none has a key.
    #[cfg(any(test, feature = "testing"))]
    pub fn sample_without_osm_ids(storage: Rc<dyn Storage>) -> CityStore {
        CityStore { keyless: true, ..CityStore::sample(storage) }
    }

    /// The store of the city made from `area`. Its street network has to be
    /// kept first (`keep_network`); until it is, the city has no places.
    pub fn for_area(storage: Rc<dyn Storage>, area: Area) -> CityStore {
        CityStore {
            storage,
            area,
            #[cfg(any(test, feature = "testing"))]
            sample: false,
            #[cfg(any(test, feature = "testing"))]
            keyless: false,
        }
    }

    /// The store of the area of the storage's project (`current_area`, which says what `project_area` is). Until that
    /// area's roads are kept (the page loads them before it opens the city) its city has no places.
    pub fn current(storage: Rc<dyn Storage>, project_area: Option<Area>) -> CityStore {
        let area = CityStore::current_area(&*storage, project_area);
        CityStore::for_area(storage, area)
    }

    /// The project whose edits the store keeps (`Storage::project`); none over the root storage.
    pub fn project(&self) -> Option<String> {
        self.storage.project()
    }

    /// The area `current` would open, whether or not its roads are kept yet: `project_area`, the one the record of
    /// `storage`'s project names (`project::context::area_of`, which the caller asks), fixed when the project was made;
    /// where there is no such record (the root storage, a project not listed, a placeholder, an area that cannot be
    /// read), the one kept under `AREA_KEY`, and the default one when none was or what was kept is not an area.
    pub fn current_area(storage: &dyn Storage, project_area: Option<Area>) -> Area {
        project_area.or_else(|| storage.recall(AREA_KEY).and_then(|v| Area::from_query(&v))).unwrap_or_else(default_area)
    }

    /// Makes `area` the one every page opens. Says whether that was kept.
    pub fn choose(storage: &dyn Storage, area: &Area) -> bool {
        if !storage.remember(AREA_KEY, &area.to_query()) {
            return false;
        }
        repository::queue(storage, [Edit::Put(Id::new(Kind::Area, AREA_RECORD))]);
        true
    }

    pub fn area(&self) -> &Area {
        &self.area
    }

    fn key(&self, base: &str) -> String {
        #[cfg(any(test, feature = "testing"))]
        if self.sample {
            return base.to_string();
        }
        format!("{base}:{}", self.area.key())
    }

    /// Keeps the street network the area's city is made from. Says whether it was kept.
    pub fn keep_network(&self, network: &Network) -> bool {
        self.keep_network_from(network, None)
    }

    /// The same for a network made from a metro tile that had `checksum`, which is kept with it so that a later
    /// visit can tell whether the tile has changed.
    pub fn keep_network_from(&self, network: &Network, checksum: Option<&str>) -> bool {
        serde_json::to_string(network).is_ok_and(|json| self.storage.remember(&self.key(NETWORK_KEY), &json))
            && self.storage.remember(&self.key(CHECKSUM_KEY), checksum.unwrap_or_default())
    }

    /// The checksum of the tile the area's network was made from, if it was made from one that had it.
    pub fn checksum(&self) -> Option<String> {
        self.storage.recall(&self.key(CHECKSUM_KEY)).filter(|c| !c.is_empty())
    }

    /// The version of the importer that made the network the store holds, read from its checksum (`+i<N>`): what
    /// a record written over it is stamped with. None where the checksum does not say (none kept, or one without the
    /// version), so such a record is unstamped and stale. The tests' hand-made city is this build's.
    fn importer(&self) -> Option<u32> {
        #[cfg(any(test, feature = "testing"))]
        if self.sample {
            return Some(cityloom_streetsmodel::IMPORTER_VERSION);
        }
        cityloom_streetsmodel::importer_of(&self.checksum()?)
    }

    /// Keeps the roads around the area (`[lon, lat]` lines, each coordinate to six decimals) with `checksum`, the one
    /// the area's roads were kept with, so that they are read only while those roads stand. Marks nothing for the
    /// sync. Says whether they were kept.
    pub fn keep_context(&self, lines: &[Vec<[f64; 2]>], checksum: Option<&str>) -> bool {
        let r6 = |v: f64| (v * 1e6).round() / 1e6;
        let lines = lines.iter().map(|line| line.iter().map(|p| [r6(p[0]), r6(p[1])]).collect()).collect();
        let record = KeptContext { checksum: checksum.filter(|c| !c.is_empty()).map(str::to_string), lines };
        serde_json::to_string(&record).is_ok_and(|json| self.storage.remember(&self.key(CONTEXT_KEY), &json))
    }

    /// The roads around the area, as kept with the roads the store holds now: None where none are kept, what is kept
    /// cannot be read, or it was kept with other roads (another checksum than the network's).
    pub fn context(&self) -> Option<Vec<Vec<[f64; 2]>>> {
        let record: KeptContext = serde_json::from_str(&self.storage.recall(&self.key(CONTEXT_KEY))?).ok()?;
        (record.checksum.filter(|c| !c.is_empty()) == self.checksum()).then_some(record.lines)
    }

    /// Whether the area's street network is kept.
    pub fn has_network(&self) -> bool {
        #[cfg(any(test, feature = "testing"))]
        if self.sample {
            return true;
        }
        self.network().is_some()
    }

    /// The OSM ways of the kept network with all their tags: none where no network is kept or it was kept before
    /// they were.
    pub fn source_ways(&self) -> Vec<SourceWay> {
        self.network().map(|n| n.ways).unwrap_or_default()
    }

    /// The street network kept for the area, as cut to its box and in that box's frame; none where none is kept.
    pub fn network(&self) -> Option<Network> {
        serde_json::from_str(&self.storage.recall(&self.key(NETWORK_KEY))?).ok()
    }

    fn layout(&self) -> Layout {
        #[cfg(any(test, feature = "testing"))]
        if self.sample {
            let mut layout = Layout::sample();
            if self.keyless {
                layout.nodes.iter_mut().for_each(|n| n.source.clear());
                layout.edges.iter_mut().for_each(|e| e.section.source.clear());
            }
            return layout;
        }
        Layout::from_network(&self.network().unwrap_or_default(), &self.area.name)
    }

    fn document(&self) -> Document {
        edits::parse(self.storage.recall(EDITS_KEY).as_deref())
    }

    /// The edits as kept: none when there are none, they are damaged or they come from a newer version.
    fn edits(&self) -> Edits {
        match self.document() {
            Document::Current(e) => e,
            _ => Edits::new(),
        }
    }

    /// The city as it is kept, or as first laid out when nothing usable is.
    pub fn open(&self) -> City {
        City::load_on(self.layout(), &self.edits())
    }

    /// Takes `street` as street `edge`'s state, as the city as kept now allows, and keeps that one record (in place
    /// of the record the street took its edit from, where that was kept under another key). Says
    /// whether it was taken and kept (not where the street has no key or the document is a newer version's).
    pub fn write_street(&self, edge: u32, street: Street) -> bool {
        let mut city = self.open();
        if !city.keep_street(edge, street) {
            return false;
        }
        let Some((key, record)) = city.street_record(edge) else { return false };
        self.put_street(&city, edge, key, record)
    }

    /// Keeps `record` as street `edge`'s, under `key`, in place of the record the street took its edit from where that
    /// was kept under another key. Every write of a street, its baseline or a scenario, goes through here.
    fn put_street(&self, city: &City, edge: u32, key: String, mut record: StreetRecord) -> bool {
        // stamped with the importer of the network kept, whatever the write: a record without it is stale
        record.import = self.importer();
        // the record the street took, under another key, is replaced: left, it would bring the older edit back
        let took = city.took_street(edge).filter(|&k| k != key).map(str::to_string);
        let unedited = self
            .unedited()
            .street_record(edge)
            .filter(|(k, _)| *k == key)
            .and_then(|(_, r)| serde_json::to_value(StreetRecord { import: record.import, ..r }).ok());
        self.upsert(Id { kind: Kind::Street, key }, STREETS, took, unedited, |draft, key| draft.put_street(key, &record))
    }

    /// The same for the junction at `node`.
    pub fn write_junction(&self, node: u32, state: State) -> bool {
        let mut city = self.open();
        if !city.keep_junction(node, state) {
            return false;
        }
        let Some((key, record)) = city.junction_record(node) else { return false };
        self.put_junction(&city, node, key, record)
    }

    /// As `put_street`, for the junction at `node`.
    fn put_junction(&self, city: &City, node: u32, key: String, mut record: JunctionRecord) -> bool {
        let took = city.took_junction(node).filter(|&k| k != key).map(str::to_string);
        // stamped with the importer of the network kept, but never an older one than it had: an all-way stop chosen since
        // signs are read would pass for one nobody chose (`City::follow_signs`)
        let kept = self.edits();
        let had = kept.junctions.get(took.as_ref().unwrap_or(&key)).and_then(|r| r.import);
        record.import = self.importer().map(|now| had.map_or(now, |had| had.max(now)));
        let unedited = self
            .unedited()
            .junction_record(node)
            .filter(|(k, _)| *k == key)
            .and_then(|(_, r)| serde_json::to_value(JunctionRecord { import: record.import, ..r }).ok());
        self.upsert(Id { kind: Kind::Junction, key }, JUNCTIONS, took, unedited, |draft, key| draft.put_junction(key, &record))
    }

    /// Changes the scenarios of street `edge` (`change` is given them and the baseline, as its record keeps both) and
    /// keeps the record. Its answer, or why nothing was changed: refused by `change`, or not kept (the street has no
    /// key of its own, or the document could not be written).
    pub fn change_street_scenarios<R>(
        &self,
        edge: u32,
        change: impl FnOnce(&mut Scenarios<Street>, &Street) -> Result<R, Refusal>,
    ) -> Result<R, ScenarioFailure> {
        self.change_street_scenarios_on(&self.open(), edge, change)
    }

    /// `change_street_scenarios` on `city`, the city as kept now, already open.
    fn change_street_scenarios_on<R>(
        &self,
        city: &City,
        edge: u32,
        change: impl FnOnce(&mut Scenarios<Street>, &Street) -> Result<R, Refusal>,
    ) -> Result<R, ScenarioFailure> {
        let Some((key, mut record)) = city.street_record(edge) else { return Err(ScenarioFailure::NotKept) };
        let answer = change(&mut record.scenarios, &record.street).map_err(ScenarioFailure::Refused)?;
        if self.put_street(city, edge, key, record) { Ok(answer) } else { Err(ScenarioFailure::NotKept) }
    }

    /// The same for the junction at `node` (each arm's `edge` 0 in the baseline and the scenarios, as kept).
    pub fn change_junction_scenarios<R>(
        &self,
        node: u32,
        change: impl FnOnce(&mut Scenarios<State>, &State) -> Result<R, Refusal>,
    ) -> Result<R, ScenarioFailure> {
        self.change_junction_scenarios_on(&self.open(), node, change)
    }

    /// `change_junction_scenarios` on `city`, the city as kept now, already open.
    fn change_junction_scenarios_on<R>(
        &self,
        city: &City,
        node: u32,
        change: impl FnOnce(&mut Scenarios<State>, &State) -> Result<R, Refusal>,
    ) -> Result<R, ScenarioFailure> {
        let Some((key, mut record)) = city.junction_record(node) else { return Err(ScenarioFailure::NotKept) };
        let answer = change(&mut record.scenarios, &record.state).map_err(ScenarioFailure::Refused)?;
        if self.put_junction(city, node, key, record) { Ok(answer) } else { Err(ScenarioFailure::NotKept) }
    }

    /// Takes `street` as the design of scenario `id` of street `edge` (an edit made within it), leaving the baseline
    /// alone. Why it was not taken and kept: `Refused(Missing)` where there is no such scenario (deleted elsewhere),
    /// `NotKept` where the street could not take the design or the document could not be written.
    pub fn write_street_scenario(&self, edge: u32, id: u32, street: Street) -> Result<(), ScenarioFailure> {
        let city = self.open();
        let Some(design) = city.street_design(edge, street) else { return Err(ScenarioFailure::NotKept) };
        self.change_street_scenarios_on(&city, edge, |scenarios, _| scenarios.set_design(id, design))
    }

    /// The same for the junction at `node`.
    pub fn write_junction_scenario(&self, node: u32, id: u32, state: State) -> Result<(), ScenarioFailure> {
        let city = self.open();
        let Some(design) = city.junction_design(node, state) else { return Err(ScenarioFailure::NotKept) };
        self.change_junction_scenarios_on(&city, node, |scenarios, _| scenarios.set_design(id, design))
    }

    /// Keeps `street` as the design of street `edge`'s baseline (`scenario` None) or of a scenario, for a page that opened
    /// it as `base`. Where the design kept now is no longer that one (another tab, or a sync, wrote it meanwhile) and
    /// the page changed it too, both are kept: `street` as the design, the other as a scenario named by `say`. Where the
    /// page changed nothing, nothing is written. A design put back as it was imported (Start over) needs no scenario.
    pub fn write_street_over(&self, edge: u32, scenario: Option<u32>, base: &Street, street: Street, say: Say) -> Result<Kept, ScenarioFailure> {
        let city = self.open();
        let Some((key, mut record)) = city.street_record(edge) else { return Err(ScenarioFailure::NotKept) };
        let Some(theirs) = design_of(&record.street, &record.scenarios, scenario).cloned() else {
            return Err(ScenarioFailure::Refused(Refusal::Missing));
        };
        let Some(ours) = city.street_design(edge, street) else { return Err(ScenarioFailure::NotKept) };
        let same = |a: &Street, b: &Street| city.same_street_design(edge, a, b);
        let changed_elsewhere = !same(&theirs, base) && !same(&theirs, &ours);
        if changed_elsewhere && same(&ours, base) {
            return Ok(Kept::Theirs);
        }
        let (of, claims) = name_and_claims(&record.scenarios, scenario, &record.claims);
        match scenario {
            None => record.street = ours,
            Some(id) => record.scenarios.set_design(id, ours).map_err(ScenarioFailure::Refused)?,
        }
        let mut kept = Kept::Written;
        if changed_elsewhere && !city.is_street_today(edge, &theirs) {
            kept = Kept::Both(record.scenarios.keep_replaced(of.as_deref(), theirs, claims, say));
        }
        if self.put_street(&city, edge, key, record) { Ok(kept) } else { Err(ScenarioFailure::NotKept) }
    }

    /// The same for the junction at `node`.
    pub fn write_junction_over(&self, node: u32, scenario: Option<u32>, base: &State, state: State, say: Say) -> Result<Kept, ScenarioFailure> {
        let mut city = self.open();
        let Some((_, record)) = city.junction_record(node) else { return Err(ScenarioFailure::NotKept) };
        let Some(theirs) = design_of(&record.state, &record.scenarios, scenario).cloned() else {
            return Err(ScenarioFailure::Refused(Refusal::Missing));
        };
        let same = |a: &State, b: &State| city.same_junction_design(node, a, b);
        // A junction is eased to the streets it is drawn with, so the page may have opened the design kept as another.
        let opened = || city.junction_editor_in(node, self.region(), scenario).is_some_and(|j| same(&j.snapshot(), base));
        let changed_elsewhere = !same(&theirs, &state) && !same(&theirs, base) && !opened();
        if changed_elsewhere && same(&state, base) {
            return Ok(Kept::Theirs);
        }
        let design = match scenario {
            // the baseline is kept in the city first: its record names the streets its arms stand on
            None => city.keep_junction(node, state).then_some(None),
            Some(_) => city.junction_design(node, state).map(Some),
        };
        let Some(design) = design else { return Err(ScenarioFailure::NotKept) };
        let Some((key, mut record)) = city.junction_record(node) else { return Err(ScenarioFailure::NotKept) };
        let (of, claims) = name_and_claims(&record.scenarios, scenario, &record.claims);
        if let (Some(id), Some(design)) = (scenario, design) {
            record.scenarios.set_design(id, design).map_err(ScenarioFailure::Refused)?;
        }
        let mut kept = Kept::Written;
        if changed_elsewhere && !city.is_junction_today(node, &theirs) {
            kept = Kept::Both(record.scenarios.keep_replaced(of.as_deref(), theirs, claims, say));
        }
        if self.put_junction(&city, node, key, record) { Ok(kept) } else { Err(ScenarioFailure::NotKept) }
    }

    /// Keeps `claims` as those chosen for street `edge`'s baseline (`scenario` None) or one of its scenarios, in its
    /// record, through the same write as a design's (the sync marks it). False, writing nothing, where the street took
    /// no record, has no such scenario or no key of its own, or the document could not be written.
    pub fn write_street_claims(&self, edge: u32, scenario: Option<u32>, claims: Option<Choice>) -> bool {
        let mut city = self.open();
        if !city.set_street_claims(edge, scenario, claims) {
            return false;
        }
        let Some((key, record)) = city.street_record(edge) else { return false };
        self.put_street(&city, edge, key, record)
    }

    /// The same for the junction at `node`.
    pub fn write_junction_claims(&self, node: u32, scenario: Option<u32>, claims: Option<Choice>) -> bool {
        let mut city = self.open();
        if !city.set_junction_claims(node, scenario, claims) {
            return false;
        }
        let Some((key, record)) = city.junction_record(node) else { return false };
        self.put_junction(&city, node, key, record)
    }

    /// The city as first laid out, with no edit: what a place's record is until the person changes it.
    fn unedited(&self) -> City {
        City::load_on(self.layout(), &Edits::new())
    }

    /// Preserve other records, including unreadable ones. A selection can write the unedited design, but must
    /// not advance its sync timestamp. A replaced key goes out as a removal with the new record.
    fn upsert(&self, id: Id, section: &str, took: Option<String>, unedited: Option<serde_json::Value>, put: impl FnOnce(&mut Draft, &str) -> bool) -> bool {
        let mut draft = match edits::draft(self.storage.recall(EDITS_KEY).as_deref()) {
            Ok(draft) => draft,
            Err(Document::Future) => return false,
            Err(Document::Damaged(raw)) => {
                if self.storage.recall(DAMAGED_KEY).is_none() && !self.storage.remember(DAMAGED_KEY, &raw) {
                    return false;
                }
                Draft::new()
            }
            Err(_) => Draft::new(),
        };
        let kept = draft.get_raw(section, &id.key).cloned();
        let replaced = took.filter(|old| draft.get_raw(section, old).is_some());
        // a place's first record is made from the place as imported, here as on any other device
        let first = kept.is_none() && replaced.is_none();
        let from = unedited.as_ref().filter(|_| first).and_then(|r| parts_of(section, r));
        let before = kept.or(unedited);
        if let Some(old) = &replaced {
            draft.remove_raw(section, old);
        }
        if !put(&mut draft, &id.key) || !self.storage.remember(EDITS_KEY, &draft.to_json()) {
            return false;
        }
        let removal = replaced.map(|key| Edit::Remove(Id { kind: id.kind, key }));
        let changed = draft.get_raw(section, &id.key) != before.as_ref();
        repository::queue(
            &*self.storage,
            changed.then_some(from.map_or_else(|| Edit::Put(id.clone()), |parts| Edit::First(id.clone(), parts))).into_iter().chain(removal),
        );
        true
    }

    /// Removes every stale street and junction record (`edits::is_stale`: made against a network from before the
    /// cutoff) from the document, keeps it once, at `IMPORT_STAMP_VERSION` at least, and marks each removal for the sync so other devices drop it too.
    /// Says how many it removed: none where the document is empty, a newer build's or damaged (left as it is: the next
    /// edit copies a damaged one aside), or could not be kept.
    pub fn discard_stale(&self) -> usize {
        let Ok(mut draft) = edits::draft(self.storage.recall(EDITS_KEY).as_deref()) else { return 0 };
        let mut stale = Vec::new();
        for (kind, section) in [(Kind::Street, STREETS), (Kind::Junction, JUNCTIONS)] {
            for key in draft.raw_keys(section) {
                if draft.get_raw(section, &key).is_some_and(edits::is_stale) {
                    draft.remove_raw(section, &key);
                    stale.push(Edit::Remove(Id { kind, key }));
                }
            }
        }
        draft.hold_import_stamp_version();
        if stale.is_empty() || !self.storage.remember(EDITS_KEY, &draft.to_json()) {
            return 0;
        }
        let count = stale.len();
        repository::queue(&*self.storage, stale);
        count
    }

    /// The index of the region the person chose, which the pages share; the
    /// first when none is chosen or it is unknown.
    pub fn region(&self) -> usize {
        let id = self.storage.recall(REGION_KEY);
        cityloom_util_text_model::catalogue::REGIONS.iter().position(|r| Some(r.id) == id.as_deref()).unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::city::edits::{self, Document, Edits, StreetRecord};
    use crate::street::model::{Street, pedestrianised};
    use cityloom_util_ports_model::ports::{MemoryStorage, test_ports};
    use cityloom_util_text_model::catalogue::StreetClass;

    /// Keeps `network` as the tiles of this build's importer make it (a checksum with its `+i<N>`), so a record
    /// written over it is fresh.
    fn fresh(store: &CityStore, network: &Network) -> bool {
        store.keep_network_from(network, Some(&cityloom_streetsmodel::with_importer("test")))
    }

    fn store() -> (CityStore, Rc<cityloom_util_ports_model::ports::MemoryStorage>) {
        let (ports, _, storage) = test_ports();
        (CityStore::sample(ports.storage), storage)
    }

    #[test]
    fn the_checksum_of_the_data_an_area_was_made_from_is_kept_with_its_network_and_for_that_area_only() {
        let (ports, ..) = test_ports();
        let area = |name, lon| CityStore::for_area(ports.storage.clone(), Area::new(name, 1.0, lon));
        let (a, b) = (area("A", 2.0), area("B", 3.0));
        let network = Network::default();
        assert_eq!(a.checksum(), None);
        assert!(a.keep_network_from(&network, Some("ab12")));
        assert_eq!((a.checksum().as_deref(), b.checksum()), (Some("ab12"), None));
        assert!(a.keep_network_from(&network, None), "a network made from data with no checksum has none");
        assert_eq!(a.checksum(), None);
        assert!(b.keep_network(&network) && b.checksum().is_none());
    }

    /// Two roads around an area, one with points finer than six decimals.
    fn around() -> Vec<Vec<[f64; 2]>> {
        vec![vec![[-73.600_000_123_4, 45.500_000_432_1], [-73.599, 45.501]], vec![[-73.61, 45.49], [-73.609_999_6, 45.489_999_6], [-73.608, 45.488]]]
    }

    /// The same, each coordinate rounded to six decimals.
    fn around_rounded() -> Vec<Vec<[f64; 2]>> {
        vec![vec![[-73.6, 45.5], [-73.599, 45.501]], vec![[-73.61, 45.49], [-73.61, 45.49], [-73.608, 45.488]]]
    }

    #[test]
    fn the_context_is_kept_per_area_with_the_checksum_of_its_roads() {
        let (ports, _, storage) = test_ports();
        let area = |name, lon| CityStore::for_area(ports.storage.clone(), Area::new(name, 1.0, lon));
        let (a, b) = (area("A", 2.0), area("B", 3.0));
        let network = Network::default();
        assert!(a.keep_network_from(&network, Some("ab12")) && b.keep_network_from(&network, Some("ab12")));
        assert_eq!(a.context(), None, "none kept yet");
        assert!(a.keep_context(&around(), Some("ab12")));
        let key = format!("{CONTEXT_KEY}:{}", a.area().key());
        assert_eq!(key, format!("cityloom-context:{}", a.area().key()));
        let raw: serde_json::Value = serde_json::from_str(&storage.recall(&key).expect("kept under the area's key")).unwrap();
        assert_eq!(raw, serde_json::json!({ "checksum": "ab12", "lines": around_rounded() }), "each coordinate to six decimals");
        assert_eq!(a.context(), Some(around_rounded()));
        assert_eq!(b.context(), None, "another area's");

        assert!(a.keep_network_from(&network, Some("cd34")));
        assert_eq!(a.context(), None, "kept with other roads");
        assert!(a.keep_network_from(&network, Some("ab12")));
        assert_eq!(a.context(), Some(around_rounded()), "read again once its roads are the ones kept");
        assert!(storage.remember(&key, "{not json"));
        assert_eq!(a.context(), None, "a record that cannot be read");

        assert!(a.keep_network_from(&network, None));
        assert!(a.keep_context(&around(), None));
        assert_eq!(serde_json::from_str::<serde_json::Value>(&storage.recall(&key).unwrap()).unwrap()["checksum"], serde_json::Value::Null);
        assert_eq!(a.context(), Some(around_rounded()), "no checksum matches roads kept with none");
        assert!(a.keep_network_from(&network, Some("ab12")));
        assert_eq!(a.context(), None, "roads kept since with a checksum are other roads");
    }

    #[test]
    fn two_dates_at_one_place_keep_their_own_streets() {
        let (ports, ..) = test_ports();
        let at = |date| CityStore::for_area(ports.storage.clone(), Area::new("Rimouski", 48.4489, -68.524).dated(date));
        let (spring, autumn) = (at("2026-04-23"), at("2026-10-01"));
        let (older, newer) = (Network::default(), tiny_network());
        let lines = around_rounded();
        assert!(spring.keep_network_from(&older, Some("ab12")) && spring.keep_context(&lines[..1], Some("ab12")));
        assert!(autumn.keep_network_from(&newer, Some("cd34")) && autumn.keep_context(&lines[1..], Some("cd34")));
        let json = |network: Option<Network>| serde_json::to_value(network.expect("kept")).unwrap();
        assert_eq!(json(spring.network()), serde_json::to_value(&older).unwrap());
        assert_eq!(json(autumn.network()), serde_json::to_value(&newer).unwrap());
        assert_eq!((spring.checksum().as_deref(), autumn.checksum().as_deref()), (Some("ab12"), Some("cd34")));
        assert_eq!((spring.context(), autumn.context()), (Some(lines[..1].to_vec()), Some(lines[1..].to_vec())));
    }

    #[test]
    fn an_area_without_a_date_is_kept_under_the_keys_it_always_was() {
        let (ports, _, storage) = test_ports();
        let plateau = CityStore::for_area(ports.storage, default_area());
        assert!(plateau.keep_network_from(&Network::default(), Some("ab12")) && plateau.keep_context(&around(), Some("ab12")));
        for key in ["cityloom-network:45.5261,-73.5978", "cityloom-checksum:45.5261,-73.5978", "cityloom-context:45.5261,-73.5978"] {
            assert!(storage.recall(key).is_some(), "{key}: {:?}", storage.keys());
        }
    }

    #[test]
    fn the_context_is_the_persons_cache_kept_for_every_project_and_never_synced() {
        use cityloom_util_ports_model::scoped::ScopedStorage;
        let place = Area::new("A", 1.0, 2.0);
        let network = Network::default();
        let inner = Rc::new(MemoryStorage::default());
        let in_project = |project: &str| CityStore::for_area(Rc::new(ScopedStorage::new(inner.clone(), project)), place.clone());
        let a = in_project("a");
        assert!(a.keep_network_from(&network, Some("ab12")));
        assert!(a.keep_context(&around(), Some("ab12")));
        let key = format!("cityloom-context:{}", place.key());
        assert!(inner.recall(&key).is_some(), "under the area's key, not the project's: {:?}", inner.keys());
        assert!(!inner.keys().iter().any(|k| k.starts_with("cityloom-context") && k.contains('@')), "{:?}", inner.keys());
        assert_eq!(in_project("b").context(), Some(around_rounded()), "read through another project");
        assert_eq!(CityStore::for_area(inner.clone(), place.clone()).context(), Some(around_rounded()), "and through the root storage");
        assert!(!inner.keys().iter().any(|k| k.starts_with("cityloom-sync")), "never marked for the sync: {:?}", inner.keys());

        // a page showing its project read-only still keeps it
        let inner = Rc::new(MemoryStorage::default());
        let shown = CityStore::for_area(Rc::new(ScopedStorage::new(inner.clone(), "a").only_to_read()), place.clone());
        assert!(shown.keep_network_from(&network, Some("ab12")));
        assert!(shown.keep_context(&around(), Some("ab12")));
        assert!(inner.recall(&key).is_some());
        assert_eq!(shown.context(), Some(around_rounded()));
        assert!(!inner.keys().iter().any(|k| k.starts_with("cityloom-sync")), "{:?}", inner.keys());
    }

    #[test]
    fn a_new_visit_opens_the_city_as_first_laid_out() {
        let (s, _) = store();
        let v = s.open().view(0);
        assert_eq!(v.edited, 0);
        assert!(v.places > 0);
    }

    /// Street `uid` of the sample city with 100 mm moved between its first two pieces (the class and total width
    /// are kept).
    fn narrowed(store: &CityStore, uid: u32) -> Street {
        let mut s = store.open().street_editor(uid, 0).unwrap().snapshot();
        s.segments[0].width_mm -= 100;
        s.segments[1].width_mm += 100;
        s
    }

    /// The edits document as kept.
    fn document(storage: &MemoryStorage) -> Edits {
        let Document::Current(e) = edits::parse(storage.recall(EDITS_KEY).as_deref()) else { panic!("no current document") };
        e
    }

    #[test]
    fn an_edit_is_kept_in_the_edits_document_under_its_key() {
        let (store, storage) = store();
        let edited = narrowed(&store, 1);
        assert!(store.write_street(1, edited.clone()));
        let e = document(&storage);
        assert_eq!(e.streets.len(), 1);
        assert!(e.streets.keys().next().unwrap().starts_with("w2000~"), "the key is built from the OSM ids");
        assert_eq!(store.open().street_editor(1, 0).unwrap().snapshot(), edited, "and it is what the store opens");
        assert_eq!(store.open().view(0).edited, 1);
    }

    #[test]
    fn a_street_written_back_keeps_its_pieces_sources() {
        use cityloom_streetsmodel::street::{PieceSource, RoadSide};
        let (store, storage) = store();
        let source = PieceSource {
            kind: 0,
            read_width_mm: 3_000,
            width_mm: 3_000,
            direction: None,
            variants: Vec::new(),
            side: RoadSide::Right,
            lanes: Vec::new(),
            ways: Vec::new(),
            tracks: Vec::new(),
        };
        let mut edited = narrowed(&store, 1);
        edited.pieces_sourced = true;
        for piece in &mut edited.segments {
            piece.source = Some(PieceSource { kind: piece.kind, ..source.clone() });
        }
        assert!(store.write_street(1, edited.clone()));
        assert!(storage.recall(EDITS_KEY).unwrap().contains(&format!("\"version\":{}", edits::SOURCE_VERSION)), "a sourced record is the source version");
        let back = store.open().street_editor(1, 0).unwrap().snapshot();
        assert!(back.pieces_sourced);
        assert_eq!(back.segments[0].source, edited.segments[0].source, "the edited piece's source is the imported one");
        assert_eq!(back, edited);
    }

    #[test]
    fn a_zoned_street_is_kept_and_comes_back_through_the_store_with_its_zones() {
        let (store, storage) = store();
        let mut e = store.open().street_editor(2, 0).unwrap();
        let length = e.frame().unwrap().length_mm;
        assert!(e.split_zone(Some(length / 2)).is_ok());
        let piece = e.snapshot().segments[0].clone();
        assert!(e.set_width(piece.uid, piece.width_mm + 100));
        let zoned = e.snapshot();
        assert_eq!(zoned.zones.len(), 2);
        assert!(store.write_street(2, zoned.clone()));
        assert!(
            storage.recall(EDITS_KEY).unwrap().contains(&format!("\"version\":{}", edits::IMPORT_STAMP_VERSION)),
            "a stamped document is the import stamp version"
        );
        assert_eq!(store.open().street_editor(2, 0).unwrap().snapshot(), zoned);
        assert_eq!(store.open().view(0).edited, 1);
    }

    #[test]
    fn a_junction_is_kept_in_the_edits_document_under_its_key() {
        let (store, storage) = store();
        let node = store.open().view(0).nodes.iter().find(|n| n.junction).unwrap().uid;
        let mut j = store.open().junction_editor(node, 0).unwrap();
        let arm = j.current().arms[0].uid;
        assert!(j.set_corner(arm, 7_000));
        assert!(store.write_junction(node, j.snapshot()));
        assert_eq!(document(&storage).junctions.len(), 1);
        assert_eq!(store.open().view(0).edited, 1);
    }

    #[test]
    fn writing_one_place_leaves_every_other_record_as_it_was() {
        let (store, storage) = store();
        assert!(store.write_street(1, narrowed(&store, 1)));
        let first = document(&storage).streets.clone();
        assert!(store.write_street(2, narrowed(&store, 2)));
        let after = document(&storage);
        assert_eq!(after.streets.len(), 2);
        for (key, record) in &first {
            assert_eq!(&after.streets[key], record, "the record of {key} was rewritten");
        }
    }

    #[test]
    fn a_record_that_matches_no_place_survives_a_write_of_another_place() {
        let (store, storage) = store();
        let mut stranger = Edits::new();
        let record = StreetRecord {
            ways: [77].into(),
            nodes: [1, 2].into(),
            leaving: [(1, 90)].into(),
            street: narrowed(&store, 3),
            scenarios: Default::default(),
            claims: None,
            import: None,
        };
        stranger.streets.insert("w77~n1~n2".into(), record.clone());
        storage.remember(EDITS_KEY, &stranger.to_json());
        assert!(store.write_street(1, narrowed(&store, 1)));
        assert_eq!(document(&storage).streets["w77~n1~n2"], record);
    }

    #[test]
    fn an_area_s_edit_does_not_remove_the_records_of_other_areas() {
        let (ports, _, storage) = test_ports();
        let area = CityStore::for_area(ports.storage.clone(), Area::new("Testville", 1.0, 2.0));
        fresh(&area, &tiny_network());
        let mut elsewhere = Edits::new();
        let record = StreetRecord {
            ways: [500].into(),
            nodes: [8, 9].into(),
            leaving: [(8, 90)].into(),
            scenarios: Default::default(),
            claims: None,
            import: None,
            street: CityStore::sample(ports.storage).open().street_editor(1, 0).unwrap().snapshot(),
        };
        elsewhere.streets.insert("w500~n8~n9".into(), record.clone());
        storage.remember(EDITS_KEY, &elsewhere.to_json());
        let street = area.open().view(0).edges[0].uid;
        let mut s = area.open().street_editor(street, 0).unwrap().snapshot();
        s.segments[0].width_mm -= 100;
        s.segments[1].width_mm += 100;
        assert!(area.write_street(street, s));
        let e = document(&storage);
        assert_eq!(e.streets.len(), 2);
        assert_eq!(e.streets["w500~n8~n9"], record);
    }

    /// The record a write keeps for the one street of `tiny_network`, kept from a tile whose checksum is `checksum`.
    fn written_over_a_network_kept_as(checksum: Option<&str>) -> serde_json::Value {
        let (ports, _, storage) = test_ports();
        let area = CityStore::for_area(ports.storage, Area::new("Testville", 1.0, 2.0));
        assert!(area.keep_network_from(&tiny_network(), checksum));
        let street = area.open().view(0).edges[0].uid;
        let mut s = area.open().street_editor(street, 0).unwrap().snapshot();
        s.segments[0].width_mm -= 100;
        s.segments[1].width_mm += 100;
        assert!(area.write_street(street, s));
        let doc: serde_json::Value = serde_json::from_str(&storage.recall(EDITS_KEY).unwrap()).unwrap();
        doc["streets"].as_object().unwrap().values().next().unwrap().clone()
    }

    #[test]
    fn a_record_written_over_a_network_kept_by_importer_10_is_stale() {
        let record = written_over_a_network_kept_as(Some("ab12+i10"));
        assert_eq!(record["import"], serde_json::json!(10), "stamped with the importer of the network it was made on");
        assert!(edits::is_stale(&record));
    }

    #[test]
    fn a_record_written_over_a_network_kept_by_importer_11_is_fresh() {
        let record = written_over_a_network_kept_as(Some("ab12+i11"));
        assert_eq!(record["import"], serde_json::json!(11));
        assert!(!edits::is_stale(&record));
    }

    #[test]
    fn a_record_written_over_a_network_whose_importer_is_unknown_is_unstamped() {
        for checksum in [None, Some("ab12")] {
            let record = written_over_a_network_kept_as(checksum);
            assert!(record.get("import").is_none(), "{checksum:?}: no version to stamp");
            assert!(edits::is_stale(&record));
        }
    }

    #[test]
    fn discarding_removes_every_stale_record_marks_each_deleted_and_keeps_the_stamped_ones() {
        let (store, storage) = store();
        let doc = serde_json::json!({
            "version": edits::IMPORT_STAMP_VERSION,
            "streets": {"w1~n1~n2": {"ways": [1]}, "w2~n2~n3": {"ways": [2], "import": edits::STALE_BEFORE_IMPORT}},
            "junctions": {"n7": {"nodes": [7], "import": 10}},
        });
        storage.remember(EDITS_KEY, &doc.to_string());
        assert_eq!(store.discard_stale(), 2);
        let after: serde_json::Value = serde_json::from_str(&storage.recall(EDITS_KEY).unwrap()).unwrap();
        assert_eq!(after["streets"], serde_json::json!({"w2~n2~n3": {"ways": [2], "import": edits::STALE_BEFORE_IMPORT}}));
        assert_eq!(after["junctions"], serde_json::json!({}));
        let sync = crate::sync::model::open(&*storage).unwrap();
        for name in ["street/w1~n1~n2", "junction/n7"] {
            let entry = &sync.records[name];
            assert!(entry.pending && entry.deleted, "{name} goes up as a removal");
        }
        assert!(!sync.records.contains_key("street/w2~n2~n3"), "the stamped record is not marked");
        assert_eq!(store.discard_stale(), 0, "nothing stale is left");
    }

    #[test]
    fn a_document_discarding_empties_is_kept_at_the_import_stamp_version() {
        for version in [edits::VERSION, edits::SCENARIO_VERSION, edits::IMPORT_STAMP_VERSION] {
            let (store, storage) = store();
            let doc = serde_json::json!({"version": version, "streets": {"w1~n1~n2": {"ways": [1]}}, "junctions": {"n7": {"nodes": [7], "import": 10}}});
            storage.remember(EDITS_KEY, &doc.to_string());
            assert_eq!(store.discard_stale(), 2);
            let after: serde_json::Value = serde_json::from_str(&storage.recall(EDITS_KEY).unwrap()).unwrap();
            assert_eq!(after["version"], edits::IMPORT_STAMP_VERSION, "read at {version}: an older build must leave it alone");
        }
    }

    #[test]
    fn discarding_leaves_a_newer_builds_document_alone() {
        let (store, storage) = store();
        let newer = format!(r#"{{"version":{},"streets":{{"w1~n1~n2":{{"ways":[1]}}}},"junctions":{{}}}}"#, edits::NEWEST + 1);
        storage.remember(EDITS_KEY, &newer);
        assert_eq!(store.discard_stale(), 0);
        assert_eq!(storage.recall(EDITS_KEY).as_deref(), Some(newer.as_str()));
        assert_eq!(storage.recall("cityloom-sync"), None, "nothing is marked");
    }

    #[test]
    fn discarding_writes_nothing_for_an_empty_or_a_damaged_document() {
        let (store, storage) = store();
        assert_eq!(store.discard_stale(), 0);
        assert_eq!(storage.recall(EDITS_KEY), None, "no document is made");
        storage.remember(EDITS_KEY, "{broken");
        assert_eq!(store.discard_stale(), 0);
        assert_eq!(storage.recall(EDITS_KEY).as_deref(), Some("{broken"));
        assert_eq!(storage.recall(DAMAGED_KEY), None, "not copied aside: the next edit does that");
        assert_eq!(storage.recall("cityloom-sync"), None);
    }

    #[test]
    fn a_damaged_document_is_backed_up_before_the_first_write_replaces_it() {
        let (store, storage) = store();
        storage.remember(EDITS_KEY, "{broken");
        assert!(store.write_street(1, narrowed(&store, 1)));
        assert_eq!(storage.recall(DAMAGED_KEY).as_deref(), Some("{broken"));
        assert_eq!(document(&storage).streets.len(), 1);
    }

    #[test]
    fn a_copy_of_a_damaged_document_already_kept_is_not_written_over() {
        let (store, storage) = store();
        storage.remember(DAMAGED_KEY, "{first damage");
        storage.remember(EDITS_KEY, "{second damage");
        assert!(store.write_street(1, narrowed(&store, 1)));
        assert_eq!(storage.recall(DAMAGED_KEY).as_deref(), Some("{first damage"));
        assert_eq!(document(&storage).streets.len(), 1);
    }

    #[test]
    fn a_record_this_build_cannot_read_survives_a_write_of_another_place_unchanged() {
        let (store, storage) = store();
        let newer = format!(r#"{{"version":{},"streets":{{"w9~n1~n2":{{"street":{{"class":"Hovercraft"}}}}}},"junctions":{{}}}}"#, edits::VERSION);
        storage.remember(EDITS_KEY, &newer);
        assert!(store.write_street(1, narrowed(&store, 1)));
        let kept: serde_json::Value = serde_json::from_str(&storage.recall(EDITS_KEY).unwrap()).unwrap();
        assert_eq!(kept["streets"]["w9~n1~n2"], serde_json::json!({"street": {"class": "Hovercraft"}}));
        assert_eq!(document(&storage).streets.len(), 1, "the one record this build reads is the new one");
    }

    #[test]
    fn a_damaged_document_that_cannot_be_backed_up_is_not_replaced() {
        let (store, storage) = store();
        storage.remember(EDITS_KEY, "{broken");
        storage.blocked(true);
        assert!(!store.write_street(1, narrowed(&store, 1)));
        storage.blocked(false);
        assert_eq!(storage.recall(EDITS_KEY).as_deref(), Some("{broken"));
    }

    #[test]
    fn a_document_from_a_newer_version_is_left_alone_and_the_write_says_it_was_not_kept() {
        let (store, storage) = store();
        let newer = format!(r#"{{"version":{},"streets":{{}},"junctions":{{}},"future":true}}"#, edits::NEWEST + 1);
        storage.remember(EDITS_KEY, &newer);
        assert!(!store.write_street(1, narrowed(&store, 1)));
        assert_eq!(storage.recall(EDITS_KEY).as_deref(), Some(newer.as_str()));
        assert_eq!(storage.recall(DAMAGED_KEY), None, "a newer document is not a damaged one");
        assert_eq!(store.open().view(0).edited, 0, "and it is not read");
    }

    #[test]
    fn a_document_two_versions_back_is_not_read_and_is_copied_aside_before_the_first_write_replaces_it() {
        let (store, storage) = store();
        assert!(store.write_street(1, narrowed(&store, 1)));
        let current = storage.recall(EDITS_KEY).unwrap();
        let previous = current.replacen(&format!("\"version\":{}", edits::IMPORT_STAMP_VERSION), "\"version\":3", 1);
        assert_ne!(previous, current);
        storage.remember(EDITS_KEY, &previous);
        assert_eq!(store.open().view(0).edited, 0, "an earlier version's document is not read");
        assert!(store.write_street(2, narrowed(&store, 2)));
        assert_eq!(storage.recall(DAMAGED_KEY).as_deref(), Some(previous.as_str()));
        assert_eq!(document(&storage).streets.len(), 1, "the document was replaced by one of this version");
    }

    #[test]
    fn a_street_made_pedestrian_comes_back_pedestrian_with_the_class_it_had_after_the_page_is_opened_again() {
        let (store, _) = store();
        let before = store.open().street_editor(1, 0).unwrap().snapshot();
        let s = pedestrianised(&before);
        assert_eq!((s.class, s.class_before), (StreetClass::Pedestrian, Some(before.class)));
        assert!(store.write_street(1, s.clone()), "a street of another class than today's is kept");
        let again = store.open().street_editor(1, 0).unwrap();
        assert_eq!(again.snapshot(), s);
        assert_eq!(again.view().class, StreetClass::Pedestrian);
    }

    #[test]
    fn a_place_with_no_key_is_not_written() {
        let (ports, _, storage) = test_ports();
        let store = CityStore::sample_without_osm_ids(ports.storage);
        let s = narrowed(&store, 1);
        assert!(!store.write_street(1, s));
        assert!(storage.recall(EDITS_KEY).is_none_or(|_| document(&storage).streets.is_empty()));
    }

    #[test]
    fn a_change_that_is_not_taken_is_not_kept() {
        let (store, storage) = store();
        let mut wrong = narrowed(&store, 1);
        wrong.row_mm += 100; // the street no longer has the room it had
        assert!(!store.write_street(1, wrong));
        assert!(!store.write_street(999, narrowed(&store, 1)), "no such street");
        assert_eq!(storage.recall(EDITS_KEY), None, "nothing is written for a change that is not taken");
    }

    #[test]
    fn an_edit_saved_against_a_street_of_another_width_is_kept_in_the_document_and_does_not_apply() {
        // The importer's output changes a street's width (a curb that was a 600 mm median is a 150 mm buffer, or joins
        // its lane): the edit saved against the old width stays in the document as an orphan, and the street is as made.
        let (store, storage) = store();
        let as_made = store.open().street_editor(1, 0).unwrap().snapshot();
        assert!(store.write_street(1, narrowed(&store, 1)));
        let mut kept = document(&storage);
        let key = kept.streets.keys().next().unwrap().clone();
        kept.streets.get_mut(&key).unwrap().street.row_mm += 450;
        storage.remember(EDITS_KEY, &kept.to_json());
        assert_eq!(store.open().view(0).edited, 0, "the edit does not apply");
        assert_eq!(store.open().street_editor(1, 0).unwrap().snapshot(), as_made, "the street is as made");
        assert_eq!(document(&storage).streets.get(&key), kept.streets.get(&key), "and the record is kept as it was");
        // another place's write leaves it where it is
        assert!(store.write_street(2, narrowed(&store, 2)));
        assert_eq!(document(&storage).streets.get(&key), kept.streets.get(&key));
        assert_eq!(document(&storage).streets.len(), 2);
    }

    #[test]
    fn a_blocked_storage_says_the_change_was_not_kept() {
        let (store, storage) = store();
        let edited = narrowed(&store, 1);
        storage.blocked(true);
        assert!(!store.write_street(1, edited));
    }

    #[test]
    fn another_tabs_change_to_a_different_place_is_not_written_over() {
        let (ports, _, storage) = test_ports();
        let (tab_a, tab_b) = (CityStore::sample(ports.storage.clone()), CityStore::sample(ports.storage));
        // both tabs opened the city before either wrote
        let (a, b) = (narrowed(&tab_a, 1), narrowed(&tab_b, 2));
        assert!(tab_a.write_street(1, a));
        assert!(tab_b.write_street(2, b));
        assert_eq!(document(&storage).streets.len(), 2);
        assert_eq!(tab_a.open().view(0).edited, 2);
    }

    fn tiny_network() -> Network {
        use cityloom_streetsmodel::{
            Control, Direction, Edge, Junction, Lane, LaneKind, NodeId, NodeRef, Point, Provenance, Road, RoadId, RoadType, WayRef, Zone,
        };
        let node = |id: u32, x_m, junction| Junction {
            id: NodeId(id),
            provenance: Provenance::of_nodes([NodeRef::new(id as i64)]),
            position: Point::new(x_m, 0.0),
            junction,
            control: Control::None,
        };
        let lane =
            |kind, way| Lane { tracks: Vec::new(), ways: Vec::new(), kind, direction: way, width_m: 3.0, buffer_type: None, windows: vec![], shape: vec![] };
        Network {
            ways: Vec::new(),
            left_hand: false,
            corridors: vec![],
            junctions: vec![node(1, 0.0, false), node(2, 100.0, false)],
            roads: vec![Road {
                edge: Edge { id: RoadId(1), from: NodeId(1), to: NodeId(2) },
                provenance: Provenance::of_ways([WayRef::new(7)]),
                against: Vec::new(),
                name: "Only Street".into(),
                road_type: RoadType::Local,
                zones: vec![Zone::whole(vec![lane(LaneKind::Driving, Direction::Forward), lane(LaneKind::Driving, Direction::Backward)])],
                points: vec![Point::new(0.0, 0.0), Point::new(100.0, 0.0)],
            }],
        }
    }

    /// `tiny_network` with a sidewalk and a 0.1 m curb on each side. `legacy` makes the curb as importer version 4 did:
    /// a lane of its own that the catalogue makes a 600 mm median.
    fn curbed_network(legacy: bool) -> Network {
        use cityloom_streetsmodel::{BufferType, Direction, Lane, LaneKind};
        let mut network = tiny_network();
        let curb = Lane {
            tracks: Vec::new(),
            ways: Vec::new(),
            kind: if legacy { LaneKind::Other } else { LaneKind::Buffer },
            direction: Direction::Forward,
            width_m: 0.1,
            buffer_type: (!legacy).then_some(BufferType::Curb),
            windows: vec![],
            shape: vec![],
        };
        let walk = Lane {
            tracks: Vec::new(),
            ways: Vec::new(),
            kind: LaneKind::Sidewalk,
            direction: Direction::Forward,
            width_m: 2.0,
            buffer_type: None,
            windows: vec![],
            shape: vec![],
        };
        let road = network.roads[0].base_lanes().to_vec();
        *network.roads[0].base_lanes_mut() = [vec![walk.clone(), curb.clone()], road, vec![curb, walk]].concat();
        network
    }

    /// A store whose street was edited and kept as importer version 4 made it, then made again as it is now.
    fn edited_before_and_imported_again() -> (CityStore, Rc<MemoryStorage>, u32, Street) {
        let (ports, _, storage) = test_ports();
        let area = CityStore::for_area(ports.storage, Area::new("Testville", 1.0, 2.0));
        assert!(fresh(&area, &curbed_network(true)));
        let street = area.open().view(0).edges[0].uid;
        let mut saved = area.open().street_editor(street, 0).unwrap().snapshot();
        assert_eq!(saved.row_mm, 11_200, "the curbs were two 600 mm medians");
        saved.segments[0].width_mm -= 100;
        saved.segments[2].width_mm += 100;
        assert!(area.write_street(street, saved.clone()));
        assert!(fresh(&area, &curbed_network(false)));
        (area, storage, street, saved)
    }

    /// `tiny_network` with a bike lane beside the road: one-way, 1.5 m, as a track mapped as ways of its own was
    /// read before those ways were fetched, or two-way, 3 m, as it is read now.
    fn network_with_bike_lane(two_way: bool) -> Network {
        use cityloom_streetsmodel::{Direction, Lane, LaneKind};
        let mut network = tiny_network();
        let bike = Lane {
            tracks: Vec::new(),
            ways: Vec::new(),
            kind: LaneKind::Bike,
            direction: if two_way { Direction::Both } else { Direction::Forward },
            width_m: if two_way { 3.0 } else { 1.5 },
            buffer_type: None,
            windows: vec![],
            shape: vec![],
        };
        network.roads[0].base_lanes_mut().insert(0, bike);
        network
    }

    /// A street edited and kept with a one-way bike lane, then made again with the two-way lane it has now.
    fn edited_with_a_one_way_bike_lane_and_imported_again() -> (CityStore, Rc<MemoryStorage>, u32, Street) {
        let (ports, _, storage) = test_ports();
        let area = CityStore::for_area(ports.storage, Area::new("Testville", 1.0, 2.0));
        assert!(fresh(&area, &network_with_bike_lane(false)));
        let street = area.open().view(0).edges[0].uid;
        let mut saved = area.open().street_editor(street, 0).unwrap().snapshot();
        let was = saved.row_mm;
        saved.segments[1].width_mm -= 100;
        saved.segments[2].width_mm += 100;
        assert_eq!(saved.row_mm, was);
        assert!(area.write_street(street, saved.clone()));
        assert!(fresh(&area, &network_with_bike_lane(true)));
        (area, storage, street, saved)
    }

    /// `tiny_network` with a 1.5 m bike lane on each side, whose OSM way gives their buffers these widths, laid out as
    /// importer version 15 did (`before`: a lane for nobody, of any width) or as it is now: a painted buffer, or
    /// nothing where the width is 0.
    fn network_with_buffers(left_m: f64, right_m: f64, before: bool) -> Network {
        use cityloom_streetsmodel::{BufferType, Direction, Lane, LaneKind, SourceWay};
        let mut network = tiny_network();
        let lane = |kind, width_m, buffer_type| Lane {
            tracks: Vec::new(),
            ways: vec![0],
            kind,
            direction: Direction::Forward,
            width_m,
            buffer_type,
            windows: vec![],
            shape: vec![],
        };
        let buffer = |width_m: f64| match before {
            true => vec![lane(LaneKind::Other, width_m, None)],
            false if width_m > 0.0 => vec![lane(LaneKind::Buffer, width_m, Some(BufferType::Stripes))],
            false => vec![],
        };
        let bike = || vec![lane(LaneKind::Bike, 1.5, None)];
        let road = network.roads[0].base_lanes().to_vec();
        *network.roads[0].base_lanes_mut() = [bike(), buffer(left_m), road, buffer(right_m), bike()].concat();
        let tags = [("cycleway:left:buffer", left_m), ("cycleway:right:buffer", right_m)].map(|(k, v)| (k.to_string(), v.to_string()));
        network.ways = vec![SourceWay { id: 7, version: None, tags: tags.into() }];
        network
    }

    /// A street edited and kept as importer version 15 made its buffers, then made again as it is now: what the store
    /// finds of it, the street kept, and the width it would have now.
    fn edited_beside_buffers_and_imported_again(left_m: f64, right_m: f64) -> (CityStore, u32, Street, i32) {
        let (ports, _, _) = test_ports();
        let area = CityStore::for_area(ports.storage, Area::new("Testville", 1.0, 2.0));
        assert!(fresh(&area, &network_with_buffers(left_m, right_m, true)));
        let street = area.open().view(0).edges[0].uid;
        let mut saved = area.open().street_editor(street, 0).unwrap().snapshot();
        saved.segments[0].width_mm -= 100;
        saved.segments[2].width_mm += 100;
        assert!(area.write_street(street, saved.clone()));
        let now = network_with_buffers(left_m, right_m, false);
        let row_mm = City::from_network(&now, "Testville").street_editor(street, 0).unwrap().snapshot().row_mm;
        assert!(fresh(&area, &now));
        (area, street, saved, row_mm)
    }

    #[test]
    fn an_edit_saved_while_a_buffer_was_a_median_still_finds_its_street() {
        for (left_m, right_m, wider_mm) in [(0.0, 0.0, 1200), (0.5, 0.5, 200), (0.5, 0.0, 700), (0.0, 1.5, 600), (0.05, 0.0, 1050)] {
            let (area, street, saved, row_mm) = edited_beside_buffers_and_imported_again(left_m, right_m);
            assert_eq!(saved.row_mm - row_mm, wider_mm, "{left_m} and {right_m}");
            let city = area.open();
            assert_eq!(city.view(0).edited, 1, "{left_m} and {right_m}");
            assert_eq!(city.street_editor(street, 0).unwrap().snapshot(), saved, "as it was saved");
        }
    }

    /// `street` with the curb every imported bike lane had before the curb was read.
    fn with_the_old_curbs(mut street: Street) -> Street {
        let bike = cityloom_util_text_model::catalogue::kind_index("bike").unwrap();
        let own = street.zones.iter_mut().filter_map(|z| z.segments.as_mut()).flatten();
        street.segments.iter_mut().chain(own).filter(|s| s.kind == bike).for_each(|s| s.curb = Some(cityloom_util_text_model::catalogue::DEFAULT_CURB));
        street
    }

    /// A store of a street with a painted bike lane on each side, and the street's uid.
    fn beside_painted_bike_lanes() -> (Rc<dyn Storage>, CityStore, u32) {
        let (ports, _, _) = test_ports();
        let area = CityStore::for_area(ports.storage.clone(), Area::new("Testville", 1.0, 2.0));
        assert!(fresh(&area, &network_with_buffers(0.0, 0.0, false)));
        let street = area.open().view(0).edges[0].uid;
        (ports.storage, area, street)
    }

    /// Makes the document kept one of a build that gave every imported bike lane a curb: it knew no `curb_chosen`.
    fn as_an_older_build_wrote(storage: &Rc<dyn Storage>) {
        let text = storage.recall(EDITS_KEY).expect("a document").replace(r#","curb_chosen":true"#, "");
        assert!(!text.contains("curb_chosen"), "{text}");
        storage.remember(EDITS_KEY, &text);
    }

    #[test]
    fn an_edit_saved_with_the_old_curb_on_a_painted_lane_is_found_and_shown_as_saved() {
        let (storage, area, street) = beside_painted_bike_lanes();
        let mut saved = with_the_old_curbs(area.open().street_editor(street, 0).unwrap().snapshot());
        saved.segments[0].width_mm -= 100;
        saved.segments[1].width_mm += 100;
        assert!(area.write_street(street, saved.clone()));
        as_an_older_build_wrote(&storage);
        let mut editor = area.open().street_editor(street, 0).unwrap();
        assert_eq!(editor.snapshot(), saved);
        assert!(editor.view().changed);
        assert!(editor.reset());
        assert!(
            editor.snapshot().segments.iter().all(|s| cityloom_util_text_model::catalogue::KINDS[s.kind].id != "bike" || s.curb.is_none()),
            "Start over gives the street as it is mapped"
        );
    }

    #[test]
    fn a_street_only_looked_at_before_the_curb_was_read_is_not_an_edit() {
        // selecting a piece keeps the street as it stands, and so does creating a scenario
        for scenario in [false, true] {
            let (storage, area, street) = beside_painted_bike_lanes();
            let today = area.open().street_editor(street, 0).unwrap().snapshot();
            let old = with_the_old_curbs(today.clone());
            assert_ne!(old, today);
            assert!(area.write_street(street, old.clone()));
            let id = scenario.then(|| area.change_street_scenarios(street, |s, _| s.create("Wider", old)).unwrap());
            as_an_older_build_wrote(&storage);
            let city = area.open();
            assert_eq!(city.view(0).edited, 0, "scenario: {scenario}");
            for shown in [None, id] {
                let editor = city.street_editor_in(street, 0, shown).unwrap();
                assert_eq!(editor.snapshot(), today, "scenario: {scenario}");
                assert!(!editor.view().changed);
            }
        }
    }

    #[test]
    fn a_street_only_looked_at_whose_zones_only_the_curb_tells_apart_is_not_an_edit() {
        use cityloom_streetsmodel::{Coordinate, Zone};
        // posts beside the bike lanes of the first half only, so that the curb alone tells the halves apart
        let (ports, _, _) = test_ports();
        let area = CityStore::for_area(ports.storage.clone(), Area::new("Testville", 1.0, 2.0));
        let mut now = network_with_buffers(0.0, 0.0, false);
        let road = &mut now.roads[0];
        let mut painted = road.base_lanes().to_vec();
        painted.iter_mut().for_each(|l| l.ways = vec![1]);
        let half = road.length_m() / 2.0;
        road.provenance.refs.push(cityloom_streetsmodel::OsmRef::Way(cityloom_streetsmodel::WayRef::new(8)));
        road.zones.push(Zone { from: Coordinate::new(half), lanes: painted, ..road.zones[0].clone() });
        now.ways[0].tags = [("cycleway:both:separation".to_string(), "flex_post".to_string())].into();
        assert!(fresh(&area, &now));
        let street = area.open().view(0).edges[0].uid;
        let today = area.open().street_editor(street, 0).unwrap().snapshot();
        assert_eq!(today.zones.iter().map(|z| z.segments.is_some()).collect::<Vec<_>>(), [false, true], "a zone with posts and one with paint");
        let old = with_the_old_curbs(today.clone()).settled();
        assert!(old.zones.iter().all(|z| z.segments.is_none()), "alike, when every bike lane had a curb");
        assert!(area.write_street(street, old));
        as_an_older_build_wrote(&ports.storage);
        assert_eq!(area.open().view(0).edited, 0);
        assert_eq!(area.open().street_editor(street, 0).unwrap().snapshot(), today);
    }

    #[test]
    fn a_curb_alone_given_to_a_painted_lane_is_an_edit_and_is_kept() {
        let (storage, area, street) = beside_painted_bike_lanes();
        let today = area.open().street_editor(street, 0).unwrap().snapshot();
        let protected = with_the_old_curbs(today.clone());
        assert!(area.write_street(street, protected.clone()));
        // a scenario made of the baseline, and one that was as imported when it was given the curb
        let copied = area.change_street_scenarios(street, |s, base| s.create("Copied", base.clone())).unwrap();
        let given = area.change_street_scenarios(street, |s, _| s.create("Given", today.clone())).unwrap();
        assert!(area.write_street_scenario(street, given, protected.clone()).is_ok());
        let city = area.open();
        assert_eq!(city.view(0).edited, 1);
        for shown in [None, Some(copied), Some(given)] {
            let editor = city.street_editor_in(street, 0, shown).unwrap();
            assert_eq!(editor.snapshot(), protected);
            assert!(editor.view().changed);
        }
        // written again as it was imported, nothing of it is left
        assert!(area.write_street(street, today));
        assert_eq!(area.open().view(0).edited, 0);
        assert!(storage.recall(EDITS_KEY).is_some());
    }

    #[test]
    fn starting_over_gives_the_street_without_the_strip_its_buffer_was() {
        let (area, street, _, row_mm) = edited_beside_buffers_and_imported_again(0.0, 0.0);
        let mut editor = area.open().street_editor(street, 0).unwrap();
        assert!(editor.reset());
        assert_eq!(editor.snapshot().row_mm, row_mm);
        assert!(area.write_street(street, editor.snapshot()));
        assert_eq!(area.open().street_editor(street, 0).unwrap().snapshot().row_mm, row_mm);
    }

    #[test]
    fn a_street_whose_way_says_nothing_of_a_buffer_takes_no_width_it_never_had() {
        let (ports, _, _) = test_ports();
        let area = CityStore::for_area(ports.storage, Area::new("Testville", 1.0, 2.0));
        assert!(fresh(&area, &network_with_buffers(0.0, 0.0, true)));
        let street = area.open().view(0).edges[0].uid;
        let mut saved = area.open().street_editor(street, 0).unwrap().snapshot();
        saved.next_uid += 1;
        assert!(area.write_street(street, saved));
        let mut now = network_with_buffers(0.0, 0.0, false);
        now.ways[0].tags.clear();
        assert!(fresh(&area, &now));
        assert_eq!(area.open().view(0).edited, 0);
    }

    #[test]
    fn an_edit_saved_with_the_bike_lane_one_way_applies_to_the_street_when_the_lane_is_two_way_as_it_was_saved() {
        let (area, _, street, saved) = edited_with_a_one_way_bike_lane_and_imported_again();
        let city = area.open();
        assert_eq!(city.view(0).edited, 1, "the record matches by the width the street had");
        let editor = city.street_editor(street, 0).unwrap();
        assert_eq!(editor.snapshot(), saved);
        let v = editor.view();
        assert!(v.checks.iter().find(|c| c.id == "fits").unwrap().ok);
        assert_eq!(v.total_mm, v.row_mm);
    }

    #[test]
    fn a_street_taken_by_its_one_way_width_keeps_it_on_every_write_and_start_over_gives_the_two_way_one() {
        let (area, storage, street, saved) = edited_with_a_one_way_bike_lane_and_imported_again();
        let mut again = area.open().street_editor(street, 0).unwrap().snapshot();
        again.segments[1].width_mm += 50;
        again.segments[2].width_mm -= 50;
        assert!(area.write_street(street, again.clone()));
        assert_eq!(document(&storage).streets.values().next().unwrap().street.row_mm, saved.row_mm);
        assert!(fresh(&area, &network_with_bike_lane(true)));
        assert_eq!(area.open().view(0).edited, 1, "found by that width at every import");
        let mut editor = area.open().street_editor(street, 0).unwrap();
        assert!(editor.reset());
        let restarted = editor.snapshot();
        assert_eq!(restarted.row_mm, saved.row_mm + 1500, "the street as imported now");
        assert!(area.write_street(street, restarted.clone()));
        assert_eq!(area.open().street_editor(street, 0).unwrap().snapshot(), restarted);
    }

    #[test]
    fn a_street_edited_under_importer_version_4_with_a_one_way_lane_is_found_by_both_changes_together() {
        let (ports, _, _storage) = test_ports();
        let area = CityStore::for_area(ports.storage, Area::new("Testville", 1.0, 2.0));
        let curbed_one_way = |legacy: bool, two_way: bool| {
            let mut n = curbed_network(legacy);
            n.roads[0].base_lanes_mut().insert(0, network_with_bike_lane(two_way).roads[0].base_lanes()[0].clone());
            n
        };
        assert!(fresh(&area, &curbed_one_way(true, false)));
        let street = area.open().view(0).edges[0].uid;
        let saved = area.open().street_editor(street, 0).unwrap().snapshot();
        assert!(area.write_street(street, saved.clone()));
        assert!(fresh(&area, &curbed_one_way(false, true)));
        assert_eq!(area.open().view(0).edited, 1);
        assert_eq!(area.open().street_editor(street, 0).unwrap().snapshot(), saved);
    }

    #[test]
    fn an_edit_saved_before_the_curbs_joined_their_pieces_applies_to_the_same_street_again_as_it_was_saved() {
        let (area, _, street, saved) = edited_before_and_imported_again();
        let city = area.open();
        assert_eq!(city.view(0).edited, 1, "the record matches by the width the street had");
        let editor = city.street_editor(street, 0).unwrap();
        assert_eq!(editor.snapshot(), saved, "its pieces, the medians too, are shown as saved");
        assert_eq!(editor.view().segments.iter().filter(|s| s.kind == cityloom_util_text_model::catalogue::kind_index("median").unwrap()).count(), 2);
    }

    #[test]
    fn a_record_that_matches_neither_the_width_the_street_has_nor_the_one_it_had_stays_an_orphan() {
        let (area, storage, _, _) = edited_before_and_imported_again();
        let mut kept = document(&storage);
        let key = kept.streets.keys().next().unwrap().clone();
        kept.streets.get_mut(&key).unwrap().street.row_mm += 50;
        storage.remember(EDITS_KEY, &kept.to_json());
        assert_eq!(area.open().view(0).edited, 0);
        assert_eq!(document(&storage).streets.get(&key), kept.streets.get(&key), "and it is kept as it was");
    }

    #[test]
    fn a_street_whose_width_did_not_change_takes_its_edit_by_that_width_as_before() {
        let (ports, _, _) = test_ports();
        let area = CityStore::for_area(ports.storage, Area::new("Testville", 1.0, 2.0));
        assert!(fresh(&area, &tiny_network()));
        let (street, edited) = shifted_street(&area, 100);
        assert!(area.write_street(street, edited.clone()));
        assert!(fresh(&area, &tiny_network()));
        assert_eq!(area.open().street_editor(street, 0).unwrap().snapshot(), edited);
        // a width that is neither is no match
        let mut wrong = edited;
        wrong.row_mm += 1;
        assert!(!area.write_street(street, wrong));
    }

    #[test]
    fn a_street_taken_by_the_width_it_had_keeps_it_so_its_pieces_and_its_width_agree_and_no_check_fails() {
        let (area, _, street, _) = edited_before_and_imported_again();
        let v = area.open().street_editor(street, 0).unwrap().view();
        assert_eq!(v.row_mm, 11_200);
        assert!(v.checks.iter().find(|c| c.id == "fits").unwrap().ok, "the street is as wide as its pieces");
        assert_eq!(v.total_mm, v.row_mm);
    }

    #[test]
    fn after_a_write_the_record_still_carries_the_width_it_had_and_matches_the_next_load() {
        let (area, storage, street, saved) = edited_before_and_imported_again();
        let mut again = area.open().street_editor(street, 0).unwrap().snapshot();
        again.segments[0].width_mm += 50;
        again.segments[2].width_mm -= 50;
        assert!(area.write_street(street, again.clone()), "a street saved at the width it had is taken");
        let record = document(&storage).streets.values().next().unwrap().street.clone();
        assert_eq!(record.row_mm, 11_200, "the width it had");
        assert_eq!(record.segments, again.segments, "its pieces as the user left them");
        assert_ne!(record.segments, saved.segments);
        assert!(fresh(&area, &curbed_network(false)), "imported again");
        let city = area.open();
        assert_eq!(city.view(0).edited, 1, "it is found by the legacy width at every import");
        let editor = city.street_editor(street, 0).unwrap();
        assert_eq!(editor.snapshot().segments, again.segments);
        assert!(editor.view().checks.iter().find(|c| c.id == "fits").unwrap().ok);
    }

    #[test]
    fn start_over_on_a_street_taken_by_the_width_it_had_gives_the_current_import_and_its_width() {
        let (area, storage, street, _) = edited_before_and_imported_again();
        let mut editor = area.open().street_editor(street, 0).unwrap();
        assert!(editor.reset());
        let restarted = editor.snapshot();
        assert_eq!(restarted.row_mm, 10_200, "the street as imported now");
        assert!(area.write_street(street, restarted.clone()));
        let record = document(&storage).streets.values().next().unwrap().street.clone();
        assert_eq!(record.row_mm, 10_200);
        assert_eq!(area.open().street_editor(street, 0).unwrap().snapshot(), restarted);
    }

    #[test]
    fn an_area_without_its_network_is_an_empty_city_until_the_network_is_kept() {
        let (ports, ..) = test_ports();
        let s = CityStore::for_area(ports.storage, Area::new("Testville", 1.0, 2.0));
        assert!(!s.has_network());
        let v = s.open().view(0);
        assert_eq!((v.name.as_str(), v.places), ("Testville", 0));
        assert!(fresh(&s, &tiny_network()));
        assert!(s.has_network());
        let v = s.open().view(0);
        assert_eq!((v.name.as_str(), v.edges.len()), ("Testville", 1));
        assert_eq!(
            cityloom_util_text_model::said::say_now(
                &cityloom_util_text_model::word_testing::i18n_for(cityloom_util_text_model::i18n::Locale::En),
                cityloom_util_text_model::units::Units::Metres,
                &v.edges[0].called
            ),
            "Only Street"
        );
    }

    #[test]
    fn what_is_edited_in_an_area_is_found_again_there_and_is_not_taken_by_another_city() {
        let (ports, _, storage) = test_ports();
        let area = CityStore::for_area(ports.storage.clone(), Area::new("Testville", 1.0, 2.0));
        fresh(&area, &tiny_network());
        let street = area.open().view(0).edges[0].uid;
        let mut s = area.open().street_editor(street, 0).unwrap().snapshot();
        s.segments[0].width_mm -= 100;
        s.segments[1].width_mm += 100;
        assert!(area.write_street(street, s));
        assert_eq!(area.open().view(0).edited, 1);
        assert_eq!(document(&storage).streets.keys().collect::<Vec<_>>(), ["w7~n1~n2"]);
        assert_eq!(CityStore::sample(ports.storage.clone()).open().view(0).edited, 0, "the record matches no place of another city");
        let other = CityStore::for_area(ports.storage, Area::new("Elsewhere", 5.0, 6.0));
        assert!(!other.has_network());
    }

    #[test]
    fn a_street_that_leaves_the_area_is_kept_though_its_far_end_is_no_osm_node() {
        let (ports, _, storage) = test_ports();
        let area = CityStore::for_area(ports.storage, Area::new("Testville", 1.0, 2.0));
        let mut network = tiny_network();
        network.junctions[1].provenance.clear(); // where the road is cut at the area's box
        fresh(&area, &network);
        let street = area.open().view(0).edges[0].uid;
        let mut s = area.open().street_editor(street, 0).unwrap().snapshot();
        s.segments[0].width_mm -= 100;
        s.segments[1].width_mm += 100;
        assert!(area.write_street(street, s));
        assert_eq!(document(&storage).streets.keys().collect::<Vec<_>>(), ["w7~n1~x~e"], "the street leaves its one real end eastward");
        assert_eq!(area.open().view(0).edited, 1);
    }

    /// The first street of `store` with `mm` moved from its first piece to its second.
    fn shifted_street(store: &CityStore, mm: i32) -> (u32, Street) {
        let street = store.open().view(0).edges[0].uid;
        let mut s = store.open().street_editor(street, 0).unwrap().snapshot();
        s.segments[0].width_mm -= mm;
        s.segments[1].width_mm += mm;
        (street, s)
    }

    #[test]
    fn a_street_that_took_an_edit_kept_under_another_key_replaces_it_when_written_so_the_older_edit_does_not_come_back() {
        let (ports, _, storage) = test_ports();
        // area A cuts the road at its box; area B holds the whole road
        let a = CityStore::for_area(ports.storage.clone(), Area::new("A", 1.0, 2.0));
        let mut cut = tiny_network();
        cut.junctions[1].provenance.clear();
        fresh(&a, &cut);
        let b = CityStore::for_area(ports.storage, Area::new("B", 1.0, 3.0));
        fresh(&b, &tiny_network());
        let (street, first) = shifted_street(&a, 100);
        assert!(a.write_street(street, first.clone()));
        assert_eq!(b.open().street_editor(street, 0).unwrap().snapshot(), first, "B's street takes A's edit by the ways and nodes they share");
        let (street, second) = shifted_street(&b, 300);
        assert!(b.write_street(street, second.clone()));
        assert_eq!(document(&storage).streets.keys().collect::<Vec<_>>(), ["w7~n1~n2"], "the record it took is replaced, not left beside it");
        assert_eq!(a.open().street_editor(street, 0).unwrap().snapshot(), second, "and A shows the later edit");
    }

    #[test]
    fn a_junction_that_took_an_edit_kept_under_another_key_replaces_it_when_written() {
        let (ports, _, storage) = test_ports();
        let store = CityStore::sample(ports.storage);
        let node = store.open().view(0).nodes.iter().find(|n| n.junction).unwrap().uid;
        let mut j = store.open().junction_editor(node, 0).unwrap();
        assert!(j.set_corner(j.current().arms[0].uid, 7_000));
        assert!(store.write_junction(node, j.snapshot()));
        // the same junction kept under a key of an older smallest node: it is found by the nodes it shares
        let mut e = document(&storage);
        let (key, record) = e.junctions.pop_first().unwrap();
        e.junctions.insert("n1".into(), record);
        storage.remember(EDITS_KEY, &e.to_json());
        let mut j = store.open().junction_editor(node, 0).unwrap();
        assert_eq!(j.current().arms[0].corner_mm, 7_000, "taken by overlap");
        assert!(j.set_corner(j.current().arms[0].uid, 6_000));
        assert!(store.write_junction(node, j.snapshot()));
        assert_eq!(document(&storage).junctions.keys().collect::<Vec<_>>(), [&key]);
    }

    #[test]
    fn a_street_whose_key_another_street_shares_is_not_written_and_the_write_says_so() {
        let (ports, _, storage) = test_ports();
        let area = CityStore::for_area(ports.storage, Area::new("Testville", 1.0, 2.0));
        let mut network = tiny_network();
        // a second road of the same way between the same two nodes, along the same line: nothing tells them apart
        let mut twin = network.roads[0].clone();
        twin.edge.id = cityloom_streetsmodel::RoadId(2);
        network.roads.push(twin);
        fresh(&area, &network);
        let street = area.open().view(0).edges[0].uid;
        let mut s = area.open().street_editor(street, 0).unwrap().snapshot();
        s.segments[0].width_mm -= 100;
        s.segments[1].width_mm += 100;
        assert!(!area.write_street(street, s), "an edit that could not come back is refused");
        assert_eq!(storage.recall(EDITS_KEY), None, "nothing is written");
    }

    #[test]
    fn the_area_given_for_the_project_wins_over_the_kept_one_and_none_kept_is_the_default() {
        let (_, _, storage) = test_ports();
        assert!(CityStore::choose(&*storage, &Area::new("Elsewhere", 45.4, -73.7)));
        let area = Area::new("Testville", 1.0, 2.0);
        assert_eq!(CityStore::current_area(&*storage, Some(area.clone())), area);
        let (_, _, empty) = test_ports();
        assert_eq!(CityStore::current_area(&*empty, None), default_area());
    }

    #[test]
    fn a_damaged_network_is_not_used() {
        let (ports, _, storage) = test_ports();
        let s = CityStore::for_area(ports.storage, Area::new("Testville", 1.0, 2.0));
        storage.remember("cityloom-network:1.0000,2.0000", "{not json");
        assert!(!s.has_network());
        let v = s.open().view(0);
        assert_eq!((v.name.as_str(), v.places), ("Testville", 0));
    }

    #[test]
    fn the_chosen_region_is_read_from_storage_with_the_first_as_the_default() {
        let (s, st) = store();
        assert_eq!(s.region(), 0);
        st.remember(REGION_KEY, "united-kingdom");
        assert_eq!(s.region(), 3);
        st.remember(REGION_KEY, "nowhere");
        assert_eq!(s.region(), 0);
    }

    use crate::sync::model::{self as sync, Entry};

    fn marked(storage: &MemoryStorage, name: &str) -> Option<Entry> {
        sync::open(storage).unwrap().records.get(name).cloned()
    }

    #[test]
    fn a_written_street_waits_to_be_sent_edited_at_the_time_of_the_write_and_again_at_the_next() {
        let (store, storage) = store();
        storage.set_now(1_800_000_000_000);
        assert!(store.write_street(1, narrowed(&store, 1)));
        let name = format!("street/{}", document(&storage).streets.keys().next().unwrap());
        assert_eq!(
            marked(&storage, &name),
            Some(Entry { edited_at: "2027-01-15T08:00:00.000Z".into(), pending: true, deleted: false, rev: 0, blocked: false })
        );
        storage.tick(5_000);
        assert!(store.write_street(1, narrowed(&store, 1)));
        assert_eq!(marked(&storage, &name).unwrap().edited_at, "2027-01-15T08:00:05.000Z");
    }

    #[test]
    fn writing_what_is_stored_already_is_not_an_edit_so_a_selection_does_not_mark_again() {
        let (store, storage) = store();
        storage.set_now(1_800_000_000_000);
        assert!(store.write_street(1, narrowed(&store, 1)));
        let name = format!("street/{}", document(&storage).streets.keys().next().unwrap());
        storage.tick(5_000);
        // what the keeper writes when the person only selects a piece: the street as it is stored
        let as_stored = store.open().street_editor(1, 0).unwrap().snapshot();
        assert!(store.write_street(1, as_stored));
        assert_eq!(marked(&storage, &name).unwrap().edited_at, "2027-01-15T08:00:00.000Z", "no new edit, no new time");
    }

    #[test]
    fn a_write_that_is_refused_marks_nothing() {
        let (ports, _, storage) = test_ports();
        let store = CityStore::sample_without_osm_ids(ports.storage);
        let (street, s) = shifted_street(&store, 100);
        assert!(!store.write_street(street, s));
        assert_eq!(storage.recall(sync::SYNC_KEY), None);
    }

    #[test]
    fn a_junction_written_marks_it_and_the_record_it_took_over_under_another_key_is_marked_deleted() {
        let (ports, _, storage) = test_ports();
        let store = CityStore::sample(ports.storage);
        let node = store.open().view(0).nodes.iter().find(|n| n.junction).unwrap().uid;
        let mut j = store.open().junction_editor(node, 0).unwrap();
        assert!(j.set_corner(j.current().arms[0].uid, 7_000));
        assert!(store.write_junction(node, j.snapshot()));
        let (key, record) = document(&storage).junctions.clone().pop_first().unwrap();
        assert!(marked(&storage, &format!("junction/{key}")).unwrap().pending);
        // the same junction kept under a key of an older smallest node, as the existing replacement test does
        let mut e = document(&storage);
        e.junctions.clear();
        e.junctions.insert("n1".into(), record);
        storage.remember(EDITS_KEY, &e.to_json());
        let mut j = store.open().junction_editor(node, 0).unwrap();
        assert!(j.set_corner(j.current().arms[0].uid, 6_000));
        assert!(store.write_junction(node, j.snapshot()));
        let gone = marked(&storage, "junction/n1").unwrap();
        assert_eq!((gone.pending, gone.deleted), (true, true), "the record it replaced is a removal other devices must learn");
    }

    /// The document as kept with `design` kept beside the first street record (or junction record) as scenario "Wider".
    fn with_a_scenario(storage: &MemoryStorage, junction: bool) {
        let mut e = document(storage);
        if junction {
            let record = e.junctions.values_mut().next().unwrap();
            let design = record.state.clone();
            record.scenarios.create("Wider", design).unwrap();
        } else {
            let record = e.streets.values_mut().next().unwrap();
            let design = record.street.clone();
            record.scenarios.create("Wider", design).unwrap();
        }
        storage.remember(EDITS_KEY, &e.to_json());
    }

    #[test]
    fn a_baseline_write_keeps_the_street_s_scenarios() {
        let (store, storage) = store();
        assert!(store.write_street(1, narrowed(&store, 1)));
        with_a_scenario(&storage, false);
        let mut again = narrowed(&store, 1);
        again.segments[0].width_mm -= 100;
        again.segments[1].width_mm += 100;
        assert!(store.write_street(1, again));
        let e = document(&storage);
        let kept = &e.streets.values().next().unwrap().scenarios;
        assert_eq!(kept.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Wider"], "the baseline write dropped the scenarios");
    }

    #[test]
    fn a_baseline_write_keeps_the_junction_s_scenarios() {
        let (store, storage) = store();
        let node = store.open().view(0).nodes.iter().find(|n| n.junction).unwrap().uid;
        let mut j = store.open().junction_editor(node, 0).unwrap();
        assert!(j.set_corner(j.current().arms[0].uid, 7_000));
        assert!(store.write_junction(node, j.snapshot()));
        with_a_scenario(&storage, true);
        let mut j = store.open().junction_editor(node, 0).unwrap();
        assert!(j.set_corner(j.current().arms[0].uid, 6_000));
        assert!(store.write_junction(node, j.snapshot()));
        assert_eq!(document(&storage).junctions.values().next().unwrap().scenarios.len(), 1, "the baseline write dropped the scenarios");
    }

    #[test]
    fn a_street_scenario_starts_as_the_baseline_and_an_edit_in_it_leaves_the_baseline_alone() {
        let (store, storage) = store();
        let baseline = store.open().street_editor(1, 0).unwrap().snapshot();
        let id = store.change_street_scenarios(1, |s, base| s.create("Wider bike lane", base.clone())).unwrap();
        let scenario = |store: &CityStore| store.open().street_editor_in(1, 0, Some(id)).unwrap().snapshot();
        assert_eq!(scenario(&store), baseline, "a new scenario is the baseline's design");
        assert_eq!(store.write_street_scenario(1, id, narrowed(&store, 1)), Ok(()));
        assert_eq!(scenario(&store), narrowed(&store, 1));
        assert_eq!(store.open().street_editor(1, 0).unwrap().snapshot(), baseline, "the baseline is as it was");
        assert_eq!(store.open().street_editor_in(1, 0, None).unwrap().snapshot(), baseline);
        assert_eq!(store.open().view(0).edited, 0, "the map reads the baseline");
        assert!(marked(&storage, &format!("street/{}", document(&storage).streets.keys().next().unwrap())).unwrap().pending, "the sync carries it");
        assert!(store.open().street_editor_in(1, 0, Some(id + 1)).is_none(), "no such scenario");
        assert_eq!(store.write_street_scenario(1, id + 1, narrowed(&store, 1)), Err(ScenarioFailure::Refused(Refusal::Missing)));
    }

    #[test]
    fn a_street_scenario_is_duplicated_renamed_and_deleted_and_each_refusal_comes_back() {
        let (store, _) = store();
        let first = store.change_street_scenarios(1, |s, base| s.create("Wider bike lane", base.clone())).unwrap();
        assert_eq!(store.write_street_scenario(1, first, narrowed(&store, 1)), Ok(()));
        let copy = store.change_street_scenarios(1, |s, _| s.duplicate(first, "Parking kept")).unwrap();
        assert_eq!(store.open().street_editor_in(1, 0, Some(copy)).unwrap().snapshot(), narrowed(&store, 1));
        assert_eq!(store.change_street_scenarios(1, |s, _| s.rename(copy, "wider BIKE lane")), Err(ScenarioFailure::Refused(Refusal::NameTaken)));
        store.change_street_scenarios(1, |s, _| s.rename(copy, "Parking kept, wider")).unwrap();
        store.change_street_scenarios(1, |s, _| s.delete(first)).unwrap();
        let names: Vec<String> = store.open().street_scenarios(1).unwrap().iter().map(|s| s.name.clone()).collect();
        assert_eq!(names, ["Parking kept, wider"]);
        let (keyless, _) = (CityStore::sample_without_osm_ids(test_ports().0.storage), ());
        assert_eq!(keyless.change_street_scenarios(1, |s, base| s.create("A", base.clone())), Err(ScenarioFailure::NotKept), "a place with no key keeps none");
    }

    fn choice(note: &str) -> cityloom_util_design_model::claims::Choice {
        use cityloom_util_design_model::claims::{Choice, Chosen, ClaimKey, ClaimKind};
        Choice { chosen: vec![Chosen { key: ClaimKey::of(ClaimKind::Walking), note: note.into() }], transit: None }
    }

    #[test]
    fn a_design_write_keeps_the_claims() {
        let (store, storage) = store();
        assert!(store.write_street(1, narrowed(&store, 1)));
        assert!(store.write_street_claims(1, None, Some(choice("Wider"))));
        assert!(marked(&storage, &format!("street/{}", document(&storage).streets.keys().next().unwrap())).unwrap().pending, "the sync carries it");
        let mut wider = narrowed(&store, 1);
        wider.segments[0].width_mm += 100;
        assert!(store.write_street(1, wider));
        assert_eq!(store.open().street_claims(1, None), Some(choice("Wider")), "the design write kept the choice");
        assert!(store.write_street_claims(1, None, None));
        assert_eq!(store.open().street_claims(1, None), None, "never chosen again");
        assert!(!document(&storage).to_json().contains("claims"));
    }

    #[test]
    fn a_junction_design_write_keeps_the_claims() {
        let (store, _) = store();
        let node = store.open().view(0).nodes.iter().find(|n| n.junction).unwrap().uid;
        let mut j = store.open().junction_editor(node, 0).unwrap();
        assert!(j.set_corner(j.current().arms[0].uid, 7_000));
        assert!(store.write_junction(node, j.snapshot()));
        assert!(store.write_junction_claims(node, None, Some(choice("Tighter"))));
        let mut j = store.open().junction_editor(node, 0).unwrap();
        assert!(j.set_corner(j.current().arms[0].uid, 6_000));
        assert!(store.write_junction(node, j.snapshot()));
        assert_eq!(store.open().junction_claims(node, None), Some(choice("Tighter")));
    }

    #[test]
    fn a_scenario_keeps_its_own_claims_and_duplicate_copies_them() {
        let (store, _) = store();
        let id = store.change_street_scenarios(1, |s, base| s.create("Wider bike lane", base.clone())).unwrap();
        assert!(store.write_street_claims(1, Some(id), Some(choice("In the scenario"))));
        assert_eq!(store.open().street_claims(1, Some(id)), Some(choice("In the scenario")));
        assert_eq!(store.open().street_claims(1, None), None, "the baseline keeps its own");
        assert_eq!(store.write_street_scenario(1, id, narrowed(&store, 1)), Ok(()));
        assert_eq!(store.open().street_claims(1, Some(id)), Some(choice("In the scenario")), "an edit in it keeps them");
        let copy = store.change_street_scenarios(1, |s, _| s.duplicate(id, "Copy")).unwrap();
        assert_eq!(store.open().street_claims(1, Some(copy)), Some(choice("In the scenario")));
        let fresh = store.change_street_scenarios(1, |s, base| s.create("Fresh", base.clone())).unwrap();
        assert_eq!(store.open().street_claims(1, Some(fresh)), None, "a new scenario starts with none");
        assert!(!store.write_street_claims(1, Some(fresh + 1), Some(choice("x"))), "no such scenario");
    }

    #[test]
    fn a_junction_scenario_keeps_its_own_claims_through_an_edit_in_it() {
        let (store, storage) = store();
        let node = store.open().view(0).nodes.iter().find(|n| n.junction).unwrap().uid;
        let id = store.change_junction_scenarios(node, |s, base| s.create("Tighter corners", base.clone())).unwrap();
        assert!(store.write_junction_claims(node, Some(id), Some(choice("In the scenario"))));
        assert!(marked(&storage, &format!("junction/{}", document(&storage).junctions.keys().next().unwrap())).unwrap().pending, "the sync carries it");
        assert_eq!(store.open().junction_claims(node, Some(id)), Some(choice("In the scenario")));
        assert_eq!(store.open().junction_claims(node, None), None, "the baseline keeps its own");
        assert_eq!(document(&storage).written_version(), edits::CLAIMS_VERSION, "a scenario's choice alone is the claims version");
        let mut j = store.open().junction_editor_in(node, 0, Some(id)).unwrap();
        assert!(j.set_corner(j.current().arms[0].uid, 7_000));
        assert_eq!(store.write_junction_scenario(node, id, j.snapshot()), Ok(()));
        assert_eq!(store.open().junction_claims(node, Some(id)), Some(choice("In the scenario")), "an edit in it keeps them");
        assert!(!store.write_junction_claims(node, Some(id + 1), Some(choice("x"))), "no such scenario");
        assert!(store.write_junction_claims(node, Some(id), None));
        assert!(document(&storage).written_version() < edits::CLAIMS_VERSION, "with no choice left the document drops back");
    }

    #[test]
    fn claims_on_an_unedited_place_are_refused() {
        let (store, storage) = store();
        assert!(!store.write_street_claims(1, None, Some(choice("x"))));
        assert!(!store.open().set_street_claims(1, None, Some(choice("x"))));
        let node = store.open().view(0).nodes.iter().find(|n| n.junction).unwrap().uid;
        assert!(!store.write_junction_claims(node, None, Some(choice("x"))));
        assert_eq!(storage.recall(EDITS_KEY), None, "nothing was written");
    }

    /// A storage that counts how often the edits document is read: each read is a load of the city or of the draft.
    struct Counting {
        inner: Rc<MemoryStorage>,
        reads: std::cell::Cell<u32>,
    }

    impl Storage for Counting {
        fn recall(&self, key: &str) -> Option<String> {
            if key == EDITS_KEY {
                self.reads.set(self.reads.get() + 1);
            }
            self.inner.recall(key)
        }
        fn remember(&self, key: &str, value: &str) -> bool {
            self.inner.remember(key, value)
        }
        fn keys(&self) -> Vec<String> {
            self.inner.keys()
        }
        fn now_ms(&self) -> u64 {
            self.inner.now_ms()
        }
        fn random_hex(&self) -> Option<String> {
            self.inner.random_hex()
        }
        fn identity(&self) -> usize {
            self.inner.identity()
        }
    }

    #[test]
    fn a_scenario_write_reads_the_edits_no_more_often_than_a_baseline_write() {
        let counting = Rc::new(Counting { inner: Rc::new(MemoryStorage::default()), reads: std::cell::Cell::new(0) });
        let store = CityStore::sample(counting.clone());
        let id = store.change_street_scenarios(1, |s, base| s.create("Wider bike lane", base.clone())).unwrap();
        let reads = |write: &dyn Fn()| {
            counting.reads.set(0);
            write();
            counting.reads.get()
        };
        let once = narrowed(&store, 1);
        let baseline = reads(&|| assert!(store.write_street(1, once.clone())));
        let narrowed_more = {
            let mut s = narrowed(&store, 1);
            s.segments[0].width_mm -= 100;
            s.segments[1].width_mm += 100;
            s
        };
        let scenario = reads(&|| assert_eq!(store.write_street_scenario(1, id, narrowed_more.clone()), Ok(())));
        assert_eq!(scenario, baseline, "a scenario write opens the city once, as a baseline write does");
        let node = store.open().view(0).nodes.iter().find(|n| n.junction).unwrap().uid;
        let jid = store.change_junction_scenarios(node, |s, base| s.create("Raised", base.clone())).unwrap();
        let state = store.open().junction_editor_in(node, 0, Some(jid)).unwrap().snapshot();
        let junction_baseline = reads(&|| assert!(store.write_junction(node, state.clone())));
        let junction_scenario = reads(&|| assert_eq!(store.write_junction_scenario(node, jid, state.clone()), Ok(())));
        assert_eq!(junction_scenario, junction_baseline);
    }

    #[test]
    fn a_street_is_kept_and_read_back_the_same_way_as_the_baseline_and_as_a_scenario() {
        let (store, storage) = store();
        let id = store.change_street_scenarios(1, |s, base| s.create("Wider bike lane", base.clone())).unwrap();
        // the road's own speed, which a record leaves undecided so that it follows the import
        let street = narrowed(&store, 1);
        assert!(store.write_street(1, street.clone()));
        assert_eq!(store.write_street_scenario(1, id, street.clone()), Ok(()));
        let e = document(&storage);
        let record = e.streets.values().next().unwrap();
        assert!(record.street.speed.is_undecided());
        assert_eq!(record.scenarios.get(id).unwrap().design, record.street, "stored alike");
        let open = |s| store.open().street_editor_in(1, 0, s).unwrap().snapshot();
        assert_eq!(open(Some(id)), open(None), "read back alike");
        assert_eq!(open(None), street);
        // a street that is not sound is taken by neither
        let mut unsound = street.clone();
        unsound.segments[0].kind = usize::MAX;
        assert!(!unsound.is_sound());
        assert!(!store.write_street(1, unsound.clone()), "the baseline does not take it");
        assert_eq!(store.write_street_scenario(1, id, unsound), Err(ScenarioFailure::NotKept), "nor does a scenario");
        assert_eq!(open(None), street);
    }

    #[test]
    fn a_record_written_for_a_scenario_is_stamped_with_the_importer_as_a_baseline_write_is() {
        let (store, storage) = store();
        let id = store.change_street_scenarios(1, |s, base| s.create("Wider bike lane", base.clone())).unwrap();
        let stamp = || document(&storage).streets.values().next().unwrap().import;
        assert_eq!(stamp(), store.importer(), "made by a scenario action, not stale");
        assert_eq!(store.write_street_scenario(1, id, narrowed(&store, 1)), Ok(()));
        assert_eq!(stamp(), store.importer());
        let node = store.open().view(0).nodes.iter().find(|n| n.junction).unwrap().uid;
        store.change_junction_scenarios(node, |s, base| s.create("Raised", base.clone())).unwrap();
        assert_eq!(document(&storage).junctions.values().next().unwrap().import, store.importer());
    }

    #[test]
    fn a_junction_scenario_starts_as_the_baseline_and_an_edit_in_it_leaves_the_baseline_alone() {
        let (store, _) = store();
        let node = store.open().view(0).nodes.iter().find(|n| n.junction).unwrap().uid;
        let state = |j: crate::junction::model::Junction| j.snapshot();
        let baseline = state(store.open().junction_editor(node, 0).unwrap());
        let id = store.change_junction_scenarios(node, |s, base| s.create("Raised", base.clone())).unwrap();
        assert_eq!(state(store.open().junction_editor_in(node, 0, Some(id)).unwrap()), baseline);
        let mut j = store.open().junction_editor_in(node, 0, Some(id)).unwrap();
        assert!(j.set_corner(j.current().arms[0].uid, 7_000));
        assert_eq!(store.write_junction_scenario(node, id, j.snapshot()), Ok(()));
        let unlabelled = |s: State| State { label: crate::junction::model::earlier(), ..s };
        assert_eq!(state(store.open().junction_editor_in(node, 0, Some(id)).unwrap()), unlabelled(j.snapshot()), "the label is not kept");
        assert_eq!(state(store.open().junction_editor(node, 0).unwrap()), baseline, "the baseline is as it was");
        let kept = store.open().junction_scenarios(node).unwrap().get(id).unwrap().design.clone();
        assert!(kept.arms.iter().all(|a| a.edge == 0), "kept as the record keeps its state");
    }

    /// Three streets that meet at one junction, run by `control`.
    fn meeting_network(control: cityloom_streetsmodel::Control) -> Network {
        let mut n = tiny_network();
        let road = n.roads[0].clone();
        for (id, x, y) in [(3, -100.0, 0.0), (4, 0.0, -100.0)] {
            let mut end = n.junctions[1].clone();
            end.id = cityloom_streetsmodel::NodeId(id);
            end.provenance = cityloom_streetsmodel::Provenance::of_nodes([cityloom_streetsmodel::NodeRef::new(id as i64)]);
            end.position = cityloom_streetsmodel::Point::new(x, y);
            n.junctions.push(end);
            let mut arm = road.clone();
            arm.edge = cityloom_streetsmodel::Edge { id: cityloom_streetsmodel::RoadId(id), to: cityloom_streetsmodel::NodeId(id), ..road.edge };
            arm.provenance = cityloom_streetsmodel::Provenance::of_ways([cityloom_streetsmodel::WayRef::new(id as i64 * 10)]);
            arm.points[1] = cityloom_streetsmodel::Point::new(x, y);
            n.roads.push(arm);
        }
        n.junctions[0].junction = true;
        n.junctions[0].control = control;
        n
    }

    #[test]
    fn a_junction_read_as_today_s_is_written_as_today_s() {
        use crate::junction::model::{ALL_WAY_STOP, PRIORITY};
        let (ports, _, _storage) = test_ports();
        let area = CityStore::for_area(ports.storage, Area::new("Testville", 1.0, 2.0));
        assert!(area.keep_network_from(&meeting_network(cityloom_streetsmodel::Control::Signs), Some("ab12+i16")));
        let node = area.open().view(0).nodes.iter().find(|n| n.junction).unwrap().uid;
        let id = area.change_junction_scenarios(node, |s, base| s.create("Raised", base.clone())).unwrap();
        let controls = || {
            let city = area.open();
            let of = |scenario| city.junction_editor_in(node, 0, scenario).unwrap().snapshot().control;
            (of(None), of(Some(id)), city.view(0).edited)
        };
        assert_eq!(controls(), (ALL_WAY_STOP, ALL_WAY_STOP, 0));

        assert!(fresh(&area, &meeting_network(cityloom_streetsmodel::Control::None)));
        assert_eq!(controls(), (PRIORITY, PRIORITY, 0));
        area.change_junction_scenarios(node, |s, _| s.rename(id, "Raised crossing")).unwrap();
        assert_eq!(controls(), (PRIORITY, PRIORITY, 0), "written with this build's stamp, it is today's in both designs");
    }

    #[test]
    fn an_all_way_stop_chosen_over_newer_roads_stays_once_written_over_older_ones() {
        use crate::junction::model::ALL_WAY_STOP;
        let (ports, _, storage) = test_ports();
        let area = CityStore::for_area(ports.storage, Area::new("Testville", 1.0, 2.0));
        let edited = || {
            let v = area.open().view(0);
            let n = v.nodes.iter().find(|n| n.junction).unwrap();
            (n.uid, n.edited, n.control)
        };
        assert!(fresh(&area, &meeting_network(cityloom_streetsmodel::Control::None)));
        let node = edited().0;
        let mut j = area.open().junction_editor(node, 0).unwrap();
        assert!(j.set_control(ALL_WAY_STOP));
        assert!(area.write_junction(node, j.snapshot()));
        assert!(edited().1);
        // the record comes to a device that still has the roads of importer 16, where a scenario is added to it
        assert!(area.keep_network_from(&meeting_network(cityloom_streetsmodel::Control::Signs), Some("ab12+i16")));
        area.change_junction_scenarios(node, |s, base| s.create("Raised", base.clone())).unwrap();
        assert_eq!(document(&storage).junctions.values().next().unwrap().import, Some(cityloom_streetsmodel::IMPORTER_VERSION));
        assert!(fresh(&area, &meeting_network(cityloom_streetsmodel::Control::None)));
        assert_eq!(edited(), (node, true, Some("jn-control-stop")));
    }

    #[test]
    fn choosing_an_area_marks_the_one_record_of_the_area() {
        let (_, _, storage) = test_ports();
        storage.set_now(1_800_000_000_000);
        assert!(CityStore::choose(&*storage, &Area::new("Kreuzberg", 52.5, 13.4)));
        assert_eq!(marked(&storage, "area/current").map(|e| (e.pending, e.deleted)), Some((true, false)));
    }

    fn say(said: &cityloom_util_text_model::said::Said) -> String {
        said.key.to_string()
    }

    /// Street 1 with its first piece `mm` narrower than imported, and what a page that opened it before opened.
    fn narrower(store: &CityStore, mm: i32) -> Street {
        let mut s = store.open().street_editor_today(1, 0).unwrap().snapshot();
        s.segments[0].width_mm -= mm;
        s.segments[1].width_mm += mm;
        s
    }

    #[test]
    fn a_write_over_the_design_the_page_opened_is_an_ordinary_write() {
        let (store, _) = store();
        let opened = store.open().street_editor(1, 0).unwrap().snapshot();
        assert_eq!(store.write_street_over(1, None, &opened, narrower(&store, 100), &say), Ok(Kept::Written));
        // the record holds it otherwise than the page does (its source, its undecided speed): still what the page kept
        assert_eq!(store.write_street_over(1, None, &narrower(&store, 100), narrower(&store, 200), &say), Ok(Kept::Written));
        assert!(store.open().street_scenarios(1).is_none_or(Scenarios::is_empty));
    }

    #[test]
    fn a_page_that_changed_nothing_leaves_a_design_changed_elsewhere_as_it_is() {
        let (store, storage) = store();
        let opened = store.open().street_editor(1, 0).unwrap().snapshot();
        assert!(store.write_street(1, narrower(&store, 100)));
        let before = storage.recall(EDITS_KEY);
        assert_eq!(store.write_street_over(1, None, &opened, opened.clone(), &say), Ok(Kept::Theirs));
        assert_eq!(storage.recall(EDITS_KEY), before);
    }

    #[test]
    fn the_design_replaced_is_kept_even_where_the_place_has_all_the_scenarios_a_person_may_make() {
        let (store, _) = store();
        let opened = store.open().street_editor(1, 0).unwrap().snapshot();
        assert!(store.write_street(1, narrower(&store, 100)));
        for i in 0..cityloom_util_design_model::scenario_terms::MAX_SCENARIOS {
            store.change_street_scenarios(1, |s, _| s.create(&format!("S{i}"), narrower(&store, 0))).unwrap();
        }
        let kept = store.write_street_over(1, None, &opened, narrower(&store, 200), &say);
        assert_eq!(kept, Ok(Kept::Both("scenario-replaced-name".into())));
        assert_eq!(store.open().street_scenarios(1).unwrap().len(), cityloom_util_design_model::scenario_terms::MAX_SCENARIOS + 1);
    }

    #[test]
    fn a_street_put_back_as_imported_elsewhere_is_no_design_to_keep() {
        let (store, _) = store();
        assert!(store.write_street(1, narrower(&store, 100)));
        let opened = store.open().street_editor(1, 0).unwrap().snapshot();
        assert!(store.write_street(1, narrower(&store, 0)));
        assert_eq!(store.write_street_over(1, None, &opened, narrower(&store, 200), &say), Ok(Kept::Written));
        assert!(store.open().street_scenarios(1).is_none_or(Scenarios::is_empty));
    }

    #[test]
    fn a_street_opened_for_the_other_side_of_the_road_is_not_taken_for_one_changed_elsewhere() {
        let (store, _) = store();
        assert!(store.write_street(1, narrower(&store, 100)));
        for region in 0..cityloom_util_text_model::catalogue::REGIONS.len() {
            let opened = store.open().street_editor(1, region).unwrap().snapshot();
            assert_eq!(store.write_street_over(1, None, &opened, opened.clone(), &say), Ok(Kept::Written), "region {region}");
        }
    }

    #[test]
    fn a_design_changed_in_a_scenario_deleted_elsewhere_is_refused_as_missing() {
        let (store, _) = store();
        let opened = store.open().street_editor(1, 0).unwrap().snapshot();
        assert_eq!(store.write_street_over(1, Some(7), &opened, opened.clone(), &say), Err(ScenarioFailure::Refused(Refusal::Missing)));
        let node = store.open().view(0).nodes.iter().find(|n| n.junction).unwrap().uid;
        let state = store.open().junction_editor(node, 0).unwrap().snapshot();
        assert_eq!(store.write_junction_over(node, Some(7), &state, state.clone(), &say), Err(ScenarioFailure::Refused(Refusal::Missing)));
    }

    #[test]
    fn a_junction_eased_to_a_street_changed_since_is_not_taken_for_one_changed_elsewhere() {
        let (store, _) = store();
        let node = store.open().view(0).nodes.iter().find(|n| n.junction).unwrap().uid;
        let mut editor = store.open().junction_editor(node, 0).unwrap();
        let (arm, edge) = (editor.snapshot().arms[0].uid, editor.snapshot().arms[0].edge);
        assert!(editor.set_corner(arm, 5_000));
        assert!(store.write_junction(node, editor.snapshot()));
        let mut street = store.open().street_editor(edge, 0).unwrap();
        assert!(street.make_pedestrian(cityloom_util_text_model::catalogue::kind_index("sidewalk").unwrap()));
        assert!(store.write_street(edge, street.snapshot()));
        let mut page = store.open().junction_editor(node, 0).unwrap();
        let opened = page.snapshot();
        let kept = store.open().junction_record(node).unwrap().1.state;
        assert!(!store.open().same_junction_design(node, &kept, &opened), "the junction opens as another than the one kept");
        let other = page.snapshot().arms[1].clone();
        assert!(page.set_corner(other.uid, other.corner_mm + 500) || page.set_corner(other.uid, other.corner_mm - 500));
        assert_eq!(store.write_junction_over(node, None, &opened, page.snapshot(), &say), Ok(Kept::Written));
        assert!(store.open().junction_scenarios(node).is_none_or(Scenarios::is_empty));
    }
}
