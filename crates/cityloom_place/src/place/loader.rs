//! Making a city of the roads around a place.

use std::cell::RefCell;
use std::rc::Rc;

use cityloom_streetsmodel::{IMPORTER_VERSION, NetworkTile, importer_of};

use crate::city::store::CityStore;
use cityloom_util_place_model::area::{Area, tiles_of};
use cityloom_util_place_model::tiles;
use cityloom_util_ports_model::ports::{AreaFailure, Fetched, Ports};
use cityloom_util_text_model::said::{Arg, Said};

/// The roads that were fetched could not be read; `e` says what was wrong with them.
fn not_understood(e: String) -> Said {
    Said::new("place-roads-not-understood").with("e", Arg::Text(e))
}

/// What can be done about a load that failed.
#[derive(Clone, Debug, PartialEq)]
pub enum Next {
    /// The same request may work later.
    Retry,
    /// There is nothing to get for this place.
    Never,
    /// The data of the place's date is no longer kept; this is the date that is.
    UseCurrent(String),
}

/// Why a place's roads could not be had, and what can be done about it.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub said: Said,
    pub next: Next,
}

fn retry(said: Said) -> Problem {
    Problem { said, next: Next::Retry }
}

fn never(said: Said) -> Problem {
    Problem { said, next: Next::Never }
}

fn not_covered(area: &Area) -> Said {
    Said::new("place-not-covered").with("area", label(area))
}

fn no_streets(area: &Area) -> Said {
    Said::new("place-no-streets").with("area", label(area))
}

/// What the server's refusal of `area`'s streets is to the person.
fn refused(failure: AreaFailure, area: &Area) -> Problem {
    match failure {
        AreaFailure::NotCovered => never(not_covered(area)),
        AreaFailure::NoRoads => never(no_streets(area)),
        AreaFailure::DataGone { current } => Problem { said: Said::new("place-area-gone").with("area", label(area)), next: Next::UseCurrent(current) },
        AreaFailure::Busy => retry(Said::new("place-area-busy")),
        AreaFailure::TooMany => retry(Said::new("place-area-too-many")),
        AreaFailure::Timeout => retry(Said::new("place-area-timeout")),
        AreaFailure::Unavailable => retry(Said::new("place-area-unavailable")),
        AreaFailure::Network => retry(Said::new("place-area-offline")),
    }
}

/// Whether the streets of a dated place are kept as this build's importer makes them: the data of a date does not
/// change, so only another importer would make other streets of it.
pub fn is_current(store: &CityStore) -> bool {
    store.has_network() && store.checksum().as_deref().and_then(importer_of) == Some(IMPORTER_VERSION)
}

/// What is asked of the world's services, one thing at a time, with the answer handed on.
#[derive(Clone)]
pub struct Loader {
    ports: Ports,
}

impl Loader {
    pub fn new(ports: Ports) -> Loader {
        Loader { ports }
    }

    /// Makes sure the store holds the street network of its area: the roads are fetched, cut out and kept, unless
    /// they already are.
    ///
    /// Where the roads come from: for a place with the date of its data, the server, which imports them
    /// (`Ports::areas`). For one without, the tile of the metropolitan area's data whose core holds the place, and
    /// every other tile there is whose core the place's box reaches; a place no tile holds is not covered.
    ///
    /// Roads that are kept stand. Those of a dated place are asked for again only when another importer than this
    /// one made them. The others are read again when the tile index gives a checksum for the tile that holds the
    /// place and it is not the one they were made from. Roads that cannot be had, or read, leave those that are
    /// kept as they are.
    pub fn load(&self, store: &CityStore, done: impl FnOnce(Result<(), Problem>) + 'static) {
        match &store.area().data {
            Some(data) => self.load_dated(store, data, done),
            None => self.load_tiles(store, done),
        }
    }

    fn load_dated(&self, store: &CityStore, data: &str, done: impl FnOnce(Result<(), Problem>) + 'static) {
        let area = store.area().clone();
        let kept = store.has_network();
        if is_current(store) {
            return done(Ok(()));
        }
        let store = store.clone();
        self.ports.areas.find(
            area.lat,
            area.lon,
            data,
            Box::new(move |answer| {
                let result = match answer {
                    Ok(streets) => keep(&["api/area".to_string()], vec![Ok(streets.tile)], &area, &store, Some(&streets.checksum)),
                    Err(failure) => Err(refused(failure, &area)),
                };
                // whatever came of it, there are roads
                done(if kept { Ok(()) } else { result })
            }),
        );
    }

    fn load_tiles(&self, store: &CityStore, done: impl FnOnce(Result<(), Problem>) + 'static) {
        let area = store.area().clone();
        let dir = tiles_of(&area);
        let kept = store.has_network();
        let (this, store) = (self.clone(), store.clone());
        self.ports.fetcher.fetch(
            &tiles::index_url(dir),
            None,
            Box::new(move |index| {
                let index = match index.map(|body| tiles::Index::parse(&body, dir)) {
                    Ok(Ok(index)) => index,
                    // whatever comes of it, there are roads
                    _ if kept => return done(Ok(())),
                    Ok(Err(why)) => return done(Err(retry(why))),
                    // without the index nothing tells whether the place is covered
                    Err(_) => return done(Err(retry(not_covered(&area)))),
                };
                if index.tile_at(area.lat, area.lon).is_none() {
                    return done(if kept { Ok(()) } else { Err(never(not_covered(&area))) });
                }
                let checksum = index.checksum_at(area.lat, area.lon);
                if !kept {
                    return this.read(&index, area, store, checksum, done);
                }
                if checksum.is_none() || store.checksum() == checksum {
                    return done(Ok(()));
                }
                // whatever comes of it, there are roads
                this.read(&index, area, store, checksum, move |_| done(Ok(())));
            }),
        );
    }

    /// Fetches every tile the area's box reaches, the one holding the place first, and keeps what lies in the box,
    /// with `checksum`, once they have all come.
    fn read(&self, index: &tiles::Index, area: Area, store: CityStore, checksum: Option<String>, done: impl FnOnce(Result<(), Problem>) + 'static) {
        let urls = index.tiles_touching(area.bounds());
        let answers: Rc<RefCell<Vec<Option<Fetched>>>> = Rc::new(RefCell::new(vec![None; urls.len()]));
        let done = Rc::new(RefCell::new(Some(done)));
        for (i, url) in urls.iter().enumerate() {
            let (answers, done, urls, area, store, checksum) = (answers.clone(), done.clone(), urls.clone(), area.clone(), store.clone(), checksum.clone());
            self.ports.fetcher.fetch(
                url,
                None,
                Box::new(move |fetched| {
                    let all = {
                        let mut answers = answers.borrow_mut();
                        answers[i] = Some(fetched);
                        if answers.iter().any(Option::is_none) {
                            return;
                        }
                        answers.drain(..).flatten().collect::<Vec<_>>()
                    };
                    let Some(done) = done.borrow_mut().take() else { return };
                    done(keep(&urls, all, &area, &store, checksum.as_deref()));
                }),
            );
        }
    }

