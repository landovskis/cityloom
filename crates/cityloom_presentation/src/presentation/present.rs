//! A presentation as it is shown: which step is up, what it says and draws, and what a person's keys and presses do.
//! The present page binds to this and decides nothing. It works on the PROJECT's storage, and it only reads.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use cityloom_report::Figure;
use leptos::prelude::*;

use crate::city::model::{City, CityView};
use crate::city::projection::Projection;
use crate::junction::figure;
use crate::junction::model::claims::claims as junction_offers;
use crate::presentation::keys::Go;
use crate::presentation::model::{Place, Presentation, Shown, shown};
use crate::presentation::offline::Readiness;
use crate::presentation::offline_vm::OfflineVm;
use crate::presentation::store::PresentationStore;
use crate::shared::area::Area;
use crate::shared::claims::{Choice, Claim, shown as chosen_claims, with_meets};
use crate::shared::i18n::{Args, I18n, Locale, detect};
use crate::shared::ports::{MapEvent, Mapper, PIECES_MIN_ZOOM, Photo, Ports};
use crate::shared::project_id::{FIRST, photo_key};
use crate::shared::said::{self, Arg, Said};
use crate::shared::units::Units;
use crate::street::drawing;
use crate::street::model::claims::claims as street_offers;
use crate::street::model::{Editor, View};

/// The zoom a street step's canvases are framed at: from where the streets are drawn as their pieces, and no closer
/// than shows the street among its neighbours.
pub const STEP_MIN_ZOOM: f64 = PIECES_MIN_ZOOM as f64;
pub const STEP_MAX_ZOOM: f64 = 19.0;

/// The box a step's figures are fitted into, each the same; the page scales the picture to its place.
const FIGURE_W: f32 = 800.0;
const FIGURE_H: f32 = 600.0;

/// The room left round a street's box on its canvas, in pixels.
pub const FRAME_PAD: f64 = 24.0;
/// The most claims a slide lists: what `present.css` has room for, whatever a design's choice holds.
const SLIDE_CLAIMS: usize = 3;

/// One canvas of the page: the map on it, and its size in pixels.
pub struct CanvasPort {
    pub mapper: Rc<dyn Mapper>,
    pub size: Box<dyn Fn() -> [f64; 2]>,
}

/// What one canvas draws on every street step: the city's overlays as the map draws them, as GeoJSON.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MapData {
    pub places: String,
    pub pieces: String,
    pub calming: String,
    pub context: String,
}

/// The box a street step's canvases frame (west, south, east, north, in degrees).
#[derive(Clone, Debug, PartialEq)]
pub struct StepDrawing {
    pub frame: [f64; 4],
    /// What a screen reader is told each map draws, Before and After, where the street opens.
    pub alts: Option<[String; 2]>,
}

/// One of a step's 2.5D figures, and what a screen reader is told it shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub figure: Figure,
    pub alt: String,
}

/// A step's two 2.5D figures: a junction's, or a street's where no map can be drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Figures {
    pub before: Picture,
    pub after: Picture,
}

#[cfg(any(test, feature = "testing"))]
pub use seen::Seen;
#[cfg(not(any(test, feature = "testing")))]
use seen::Seen;

/// Private in the shipped build: a test above this slice makes a `Seen` of its own.
mod seen {
    use crate::shared::catalogue::{KINDS, Side};
    use crate::shared::said::{Arg, Said};
    use crate::street::model::{CalmingKind, CalmingKindExt, Editor};

    /// What a street's map draws, as far as words tell two designs apart: each stretch's pieces in order and the raised
    /// elements along the street.
    #[derive(PartialEq)]
    pub struct Seen {
        /// The stretch's name where the street has more than one, and its pieces.
        pub stretches: Vec<(Option<Said>, Vec<SeenPiece>)>,
        /// Where each raised element starts and ends, what it is and the side a chicane starts on.
        pub raised: Vec<(i32, i32, CalmingKind, Option<Side>)>,
    }

