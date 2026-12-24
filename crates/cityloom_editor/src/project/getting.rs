//! Which projects of this device still wait for their streets, and the getting of them, one at a time.
//!
//! Only a place with the date of its data has streets of its own to get (`place::loader`): one in a pre-built city is
//! read from that city's tiles by its map page. The ids wait under `GETTING_KEY`, so that a page left in the middle is
//! taken up again by the next visit. A project made here waits from its creation, and one from elsewhere once its map
//! page finds its data gone (`place::load_for_page`), which is where the current streets are offered.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use leptos::prelude::*;

use crate::city::store::CityStore;
pub use crate::place::loader::Next;
use crate::place::loader::{self, Loader, Problem};
use crate::project::model::{Project, Refused};
use crate::project::store::{self, ProjectStore};
use crate::shared::area::Area;
use crate::shared::i18n::{Args, I18n};
use crate::shared::ports::{Ports, Storage};
use crate::shared::said::{Said, say, say_now};
use crate::shared::units::Units;

/// The ids of the projects whose streets this device still waits for, a JSON array, in the root storage. Never synced.
pub const GETTING_KEY: &str = "cityloom-getting";

/// The ids that wait, the longest first; none where nothing that can be read is kept.
fn waiting(storage: &dyn Storage) -> Vec<String> {
    storage.recall(GETTING_KEY).and_then(|ids| serde_json::from_str(&ids).ok()).unwrap_or_default()
}

/// Applies `change` to the ids that wait, and keeps them where it changed them. A storage that refuses is left as it
/// is: the project's map page gets the streets all the same.
fn change(storage: &dyn Storage, change: impl FnOnce(&mut Vec<String>)) {
    let before = waiting(storage);
    let mut ids = before.clone();
    change(&mut ids);
    if ids != before {
        storage.remember(GETTING_KEY, &serde_json::json!(ids).to_string());
    }
}

/// Has project `id` wait for its streets. One the list does not hold (a shared design's copy) is left out: no row
/// would show it, and nothing would ever remove it.
pub fn add(storage: &dyn Storage, id: &str) {
    if store::find(storage, id).is_none() {
        return;
    }
    change(storage, |ids| {
        if !ids.iter().any(|held| held == id) {
            ids.push(id.to_string());
        }
    });
}

/// Project `id` waits no more.
pub fn remove(storage: &dyn Storage, id: &str) {
    change(storage, |ids| ids.retain(|held| held != id));
}

/// Where a project's streets stand, as its row says it.
#[derive(Clone, PartialEq, Debug)]
pub enum Streets {
    /// They are asked for, or will be once those before them are had.
    Getting,
    /// They could not be had: why, in words, and what can be done.
    Failed { why: String, next: Next },
    /// There is nothing to say.
    Settled,
}

/// Why the streets could not be had, as the home page says it.
fn why(problem: &Problem) -> Said {
    match problem.next {
        // The loader's words send the person to this page: here the offer is beside them.
        Next::UseCurrent(_) => Said::new("project-streets-gone"),
        Next::Retry | Next::Never => problem.said.clone(),
    }
}

/// Gets the streets of the projects that wait, one project at a time.
pub struct Getter {
    ports: Ports,
    i18n: Rc<I18n>,
    store: ProjectStore,
    /// Whether a request is on its way.
    asking: Cell<bool>,
    /// The projects whose streets could not be had while this page was open, each with the area asked for.
    failed: RefCell<BTreeMap<String, (Area, Problem)>>,
    /// Changed when what `streets` says may have.
    version: ArcRwSignal<u32>,
    me: Weak<Getter>,
}

impl Getter {
    /// Over the ROOT ports: the list of the waiting and the kept streets belong to no project.
    pub fn new(ports: Ports, i18n: Rc<I18n>) -> Rc<Getter> {
        let store = ProjectStore::new(ports.storage.clone());
        Rc::new_cyclic(|me| Getter {
            ports,
            i18n,
            store,
            asking: Cell::new(false),
            failed: RefCell::new(BTreeMap::new()),
            version: ArcRwSignal::new(0),
            me: me.clone(),
        })
    }

