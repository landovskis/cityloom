//! The transit facts of the area a page works in: those kept, shown at once, and those the server gives.

use std::cell::Cell;
use std::rc::Rc;

use cityloom_streetsmodel::{Frame, Network, NodeId, RoadId};
use leptos::prelude::*;
use serde::Deserialize;

use cityloom_transitmodel::FACTS_VERSION;
use cityloom_transitmodel::UnitFacts;

use crate::city::store::CityStore;
use crate::transit::model::{AreaTransit, JunctionTransit, StreetTransit, cut, join};
use crate::transit::store::{Kept, TransitStore};
use cityloom_util_place_model::area::{Area, Bounds, HALF_M, default_metro, metro_of};
use cityloom_util_ports_model::ports::{NoAnswer, Ports, TransitApi};
use cityloom_util_ports_model::presents::Presents;
use cityloom_util_text_model::i18n::{Args, I18n};
use cityloom_util_text_model::time::stamp;
use cityloom_util_view::core::Core;

/// The most tiles the server takes in one request. The box asked for is at most 1.8 km across and a tile's core about
/// 2 km, so it reaches four at most.
const MAX_TILES: usize = 4;
/// How far past the area's box the streets of the facts that are kept may be, in metres.
const MARGIN_M: f64 = 100.0;

struct Model {
    network: Network,
    frame: Frame,
    /// `YYYY-MM-DD`, UTC.
    today: String,
    kept: Option<Kept>,
    /// The last thing heard was that there are no facts, or that they cannot be had.
    unavailable: bool,
    /// The server has answered for what is kept.
    confirmed: bool,
}

struct Shown {
    transit: AreaTransit,
    no_timetable: bool,
    timetable: bool,
    known: bool,
    confirmed: bool,
}

impl Presents for Model {
    type View = Shown;

    fn present(&self) -> Shown {
        let facts = self.kept.as_ref().map(|kept| &kept.facts);
        Shown {
            transit: join(&self.network, &self.frame, facts, &self.today),
            no_timetable: facts.map_or(self.unavailable, |facts| facts.sources.is_empty()),
            timetable: facts.is_some_and(|facts| !facts.sources.is_empty()),
            known: facts.is_some(),
            confirmed: self.confirmed,
        }
    }
}

/// What the server answers: one of the three.
enum Reply {
    Facts(Kept),
    Unchanged,
    Unavailable,
}

impl Reply {
    /// The reply a body is; none where it is none of the three.
    fn parse(body: &[u8]) -> Option<Reply> {
        #[derive(Deserialize)]
        struct Body {
            stamp: Option<String>,
            facts: Option<UnitFacts>,
            unchanged: Option<bool>,
            available: Option<bool>,
        }
        match serde_json::from_slice(body).ok()? {
            Body { stamp: Some(stamp), facts: Some(facts), .. } => Some(Reply::Facts(Kept { stamp, facts, version: FACTS_VERSION })),
            Body { unchanged: Some(true), .. } => Some(Reply::Unchanged),
            Body { available: Some(false), .. } => Some(Reply::Unavailable),
            _ => None,
        }
    }
}

struct Inner {
    api: Rc<dyn TransitApi>,
    store: TransitStore,
    area: Area,
    /// Their names, `x_y`.
    tiles: Vec<String>,
    i18n: Rc<I18n>,
    core: Core<Model>,
    /// How many asks were made, and the latest of them whose answer was taken.
    asked: Cell<u64>,
    taken: Cell<u64>,
}

impl Inner {
    /// The body of the ask, with the stamp of what is kept. None where there is nothing to ask by: an area with no date
    /// that no tile holds. A position goes here, in the body, and nowhere else.
    fn body(&self) -> Option<String> {
        let mut body = match &self.area.data {
            Some(data) => serde_json::json!({ "lat": self.area.lat, "lon": self.area.lon, "data": data }),
            None if self.tiles.is_empty() => return None,
            // the city whose tiles the area's roads are read from (`cityloom_util_place_model::area::tiles_of`)
            None => serde_json::json!({ "area": metro_of(&self.area).unwrap_or_else(default_metro).id, "tiles": self.tiles }),
        };
        // only what this format kept whole is offered as held
        let whole = |model: &Model| model.kept.as_ref().filter(|kept| kept.version == FACTS_VERSION).map(|kept| kept.stamp.clone());
        if let Some(have) = self.core.read(whole) {
            body["have"] = have.into();
        }
        Some(body.to_string())
    }