    #[derive(PartialEq)]
    pub struct SeenPiece {
        kind: usize,
        width_mm: i32,
        /// Not said, but two pieces that differ by these are not the same.
        direction: Option<&'static str>,
        tram: bool,
    }

    impl Seen {
        pub(super) fn of(mut editor: Editor) -> Seen {
            let whole = editor.view();
            let several = whole.zones.zones.len() > 1;
            let mut stretches = Vec::new();
            for zone in 0..whole.zones.zones.len().max(1) {
                // a stretch past the loaded end of the street cannot be chosen, and is not drawn
                if several && !editor.select_zone(zone) {
                    continue;
                }
                let view = editor.view();
                let pieces = view.segments.iter().map(|s| SeenPiece { kind: s.kind, width_mm: s.width_mm, direction: s.direction, tram: s.tram }).collect();
                stretches.push((several.then(|| view.zones.zones[zone].label.clone()), pieces));
            }
            let raised = whole.calming.iter().map(|c| (c.from_mm, c.length_mm, c.kind, c.first)).collect();
            Seen { stretches, raised }
        }

        /// "{ name }, seen from above: { pieces }." A list is put together from `say`'s words, two at a time.
        pub fn said(&self, name: &Said, say: impl Fn(&Said) -> String) -> Said {
            let joined = |key, items: Vec<String>| {
                items.into_iter().reduce(|first, next| say(&Said::new(key).with("first", Arg::Text(first)).with("next", Arg::Text(next)))).unwrap_or_default()
            };
            let stretch = |(label, pieces): &(Option<Said>, Vec<SeenPiece>)| {
                let piece = |p: &SeenPiece| {
                    say(&Said::new("presentation-map-piece").with("kind", Arg::KindLower(KINDS[p.kind].id)).with("width", Arg::Length(p.width_mm)))
                };
                let pieces = joined("presentation-map-list", pieces.iter().map(piece).collect());
                match label {
                    Some(label) => say(&Said::new("presentation-map-stretch").with("stretch", Arg::Text(say(label))).with("pieces", Arg::Text(pieces))),
                    None => pieces,
                }
            };
            let stretches = joined("presentation-map-stretches", self.stretches.iter().map(stretch).collect());
            let raised = self.raised.iter().map(|(.., kind, _)| say(&Said::new("presentation-map-raised").with("kind", Arg::MsgLower(kind.name_key()))));
            let pieces = joined("presentation-map-list", (!stretches.is_empty()).then_some(stretches).into_iter().chain(raised).collect());
            Said::new("presentation-map-alt").with("name", Arg::Text(say(name))).with("pieces", Arg::Text(pieces))
        }
    }
}

/// The overlays of the city as it is and as After, the same on every street step.
pub struct CityMaps {
    pub before: MapData,
    pub after: MapData,
}

/// What the maps of the street steps are made from, read from the city once.
pub struct CityDrawn {
    pub maps: CityMaps,
    /// Each place's box, by the id the map gives it.
    pub boxes: Vec<(String, [f64; 4])>,
}

/// The city drawn in plan exactly as the map page draws it, which is where the present page's maps come from.
pub trait PlanMap {
    /// The overlays of the city as it is (`before`) and as After, with `context`, the roads around the place, and each
    /// place's box.
    fn draw(&self, before: &CityView, after: &CityView, projection: &Projection, context: &[Vec<[f64; 2]>]) -> CityDrawn;

    /// Puts `data` on a canvas, its lines' widths those of the latitude `lat`.
    fn paint(&self, mapper: &dyn Mapper, lat: f64, data: &MapData);
}

/// A claim as a place step tells it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Told {
    pub text: String,
    /// Where a transit claim's figures come from.
    pub source: Option<String>,
    /// The advocate's own words; empty where there are none.
    pub note: String,
}

/// What the present page is handed about where it stands.
pub struct Surroundings {
    /// Where leaving goes.
    pub back: String,
    /// The project's area, whose tiles are kept to run offline.
    pub area: Area,
    pub plan: Rc<dyn PlanMap>,
}

