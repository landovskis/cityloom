//! A presentation as it is shown: which step is up, what it says and draws, and what a person's keys and presses do.
//! The present page binds to this and decides nothing. It works on the PROJECT's storage, and it only reads.

use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::rc::{Rc, Weak};
use std::sync::Arc;

use leptos::prelude::*;

use crate::city::model::{City, CityView};
use crate::city::projection::Projection;
use crate::junction::view::figure;
use crate::map::vm::{Design, overlay, style};
use crate::presentation::figure_svg::svg;
use crate::presentation::keys::Go;
use crate::presentation::model::{Place, Presentation, Shown, shown};
use crate::presentation::store::PresentationStore;
use crate::shared::i18n::{Args, I18n};
use crate::shared::ports::{Photo, Ports};
use crate::shared::project_id::{FIRST, photo_key};
use crate::shared::said::{self, Arg, Said};
use crate::shared::units::Units;

/// The zoom a street step's canvases are framed at: from where the streets are drawn as their pieces, and no closer
/// than shows the street among its neighbours.
pub const STEP_MIN_ZOOM: f64 = style::PIECES_MIN_ZOOM as f64;
pub const STEP_MAX_ZOOM: f64 = 19.0;

/// The box a junction's figures are fitted into, each the same; the page scales the picture to its place.
const FIGURE_W: f32 = 800.0;
const FIGURE_H: f32 = 600.0;

/// What one canvas of a street step draws: the overlays the map draws, as GeoJSON.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapData {
    pub places: String,
    pub pieces: String,
    pub calming: String,
    pub context: String,
}

/// A street step's two canvases and the box they frame (west, south, east, north, in degrees).
#[derive(Clone, Debug, PartialEq)]
pub struct StepDrawing {
    pub before: MapData,
    pub after: MapData,
    pub frame: [f64; 4],
}

/// A junction step's two 2.5D figures, as SVG.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JunctionDrawing {
    pub before_svg: String,
    pub after_svg: String,
}

/// The Before and After of the step that is up, where it is a place.
#[derive(Clone, Debug, PartialEq)]
pub enum Drawing {
    Street(StepDrawing),
    Junction(JunctionDrawing),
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
    presentation: Presentation,
    screens: Vec<Shown>,
    /// The city as it is and as After, made when the first street step is drawn.
    views: OnceCell<(CityView, CityView)>,
    /// The photos found on this device, by id.
    photos: RefCell<HashMap<String, Arc<Photo>>>,
    photos_read: ArcRwSignal<u32>,
    at: ArcRwSignal<usize>,
    started: ArcRwSignal<bool>,
    fullscreen_left: ArcRwSignal<bool>,
}