    fn changed(&self) {
        self.version.update(|v| *v = v.wrapping_add(1));
    }

    /// Project `id` and its area, where it is listed and its place has streets of its own.
    fn dated(&self, id: &str) -> Option<(Project, Area)> {
        let project = self.store.get(id)?;
        let area = Area::from_query(&project.area).filter(|area| area.data.is_some())?;
        Some((project, area))
    }

    /// Whether the streets of `area` are kept, by this page's request or by another page.
    fn kept(&self, area: &Area) -> bool {
        loader::is_current(&CityStore::for_area(self.ports.storage.clone(), area.clone()))
    }

    /// Where the streets of project `id` stand; tracked. Kept streets are settled, listed as waiting or not.
    pub fn streets(&self, id: &str) -> Streets {
        self.version.track();
        if !waiting(&*self.ports.storage).iter().any(|held| held == id) {
            return Streets::Settled;
        }
        let Some((_, area)) = self.dated(id) else { return Streets::Settled };
        if self.kept(&area) {
            return Streets::Settled;
        }
        match self.failed.borrow().get(id) {
            Some((asked, problem)) if *asked == area => Streets::Failed { why: say(&self.i18n, Units::Metres, &why(problem)), next: problem.next.clone() },
            _ => Streets::Getting,
        }
    }

    /// Has project `id` wait, where its place has streets of its own, and asks for them when its turn comes.
    pub fn want(&self, id: &str) {
        if self.dated(id).is_some() {
            add(&*self.ports.storage, id);
            self.changed();
            self.next();
        }
    }

    /// Lets the streets already kept settle their projects, and asks for those of the first project still without,
    /// unless a request is on its way. One that failed waits for the person, or for other data.
    pub fn next(&self) {
        for id in waiting(&*self.ports.storage) {
            let Some((_, area)) = self.dated(&id) else { continue };
            let store = CityStore::for_area(self.ports.storage.clone(), area.clone());
            if loader::is_current(&store) {
                remove(&*self.ports.storage, &id);
                self.changed();
            } else if !self.asking.get() && self.failed.borrow().get(&id).is_none_or(|(asked, _)| *asked != area) {
                self.failed.borrow_mut().remove(&id);
                self.asking.set(true);
                self.changed();
                let me = self.me.clone();
                Loader::new(self.ports.clone()).load(&store, move |result| {
                    if let Some(getter) = me.upgrade() {
                        getter.answered(id, area, result);
                    }
                });
            }
        }
    }

    /// The answer for project `id`, asked for `area`. A project deleted, moved to other data, or settled by another
    /// tab meanwhile has nothing said of it; a request that failed where the streets were kept meanwhile (its map
    /// page, or another tab) is a success.
    fn answered(&self, id: String, area: Area, result: Result<(), Problem>) {
        self.asking.set(false);
        if let Some((project, now)) = self.dated(&id)
            && now == area
            && waiting(&*self.ports.storage).contains(&id)
        {
            match result {
                Err(problem) if !self.kept(&area) => {
                    let words = say_now(&self.i18n, Units::Metres, &why(&problem));
                    self.ports.announcer.say(&self.i18n.tr_now("project-streets-failed", &Args::new().str("name", project.name).str("why", words)));
                    self.failed.borrow_mut().insert(id, (area, problem));
                }
                _ => {
                    remove(&*self.ports.storage, &id);
                    self.ports.announcer.say(&self.i18n.tr_now("project-streets-ready", &Args::new().str("name", project.name)));
                }
            }
        }
        self.changed();
        self.next();
    }

    /// Asks again for the streets of project `id`, where that may work. False where nothing of the kind was offered.
    pub fn retry(&self, id: &str) -> bool {
        if !matches!(self.failed.borrow().get(id), Some((_, Problem { next: Next::Retry, .. }))) {
            return false;
        }
        self.failed.borrow_mut().remove(id);
        self.changed();
        self.next();
        true
    }