    /// The roads around the store's place, for the map to draw as context: the centre line of each road of the tiles its
    /// box touches, as `[lon, lat]`, with what lies in the box taken out. Those kept with the roads the store holds
    /// (`CityStore::context`, kept by `load`) are given at once and nothing is fetched; with no roads kept the context
    /// is empty. Otherwise (roads kept by an earlier version, or a context the storage refused) they are fetched once
    /// from the tile index and the tiles and kept with the roads' checksum. `done` is called once, when every tile has
    /// answered; a tile that cannot be had or read is left out of what is given, and nothing is then kept; with no
    /// index, or a place no tile holds, the context is empty. A dated place has only the context kept from its own
    /// streets.
    pub fn context(&self, store: &CityStore, done: impl FnOnce(Vec<Vec<[f64; 2]>>) + 'static) {
        if let Some(kept) = store.context() {
            return done(kept);
        }
        if !store.has_network() || store.area().data.is_some() {
            return done(Vec::new());
        }
        let dir = tiles_of(store.area());
        let (fetcher, store) = (self.ports.fetcher.clone(), store.clone());
        self.ports.fetcher.fetch(
            &tiles::index_url(dir),
            None,
            Box::new(move |index| {
                let Ok(Ok(index)) = index.map(|body| tiles::Index::parse(&body, dir)) else { return done(Vec::new()) };
                let urls = index.tiles_touching(store.area().bounds());
                if urls.is_empty() {
                    return done(Vec::new());
                }
                let answers: Rc<RefCell<Vec<Option<Fetched>>>> = Rc::new(RefCell::new(vec![None; urls.len()]));
                let done = Rc::new(RefCell::new(Some(done)));
                for (i, url) in urls.iter().enumerate() {
                    let (answers, done, store) = (answers.clone(), done.clone(), store.clone());
                    fetcher.fetch(
                        url,
                        None,
                        Box::new(move |fetched| {
                            let all = {
                                let mut answers = answers.borrow_mut();
                                answers[i] = Some(fetched);
                                if answers.iter().any(Option::is_none) {
                                    return;
                                }
                                answers.drain(..).flatten().collect::<Vec<_>>()
                            };
                            let Some(done) = done.borrow_mut().take() else { return };
                            let (lines, whole) = around(all, &store.area().bounds().frame());
                            if whole {
                                // whether it is kept or not, it is drawn
                                store.keep_context(&lines, store.checksum().as_deref());
                            }
                            done(lines);
                        }),
                    );
                }
            }),
        );
    }
}

/// The roads of the tiles fetched, merged by id, outside `rect`, and whether every tile was in them: a tile that could
/// not be had, or read, or whose frame is not the first one's, is left out.
fn around(fetched: Vec<Fetched>, rect: &cityloom_streetsmodel::Frame) -> (Vec<Vec<[f64; 2]>>, bool) {
    let mut merged: Option<NetworkTile> = None;
    let mut whole = true;
    for fetched in fetched {
        let Some(tile) = fetched.ok().and_then(|bytes| serde_json::from_slice::<NetworkTile>(&bytes).ok()) else {
            whole = false;
            continue;
        };
        match &mut merged {
            None => merged = Some(tile),
            Some(m) if m.frame != tile.frame => whole = false,
            Some(m) => m.network.absorb(&tile.network),
        }
    }
    (merged.map_or_else(Vec::new, |m| m.network.lines_outside(&m.frame, rect)), whole)
}

/// Reads the tiles fetched from `urls`, merges them by id, and keeps what lies in the area's box with `checksum`.
fn keep(urls: &[String], fetched: Vec<Fetched>, area: &Area, store: &CityStore, checksum: Option<&str>) -> Result<(), Problem> {
    let mut merged: Option<NetworkTile> = None;
    for (url, fetched) in urls.iter().zip(fetched) {
        let bytes = fetched.map_err(|e| retry(Said::new("place-fetch-failed").with("area", label(area)).with("e", Arg::Text(e))))?;
        let tile: NetworkTile = serde_json::from_slice(&bytes).map_err(|e| retry(not_understood(e.to_string())))?;
        match &mut merged {
            None => merged = Some(tile),
            // the tiles of one area share its frame: one that does not is not of the same data
            Some(m) if m.frame != tile.frame => return Err(retry(not_understood(url.clone()))),
            Some(m) => m.network.absorb(&tile.network),
        }
    }
    let Some(tile) = merged else { return Err(never(not_covered(area))) };
    let network = tile.network.clip_to(&tile.frame, &area.bounds().frame());
    if network.roads.is_empty() {
        return Err(never(no_streets(area)));
    }
    if !store.keep_network_from(&network, checksum) {
        return Err(retry(Said::new("place-roads-not-kept")));
    }
    // the roads around the place, for the map; the roads are kept whether or not these are
    store.keep_context(&tile.network.lines_outside(&tile.frame, &area.bounds().frame()), checksum);
    Ok(())
}

/// What an area is called in a message: its name, or where it is when it has none. Data, not words of the app.
fn label(area: &Area) -> Arg {
    Arg::Text(if area.name.is_empty() { area.position() } else { area.name.clone() })
}

#[cfg(test)]
mod tests {
    use cityloom_streetsmodel::{IMPORTER_VERSION, Network, with_importer, with_importer_version};

    use super::*;
    use crate::city::store::{CONTEXT_KEY, NETWORK_KEY};
    use cityloom_util_place_model::area::default_area;
    use cityloom_util_place_model::tiles::testing::{AREA, INDEX, covering, tile};
    use cityloom_util_ports_model::ports::{AreaFailure, AreaStreets, FakeAreas, FakeFetcher, MemoryStorage, Ports, test_ports_full, test_ports_with_fetcher};

    type Seen<T> = Rc<RefCell<Option<T>>>;

    fn seen<T>() -> Seen<T> {
        Rc::new(RefCell::new(None))
    }

    /// What a loader said, in English.
    fn en(said: &Said) -> String {
        cityloom_util_text_model::said::say_now(
            &cityloom_util_text_model::word_testing::i18n_for(cityloom_util_text_model::i18n::Locale::En),
            cityloom_util_text_model::units::Units::Metres,
            said,
        )
    }

    /// What a loader said, in French.
    fn fr(said: &Said) -> String {
        cityloom_util_text_model::said::say_now(
            &cityloom_util_text_model::word_testing::i18n_for(cityloom_util_text_model::i18n::Locale::FrCa),
            cityloom_util_text_model::units::Units::Metres,
            said,
        )
    }

    /// The URLs asked and not yet answered, oldest first.
    fn urls(fetcher: &FakeFetcher) -> Vec<String> {
        fetcher.asked().into_iter().map(|(url, _)| url).collect()
    }

    /// The network kept for `area`, if one is.
    fn kept_network(ports: &Ports, area: &Area) -> Option<Network> {
        ports.storage.recall(&format!("{NETWORK_KEY}:{}", area.key())).map(|json| serde_json::from_str(&json).unwrap())
    }

    /// The name of each street of the city kept for `store`, in English.
    fn names(store: &CityStore) -> Vec<String> {
        let mut names: Vec<String> = store.open().view(0).edges.iter().map(|e| en(&e.called)).collect();
        names.sort();
        names.dedup();
        names
    }

    #[test]
    fn a_dated_area_with_no_name_is_called_by_its_position() {
        let area = Area::new("", 48.4489, -68.524).dated("2026-04-23");
        assert_eq!(label(&area), Arg::Text("48.4489,-68.5240".into()));
    }