    /// Takes the answer to ask number `ask`, unless a later ask's was already taken. An answer that did not come, or
    /// that is none of the three, leaves what is kept.
    fn answered(&self, ask: u64, answer: Result<Vec<u8>, NoAnswer>) {
        if ask <= self.taken.get() {
            return;
        }
        let Some(reply) = answer.ok().and_then(|body| Reply::parse(&body)) else {
            // not taken: an earlier ask's answer may still come, and is better than none
            return self.nothing_to_have();
        };
        self.taken.set(ask);
        match reply {
            Reply::Facts(Kept { stamp, facts, version }) => {
                // the answer is of whole tiles: only the area's part is held, in the page and in storage
                let within = Bounds::around(self.area.lat, self.area.lon, HALF_M + MARGIN_M);
                let facts = self.core.read(|model| cut(facts, &within, &model.network));
                let kept = Kept { stamp, facts, version };
                self.store.keep(&kept);
                self.core.edit(|model| (model.kept, model.confirmed) = (Some(kept), true));
            }
            Reply::Unchanged => self.core.edit(|model| model.confirmed = true),
            Reply::Unavailable => {
                self.store.drop_kept();
                self.core.edit(|model| (model.kept, model.unavailable, model.confirmed) = (None, true, false));
            }
        }
    }

    /// There is nothing to be had now: said only where nothing is kept.
    fn nothing_to_have(&self) {
        if self.core.read(|model| model.kept.is_none() && !model.unavailable) {
            self.core.edit(|model| model.unavailable = true);
        }
    }
}

/// The file or name of a tile (`data/metro/12_9.json`, or `12_9`) as the server names it (`12_9`).
fn tile_name(tile: &str) -> &str {
    let file = tile.rsplit_once('/').map_or(tile, |(_, file)| file);
    file.strip_suffix(".json").unwrap_or(file)
}

/// The names of the tiles to ask for: each once, `MAX_TILES` at most, in the order given.
fn tile_names(tiles: &[String]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for name in tiles.iter().map(|tile| tile_name(tile)) {
        if names.len() < MAX_TILES && !names.iter().any(|held| held == name) {
            names.push(name.to_string());
        }
    }
    names
}

/// The handle the pages hold. It is `Copy`, as the slices' view-models' handles are.
#[derive(Clone, Copy)]
pub struct TransitVm {
    inner: StoredValue<Rc<Inner>, LocalStorage>,
}

impl TransitVm {
    /// The facts of `area`, whose roads are kept already: those kept are shown, and nothing is asked until `refresh`.
    /// `tiles` are those of the metro index that the area's box, widened, touches, the one holding its centre first, as their files
    /// (`Index::tiles_touching`) or names; a dated area needs none.
    pub fn new(ports: Ports, area: Area, tiles: Vec<String>, i18n: Rc<I18n>) -> Self {
        let store = TransitStore::new(ports.storage.clone(), &area);
        let model = Model {
            network: CityStore::for_area(ports.storage.clone(), area.clone()).network().unwrap_or_default(),
            frame: area.bounds().frame(),
            today: stamp(ports.storage.now_ms()).chars().take(10).collect(),
            kept: store.kept(),
            unavailable: false,
            confirmed: false,
        };
        let core = Core::new(model);
        let inner = Inner { api: ports.transit.clone(), store, area, tiles: tile_names(&tiles), i18n, core, asked: Cell::new(0), taken: Cell::new(0) };
        TransitVm { inner: StoredValue::new_local(Rc::new(inner)) }
    }

    /// Asks the server for newer facts than those kept. The answer may never come: nothing waits for it.
    pub fn refresh(&self) {
        let Some(inner) = self.inner.try_get_value() else { return };
        let Some(body) = inner.body() else { return inner.nothing_to_have() };
        let ask = inner.asked.get() + 1;
        inner.asked.set(ask);
        let vm = *self;
        inner.api.ask(
            &body,
            Box::new(move |answer| {
                // the page may have dropped the view-model since
                if let Some(inner) = vm.inner.try_get_value() {
                    inner.answered(ask, answer);
                }
            }),
        );
    }

    /// Whether facts of the area are held, kept or answered; drawn again when they change. Until then nothing is known
    /// of any road or junction, which is not that no route uses it.
    pub fn known(&self) -> bool {
        self.inner.with_value(|inner| inner.core.view().known)
    }

    /// Whether the server has answered for the facts held, with facts or that they are unchanged; drawn again when
    /// that changes. Until then they are only what was kept from an earlier visit.
    pub fn confirmed(&self) -> bool {
        self.inner.with_value(|inner| inner.core.view().confirmed)
    }

    /// The revision of the facts held, to key what is made from them; drawn again when they change.
    pub fn revision(&self) -> u32 {
        self.inner.with_value(|inner| inner.core.revision())
    }

    /// What is known of the road; drawn again when the facts change.
    pub fn street(&self, road: RoadId) -> Option<StreetTransit> {
        self.inner.with_value(|inner| inner.core.view().transit.streets.get(&road).cloned())
    }

    /// The same for the junction at `node`.
    pub fn junction(&self, node: NodeId) -> Option<JunctionTransit> {
        self.inner.with_value(|inner| inner.core.view().transit.junctions.get(&node).cloned())
    }

    /// Whether the facts held are from a feed, so that there is a timetable; not so before there are facts.
    pub fn timetable(&self) -> bool {
        self.inner.with_value(|inner| inner.core.view().timetable)
    }

    /// That there is no timetable, in the page's language, where there is none.
    pub fn notice(&self) -> Option<String> {
        self.inner.with_value(|inner| inner.core.view().no_timetable.then(|| inner.i18n.tr("transit-none", &Args::new())))
    }
}