    /// Takes the current date of the data for project `id`, whose own is gone, and asks with it. None where nothing
    /// of the kind was offered.
    pub fn use_current(&self, id: &str) -> Option<Result<(), Refused>> {
        let (area, current) = match self.failed.borrow().get(id) {
            Some((area, Problem { next: Next::UseCurrent(current), .. })) => (area.clone(), current.clone()),
            _ => return None,
        };
        // Another tab may have taken the offer, or deleted the project: nothing is written, and the offer goes.
        if self.dated(id).is_none_or(|(_, now)| now != area) {
            self.next();
            return Some(Ok(()));
        }
        let taken = self.store.use_data(id, &current);
        if taken.is_ok() {
            self.failed.borrow_mut().remove(id);
            self.want(id);
        }
        Some(taken)
    }
}

#[cfg(test)]
mod tests {
    use cityloom_model::{IMPORTER_VERSION, with_importer_version};

    use super::*;
    use crate::city::store::{CHECKSUM_KEY, NETWORK_KEY};
    use crate::place::tiles::testing::tile;
    use crate::project::PROJECTS_KEY;
    use crate::project::tests::page::{DATE, Home, home, home_over};
    use crate::project::vm::Focus;
    use crate::shared::i18n::Locale;
    use crate::shared::ports::{AreaFailure, AreaStreets, MemoryStorage, TestPorts, test_ports_full};

    const NEWER: &str = "2026-10-01";
    const GONE: &str = "The map data was updated before this project's streets were fetched.";

    /// The streets the server gives for a place of `LIST` at `lat`, `lon`.
    fn streets_at(lat: f64, lon: f64, date: &str) -> AreaStreets {
        let frame = cityloom_model::Frame { south: lat - 0.02, west: lon - 0.03, north: lat + 0.02, east: lon + 0.03 };
        let tile = tile(&frame, &[(1, "Rue Saint-Germain", &[(lat, lon - 0.001), (lat, lon + 0.001)])]);
        AreaStreets { tile, checksum: with_importer_version(date, IMPORTER_VERSION) }
    }

    fn rimouski_streets() -> AreaStreets {
        streets_at(48.4489, -68.524, DATE)
    }

    fn rimouski_area() -> Area {
        Area::new("Rimouski", 48.4489, -68.524).dated(DATE)
    }

    fn gone() -> Result<AreaStreets, AreaFailure> {
        Err(AreaFailure::DataGone { current: NEWER.to_string() })
    }

    fn asked(date: &str) -> Vec<(String, String)> {
        vec![("48.4489,-68.5240".to_string(), date.to_string())]
    }

    fn record(h: &Home, id: &str) -> Project {
        ProjectStore::new(h.t.ports.storage.clone()).get(id).unwrap()
    }

    fn list_of(storage: &MemoryStorage) -> Vec<String> {
        waiting(storage)
    }

    /// Another visit of the home page over the same browser's storage.
    fn again(h: Home) -> Home {
        let mut t: TestPorts = test_ports_full();
        t.ports.storage = h.t.storage.clone();
        t.storage = h.t.storage;
        home_over(Locale::En, t)
    }

    /// A home page with a project in Rimouski whose streets are being got.
    fn waiting_for_rimouski() -> (Home, String) {
        let h = home();
        let id = h.make("Study", "rimou");
        h.t.announcer.take();
        (h, id)
    }

    #[test]
    fn a_project_in_a_town_gets_its_streets_and_says_so() {
        for (locale, ready) in [(Locale::En, "The map of Study is ready."), (Locale::FrCa, "La carte du projet Study est prête.")] {
            let h = home_over(locale, test_ports_full());
            let id = h.make("Study", "rimou");
            h.t.announcer.take();
            assert_eq!(h.vm.streets(&id), Streets::Getting);
            assert_eq!(h.t.areas.calls(), asked(DATE));
            assert_eq!(list_of(&h.t.storage), [id.clone()]);
            assert!(h.t.areas.answer(Ok(rimouski_streets())));
            assert_eq!(h.vm.streets(&id), Streets::Settled);
            assert_eq!(h.t.announcer.take(), [ready]);
            assert!(list_of(&h.t.storage).is_empty());
            assert!(CityStore::for_area(h.t.ports.storage.clone(), rimouski_area()).has_network());
        }
    }