    /// The places of tile 12_9 and of tiles 12_9 and 12_10, whose boxes reach 0.0036 degrees north and south.
    fn in_one_tile() -> Area {
        Area::new("Inland", 45.371, -74.078)
    }

    fn on_the_edge() -> Area {
        Area::new("Edgeton", 45.378, -74.078)
    }

    /// Tile 12_9: a street through the middle of `in_one_tile`, one across its box, one south of it, and one running
    /// north into 12_10, which that tile holds too.
    fn south() -> Vec<u8> {
        tile(
            &AREA,
            &[
                (1, "Inside Street", &[(45.371, -74.080), (45.371, -74.076)]),
                (2, "Across Street", &[(45.372, -74.090), (45.372, -74.070)]),
                (3, "Far Street", &[(45.364, -74.080), (45.364, -74.076)]),
                (4, "Shared Street", &[(45.373, -74.076), (45.385, -74.076)]),
            ],
        )
    }

    /// Tile 12_10: the street both tiles hold, and one in the north of `on_the_edge`'s box.
    fn north() -> Vec<u8> {
        tile(&AREA, &[(4, "Shared Street", &[(45.373, -74.076), (45.385, -74.076)]), (5, "North Street", &[(45.381, -74.080), (45.381, -74.076)])])
    }

    fn parsed(bytes: &[u8]) -> NetworkTile {
        serde_json::from_slice(bytes).unwrap()
    }

    /// A load of `area` begun on fresh ports: the ports, the fetcher, the store and what the load said.
    fn loading(area: Area) -> (Ports, Rc<FakeFetcher>, CityStore, Seen<Result<(), Problem>>) {
        let (ports, fetcher, ..) = test_ports_with_fetcher();
        let store = CityStore::for_area(ports.storage.clone(), area);
        let result = seen();
        let r = result.clone();
        Loader::new(ports.clone()).load(&store, move |x| *r.borrow_mut() = Some(x));
        (ports, fetcher, store, result)
    }

    #[test]
    fn a_toronto_place_reads_torontos_tiles_and_no_other() {
        let area = cityloom_util_place_model::area::metro("toronto").expect("Toronto is in the catalogue").start();
        let (index, tile) = covering(area.lat, area.lon, Some("t"), "Augusta Avenue");
        let (ports, fetcher, store, result) = loading(area.clone());
        assert_eq!(urls(&fetcher), ["data/metro-toronto/index.json"]);
        fetcher.answer(Ok(index.clone()));
        assert_eq!(urls(&fetcher), ["data/metro-toronto/0_0.json"]);
        fetcher.answer(Ok(tile.clone()));
        assert_eq!(result.borrow_mut().take(), Some(Ok(())));
        assert_eq!(names(&store), ["Augusta Avenue"]);
        assert!(fetcher.asked().is_empty());

        // the roads around it, where they were not kept with its roads
        ports.storage.remember(&format!("{CONTEXT_KEY}:{}", area.key()), "");
        let store = CityStore::for_area(ports.storage.clone(), area);
        Loader::new(ports).context(&store, |_| ());
        assert_eq!(urls(&fetcher), ["data/metro-toronto/index.json"]);
        fetcher.answer(Ok(index));
        assert_eq!(urls(&fetcher), ["data/metro-toronto/0_0.json"]);
    }

    #[test]
    fn a_toronto_place_whose_index_cannot_be_had_is_not_covered() {
        let area = cityloom_util_place_model::area::metro("toronto").expect("Toronto is in the catalogue").start();
        let (_, fetcher, _, result) = loading(area);
        fetcher.answer(Err("404".into()));
        let said = result.borrow_mut().take().expect("it is answered").unwrap_err().said;
        assert_eq!(said, Said::new("place-not-covered").with("area", Arg::Text("Kensington Market, Toronto".into())));
        assert!(fetcher.asked().is_empty(), "another city's tiles are not tried");
    }

    #[test]
    fn a_place_in_a_tile_is_cut_out_of_that_tile_and_kept_with_its_checksum() {
        let area = in_one_tile();
        let (ports, fetcher, store, result) = loading(area.clone());
        assert_eq!(urls(&fetcher), vec!["data/metro/index.json"]);
        fetcher.answer(Ok(INDEX.as_bytes().to_vec()));
        assert_eq!(urls(&fetcher), vec!["data/metro/12_9.json"]);
        assert!(result.borrow().is_none(), "nothing is done before the roads arrive");
        fetcher.answer(Ok(south()));
        assert_eq!(result.borrow_mut().take(), Some(Ok(())));
        assert!(fetcher.asked().is_empty(), "nothing more is asked: the roads come from the tile alone");
        let t = parsed(&south());
        assert_eq!(kept_network(&ports, &area), Some(t.network.clip_to(&t.frame, &area.bounds().frame())));
        assert_eq!(store.checksum(), Some(with_importer("new")));
        assert_eq!(names(&store), vec!["Across Street", "Inside Street", "Shared Street"], "Far Street is south of the box");
        assert_eq!(store.open().view(0).name, "Inland", "the city opens on the area");
    }

    #[test]
    fn a_place_whose_box_reaches_another_tile_is_read_from_both_with_each_road_once() {
        let area = on_the_edge();
        let (ports, fetcher, store, result) = loading(area.clone());
        fetcher.answer(Ok(INDEX.as_bytes().to_vec()));
        assert_eq!(urls(&fetcher), vec!["data/metro/12_9.json", "data/metro/12_10.json"], "the tile holding the place first");
        fetcher.answer(Ok(south()));
        assert!(result.borrow().is_none(), "the page waits for every tile");
        fetcher.answer(Ok(north()));
        assert_eq!(result.borrow_mut().take(), Some(Ok(())));
        let mut merged = parsed(&south());
        merged.network.absorb(&parsed(&north()).network);
        let kept = kept_network(&ports, &area).unwrap();
        assert_eq!(kept, merged.network.clip_to(&AREA, &area.bounds().frame()));
        let shared = kept.roads.iter().filter(|r| r.name == "Shared Street").count();
        assert_eq!(shared, 1, "the road both tiles hold is kept once");
        assert_eq!(names(&store), vec!["North Street", "Shared Street"], "Inside Street and Across Street are south of the box");
        assert_eq!(store.checksum(), Some(with_importer("new")), "the checksum of the tile holding the place");
    }

    #[test]
    fn a_place_no_tile_holds_is_not_covered_and_nothing_else_is_asked() {
        // no index, as where the tiles are not deployed; an index that does not list the place's tile
        let answers: [Result<Vec<u8>, String>; 2] = [Err("the server answered 404".into()), Ok(INDEX.as_bytes().to_vec())];
        for (i, answer) in answers.into_iter().enumerate() {
            let (_, fetcher, store, result) = loading(Area::new("Paris", 48.85, 2.35));
            fetcher.answer(answer);
            assert!(fetcher.asked().is_empty(), "case {i}: nothing more is asked");
            let message = result.borrow_mut().take().unwrap().unwrap_err().said;
            assert_eq!(en(&message), "CityLoom has no street data for Paris.", "case {i}");
            assert_eq!(fr(&message), "CityLoom n’a pas de données de rues pour Paris.", "case {i}");
            assert!(!store.has_network(), "case {i}");
        }
    }