/// The Before and After of the step that is up, where it is a place.
#[derive(Clone, Debug, PartialEq)]
pub enum Drawing {
    Street(StepDrawing),
    Junction(Rc<Figures>),
}

impl StepDrawing {
    /// The box to fit on a canvas with `size` pixels of room: the frame, cut back about its middle where fitting all of
    /// it would zoom farther out than the pieces are drawn (`STEP_MIN_ZOOM`). The map itself stops at `STEP_MAX_ZOOM`.
    pub fn framed(&self, [width, height]: [f64; 2]) -> [f64; 4] {
        let [west, south, east, north] = self.frame;
        // Web Mercator, the world 1 wide: what a canvas of `px` pixels shows just above the lowest zoom (a fit that
        // lands a rounding error under it would draw no pieces)
        let widest = |px: f64| px / (512.0 * 2f64.powf(STEP_MIN_ZOOM + 0.01));
        let y_of = |lat: f64| (1.0 - lat.to_radians().tan().asinh() / std::f64::consts::PI) / 2.0;
        let lat_of = |y: f64| (std::f64::consts::PI * (1.0 - 2.0 * y)).sinh().atan().to_degrees();
        let (mut w, mut e) = (west, east);
        let most = widest(width) * 360.0;
        if e - w > most {
            let middle = (w + e) / 2.0;
            (w, e) = (middle - most / 2.0, middle + most / 2.0);
        }
        let (mut s, mut n) = (south, north);
        let (top, bottom) = (y_of(north), y_of(south));
        let most = widest(height);
        if bottom - top > most {
            let middle = (top + bottom) / 2.0;
            (s, n) = (lat_of(middle + most / 2.0), lat_of(middle - most / 2.0));
        }
        [w, s, e, n]
    }
}

/// The language of the present page: that of the presentation the project keeps, else the person's.
pub fn page_language(ports: &Ports) -> Locale {
    let store = PresentationStore::new(ports.storage.clone());
    if store.is_absent() || store.is_future() { detect(ports) } else { store.load().language }
}

/// A canvas and the size it had when it was last fitted.
struct Canvas {
    port: CanvasPort,
    fitted: Cell<[f64; 2]>,
}

pub struct PresentVm {
    ports: Ports,
    /// The words of the document's language, which is not necessarily the page's.
    i18n: Rc<I18n>,
    city: City,
    region: usize,
    projection: Projection,
    context: Vec<Vec<[f64; 2]>>,
    back: String,
    plan: Rc<dyn PlanMap>,
    presentation: Presentation,
    screens: Vec<Shown>,
    /// The key that says why the kept presentation is not the one shown, where it cannot be read.
    unreadable: Option<&'static str>,
    /// The city's overlays as it is and as After, made when the first street step is drawn or the canvases come.
    drawn: OnceCell<CityDrawn>,
    /// The photos found on this device, by id.
    photos: RefCell<HashMap<String, Arc<Photo>>>,
    photos_read: ArcRwSignal<u32>,
    /// What each step draws, made once: the city is read once, so it does not change.
    drawings: RefCell<HashMap<usize, Option<Rc<Drawing>>>>,
    /// The same for the figures of a street step, which only a page with no map asks for.
    flat: RefCell<HashMap<usize, Option<Rc<Figures>>>>,
    /// What each step claims, made once, as its drawing is.
    claimed: RefCell<HashMap<usize, Rc<Vec<Told>>>>,
    /// Before and After, once the page has made them.
    canvases: RefCell<Option<Rc<[Canvas; 2]>>>,
    no_webgl: ArcRwSignal<bool>,
    at: ArcRwSignal<usize>,
    started: ArcRwSignal<bool>,
    /// Leaving was asked for with no network and no page to go back to.
    held: ArcRwSignal<bool>,
    offline: Rc<OfflineVm>,
}

impl PresentVm {
    /// Whether the presentation can run offline, which the title step shows.
    pub fn offline(&self) -> &Rc<OfflineVm> {
        &self.offline
    }

    /// Tracked.
    pub fn readiness(&self) -> Readiness {
        self.offline.readiness()
    }