impl PresentVm {
    /// The presentation that `ports.storage`'s project keeps, over `city` as `region` reads it. `i18n` is in the
    /// presentation's language, `context` the roads around the place, `back` where leaving goes.
    pub fn new(
        ports: Ports,
        i18n: Rc<I18n>,
        city: City,
        region: usize,
        projection: Projection,
        context: Option<Vec<Vec<[f64; 2]>>>,
        back: String,
    ) -> Rc<PresentVm> {
        let presentation = PresentationStore::new(ports.storage.clone()).load();
        let resolve = |key: &str| city.street_uid(key).map(Place::Street).or_else(|| city.junction_uid(key).map(Place::Junction));
        let (screens, _) = shown(&presentation, &resolve);
        let vm = Rc::new(PresentVm {
            ports,
            i18n,
            city,
            region,
            projection,
            context: context.unwrap_or_default(),
            back,
            presentation,
            screens,
            views: OnceCell::new(),
            photos: RefCell::default(),
            photos_read: ArcRwSignal::new(0),
            at: ArcRwSignal::new(0),
            started: ArcRwSignal::new(false),
            fullscreen_left: ArcRwSignal::new(false),
        });
        let me = Rc::downgrade(&vm);
        vm.ports.screen.listen_left(Box::new(move || {
            if let Some(vm) = me.upgrade() {
                vm.on_fullscreen_left();
            }
        }));
        vm.read_photos(Rc::downgrade(&vm));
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
        let word = |key| self.i18n.tr_now(key, &Args::new());
        let or = |own: &str, other: &dyn Fn() -> String| if own.is_empty() { other() } else { own.to_string() };
        match screen {
            Shown::Title => or(&self.presentation.title, &|| word("presentation-heading")),
            Shown::Closing => word("presentation-closing-heading"),
            Shown::Place { index, .. } => {
                let step = &self.presentation.steps[index];
                or(&step.title, &|| {
                    // a step is shown only where the city has its place
                    let name = self.city.place_name(&step.place);
                    name.map(|name| said::say_now(&self.i18n, Units::default(), &name)).unwrap_or_default()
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

    /// The photos of the step that are on this device, in the step's order, each with its description; tracked.
    pub fn photos(&self) -> Vec<Arc<Photo>> {
        self.photos_read.track();
        let Shown::Place { index, .. } = self.shown() else { return Vec::new() };
        let photos = self.photos.borrow();
        self.presentation.steps[index].photos.iter().filter_map(|id| photos.get(id).cloned()).collect()
    }

    /// What the After side is called: the scenario chosen, or the design as it is now where none is or the place that
    /// is up does not have it; tracked.
    pub fn after_label(&self) -> Said {
        let name = match self.shown() {
            Shown::Place { uid, .. } => self.scenario_at(uid),
            Shown::Title | Shown::Closing => self.scenario(),
        };
        match name {
            Some(name) => Said::new("presentation-after-name").with("name", Arg::Text(name)),
            None => Said::new("presentation-after-baseline"),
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

    /// Whether full screen ended since the start, so that the page offers its own way out; tracked.
    pub fn fullscreen_left(&self) -> bool {
        self.fullscreen_left.get()
    }

    /// Fills the screen and goes to the first place (the closing where there is none). Called from a press.
    pub fn start(&self) {
        self.ports.screen.enter_fullscreen();
        self.fullscreen_left.set(false);
        self.started.set(true);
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
                self.ports.navigator.go(&self.back);
            }
        }
    }

    /// The page no longer fills the screen. The presentation goes on in its window.
    pub fn on_fullscreen_left(&self) {
        self.fullscreen_left.set(true);
    }

    fn move_to(&self, to: usize) {
        let to = to.min(self.count() - 1);
        if to != self.at.get_untracked() {
            self.at.set(to);
            self.ports.announcer.say(&self.title_of(self.screens[to]));
        }
    }

    /// The Before and After of the step that is up: none on the title and the closing, nor for a place that cannot be
    /// drawn. Tracked.
    pub fn drawing(&self) -> Option<Drawing> {
        match self.shown() {
            Shown::Place { uid: Place::Street(uid), .. } => self.street_drawing(uid).map(Drawing::Street),
            Shown::Place { uid: Place::Junction(uid), .. } => self.junction_drawing(uid).map(Drawing::Junction),
            Shown::Title | Shown::Closing => None,
        }
    }

    fn street_drawing(&self, uid: u32) -> Option<StepDrawing> {
        let (before, after) = self.views.get_or_init(|| (self.city.view(self.region), self.city.view_after(self.region, self.presentation.after.as_deref())));
        let id = format!("s-{uid}");
        let (_, frame) = overlay::place_boxes(before, &self.projection).into_iter().find(|(place, _)| *place == id)?;
        let context = overlay::context(&self.context);
        let data = |view: &CityView, design| MapData {
            // a presentation marks no conflict with a rule
            places: overlay::places(view, &self.projection, &BTreeSet::new()),
            pieces: overlay::pieces(view, &self.projection, design),
            calming: overlay::calming(view, &self.projection, design),
            context: context.clone(),
        };
        Some(StepDrawing { before: data(before, Design::Before), after: data(after, Design::After), frame })
    }

    fn junction_drawing(&self, uid: u32) -> Option<JunctionDrawing> {
        let before = self.city.junction_editor_today(uid, self.region)?.view();
        let after = self.city.junction_editor_in(uid, self.region, self.junction_scenario(uid))?.view();
        // the present page has no choice of units: metres, as a page starts
        let (before_figure, after_figure) = figure::figures(&before, &after, &self.i18n, Units::default(), FIGURE_W, FIGURE_H);
        Some(JunctionDrawing {
            before_svg: svg(&before_figure, &figure::alt(&before, &self.i18n)),
            after_svg: svg(&after_figure, &figure::alt(&after, &self.i18n)),
        })
    }
}