    #[test]
    fn a_project_in_a_pre_built_city_waits_for_nothing() {
        let h = home();
        let id = h.make("Study", "toron");
        assert_eq!(h.vm.streets(&id), Streets::Settled);
        assert_eq!(h.t.storage.recall(GETTING_KEY), None);
    }

    #[test]
    fn a_list_of_the_waiting_that_cannot_be_read_is_read_as_empty() {
        for damaged in ["{broken", r#"{"p1":true}"#, "[1]"] {
            let t = test_ports_full();
            t.storage.remember(GETTING_KEY, damaged);
            let h = home_over(Locale::En, t);
            assert!(h.t.areas.calls().is_empty(), "{damaged}");
            let id = h.make("Study", "rimou");
            assert_eq!(list_of(&h.t.storage), [id], "{damaged}");
        }
    }

    #[test]
    fn two_projects_are_fetched_one_after_the_other() {
        let (h, first) = waiting_for_rimouski();
        let second = h.make("Other", "matane");
        assert_eq!(h.t.areas.calls(), asked(DATE), "one at a time");
        assert_eq!((h.vm.streets(&first), h.vm.streets(&second)), (Streets::Getting, Streets::Getting));
        assert!(h.t.areas.answer(Ok(rimouski_streets())));
        assert_eq!(h.t.areas.calls(), [("48.8450,-67.5300".to_string(), DATE.to_string())]);
        assert!(h.t.areas.answer(Ok(streets_at(48.845, -67.53, DATE))));
        assert_eq!((h.vm.streets(&first), h.vm.streets(&second)), (Streets::Settled, Streets::Settled));
        assert!(h.t.areas.calls().is_empty());
    }

    #[test]
    fn the_next_visit_asks_again_for_an_unfinished_project_without_announcing_it() {
        let (h, id) = waiting_for_rimouski();
        let h = again(h);
        assert_eq!(h.vm.streets(&id), Streets::Getting);
        assert_eq!(h.t.areas.calls(), asked(DATE));
        assert!(h.t.announcer.take().is_empty());
    }

    #[test]
    fn a_project_whose_streets_are_kept_already_is_settled_without_asking() {
        let (h, id) = waiting_for_rimouski();
        let streets = rimouski_streets();
        let t: cityloom_model::NetworkTile = serde_json::from_slice(&streets.tile).unwrap();
        // its map page got them meanwhile
        assert!(CityStore::for_area(h.t.ports.storage.clone(), rimouski_area()).keep_network_from(&t.network, Some(&streets.checksum)));
        let h = again(h);
        assert_eq!(h.vm.streets(&id), Streets::Settled);
        assert!(h.t.areas.calls().is_empty() && h.t.announcer.take().is_empty());
        assert!(list_of(&h.t.storage).is_empty());
    }

    #[test]
    fn a_failure_says_why_and_trying_again_asks_again() {
        let (h, id) = waiting_for_rimouski();
        let busy = "Many towns are being fetched right now. Try again in a moment.";
        assert!(h.t.areas.answer(Err(AreaFailure::Busy)));
        assert_eq!(h.vm.streets(&id), Streets::Failed { why: busy.to_string(), next: Next::Retry });
        assert_eq!(h.t.announcer.take(), [format!("Study: {busy}")]);
        assert!(h.t.areas.calls().is_empty(), "not asked again by itself");
        h.vm.refresh();
        assert!(h.t.areas.calls().is_empty(), "nor when the list is read again");
        h.vm.use_current(&id);
        assert!(h.t.areas.calls().is_empty(), "no date to use");
        h.vm.get_streets(&id);
        assert_eq!(h.vm.streets(&id), Streets::Getting);
        assert_eq!(h.t.areas.calls(), asked(DATE));
        assert_eq!(h.vm.focus_request().1, Focus::NameLink(id.clone()), "the button is gone");
        assert!(h.t.areas.answer(Ok(rimouski_streets())));
        assert_eq!(h.vm.streets(&id), Streets::Settled);
    }