    #[test]
    fn an_index_that_is_not_one_is_said() {
        let (_, fetcher, store, result) = loading(in_one_tile());
        fetcher.answer(Ok(b"<html>".to_vec()));
        assert!(fetcher.asked().is_empty());
        assert!(en(&result.borrow_mut().take().unwrap().unwrap_err().said).starts_with("The tile index was not understood ("));
        assert!(!store.has_network());
    }

    #[test]
    fn each_thing_that_goes_wrong_with_a_tile_is_said_and_nothing_is_kept() {
        let english =
            ["The roads of Edgeton could not be fetched (offline)", "The roads were not understood (", "The roads were not understood (data/metro/12_10.json)"];
        let french = [
            "Les rues de Edgeton n’ont pas pu être obtenues (offline)",
            "Les rues n’ont pas été comprises (",
            "Les rues n’ont pas été comprises (data/metro/12_10.json)",
        ];
        let elsewhere = cityloom_streetsmodel::Frame { south: 45.0, ..AREA };
        for step in 0..3 {
            let (_, fetcher, store, result) = loading(on_the_edge());
            fetcher.answer(Ok(INDEX.as_bytes().to_vec()));
            fetcher.answer(Ok(south()));
            match step {
                0 => fetcher.answer(Err("offline".into())),
                1 => fetcher.answer(Ok(b"{not json".to_vec())),
                _ => fetcher.answer(Ok(tile(&elsewhere, &[(5, "North Street", &[(45.381, -74.080), (45.381, -74.076)])]))),
            };
            assert!(fetcher.asked().is_empty(), "step {step}: nothing more is asked");
            let message = result.borrow_mut().take().unwrap().unwrap_err().said;
            assert!(en(&message).starts_with(english[step]), "step {step}: {}", en(&message));
            assert!(fr(&message).starts_with(french[step]), "step {step}: {}", fr(&message));
            assert!(!store.has_network(), "step {step}: {message:?}");
        }
    }

    #[test]
    fn a_place_whose_tile_has_no_roads_in_its_box_is_said_and_not_kept() {
        let (_, fetcher, store, result) = loading(Area::new("Mid-field", 45.371, -74.078));
        fetcher.answer(Ok(INDEX.as_bytes().to_vec()));
        fetcher.answer(Ok(tile(&AREA, &[(3, "Far Street", &[(45.364, -74.080), (45.364, -74.076)])])));
        let message = result.borrow_mut().take().unwrap().unwrap_err().said;
        assert_eq!(en(&message), "OpenStreetMap has no streets around Mid-field");
        assert_eq!(fr(&message), "OpenStreetMap n’a aucune rue autour de Mid-field");
        assert!(!store.has_network());
    }

    #[test]
    fn blocked_storage_is_said_and_not_taken_for_success() {
        let (mut ports, fetcher, ..) = test_ports_with_fetcher();
        let storage = Rc::new(MemoryStorage::default());
        ports.storage = storage.clone();
        let store = CityStore::for_area(ports.storage.clone(), in_one_tile());
        storage.blocked(true);
        let result = seen();
        let r = result.clone();
        Loader::new(ports).load(&store, move |x| *r.borrow_mut() = Some(x));
        fetcher.answer(Ok(INDEX.as_bytes().to_vec()));
        fetcher.answer(Ok(south()));
        assert_eq!(en(&result.borrow_mut().take().unwrap().unwrap_err().said), "The roads could not be kept: storage is blocked or full");
    }

    #[test]
    fn the_default_area_is_read_like_any_other_from_its_tile() {
        let d = default_area();
        let (index, tile) = covering(d.lat, d.lon, None, "Rue Rachel");
        let (_, fetcher, store, result) = loading(d);
        fetcher.answer(Ok(index));
        assert_eq!(urls(&fetcher), vec!["data/metro/0_0.json"]);
        fetcher.answer(Ok(tile));
        assert_eq!(result.borrow_mut().take(), Some(Ok(())));
        assert_eq!(names(&store), vec!["Rue Rachel"]);
        assert_eq!(store.checksum(), None, "the index gave no checksum");
    }

    /// The network an area was kept with before the load: one street, Only Street.
    fn kept_before() -> Vec<u8> {
        let (_, tile) = covering(1.0, 2.0, None, "Only Street");
        tile
    }

    /// What `kept_from` gives back: the fetcher, the store and what the load said.
    type Kept = (Rc<FakeFetcher>, CityStore, Seen<Result<(), Problem>>);

    /// Testville with its network kept as made from a tile that had `checksum`, and its load begun.
    fn kept_from(checksum: Option<&str>) -> Kept {
        let (ports, fetcher, ..) = test_ports_with_fetcher();
        let area = Area::new("Testville", 1.0, 2.0);
        let store = CityStore::for_area(ports.storage.clone(), area.clone());
        let t = parsed(&kept_before());
        assert!(store.keep_network_from(&t.network.clip_to(&t.frame, &area.bounds().frame()), checksum));
        let result = seen();
        let r = result.clone();
        Loader::new(ports).load(&store, move |x| *r.borrow_mut() = Some(x));
        (fetcher, store, result)
    }

    /// The index of Testville's tile, whose checksum is `new`, and that tile, whose street is now `name`.
    fn testville_now(name: &str) -> (Vec<u8>, Vec<u8>) {
        covering(1.0, 2.0, Some("new"), name)
    }

    #[test]
    fn an_area_already_kept_is_not_read_again_while_its_tile_is_the_same() {
        let (fetcher, store, result) = kept_from(Some(&with_importer("new")));
        assert_eq!(urls(&fetcher), vec!["data/metro/index.json"]);
        fetcher.answer(Ok(testville_now("Changed Street").0));
        assert!(fetcher.asked().is_empty(), "only the index is asked: the tile is not fetched again");
        assert_eq!(result.borrow_mut().take(), Some(Ok(())));
        assert_eq!(store.checksum(), Some(with_importer("new")));
        assert_eq!(names(&store), vec!["Only Street"]);
    }

    #[test]
    fn an_area_whose_tile_has_changed_is_read_again_and_keeps_the_new_checksum() {
        let (fetcher, store, result) = kept_from(Some("old"));
        let (index, tile) = testville_now("Changed Street");
        fetcher.answer(Ok(index));
        assert_eq!(urls(&fetcher), vec!["data/metro/0_0.json"]);
        assert!(result.borrow().is_none(), "the page waits for the new roads");
        fetcher.answer(Ok(tile));
        assert_eq!(result.borrow_mut().take(), Some(Ok(())));
        assert_eq!(store.checksum(), Some(with_importer("new")));
        assert_eq!(names(&store), vec!["Changed Street"]);
    }

    #[test]
    fn an_area_made_by_an_earlier_importer_or_before_checksums_were_is_read_again_once() {
        // what an earlier version kept: the tile's checksum as the index gives it, with no importer version; and nothing
        for checksum in [Some("new"), None] {
            let (fetcher, store, result) = kept_from(checksum);
            let (index, tile) = testville_now("Only Street");
            fetcher.answer(Ok(index));
            assert_eq!(urls(&fetcher), vec!["data/metro/0_0.json"], "{checksum:?}");
            fetcher.answer(Ok(tile));
            assert_eq!(result.borrow_mut().take(), Some(Ok(())), "{checksum:?}");
            assert_eq!(store.checksum(), Some(with_importer("new")), "{checksum:?}: kept as made by this importer, not read again");
        }
    }