    /// Keeps what the presentation needs to run offline. Called from a press.
    pub fn make_ready(&self) {
        self.offline.make_ready();
    }

    /// The presentation that `ports.storage`'s project keeps, over `city` as `region` reads it. `i18n` is in the
    /// presentation's language, `context` the roads around the place.
    pub fn new(
        ports: Ports,
        i18n: Rc<I18n>,
        city: City,
        region: usize,
        projection: Projection,
        context: Option<Vec<Vec<[f64; 2]>>>,
        surroundings: Surroundings,
    ) -> Rc<PresentVm> {
        let Surroundings { back, area, plan } = surroundings;
        let store = PresentationStore::new(ports.storage.clone());
        let unreadable =
            if store.is_future() { Some("presentation-newer-unpresentable") } else { store.is_damaged().then_some("presentation-damaged-read-only") };
        let presentation = store.load();
        let resolve = |key: &str| city.street_uid(key).map(Place::Street).or_else(|| city.junction_uid(key).map(Place::Junction));
        let (screens, _) = shown(&presentation, &resolve);
        let offline = OfflineVm::new(ports.clone(), i18n.clone(), area);
        let vm = Rc::new(PresentVm {
            offline,
            ports,
            i18n,
            city,
            region,
            projection,
            context: context.unwrap_or_default(),
            back,
            plan,
            presentation,
            screens,
            unreadable,
            drawn: OnceCell::new(),
            photos: RefCell::default(),
            photos_read: ArcRwSignal::new(0),
            drawings: RefCell::default(),
            flat: RefCell::default(),
            claimed: RefCell::default(),
            canvases: RefCell::default(),
            no_webgl: ArcRwSignal::new(false),
            at: ArcRwSignal::new(0),
            started: ArcRwSignal::new(false),
            held: ArcRwSignal::new(false),
        });
        vm.read_photos(Rc::downgrade(&vm));
        // the page that runs offline is the one that registers the worker, and says at once how it stands
        vm.offline.register();
        vm.offline.check();
        vm
    }

    /// Asks once for every photo the steps name. The store may answer late; one not on this device is not answered.
    fn read_photos(&self, me: Weak<PresentVm>) {
        let project = self.ports.storage.project().unwrap_or_else(|| FIRST.to_string());
        let wanted: HashMap<String, String> =
            self.presentation.steps.iter().flat_map(|step| &step.photos).map(|id| (photo_key(&project, id), id.clone())).collect();
        if wanted.is_empty() {
            return;
        }
        self.ports.photos.get_many(
            wanted.keys().cloned().collect(),
            Box::new(move |found| {
                let Some(vm) = me.upgrade() else { return };
                let found = found.into_iter().filter_map(|(key, photo)| Some((wanted.get(&key)?.clone(), Arc::new(photo))));
                vm.photos.borrow_mut().extend(found);
                vm.photos_read.update(|n| *n = n.wrapping_add(1));
            }),
        );
    }

    pub fn i18n(&self) -> Rc<I18n> {
        self.i18n.clone()
    }

    /// The words of `key` in the presentation's language, which does not change while the page is open.
    pub fn word(&self, key: &'static str) -> String {
        self.i18n.tr_now(key, &Args::new())
    }

    /// What `said` says in the presentation's language.
    pub fn say(&self, said: &Said) -> String {
        said::say_now(&self.i18n, Units::default(), said)
    }