    #[test]
    fn each_announced_failure_names_its_project() {
        for (locale, colon) in [(Locale::En, ": "), (Locale::FrCa, "\u{a0}: ")] {
            let h = home_over(locale, test_ports_full());
            let first = h.make("Study", "rimou");
            let second = h.make("Other", "matane");
            h.t.announcer.take();
            for (name, id) in [("Study", first), ("Other", second)] {
                assert!(h.t.areas.answer(Err(AreaFailure::Busy)));
                let Streets::Failed { why, .. } = h.vm.streets(&id) else { panic!("{name} failed") };
                assert!(!why.starts_with(name), "the row keeps the reason alone: {why}");
                assert_eq!(h.t.announcer.take(), [format!("{name}{colon}{why}")]);
            }
        }
    }

    /// Keeps `rimouski_streets` as a map page or another tab does, while the home page's request is still out.
    fn kept_elsewhere(h: &Home) {
        let streets = rimouski_streets();
        let tile: cityloom_model::NetworkTile = serde_json::from_slice(&streets.tile).unwrap();
        assert!(CityStore::for_area(h.t.ports.storage.clone(), rimouski_area()).keep_network_from(&tile.network, Some(&streets.checksum)));
    }

    #[test]
    fn a_request_that_fails_after_a_map_page_kept_the_streets_is_a_success() {
        let (h, id) = waiting_for_rimouski();
        kept_elsewhere(&h);
        assert_eq!(h.vm.streets(&id), Streets::Settled, "there are streets, whatever the request does");
        assert!(h.t.areas.answer(Err(AreaFailure::Busy)));
        assert_eq!(h.t.announcer.take(), ["The map of Study is ready."]);
        assert_eq!(h.vm.streets(&id), Streets::Settled);
        assert!(list_of(&h.t.storage).is_empty());
        h.vm.refresh();
        assert!(h.t.areas.calls().is_empty() && h.t.announcer.take().is_empty());
    }

    #[test]
    fn a_request_for_a_project_another_tab_settled_says_nothing() {
        for answer in [Ok(rimouski_streets()), Err(AreaFailure::Busy)] {
            let (h, id) = waiting_for_rimouski();
            kept_elsewhere(&h);
            remove(&*h.t.storage, &id);
            assert!(h.t.areas.answer(answer));
            assert_eq!((h.vm.streets(&id), h.t.announcer.take()), (Streets::Settled, Vec::<String>::new()));
        }
    }

    #[test]
    fn streets_kept_settle_the_row_though_the_wait_cannot_be_removed() {
        let (h, id) = waiting_for_rimouski();
        h.t.storage.refuse(GETTING_KEY);
        assert!(h.t.areas.answer(Ok(rimouski_streets())));
        assert_eq!(list_of(&h.t.storage), std::slice::from_ref(&id));
        assert_eq!(h.vm.streets(&id), Streets::Settled);
        assert!(h.t.areas.calls().is_empty());
    }

    #[test]
    fn a_place_with_nothing_to_get_offers_no_retry_and_holds_no_other_project_back() {
        let (h, id) = waiting_for_rimouski();
        let other = h.make("Other", "matane");
        assert!(h.t.areas.answer(Err(AreaFailure::NoRoads)));
        let why = "OpenStreetMap has no streets around Rimouski".to_string();
        assert_eq!(h.vm.streets(&id), Streets::Failed { why, next: Next::Never });
        assert_eq!(h.vm.streets(&other), Streets::Getting);
        assert!(h.t.areas.answer(Ok(streets_at(48.845, -67.53, DATE))));
        h.vm.get_streets(&id);
        assert!(h.t.areas.calls().is_empty());
    }