    #[test]
    fn an_area_is_kept_as_it_is_when_nothing_says_its_data_changed_or_it_cannot_be_checked() {
        // no index, an index that is not one, a place no tile holds, and an index with no checksums
        let answers: [Result<Vec<u8>, String>; 4] = [
            Err("offline".into()),
            Ok(b"<html>".to_vec()),
            Ok(br#"{"lon0":50.0,"lat0":50.0,"dlon":0.0257,"dlat":0.018,"tiles":["0_0"],"checksums":{"0_0":"x"}}"#.to_vec()),
            Ok(covering(1.0, 2.0, None, "Changed Street").0),
        ];
        for (i, answer) in answers.into_iter().enumerate() {
            let (fetcher, store, result) = kept_from(Some("old"));
            fetcher.answer(answer);
            assert!(fetcher.asked().is_empty(), "case {i}: nothing more is asked");
            assert_eq!(result.borrow_mut().take(), Some(Ok(())), "case {i}");
            assert_eq!(store.checksum().as_deref(), Some("old"), "case {i}");
        }
    }

    #[test]
    fn a_refresh_that_fails_leaves_the_roads_that_are_kept() {
        // a tile that cannot be had, one that is not a tile, and one with no roads in the box
        let empty = tile(&AREA, &[]);
        let answers: [Result<Vec<u8>, String>; 3] = [Err("the server answered 404".into()), Ok(b"{not json".to_vec()), Ok(empty)];
        for (step, answer) in answers.into_iter().enumerate() {
            let (fetcher, store, result) = kept_from(Some("old"));
            fetcher.answer(Ok(testville_now("Changed Street").0));
            fetcher.answer(answer);
            assert!(fetcher.asked().is_empty(), "step {step}: nothing more is asked");
            assert_eq!(result.borrow_mut().take(), Some(Ok(())), "step {step}");
            assert_eq!(store.checksum().as_deref(), Some("old"), "step {step}");
            assert_eq!(names(&store), vec!["Only Street"], "step {step}");
        }
    }

    // ---- the roads around the place ----

    /// The lines of the roads around a place, as `Loader::context` gives them.
    type Lines = Vec<Vec<[f64; 2]>>;

    /// What `asking_context` gives back: the ports, the fetcher, the store and every context it was given.
    type Asking = (Ports, Rc<FakeFetcher>, CityStore, Rc<RefCell<Vec<Lines>>>);

    /// The context of `store` asked for on `ports`: every context it was given.
    fn asking_context_on(ports: &Ports, store: &CityStore) -> Rc<RefCell<Vec<Lines>>> {
        let given = Rc::new(RefCell::new(Vec::new()));
        let g = given.clone();
        Loader::new(ports.clone()).context(store, move |lines| g.borrow_mut().push(lines));
        given
    }

    /// The context of `area` asked for on fresh ports, with the area's roads kept (as a tile of this importer made
    /// them) and no context.
    fn asking_context(area: &Area) -> Asking {
        let (ports, fetcher, ..) = test_ports_with_fetcher();
        let store = CityStore::for_area(ports.storage.clone(), area.clone());
        let t = parsed(&south());
        assert!(store.keep_network_from(&t.network.clip_to(&t.frame, &area.bounds().frame()), Some(&with_importer("new"))));
        let given = asking_context_on(&ports, &store);
        (ports, fetcher, store, given)
    }

    /// Whether a point in degrees lies strictly inside the box of `area`.
    fn inside(area: &Area, [lon, lat]: [f64; 2]) -> bool {
        let b = area.bounds().frame();
        b.west < lon && lon < b.east && b.south < lat && lat < b.north
    }

    /// Whether a point in degrees, rounded to six decimals as the context is kept, lies inside the box of `area` by
    /// more than that rounding: a road cut on the box's edge may end a hair inside it once rounded.
    fn inside_beyond_rounding(area: &Area, [lon, lat]: [f64; 2]) -> bool {
        let (b, hair) = (area.bounds().frame(), 1e-6);
        b.west + hair < lon && lon < b.east - hair && b.south + hair < lat && lat < b.north - hair
    }

    /// How many lines hold a point within a hair of (`lat`, `lon`).
    fn lines_through(lines: &Lines, lat: f64, lon: f64) -> usize {
        lines.iter().filter(|l| l.iter().any(|p| (p[0] - lon).abs() < 1e-7 && (p[1] - lat).abs() < 1e-7)).count()
    }

    /// `lines` with each coordinate rounded to six decimals, as the context is kept.
    fn rounded(lines: &Lines) -> Lines {
        let r6 = |v: f64| (v * 1e6).round() / 1e6;
        lines.iter().map(|l| l.iter().map(|p| [r6(p[0]), r6(p[1])]).collect()).collect()
    }

    /// The roads around `on_the_edge`, as tiles 12_9 and 12_10 hold them.
    fn around_the_edge() -> Lines {
        let mut merged = parsed(&south());
        merged.network.absorb(&parsed(&north()).network);
        merged.network.lines_outside(&AREA, &on_the_edge().bounds().frame())
    }

    /// The context record kept for `area`, as stored.
    fn kept_context(ports: &Ports, area: &Area) -> Option<String> {
        ports.storage.recall(&format!("{CONTEXT_KEY}:{}", area.key()))
    }

    /// The checksum a context record of `area` was kept with.
    fn context_checksum(ports: &Ports, area: &Area) -> serde_json::Value {
        let raw: serde_json::Value = serde_json::from_str(&kept_context(ports, area).expect("a context kept")).unwrap();
        raw["checksum"].clone()
    }

    /// Roads around Testville that are none of its tile's.
    fn elsewhere_lines() -> Lines {
        vec![vec![[2.5, 1.5], [2.6, 1.6]]]
    }

    /// Testville with its network kept as made from a tile that had `checksum` and a context kept with the same, and its
    /// load begun: the ports, the fetcher, the store and what the load said.
    fn kept_with_context(checksum: &str) -> (Ports, Rc<FakeFetcher>, CityStore, Seen<Result<(), Problem>>) {
        let (ports, fetcher, ..) = test_ports_with_fetcher();
        let area = Area::new("Testville", 1.0, 2.0);
        let store = CityStore::for_area(ports.storage.clone(), area.clone());
        let t = parsed(&kept_before());
        assert!(store.keep_network_from(&t.network.clip_to(&t.frame, &area.bounds().frame()), Some(checksum)));
        assert!(store.keep_context(&elsewhere_lines(), Some(checksum)));
        let result = seen();
        let r = result.clone();
        Loader::new(ports.clone()).load(&store, move |x| *r.borrow_mut() = Some(x));
        (ports, fetcher, store, result)
    }

    /// The index of Testville's tile, whose checksum is `new`, and that tile, whose one street now runs from the place
    /// out across the east edge of its box.
    fn testville_reaching_out() -> (Vec<u8>, Vec<u8>) {
        let (index, _) = covering(1.0, 2.0, Some("new"), "Long Street");
        let frame = cityloom_streetsmodel::Frame { south: 1.0 - 0.015, west: 2.0 - 0.02, north: 1.0 + 0.015, east: 2.0 + 0.02 };
        (index, tile(&frame, &[(1, "Long Street", &[(1.0, 1.999), (1.0, 2.015)])]))
    }

    #[test]
    fn the_context_asks_the_index_then_every_tile_the_box_touches_and_nothing_else() {
        let (_, fetcher, _, given) = asking_context(&on_the_edge());
        assert_eq!(urls(&fetcher), vec!["data/metro/index.json"]);
        fetcher.answer(Ok(INDEX.as_bytes().to_vec()));
        assert_eq!(urls(&fetcher), vec!["data/metro/12_9.json", "data/metro/12_10.json"], "the tiles the place's box touches");
        fetcher.answer(Ok(south()));
        fetcher.answer(Ok(north()));
        assert!(fetcher.asked().is_empty(), "nothing more is asked");
        assert_eq!(given.borrow().len(), 1);
    }

    #[test]
    fn the_context_is_given_once_every_tile_has_answered() {
        let (_, fetcher, _, given) = asking_context(&on_the_edge());
        fetcher.answer(Ok(INDEX.as_bytes().to_vec()));
        fetcher.answer(Ok(south()));
        assert!(given.borrow().is_empty(), "the context waits for every tile");
        fetcher.answer(Ok(north()));
        assert_eq!(given.borrow().len(), 1, "given once");
    }

    #[test]
    fn the_context_is_the_roads_outside_the_box_merged_by_id_and_nothing_inside() {
        let area = on_the_edge();
        let (_, fetcher, store, given) = asking_context(&area);
        fetcher.answer(Ok(INDEX.as_bytes().to_vec()));
        fetcher.answer(Ok(south()));
        fetcher.answer(Ok(north()));
        let given = given.borrow();
        let [lines] = &given[..] else { panic!("one context: {given:?}") };
        assert_eq!(*lines, around_the_edge());
        assert!(!lines.is_empty());
        assert!(lines.iter().flatten().all(|&p| !inside(&area, p)), "nothing inside the place's box: {lines:?}");
        assert_eq!(lines_through(lines, 45.381, -74.080), 0, "North Street lies in the box");
        assert_eq!(lines_through(lines, 45.385, -74.076), 1, "the part of Shared Street north of the box, once");
        assert_eq!(lines_through(lines, 45.373, -74.076), 1, "the part of Shared Street south of the box, once");
        assert_eq!(store.context(), Some(rounded(lines)), "kept, to six decimals");
    }

    #[test]
    fn a_tile_that_fails_or_cannot_be_read_is_left_out_of_the_context() {
        let area = on_the_edge();
        let elsewhere = cityloom_streetsmodel::Frame { south: 45.0, ..AREA };
        let only_south = parsed(&south()).network.lines_outside(&AREA, &area.bounds().frame());
        assert!(!only_south.is_empty());
        let answers: [Result<Vec<u8>, String>; 3] =
            [Err("offline".into()), Ok(b"{not json".to_vec()), Ok(tile(&elsewhere, &[(5, "North Street", &[(45.381, -74.080), (45.381, -74.076)])]))];
        for (step, answer) in answers.into_iter().enumerate() {
            let (ports, fetcher, store, given) = asking_context(&area);
            fetcher.answer(Ok(INDEX.as_bytes().to_vec()));
            fetcher.answer(Ok(south()));
            fetcher.answer(answer);
            assert!(fetcher.asked().is_empty(), "step {step}: nothing more is asked");
            assert_eq!(*given.borrow(), vec![only_south.clone()], "step {step}: the roads of the tile that came, once");
            assert_eq!(store.context(), None, "step {step}: nothing partial is kept");
            assert_eq!(kept_context(&ports, &area), None, "step {step}");
        }
    }

    #[test]
    fn a_place_not_covered_or_an_index_not_had_gives_no_context_and_asks_nothing_more() {
        // no index, and an index that is not one, over roads kept
        let answers: [Result<Vec<u8>, String>; 2] = [Err("the server answered 404".into()), Ok(b"<html>".to_vec())];
        for (i, answer) in answers.into_iter().enumerate() {
            let area = on_the_edge();
            let (ports, fetcher, store, given) = asking_context(&area);
            fetcher.answer(answer);
            assert!(fetcher.asked().is_empty(), "case {i}: nothing more is asked");
            assert_eq!(*given.borrow(), vec![Lines::new()], "case {i}: an empty context, once");
            assert_eq!((store.context(), kept_context(&ports, &area)), (None, None), "case {i}: nothing kept");
        }
        // a place no tile holds, whose roads are not kept: nothing is asked at all
        let (ports, fetcher, ..) = test_ports_with_fetcher();
        let store = CityStore::for_area(ports.storage.clone(), Area::new("Paris", 48.85, 2.35));
        let given = asking_context_on(&ports, &store);
        assert!(fetcher.asked().is_empty(), "nothing asked");
        assert_eq!(*given.borrow(), vec![Lines::new()], "an empty context, at once");
        assert_eq!(store.context(), None);
    }

    #[test]
    fn a_load_that_reads_the_tiles_keeps_the_roads_around_the_place_with_their_checksum() {
        let area = on_the_edge();
        let (ports, fetcher, store, result) = loading(area.clone());
        fetcher.answer(Ok(INDEX.as_bytes().to_vec()));
        fetcher.answer(Ok(south()));
        fetcher.answer(Ok(north()));
        assert_eq!(result.borrow_mut().take(), Some(Ok(())));
        let context = store.context().expect("the roads around the place are kept with the roads");
        assert_eq!(context, rounded(&around_the_edge()));
        assert!(!context.is_empty());
        assert!(context.iter().flatten().all(|&p| !inside_beyond_rounding(&area, p)), "nothing inside the place's box: {context:?}");
        assert_eq!(context_checksum(&ports, &area), serde_json::json!(with_importer("new")), "with the checksum of the roads kept");
    }

    #[test]
    fn a_load_that_reads_no_tile_leaves_the_context_as_it_was() {
        let not_covering = br#"{"lon0":50.0,"lat0":50.0,"dlon":0.0257,"dlat":0.018,"tiles":["0_0"],"checksums":{"0_0":"x"}}"#.to_vec();
        // the same checksum, no index, and a place no tile holds
        let answers: [Result<Vec<u8>, String>; 3] = [Ok(testville_reaching_out().0), Err("offline".into()), Ok(not_covering)];
        for (i, answer) in answers.into_iter().enumerate() {
            let (ports, fetcher, store, result) = kept_with_context(&with_importer("new"));
            let before = kept_context(&ports, store.area());
            assert!(before.is_some(), "case {i}");
            fetcher.answer(answer);
            assert!(fetcher.asked().is_empty(), "case {i}: only the index is asked");
            assert_eq!(result.borrow_mut().take(), Some(Ok(())), "case {i}");
            assert_eq!(kept_context(&ports, store.area()), before, "case {i}: the context kept is as it was");
            assert_eq!(store.context(), Some(elsewhere_lines()), "case {i}");
        }
    }

    #[test]
    fn a_refresh_that_fails_leaves_the_context_kept() {
        // a tile that cannot be had, one that is not a tile, and one with no roads in the box
        let answers: [Result<Vec<u8>, String>; 3] = [Err("the server answered 404".into()), Ok(b"{not json".to_vec()), Ok(tile(&AREA, &[]))];
        for (step, answer) in answers.into_iter().enumerate() {
            let (ports, fetcher, store, result) = kept_with_context("old");
            let before = kept_context(&ports, store.area());
            fetcher.answer(Ok(testville_reaching_out().0));
            fetcher.answer(answer);
            assert!(fetcher.asked().is_empty(), "step {step}: nothing more is asked");
            assert_eq!(result.borrow_mut().take(), Some(Ok(())), "step {step}");
            assert_eq!(kept_context(&ports, store.area()), before, "step {step}: the context kept is as it was");
            assert_eq!(store.context(), Some(elsewhere_lines()), "step {step}");
        }
    }

    #[test]
    fn a_load_that_reads_again_for_a_changed_tile_keeps_its_new_context() {
        let (ports, fetcher, store, result) = kept_with_context("old");
        let (index, tile) = testville_reaching_out();
        fetcher.answer(Ok(index));
        assert_eq!(urls(&fetcher), vec!["data/metro/0_0.json"]);
        fetcher.answer(Ok(tile.clone()));
        assert_eq!(result.borrow_mut().take(), Some(Ok(())));
        assert_eq!(store.checksum(), Some(with_importer("new")));
        let t = parsed(&tile);
        let now = rounded(&t.network.lines_outside(&t.frame, &store.area().bounds().frame()));
        assert!(!now.is_empty(), "Long Street runs out of the box");
        assert_eq!(store.context(), Some(now), "the new tile's roads around the place");
        assert_eq!(context_checksum(&ports, store.area()), serde_json::json!(with_importer("new")));
    }

    #[test]
    fn a_context_that_cannot_be_kept_does_not_fail_the_load() {
        let area = on_the_edge();
        let (mut ports, fetcher, ..) = test_ports_with_fetcher();
        let storage = Rc::new(MemoryStorage::default());
        storage.refuse(&format!("{CONTEXT_KEY}:{}", area.key()));
        ports.storage = storage.clone();
        let store = CityStore::for_area(ports.storage.clone(), area.clone());
        let result = seen();
        let r = result.clone();
        Loader::new(ports.clone()).load(&store, move |x| *r.borrow_mut() = Some(x));
        fetcher.answer(Ok(INDEX.as_bytes().to_vec()));
        fetcher.answer(Ok(south()));
        fetcher.answer(Ok(north()));
        assert_eq!(result.borrow_mut().take(), Some(Ok(())));
        assert!(kept_network(&ports, &area).is_some(), "the roads are kept");
        assert_eq!(store.checksum(), Some(with_importer("new")));
        assert_eq!(store.context(), None);
    }

    #[test]
    fn the_context_kept_with_the_roads_is_given_at_once_and_nothing_is_asked() {
        let (ports, fetcher, store, result) = loading(on_the_edge());
        fetcher.answer(Ok(INDEX.as_bytes().to_vec()));
        fetcher.answer(Ok(south()));
        fetcher.answer(Ok(north()));
        assert_eq!(result.borrow_mut().take(), Some(Ok(())));
        let kept = store.context().expect("kept by the load");
        let given = asking_context_on(&ports, &store);
        assert_eq!(*given.borrow(), vec![kept], "given at once");
        assert!(fetcher.asked().is_empty(), "nothing asked");
    }

    #[test]
    fn roads_kept_without_their_context_have_it_fetched_once_and_kept() {
        let area = on_the_edge();
        let (ports, fetcher, store, given) = asking_context(&area);
        fetcher.answer(Ok(INDEX.as_bytes().to_vec()));
        fetcher.answer(Ok(south()));
        fetcher.answer(Ok(north()));
        let first = given.borrow()[..].to_vec();
        assert_eq!(first, vec![around_the_edge()]);
        assert_eq!(store.context(), Some(rounded(&first[0])), "kept");
        assert_eq!(context_checksum(&ports, &area), serde_json::json!(with_importer("new")), "with the checksum of the roads kept");

        let again = asking_context_on(&ports, &store);
        assert!(fetcher.asked().is_empty(), "nothing more is asked");
        assert_eq!(*again.borrow(), vec![rounded(&first[0])], "the same roads, as kept");
    }

    #[test]
    fn a_context_made_with_other_roads_is_fetched_again() {
        let area = on_the_edge();
        let (ports, fetcher, ..) = test_ports_with_fetcher();
        let store = CityStore::for_area(ports.storage.clone(), area.clone());
        let t = parsed(&south());
        assert!(store.keep_network_from(&t.network.clip_to(&t.frame, &area.bounds().frame()), Some(&with_importer("new"))));
        assert!(store.keep_context(&elsewhere_lines(), Some("old")));
        let given = asking_context_on(&ports, &store);
        assert_eq!(urls(&fetcher), vec!["data/metro/index.json"]);
        fetcher.answer(Ok(INDEX.as_bytes().to_vec()));
        assert_eq!(urls(&fetcher), vec!["data/metro/12_9.json", "data/metro/12_10.json"]);
        fetcher.answer(Ok(south()));
        fetcher.answer(Ok(north()));
        assert_eq!(*given.borrow(), vec![around_the_edge()]);
        assert_eq!(context_checksum(&ports, &area), serde_json::json!(with_importer("new")), "kept with the network's checksum");
        assert_eq!(store.context(), Some(rounded(&around_the_edge())));
    }

    // ---- a place with the date of its data, whose streets the server imports ----

    fn rimouski() -> Area {
        Area::new("Rimouski", 48.4489, -68.524).dated("2026-04-23")
    }

    /// The server's answer for `rimouski`: a street through its middle that runs on out of its box.
    fn rimouski_streets(importer: u32) -> AreaStreets {
        let frame = cityloom_streetsmodel::Frame { south: 48.43, west: -68.56, north: 48.47, east: -68.49 };
        let tile = tile(&frame, &[(1, "Rue Saint-Germain", &[(48.4489, -68.525), (48.4489, -68.500)])]);
        AreaStreets { tile, checksum: with_importer_version("2026-04-23", importer) }
    }

    /// What `dated` gives back: the ports, the server, the fetcher, the store and what the load said.
    type Dated = (Ports, Rc<FakeAreas>, Rc<FakeFetcher>, CityStore, Seen<Result<(), Problem>>);

    /// A load of `area` begun on fresh ports, with its roads first kept with `kept` as their checksum, if one is given.
    fn dated(area: Area, kept: Option<&str>) -> Dated {
        let t = test_ports_full();
        let (mut ports, fetcher) = (t.ports, Rc::new(FakeFetcher::default()));
        ports.fetcher = fetcher.clone();
        let store = CityStore::for_area(ports.storage.clone(), area.clone());
        if let Some(checksum) = kept {
            let t = parsed(&kept_before());
            assert!(store.keep_network_from(&t.network, Some(checksum)));
        }
        let result = seen();
        let r = result.clone();
        Loader::new(ports.clone()).load(&store, move |x| *r.borrow_mut() = Some(x));
        (ports, t.areas, fetcher, store, result)
    }

    #[test]
    fn a_dated_place_asks_the_server_with_its_date_and_no_tile() {
        let area = rimouski();
        let (ports, areas, fetcher, store, result) = dated(area.clone(), None);
        assert_eq!(areas.calls(), [("48.4489,-68.5240".to_string(), "2026-04-23".to_string())]);
        assert!(fetcher.asked().is_empty());
        assert!(result.borrow().is_none(), "nothing is done before the streets arrive");
        let streets = rimouski_streets(IMPORTER_VERSION);
        assert!(areas.answer(Ok(streets.clone())));
        assert_eq!(result.borrow_mut().take(), Some(Ok(())));
        let t = parsed(&streets.tile);
        assert_eq!(kept_network(&ports, &area), Some(t.network.clip_to(&t.frame, &area.bounds().frame())));
        assert_eq!(store.checksum(), Some(streets.checksum));
        assert_eq!(store.context(), Some(rounded(&t.network.lines_outside(&t.frame, &area.bounds().frame()))));
        assert!(fetcher.asked().is_empty() && areas.calls().is_empty());
    }

    #[test]
    fn a_dated_place_inside_montreals_box_still_asks_the_server() {
        let area = in_one_tile().dated("2026-04-23");
        assert!(cityloom_util_place_model::area::is_montreal(&area));
        let (_, areas, fetcher, ..) = dated(area, None);
        assert_eq!(areas.calls().len(), 1);
        assert!(fetcher.asked().is_empty());
    }

    #[test]
    fn a_place_without_a_date_never_asks_the_server() {
        for area in [in_one_tile(), Area::new("Rimouski", 48.4489, -68.524)] {
            let (_, areas, fetcher, ..) = dated(area.clone(), None);
            assert_eq!(urls(&fetcher), ["data/metro/index.json"], "{area:?}");
            fetcher.answer(Ok(INDEX.as_bytes().to_vec()));
            assert!(areas.calls().is_empty(), "{area:?}");
        }
    }

    #[test]
    fn streets_kept_by_this_importer_are_not_asked_for_again() {
        let kept = with_importer("2026-04-23");
        let (_, areas, fetcher, store, result) = dated(rimouski(), Some(&kept));
        assert!(areas.calls().is_empty() && fetcher.asked().is_empty());
        assert_eq!(result.borrow_mut().take(), Some(Ok(())));
        assert_eq!(names(&store), ["Only Street"]);
    }

    #[test]
    fn streets_kept_by_an_older_importer_are_asked_for_again() {
        let kept = with_importer_version("2026-04-23", IMPORTER_VERSION - 1);
        let (_, areas, _, store, result) = dated(rimouski(), Some(&kept));
        assert_eq!(areas.calls().len(), 1);
        areas.answer(Ok(rimouski_streets(IMPORTER_VERSION)));
        assert_eq!(result.borrow_mut().take(), Some(Ok(())));
        assert_eq!(store.checksum(), Some(with_importer("2026-04-23")));
        assert_eq!(names(&store), ["Rue Saint-Germain"]);
    }

    #[test]
    fn streets_of_an_older_importer_stand_when_they_cannot_be_had_again() {
        let kept = with_importer_version("2026-04-23", IMPORTER_VERSION - 1);
        let not_a_tile = AreaStreets { tile: b"{not json".to_vec(), checksum: with_importer("2026-04-23") };
        let answers = [Err(AreaFailure::Network), Err(AreaFailure::DataGone { current: "2026-12-22".into() }), Ok(not_a_tile)];
        for answer in answers {
            let (_, areas, _, store, result) = dated(rimouski(), Some(&kept));
            areas.answer(answer.clone());
            assert_eq!(result.borrow_mut().take(), Some(Ok(())), "{answer:?}");
            assert_eq!(store.checksum(), Some(kept.clone()), "{answer:?}");
            assert_eq!(names(&store), ["Only Street"], "{answer:?}");
        }
    }

    #[test]
    fn each_failure_says_what_can_be_done() {
        let streets = |tile: Vec<u8>| Ok(AreaStreets { tile, checksum: with_importer("2026-04-23") });
        let gone = AreaFailure::DataGone { current: "2026-12-22".into() };
        let cases = [
            (Err(AreaFailure::NotCovered), Next::Never, "CityLoom has no street data for Rimouski."),
            (Err(AreaFailure::NoRoads), Next::Never, "OpenStreetMap has no streets around Rimouski"),
            (streets(tile(&AREA, &[])), Next::Never, "OpenStreetMap has no streets around Rimouski"),
            (
                Err(gone),
                Next::UseCurrent("2026-12-22".into()),
                "The streets of Rimouski as they were when this project was made are no longer available. Open Projects to use the current ones.",
            ),
            (Err(AreaFailure::Busy), Next::Retry, "Many towns are being fetched right now. Try again in a moment."),
            (Err(AreaFailure::TooMany), Next::Retry, "Too many requests came from your connection. Wait a minute and try again."),
            (Err(AreaFailure::Timeout), Next::Retry, "Getting the streets took too long. Try again."),
            (Err(AreaFailure::Unavailable), Next::Retry, "The streets cannot be fetched right now. Try again later."),
            (Err(AreaFailure::Network), Next::Retry, "CityLoom could not be reached. Check your connection and try again."),
            (streets(b"{not json".to_vec()), Next::Retry, "The roads were not understood ("),
        ];
        for (answer, next, english) in cases {
            let (_, areas, fetcher, store, result) = dated(rimouski(), None);
            areas.answer(answer.clone());
            let problem = result.borrow_mut().take().unwrap().unwrap_err();
            assert_eq!(problem.next, next, "{answer:?}");
            assert!(en(&problem.said).starts_with(english), "{answer:?}: {}", en(&problem.said));
            assert_ne!(fr(&problem.said), en(&problem.said), "{answer:?}");
            assert!(!store.has_network() && fetcher.asked().is_empty(), "{answer:?}");
        }
    }

    #[test]
    fn a_tile_place_that_fails_says_what_can_be_done() {
        let next = |area: Area, answers: &[Result<Vec<u8>, String>]| {
            let (_, fetcher, _, result) = loading(area);
            for answer in answers {
                fetcher.answer(answer.clone());
            }
            result.borrow_mut().take().unwrap().unwrap_err().next
        };
        let index = || Ok(INDEX.as_bytes().to_vec());
        assert_eq!(next(Area::new("Paris", 48.85, 2.35), &[index()]), Next::Never, "no tile holds it");
        assert_eq!(next(Area::new("Paris", 48.85, 2.35), &[Err("offline".into())]), Next::Retry, "no index");
        assert_eq!(next(Area::new("Mid-field", 45.371, -74.078), &[index(), Ok(tile(&AREA, &[]))]), Next::Never, "no streets");
        assert_eq!(next(in_one_tile(), &[index(), Err("offline".into())]), Next::Retry, "no tile");
    }

    #[test]
    fn context_of_a_dated_place_comes_from_its_own_tile() {
        let area = rimouski();
        let (ports, areas, fetcher, store, _) = dated(area.clone(), None);
        let streets = rimouski_streets(IMPORTER_VERSION);
        areas.answer(Ok(streets.clone()));
        let t = parsed(&streets.tile);
        let around = rounded(&t.network.lines_outside(&t.frame, &area.bounds().frame()));
        assert!(!around.is_empty(), "the street runs out of the box");
        assert_eq!(*asking_context_on(&ports, &store).borrow(), vec![around]);
        // where it was not kept, Montréal's tiles are not where it comes from
        ports.storage.remember(&format!("{CONTEXT_KEY}:{}", area.key()), "");
        assert_eq!(*asking_context_on(&ports, &store).borrow(), vec![Lines::new()]);
        assert!(fetcher.asked().is_empty() && areas.calls().is_empty());
    }
}
