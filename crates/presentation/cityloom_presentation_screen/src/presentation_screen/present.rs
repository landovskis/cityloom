//! A presentation as it is shown: which step is up, what it says and draws, and what a person's keys and presses do.
//! The present page binds to this and decides nothing. It works on the PROJECT's storage, and it only reads.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use leptos::prelude::*;

use crate::city::model::{City, CityView};
use crate::city::projection::Projection;
use crate::presentation::model::Shown;
use crate::presentation::step::StepKinds;
pub use crate::presentation::step::{Figures, Picture, Told};
use crate::presentation::store::PresentationStore;
use crate::presentation::talk::Talk;
use crate::presentation_screen::keys::Go;
use crate::presentation_screen::offline::Readiness;
use crate::presentation_screen::offline_vm::OfflineVm;
use cityloom_util_place_model::area::Area;
use cityloom_util_ports_model::ports::{CityDrawn, CityMaps, MapData, MapEvent, Mapper, PIECES_MIN_ZOOM, Photo, Ports};
use cityloom_util_text_model::i18n::{Args, I18n, Locale, detect};
use cityloom_util_text_model::said::{Arg, Said};

/// The zoom a street step's canvases are framed at: from where the streets are drawn as their pieces, and no closer
/// than shows the street among its neighbours.
pub const STEP_MIN_ZOOM: f64 = PIECES_MIN_ZOOM as f64;
pub const STEP_MAX_ZOOM: f64 = 19.0;

/// The room left round a street's box on its canvas, in pixels.
pub const FRAME_PAD: f64 = 24.0;

/// One canvas of the page: the map on it, and its size in pixels.
pub struct CanvasPort {
    pub mapper: Rc<dyn Mapper>,
    pub size: Box<dyn Fn() -> [f64; 2]>,
}

/// The box a street step's canvases frame (west, south, east, north, in degrees).
#[derive(Clone, Debug, PartialEq)]
pub struct StepDrawing {
    pub frame: [f64; 4],
    /// What a screen reader is told each map draws, Before and After, where the street opens.
    pub alts: Option<[String; 2]>,
}

/// The city drawn in plan exactly as the map page draws it, which is where the present page's maps come from.
pub trait PlanMap {
    /// The overlays of the city as it is (`before`) and as After, with `context`, the roads around the place, and each
    /// place's box.
    fn draw(&self, before: &CityView, after: &CityView, projection: &Projection, context: &[Vec<[f64; 2]>]) -> CityDrawn;

    /// Puts `data` on a canvas, its lines' widths those of the latitude `lat`.
    fn paint(&self, mapper: &dyn Mapper, lat: f64, data: &MapData);
}

/// What the present page is handed about where it stands.
pub struct Surroundings {
    /// Where leaving goes.
    pub back: String,
    /// The project's area, whose tiles are kept to run offline.
    pub area: Area,
    pub plan: Rc<dyn PlanMap>,
    /// The kinds of place a step may show.
    pub kinds: StepKinds,
}