    #[test]
    fn data_gone_changes_nothing_until_the_person_accepts() {
        let (h, id) = waiting_for_rimouski();
        let before = h.t.storage.recall(PROJECTS_KEY).unwrap();
        let sync = h.t.storage.recall(crate::sync::model::SYNC_KEY);
        assert!(h.t.areas.answer(gone()));
        assert_eq!(h.vm.streets(&id), Streets::Failed { why: GONE.to_string(), next: Next::UseCurrent(NEWER.to_string()) });
        assert_eq!(h.t.announcer.take(), [format!("Study: {GONE}")]);
        h.vm.get_streets(&id);
        h.vm.refresh();
        assert!(h.t.areas.calls().is_empty());
        assert_eq!(h.t.storage.recall(PROJECTS_KEY).unwrap(), before, "byte for byte");
        assert_eq!(h.t.storage.recall(crate::sync::model::SYNC_KEY), sync);

        h.t.storage.tick(1_000);
        h.vm.use_current(&id);
        assert_eq!(record(&h, &id).area, format!("area=48.4489,-68.5240&name=Rimouski&data={NEWER}"));
        assert_ne!(h.t.storage.recall(crate::sync::model::SYNC_KEY), sync, "the change goes to the other devices");
        assert_eq!(h.t.areas.calls(), asked(NEWER));
        assert_eq!(h.vm.streets(&id), Streets::Getting);
        assert_eq!(h.vm.focus_request().1, Focus::NameLink(id.clone()));
        assert!(h.t.areas.answer(Ok(streets_at(48.4489, -68.524, NEWER))));
        assert_eq!(h.vm.streets(&id), Streets::Settled);
    }

    #[test]
    fn a_current_date_that_is_no_date_is_refused_and_the_record_stays() {
        let (h, id) = waiting_for_rimouski();
        let before = h.t.storage.recall(PROJECTS_KEY).unwrap();
        assert!(h.t.areas.answer(Err(AreaFailure::DataGone { current: "soon".into() })));
        h.t.announcer.take();
        h.vm.use_current(&id);
        assert_eq!(h.t.storage.recall(PROJECTS_KEY).unwrap(), before);
        assert_eq!(h.t.announcer.take(), ["The list of projects could not be changed on this device."]);
        assert!(h.t.areas.calls().is_empty());
    }

    #[test]
    fn use_data_changes_only_the_date_of_a_place_that_has_one() {
        let t = test_ports_full();
        let store = ProjectStore::new(t.ports.storage.clone());
        let town = store.create_in("Town", &rimouski_area(), "QC").unwrap();
        let city = store.create("City").unwrap();
        let before = t.storage.recall(PROJECTS_KEY);
        assert_eq!(store.use_data(&town.id, "soon"), Err(Refused::Unusable), "it would leave the place with no date");
        assert_eq!(store.use_data(&city.id, NEWER), Err(Refused::Unusable), "a town's streets are not looked for in a city's tiles, nor the other way");
        assert_eq!(store.use_data("gone", NEWER), Err(Refused::Unknown));
        assert_eq!(t.storage.recall(PROJECTS_KEY), before);
        assert_eq!(store.use_data(&town.id, NEWER), Ok(()));
        assert_eq!(store.get(&town.id).unwrap(), Project { area: rimouski_area().dated(NEWER).to_query(), ..town });
    }

    #[test]
    fn a_project_deleted_meanwhile_stays_deleted_and_nothing_is_said() {
        for answer in [Ok(rimouski_streets()), Err(AreaFailure::Busy), gone()] {
            // deleted here, and in another tab
            for here in [true, false] {
                let (h, id) = waiting_for_rimouski();
                if here {
                    h.vm.ask_delete(&id);
                    assert!(h.vm.confirm_delete());
                } else {
                    assert!(ProjectStore::new(h.t.ports.storage.clone()).delete(&id));
                }
                h.t.announcer.take();
                assert!(h.t.areas.answer(answer.clone()));
                assert_eq!((h.vm.streets(&id), h.t.announcer.take()), (Streets::Settled, Vec::<String>::new()));
                assert!(h.vm.rows().is_empty() && list_of(&h.t.storage).is_empty());
            }
        }
    }

    #[test]
    fn a_project_the_sync_removes_waits_no_more() {
        let (h, id) = waiting_for_rimouski();
        assert!(ProjectStore::new(h.t.ports.storage.clone()).remove_raw(&id));
        assert!(list_of(&h.t.storage).is_empty());
    }

    #[test]
    fn a_project_moved_to_other_data_meanwhile_says_nothing_of_the_old_request() {
        for answer in [Ok(rimouski_streets()), Err(AreaFailure::Busy)] {
            let (h, id) = waiting_for_rimouski();
            assert_eq!(ProjectStore::new(h.t.ports.storage.clone()).use_data(&id, NEWER), Ok(()));
            assert!(h.t.areas.answer(answer));
            assert!(h.t.announcer.take().is_empty());
            assert_eq!(h.vm.streets(&id), Streets::Getting);
            assert_eq!(h.t.areas.calls(), asked(NEWER));
        }
    }