    /// Why there is nothing of the person's to show: the presentation kept is damaged, or a newer version's.
    pub fn unreadable(&self) -> Option<&'static str> {
        self.unreadable
    }

    /// Whether the presentation has places and none of them can be shown: all gone, or the city's roads are not here.
    pub fn places_missing(&self) -> bool {
        !self.presentation.steps.is_empty() && !self.screens.iter().any(|screen| matches!(screen, Shown::Place { .. }))
    }

    /// The step that is up, from 0 (the title); tracked.
    pub fn at(&self) -> usize {
        self.at.get()
    }

    /// How many steps there are: the title, the places that are still in the city, and the closing.
    pub fn count(&self) -> usize {
        self.screens.len()
    }

    /// Tracked.
    pub fn shown(&self) -> Shown {
        self.screens[self.at()]
    }

    /// "3 / 7"; tracked.
    pub fn counter(&self) -> Said {
        Said::new("presentation-counter").with("at", Arg::Num(self.at() as i64 + 1)).with("count", Arg::Num(self.count() as i64))
    }

    /// The title of the step that is up; tracked.
    pub fn heading(&self) -> String {
        self.title_of(self.shown())
    }

    fn title_of(&self, screen: Shown) -> String {
        let word = |key| self.word(key);
        let or = |own: &str, other: &dyn Fn() -> String| if own.is_empty() { other() } else { own.to_string() };
        match screen {
            Shown::Title => or(&self.presentation.title, &|| word("presentation-heading")),
            Shown::Closing => word("presentation-closing-heading"),
            Shown::Place { index, .. } => {
                let step = &self.presentation.steps[index];
                or(&step.title, &|| {
                    // a step is shown only where the city has its place
                    let name = self.city.place_name(&step.place);
                    name.map(|name| self.say(&name)).unwrap_or_default()
                })
            }
        }
    }

    /// What the step says under its title: who presents, the place's line or the closing ask; tracked.
    pub fn line(&self) -> String {
        match self.shown() {
            Shown::Title => self.presentation.presenter.clone(),
            Shown::Closing => self.presentation.closing.clone(),
            Shown::Place { index, .. } => self.presentation.steps[index].line.clone(),
        }
    }

    /// The first `SLIDE_CLAIMS` claims chosen for the design shown as After of the place that is up, in the
    /// advocate's order; none on another step, nor for a place that cannot be drawn. Tracked.
    pub fn claims(&self) -> Vec<Told> {
        let at = self.at();
        let Shown::Place { uid, .. } = self.screens[at] else { return Vec::new() };
        if let Some(told) = self.claimed.borrow().get(&at) {
            return told.to_vec();
        }
        let told = Rc::new(self.make_claims(uid));
        self.claimed.borrow_mut().insert(at, told.clone());
        told.to_vec()
    }

    fn make_claims(&self, place: Place) -> Vec<Told> {
        let (offered, choice) = match place {
            Place::Street(uid) => self.street_claims(uid),
            Place::Junction(uid) => self.junction_claims(uid),
        };
        let told =
            |(claim, note): (Claim, String)| Told { text: self.say(&with_meets(&claim)), source: claim.source.as_ref().map(|source| self.say(source)), note };
        chosen_claims(&offered, choice.as_ref()).chosen.into_iter().take(SLIDE_CLAIMS).map(told).collect()
    }

    /// What the street's After offers against Before, and the claims chosen for that design. A transit claim is made
    /// from the figures the design keeps, as the report's is.
    fn street_claims(&self, uid: u32) -> (Vec<Claim>, Option<Choice>) {
        let Some((before, after)) = self.street_editors(uid) else { return Default::default() };
        let scenario = self.scenario().and_then(|name| self.city.street_scenario_named(uid, &name));
        let choice = self.city.street_claims(uid, scenario);
        let kept = choice.as_ref().and_then(|c| c.transit.as_ref()?.street.as_ref());
        let (before_street, after_street) = (before.snapshot(), after.snapshot());
        let offered = street_offers(&before.view(), &before_street, &after.view(), &after_street, kept);
        (offered, choice)
    }

    fn junction_claims(&self, uid: u32) -> (Vec<Claim>, Option<Choice>) {
        let scenario = self.junction_scenario(uid);
        let (Some(before), Some(after)) = (self.city.junction_editor_today(uid, self.region), self.city.junction_editor_in(uid, self.region, scenario)) else {
            return Default::default();
        };
        let (before, after) = (before.view(), after.view());
        let choice = self.city.junction_claims(uid, scenario);
        let kept = choice.as_ref().and_then(|c| c.transit.as_ref()?.junction.as_ref());
        // the kept figures name the streets the buses arrive by with their keys
        let arm_keys = after.arms.iter().filter_map(|a| Some((a.uid, self.city.street_key(a.edge)?))).collect();
        (junction_offers(&before, &after, kept, &arm_keys), choice)
    }

    /// The photos of the step that are on this device, in the step's order, each with its description; tracked.
    pub fn photos(&self) -> Vec<Arc<Photo>> {
        self.photos_read.track();
        let Shown::Place { index, .. } = self.shown() else { return Vec::new() };
        let photos = self.photos.borrow();
        self.presentation.steps[index].photos.iter().filter_map(|id| photos.get(id).cloned()).collect()
    }

    /// What the After side is called: "After" and the scenario chosen, or the design as it is now where none is or the
    /// place that is up does not have it; tracked.
    pub fn after_label(&self) -> Said {
        let name = match self.shown() {
            Shown::Place { uid, .. } => self.scenario_at(uid),
            Shown::Title | Shown::Closing => self.scenario(),
        };
        match name {
            Some(name) => Said::new("presentation-after-name").with("name", Arg::Text(name)),
            None => Said::new("presentation-after-now"),
        }
    }

    /// The scenario chosen as After, in the city's spelling where the city has it.
    fn scenario(&self) -> Option<String> {
        let chosen = self.presentation.after.as_ref()?;
        let spelled = self.city.scenario_names().into_iter().find(|name| name.to_lowercase() == chosen.to_lowercase());
        Some(spelled.unwrap_or_else(|| chosen.clone()))
    }

    /// The scenario that `place`'s After is drawn with: none where it has no scenario by the chosen name, or, for a
    /// junction, one whose design cannot be drawn.
    fn scenario_at(&self, place: Place) -> Option<String> {
        let name = self.scenario()?;
        let has = match place {
            Place::Street(uid) => self.city.street_key(uid).is_some_and(|key| self.city.has_scenario(&key, &name)),
            Place::Junction(uid) => self.junction_scenario(uid).is_some(),
        };
        has.then_some(name)
    }

    /// The junction's scenario of the chosen name, where it has one whose design can be drawn.
    fn junction_scenario(&self, uid: u32) -> Option<u32> {
        let id = self.city.junction_scenario_named(uid, &self.scenario()?)?;
        self.city.junction_editor_in(uid, self.region, Some(id)).map(|_| id)
    }

    /// Whether the presentation was started with a press; tracked.
    pub fn started(&self) -> bool {
        self.started.get()
    }

    /// Fills the screen and goes to the first place (the closing where there is none). Called from a press.
    pub fn start(&self) {
        self.ports.screen.enter_fullscreen();
        self.started.set(true);
        self.held.set(false);
        self.move_to(1);
    }

    /// Does what a key or a press asks. Next on the title before the start is the start; the ends hold.
    pub fn go(&self, go: Go) {
        let at = self.at.get_untracked();
        match go {
            Go::Next if at == 0 && !self.started.get_untracked() => self.start(),
            Go::Next => self.move_to(at + 1),
            Go::Previous => self.move_to(at.saturating_sub(1)),
            Go::First => self.move_to(0),
            Go::Last => self.move_to(self.count() - 1),
            Go::Leave => {
                self.ports.screen.exit_fullscreen();
                if !self.ports.navigator.leave(&self.back) {
                    self.hold();
                }
            }
        }
    }

    /// Stays, where there is no network and no page to go back to: at the title as before the start, which says why.
    fn hold(&self) {
        self.move_to(0);
        self.started.set(false);
        self.held.set(true);
        self.ports.announcer.say(&self.i18n.tr_now("presentation-leave-offline", &Args::new()));
    }

    /// Whether leaving was asked for and the page stayed; tracked.
    pub fn held(&self) -> bool {
        self.held.get()
    }

    fn move_to(&self, to: usize) {
        let to = to.min(self.count() - 1);
        if to != self.at.get_untracked() {
            self.at.set(to);
            self.ports.announcer.say(&self.title_of(self.screens[to]));
            self.fit_canvases();
        }
    }

    /// The Before and After of the step that is up: none on the title and the closing, nor for a place that cannot be
    /// drawn. Tracked: it changes with the step alone, and is the same one each time a step is up.
    pub fn drawing(&self) -> Option<Rc<Drawing>> {
        self.drawing_at(self.at())
    }

    fn drawing_at(&self, at: usize) -> Option<Rc<Drawing>> {
        if let Some(made) = self.drawings.borrow().get(&at) {
            return made.clone();
        }
        let made = self.make_drawing(self.screens[at]).map(Rc::new);
        self.drawings.borrow_mut().insert(at, made.clone());
        made
    }

    /// Makes step `step` one that cannot be drawn, which no place of the sample city is.
    #[cfg(any(test, feature = "testing"))]
    pub fn lose_drawing(&self, step: usize) {
        self.drawings.borrow_mut().insert(step, None);
    }

    /// The 2.5D figures of the street that is up, for a page that can draw no map; none on another step. Tracked.
    pub fn street_figures(&self) -> Option<Rc<Figures>> {
        let at = self.at();
        let Shown::Place { uid: Place::Street(uid), .. } = self.screens[at] else { return None };
        self.flat.borrow_mut().entry(at).or_insert_with(|| self.make_street_figures(uid).map(Rc::new)).clone()
    }

    /// What both canvases draw on every street step.
    pub fn city_maps(&self) -> &CityMaps {
        &self.drawn().maps
    }

    fn drawn(&self) -> &CityDrawn {
        self.drawn.get_or_init(|| {
            let before = self.city.view(self.region);
            let after = self.city.view_after(self.region, self.presentation.after.as_deref());
            self.plan.draw(&before, &after, &self.projection, &self.context)
        })
    }

    /// Whether the browser could start no map (no WebGL); tracked.
    pub fn no_webgl(&self) -> bool {
        self.no_webgl.get()
    }

    /// Takes the page's two canvases, Before and After, listens to them, gives them the city's streets and frames the
    /// step that is up.
    pub fn mount_canvases(self: &Rc<Self>, before: CanvasPort, after: CanvasPort) {
        let canvases = Rc::new([before, after].map(|port| Canvas { port, fitted: Cell::default() }));
        *self.canvases.borrow_mut() = Some(canvases.clone());
        for (side, canvas) in canvases.iter().enumerate() {
            let me = Rc::downgrade(self);
            canvas.port.mapper.listen(Box::new(move |event| {
                if let Some(vm) = me.upgrade() {
                    vm.on_canvas_event(side, event);
                }
            }));
        }
        self.send_city(&canvases);
        self.fit_canvases();
    }

    fn canvases(&self) -> Option<Rc<[Canvas; 2]>> {
        self.canvases.borrow().clone()
    }

    /// Sends both canvases the city's streets, once: they are the same on every step. A presentation that shows no
    /// street sends nothing.
    fn send_city(&self, canvases: &[Canvas; 2]) {
        let Some(frame) = self.screens.iter().find_map(|screen| match screen {
            Shown::Place { uid: Place::Street(uid), .. } => self.frame_of(*uid),
            _ => None,
        }) else {
            return;
        };
        // the lines' widths on the ground are a matter of the latitude, which the places of one city share
        let lat = (frame[1] + frame[3]) / 2.0;
        let maps = self.city_maps();
        for (canvas, data) in canvases.iter().zip([&maps.before, &maps.after]) {
            self.plan.paint(&*canvas.port.mapper, lat, data);
        }
    }

    /// Frames the street step that is up on both canvases; any other step is none of theirs.
    fn fit_canvases(&self) {
        let Some(canvases) = self.canvases() else { return };
        let Some(drawing) = self.drawing_at(self.at.get_untracked()) else { return };
        let Drawing::Street(street) = &*drawing else { return };
        for canvas in canvases.iter() {
            self.fit(canvas, street);
        }
    }

    fn frame_of(&self, uid: u32) -> Option<[f64; 4]> {
        let id = format!("s-{uid}");
        self.drawn().boxes.iter().find(|(place, _)| *place == id).map(|(_, frame)| *frame)
    }

    fn fit(&self, canvas: &Canvas, street: &StepDrawing) {
        let size = (canvas.port.size)();
        // kept before the fit: the map answers a fit at once, and that answer must find nothing to do
        canvas.fitted.set(size);
        let room = size.map(|side| side - 2.0 * FRAME_PAD);
        if room.iter().all(|&side| side > 0.0) {
            canvas.port.mapper.fit(street.framed(room), [FRAME_PAD; 4]);
        }
    }

    /// What canvas `side` says. A map says its zoom after every move and resize: one whose size is not the one it was
    /// fitted to (full screen, a window resized) is fitted again.
    fn on_canvas_event(&self, side: usize, event: MapEvent) {
        match event {
            MapEvent::Failed if !self.no_webgl.get_untracked() => self.no_webgl.set(true),
            MapEvent::Zoom { .. } => {
                let Some(canvases) = self.canvases() else { return };
                let canvas = &canvases[side];
                if (canvas.port.size)() == canvas.fitted.get() {
                    return;
                }
                if let Some(Drawing::Street(street)) = self.drawing_at(self.at.get_untracked()).as_deref() {
                    self.fit(canvas, street);
                }
            }
            _ => {}
        }
    }

    fn make_drawing(&self, screen: Shown) -> Option<Drawing> {
        match screen {
            Shown::Place { uid: Place::Street(uid), .. } => self.street_drawing(uid).map(Drawing::Street),
            Shown::Place { uid: Place::Junction(uid), .. } => self.junction_drawing(uid).map(Rc::new).map(Drawing::Junction),
            Shown::Title | Shown::Closing => None,
        }
    }

    fn street_drawing(&self, uid: u32) -> Option<StepDrawing> {
        let frame = self.frame_of(uid)?;
        Some(StepDrawing { frame, alts: self.map_words(uid) })
    }

    /// The street's editors as it is today and with the chosen scenario, where it has it.
    fn street_editors(&self, uid: u32) -> Option<(Editor, Editor)> {
        let before = self.city.street_editor_today(uid, self.region)?;
        let scenario = self.scenario().and_then(|name| self.city.street_scenario_named(uid, &name));
        Some((before, self.city.street_editor_in(uid, self.region, scenario)?))
    }

    /// What a screen reader is told each of a street's maps draws: the pieces in order, seen from above. Where After
    /// draws the same as Before it says that instead.
    fn map_words(&self, uid: u32) -> Option<[String; 2]> {
        let (before, after) = self.street_editors(uid)?;
        let name = before.view().name;
        let (before, after) = (Seen::of(before), Seen::of(after));
        let words = |seen: &Seen| self.say(&seen.said(&name, |said| self.say(said)));
        let after_words = if after == before { self.word("presentation-map-same") } else { words(&after) };
        Some([words(&before), after_words])
    }

    /// The street's two designs as the report draws them.
    fn make_street_figures(&self, uid: u32) -> Option<Figures> {
        let (before, after) = self.street_editors(uid)?;
        let (before, after) = (before.view(), after.view());
        let (before_figure, after_figure) = drawing::figures(&before, &after, &self.i18n, FIGURE_W, FIGURE_H);
        let alt = |v: &View| drawing::alt(v, &self.i18n, Units::default());
        Some(Figures { before: Picture { figure: before_figure, alt: alt(&before) }, after: Picture { figure: after_figure, alt: alt(&after) } })
    }

    fn junction_drawing(&self, uid: u32) -> Option<Figures> {
        let before = self.city.junction_editor_today(uid, self.region)?.view();
        let after = self.city.junction_editor_in(uid, self.region, self.junction_scenario(uid))?.view();
        // the present page has no choice of units: metres, as a page starts
        let (before_figure, after_figure) = figure::figures(&before, &after, &self.i18n, Units::default(), FIGURE_W, FIGURE_H);
        let picture = |figure, view| Picture { figure, alt: figure::alt(view, &self.i18n) };
        Some(Figures { before: picture(before_figure, &before), after: picture(after_figure, &after) })
    }
}