/// The Before and After of the step that is up, where it is a place.
#[derive(Clone, Debug, PartialEq)]
pub enum Drawing {
    Plan(StepDrawing),
    Figures(Rc<Figures>),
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
    /// What is said and shown; this adds how it is stepped through.
    talk: Rc<Talk>,
    projection: Projection,
    context: Vec<Vec<[f64; 2]>>,
    back: String,
    plan: Rc<dyn PlanMap>,
    /// The city's overlays as it is and as After, made when the first street step is drawn or the canvases come.
    drawn: OnceCell<CityDrawn>,
    /// What each step draws, made once: the city is read once, so it does not change.
    drawings: RefCell<HashMap<usize, Option<Rc<Drawing>>>>,
    /// The same for the figures of a step shown in plan, which only a page with no map asks for.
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
        let Surroundings { back, area, plan, kinds } = surroundings;
        let offline = OfflineVm::new(ports.clone(), i18n.clone(), area);
        let talk = Talk::new(ports.clone(), i18n, city, region, kinds);
        let vm = Rc::new(PresentVm {
            offline,
            ports,
            talk,
            projection,
            context: context.unwrap_or_default(),
            back,
            plan,
            drawn: OnceCell::new(),
            drawings: RefCell::default(),
            flat: RefCell::default(),
            claimed: RefCell::default(),
            canvases: RefCell::default(),
            no_webgl: ArcRwSignal::new(false),
            at: ArcRwSignal::new(0),
            started: ArcRwSignal::new(false),
            held: ArcRwSignal::new(false),
        });
        // the page that runs offline is the one that registers the worker, and says at once how it stands
        vm.offline.register();
        vm.offline.check();
        vm
    }

    pub fn i18n(&self) -> Rc<I18n> {
        self.talk.i18n()
    }

    /// The words of `key` in the presentation's language, which does not change while the page is open.
    pub fn word(&self, key: &'static str) -> String {
        self.talk.word(key)
    }

    /// What `said` says in the presentation's language.
    pub fn say(&self, said: &Said) -> String {
        self.talk.say(said)
    }

    /// Why there is nothing of the person's to show: the presentation kept is damaged, or a newer version's.
    pub fn unreadable(&self) -> Option<&'static str> {
        self.talk.unreadable()
    }

    /// Whether the presentation has places and none of them can be shown: all gone, or the city's roads are not here.
    pub fn places_missing(&self) -> bool {
        self.talk.places_missing()
    }

    /// The step that is up, from 0 (the title); tracked.
    pub fn at(&self) -> usize {
        self.at.get()
    }

    /// How many steps there are: the title, the places that are still in the city, and the closing.
    pub fn count(&self) -> usize {
        self.talk.screens().len()
    }

    /// Tracked.
    pub fn shown(&self) -> Shown {
        self.talk.screens()[self.at()]
    }

    /// "3 / 7"; tracked.
    pub fn counter(&self) -> Said {
        Said::new("presentation-counter").with("at", Arg::Num(self.at() as i64 + 1)).with("count", Arg::Num(self.count() as i64))
    }

    /// The title of the step that is up; tracked.
    pub fn heading(&self) -> String {
        self.talk.title_of(self.shown())
    }

    /// What the step says under its title: who presents, the place's line or the closing ask; tracked.
    pub fn line(&self) -> String {
        self.talk.line_of(self.shown())
    }

    /// The claims of the place that is up (`Talk::claims_of`), in the document's language; none on another step.
    /// Tracked.
    pub fn claims(&self) -> Vec<Told> {
        let at = self.at();
        if let Some(told) = self.claimed.borrow().get(&at) {
            return told.to_vec();
        }
        let told = Rc::new(self.talk.claims_of(self.talk.screens()[at]));
        self.claimed.borrow_mut().insert(at, told.clone());
        told.to_vec()
    }

    /// The photos of the step that are on this device, in the step's order, each with its description; tracked.
    pub fn photos(&self) -> Vec<Arc<Photo>> {
        self.talk.photos_of(self.shown())
    }

    /// What the After side is called: "After" and the scenario chosen, or the design as it is now where none is or the
    /// place that is up does not have it; tracked.
    pub fn after_label(&self) -> Said {
        self.talk.after_label_of(self.shown())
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
        self.ports.announcer.say(&self.talk.i18n().tr_now("presentation-leave-offline", &Args::new()));
    }

    /// Whether leaving was asked for and the page stayed; tracked.
    pub fn held(&self) -> bool {
        self.held.get()
    }

    fn move_to(&self, to: usize) {
        let to = to.min(self.count() - 1);
        if to != self.at.get_untracked() {
            self.at.set(to);
            self.ports.announcer.say(&self.talk.title_of(self.talk.screens()[to]));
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
        let made = self.make_drawing(self.talk.screens()[at]).map(Rc::new);
        self.drawings.borrow_mut().insert(at, made.clone());
        made
    }

    /// Makes step `step` one that cannot be drawn, which no place of the sample city is.
    #[cfg(any(test, feature = "testing"))]
    pub fn lose_drawing(&self, step: usize) {
        self.drawings.borrow_mut().insert(step, None);
    }

    /// The 2.5D figures of the step that is up and shown in plan, for a page that can draw no map; none on another
    /// step. Tracked.
    pub fn flat_figures(&self) -> Option<Rc<Figures>> {
        let at = self.at();
        let screen = self.talk.screens()[at];
        self.talk.plan_box(screen)?;
        self.flat.borrow_mut().entry(at).or_insert_with(|| self.talk.figures(screen).map(Rc::new)).clone()
    }

    /// What both canvases draw on every street step.
    pub fn city_maps(&self) -> &CityMaps {
        &self.drawn().maps
    }

    fn drawn(&self) -> &CityDrawn {
        self.drawn.get_or_init(|| {
            let (city, region) = (self.talk.city(), self.talk.region());
            let before = city.view(region);
            let after = city.view_after(region, self.talk.after());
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
        let Some(frame) = self.talk.screens().iter().find_map(|&screen| self.frame_of(&self.talk.plan_box(screen)?)) else {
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
        let Drawing::Plan(street) = &*drawing else { return };
        for canvas in canvases.iter() {
            self.fit(canvas, street);
        }
    }

    fn frame_of(&self, id: &str) -> Option<[f64; 4]> {
        self.drawn().boxes.iter().find(|(place, _)| place == id).map(|(_, frame)| *frame)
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
                if let Some(Drawing::Plan(street)) = self.drawing_at(self.at.get_untracked()).as_deref() {
                    self.fit(canvas, street);
                }
            }
            _ => {}
        }
    }

    fn make_drawing(&self, screen: Shown) -> Option<Drawing> {
        match self.talk.plan_box(screen) {
            Some(id) => Some(Drawing::Plan(StepDrawing { frame: self.frame_of(&id)?, alts: self.talk.alts(screen) })),
            None => self.talk.figures(screen).map(Rc::new).map(Drawing::Figures),
        }
    }
}