    #[test]
    fn a_date_taken_in_another_tab_replaces_the_offer_here() {
        let (h, id) = waiting_for_rimouski();
        assert!(h.t.areas.answer(gone()));
        assert_eq!(ProjectStore::new(h.t.ports.storage.clone()).use_data(&id, NEWER), Ok(()));
        let before = h.t.storage.recall(PROJECTS_KEY);
        h.vm.use_current(&id);
        assert_eq!(h.t.storage.recall(PROJECTS_KEY), before);
        assert_eq!(h.vm.streets(&id), Streets::Getting);
        assert_eq!(h.vm.focus_request().1, Focus::NameLink(id.clone()), "the button is gone");
        assert_eq!(h.t.areas.calls(), asked(NEWER));
    }

    #[test]
    fn full_storage_says_so_and_keeps_the_project() {
        let (h, id) = waiting_for_rimouski();
        h.t.storage.refuse(&format!("{NETWORK_KEY}:{}", rimouski_area().key()));
        h.t.storage.refuse(&format!("{CHECKSUM_KEY}:{}", rimouski_area().key()));
        assert!(h.t.areas.answer(Ok(rimouski_streets())));
        let why = "The roads could not be kept: storage is blocked or full".to_string();
        assert_eq!(h.vm.streets(&id), Streets::Failed { why: why.clone(), next: Next::Retry });
        assert_eq!(h.t.announcer.take(), [format!("Study: {why}")]);
        assert_eq!(record(&h, &id).name, "Study");
        assert_eq!(list_of(&h.t.storage), [id]);
    }

    /// The records of projects made before a place could be a town: the list byte for byte, its streets under the
    /// keys they always had, and read from the city's tiles.
    #[test]
    fn a_project_made_before_towns_is_left_as_it_was_and_reads_its_city_s_tiles() {
        let kept = r#"{"version":1,"projects":[{"id":"p1","name":"Plateau","area":"area=45.5261,-73.5978&name=Plateau%20Mont-Royal%2C%20Montr%C3%A9al","created_at":"2026-11-12T15:00:00.000Z"},{"id":"p2","name":"Verdun","area":"area=45.4586,-73.5719&name=Verdun","created_at":"2026-11-12T15:00:00.000Z"}]}"#;
        let t = test_ports_full();
        t.storage.remember(PROJECTS_KEY, kept);
        let h = home_over(Locale::En, t);
        h.places();
        h.vm.refresh();
        assert_eq!(h.vm.rows().len(), 2);
        assert_eq!((h.vm.streets("p1"), h.vm.streets("p2")), (Streets::Settled, Streets::Settled));
        assert!(h.t.areas.calls().is_empty());
        assert_eq!(h.t.storage.recall(PROJECTS_KEY).as_deref(), Some(kept));
        assert_eq!(h.t.storage.recall(GETTING_KEY), None);

        let ports = crate::shared::scoped::in_project(h.t.ports.clone(), "p2");
        assert_eq!(CityStore::current_area(&*ports.storage, crate::project::context::area_of(&*ports.storage)).key(), "45.4586,-73.5719");
        crate::place::load_for_page(ports, |_| ());
        assert_eq!(h.fetcher.asked(), [("data/metro/index.json".to_string(), None)]);
        assert!(h.t.areas.calls().is_empty());
    }

    /// A project that came from another device (never made here), whose map page is opened: what that page's load
    /// gives.
    fn map_page_of(h: &Home, id: &str, answer: Result<AreaStreets, AreaFailure>) -> Result<(), Problem> {
        let ports = crate::shared::scoped::in_project(h.t.ports.clone(), id);
        let result = Rc::new(RefCell::new(None));
        let told = result.clone();
        crate::place::load_for_page(ports, move |r| *told.borrow_mut() = Some(r));
        assert!(h.t.areas.answer(answer));
        result.borrow_mut().take().expect("the load is done")
    }

    /// A home page over a browser that pulled the project `p9` in Rimouski from the server.
    fn with_a_pulled_project() -> Home {
        let t = test_ports_full();
        let pulled = Project {
            id: "p9".into(),
            name: "Elsewhere".into(),
            area: rimouski_area().to_query(),
            created_at: crate::sync::model::stamp(0),
            placeholder: false,
        };
        assert!(ProjectStore::new(t.ports.storage.clone()).put_raw(pulled));
        home_over(Locale::En, t)
    }

    #[test]
    fn data_gone_on_the_map_page_is_offered_on_the_home_page() {
        let h = with_a_pulled_project();
        assert_eq!(h.vm.streets("p9"), Streets::Settled);
        assert!(h.t.areas.calls().is_empty(), "a project from another device is not fetched here");
        let problem = map_page_of(&h, "p9", gone()).unwrap_err();
        assert_eq!(problem.next, Next::UseCurrent(NEWER.to_string()));
        assert_eq!(problem.said.key, "place-area-gone", "the home page lists it, so the map sends there");
        assert_eq!(list_of(&h.t.storage), ["p9"]);
        let h = again(h);
        assert_eq!(h.t.areas.calls(), asked(DATE));
        assert!(h.t.areas.answer(gone()));
        assert_eq!(h.vm.streets("p9"), Streets::Failed { why: GONE.to_string(), next: Next::UseCurrent(NEWER.to_string()) });
    }

    #[test]
    fn the_page_s_load_keeps_why_there_are_no_roads_until_one_goes_well() {
        let h = with_a_pulled_project();
        assert_eq!(crate::place::why_no_roads(), None);
        let problem = map_page_of(&h, "p9", gone()).unwrap_err();
        assert_eq!(crate::place::why_no_roads(), Some(problem.said));
        map_page_of(&h, "p9", Ok(rimouski_streets())).unwrap();
        assert_eq!(crate::place::why_no_roads(), None);
    }

    #[test]
    fn a_shared_design_s_copy_whose_data_is_gone_leaves_no_id_behind_and_is_not_sent_to_projects() {
        let h = home();
        let copy = crate::project::copies::keep(&h.t.ports.storage, "tok", "Shared", &rimouski_area().to_query(), &[]).unwrap();
        let problem = map_page_of(&h, &copy, gone()).unwrap_err();
        assert_eq!(problem.next, Next::UseCurrent(NEWER.to_string()));
        assert_eq!(h.t.storage.recall(GETTING_KEY), None);
        // Projects does not list the copy, so there is nothing to do there: the message says only what is so.
        for (locale, said) in [
            (Locale::En, "The streets of Rimouski as they were when this project was made are no longer available."),
            (Locale::FrCa, "Les rues de Rimouski telles qu’elles étaient à la création de ce projet ne sont plus disponibles."),
        ] {
            let words = say_now(&crate::i18n_for(locale), Units::Metres, &problem.said);
            assert_eq!(words.replace(['\u{2068}', '\u{2069}'], ""), said);
        }
        assert_eq!(crate::place::why_no_roads(), Some(problem.said), "the map says the same");
    }

    #[test]
    fn the_map_page_adds_only_a_project_whose_data_is_gone() {
        for answer in [Ok(rimouski_streets()), Err(AreaFailure::Busy), Err(AreaFailure::NoRoads)] {
            let h = with_a_pulled_project();
            let _ = map_page_of(&h, "p9", answer);
            assert_eq!(h.t.storage.recall(GETTING_KEY), None);
        }
        // and a page in no project adds none
        let h = with_a_pulled_project();
        let root = h.t.ports.clone();
        CityStore::choose(&*root.storage, &rimouski_area());
        let told = Rc::new(RefCell::new(None));
        let said = told.clone();
        crate::place::load_for_page(root, move |r| *said.borrow_mut() = r.err().map(|problem| problem.said.key));
        assert!(h.t.areas.answer(gone()));
        assert_eq!(h.t.storage.recall(GETTING_KEY), None);
        assert_eq!(*told.borrow(), Some("place-area-gone-unlisted".into()));
    }
}
