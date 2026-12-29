//! The city map's view-model: how the city reads as places to open, what needs
//! attention and what has changed, where the camera is, and what pressing
//! "start over" means. The view binds to its properties and sends it commands.

pub mod areas;
pub mod camera;
mod handover;
pub mod overlay;
pub mod plan;
pub(in crate::map) mod report;
pub(in crate::map) mod report_review;
pub mod selection;
pub mod style;
mod transit;

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

use leptos::prelude::*;

use crate::city::model::{City, CityView, EdgeView, NodeView, PieceStretch, PieceView, street_note};
use crate::city::projection::Projection;
use crate::city::store::CityStore;
use crate::map::model::corridor::{self, Op, Outcome, Plan, Report};
use crate::map::model::editable;
use crate::map::model::network::{
    self, Check, LineStop, NetworkFinding, NetworkReport, Place, PlaceKind, RouteCoverage, RouteRead, RouteStops, Severity, StopTally,
};
use crate::map::model::tools::Tools;
use crate::map::model::transit::MapStreet;
use crate::map::vm::areas::AreasVm;
#[cfg(any(test, feature = "testing", target_arch = "wasm32"))]
use crate::map::vm::camera::Insets;
use crate::map::vm::camera::{Camera, World};
use crate::map::vm::selection::SelectionVm;
use crate::restriction::draw::Draw;
use crate::restriction::model::{Conflict, Restriction, Rule, conflicts, speed_unknown};
use crate::shared::catalogue::kind_key;
use crate::shared::core::{Core, Presents};
use crate::shared::i18n::{Args, I18n, Locale};
use crate::shared::ports::{MapEvent, Ports};
use crate::shared::project_id::link_in;
use crate::shared::said::{self, Arg, Said};
use crate::shared::units::Units;
use crate::street::model::{CalmingKind, CalmingKindExt, MapCalming};

/// How far a zoom button, or a key, zooms at once.
const ZOOM_STEP: f64 = 1.4;
/// How far an arrow key pans, in pixels.
#[cfg(any(test, feature = "testing", target_arch = "wasm32"))]
const PAN_PX: f64 = 80.0;

/// What the map page says where it has no map to show: the keys of its messages.
pub const MISSING: &str = "map-canvas-missing";
pub const NO_ROADS: &str = "map-no-roads";

/// Whether the map is there to draw the places on.
#[derive(Clone, Debug, PartialEq)]
pub enum CanvasState {
    /// Asked for; the map has not said it is there.
    Waiting,
    Ready,
    /// There will be no map, for the reason the message with this key gives.
    Unavailable(&'static str),
}

/// Text as the search compares it: lower case, with the typographic apostrophe and the no-break spaces
/// the French page shows made the plain ones a keyboard types.
fn fold(text: &str) -> String {
    text.to_lowercase().replace('\u{2019}', "'").replace(['\u{a0}', '\u{202f}'], " ")
}

/// What a `hot` name (`s-7`, `j-3`) names.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Hot {
    Street(u32),
    Junction(u32),
}

/// Reads a `hot` name, the one place its form is known.
fn parse_hot(hot: &str) -> Option<Hot> {
    let (kind, uid) = hot.split_once('-')?;
    let uid: u32 = uid.parse().ok()?;
    match kind {
        "s" => Some(Hot::Street(uid)),
        "j" => Some(Hot::Junction(uid)),
        _ => None,
    }
}

/// The place a `hot` name (`s-7`, `j-3`) opens, in `project`, read-only where the map is.
fn href_of(hot: &str, project: Option<&str>, read_only: bool) -> Option<String> {
    match parse_hot(hot)? {
        Hot::Street(uid) => Some(street_href(uid, project, read_only)),
        Hot::Junction(uid) => Some(junction_href(uid, project, read_only)),
    }
}

struct CityModel {
    city: City,
    region: usize,
}

impl Presents for CityModel {
    type View = CityView;
    fn present(&self) -> CityView {
        self.city.view(self.region)
    }
}

// ---- words ------------------------------------------------------------------------------
//
// What the page says is worded with the tracked `tr`/`say`: a view that reads a property is drawn again when
// the language is switched. A command words what it announces with `tr_now`.

/// `1 street`, `3 streets`, as data to be worded.
fn streets(n: usize) -> Arg {
    Arg::Said(Box::new(Said::new("map-streets").with("n", Arg::Num(n as i64))))
}

/// A street's sentence with its zone count added when it has several (the `-zones` messages).
fn with_zones(said: Said, n: usize) -> Said {
    if n > 1 { said.with("zones", zones(n)) } else { said }
}

/// `2 curbside uses`, `1 stop`, as data to be worded.
fn counted(key: &'static str, n: usize) -> Arg {
    Arg::Said(Box::new(Said::new(key).with("n", Arg::Num(n as i64))))
}

/// What a street's curbside and stops hold, as data (`2 curbside uses, 1 stop`), or `None` when it holds
/// neither: the street is then worded as it always was.
fn programme(e: &EdgeView) -> Option<Arg> {
    match (e.curb_count, e.stop_count) {
        (0, 0) => None,
        (n, 0) => Some(counted("map-curb", n)),
        (0, m) => Some(counted("map-stops", m)),
        (n, m) => Some(Arg::Said(Box::new(Said::new("map-programme").with("curb", counted("map-curb", n)).with("stops", counted("map-stops", m))))),
    }
}

/// A street's sentence: the first of `keys` or the second (several zones), and the third or fourth (the
/// `-programme` variants) when the street has curbside uses or stops.
fn street_said(keys: [&'static str; 4], e: &EdgeView) -> Said {
    let programme = programme(e);
    let key = keys[usize::from(e.zones > 1) + 2 * usize::from(programme.is_some())];
    let said = with_zones(Said::new(key), e.zones);
    match programme {
        Some(p) => said.with("programme", p),
        None => said,
    }
}

/// `1 zone`, `3 zones`, as data to be worded.
fn zones(n: usize) -> Arg {
    Arg::Said(Box::new(Said::new("map-zones").with("n", Arg::Num(n as i64))))
}

/// What a city's place says, in the language of the page.
fn all_said(i18n: &I18n, units: Units, said: &[Said]) -> Vec<String> {
    said.iter().map(|s| said::say(i18n, units, s)).collect()
}

/// A stop's name, the CityLoom stop it is matched to, and what that one lacks: what is missing first, then the
/// sentences about its boarding area. `tr` and `say` are the watching ones on screen and the plain ones in the report.
fn stop_line(stop: &LineStop, tr: &dyn Fn(&str, &Args) -> String, say: &dyn Fn(&Said) -> String) -> String {
    let word = |key: &str| tr(key, &Args::new());
    let named = |name: &str| if name.is_empty() { word("net-stops-unnamed") } else { name.to_owned() };
    let matched = match &stop.cityloom {
        Some(cityloom) => tr("net-stops-matched", &Args::new().str("name", named(cityloom))),
        None => word("net-stops-none"),
    };
    let mut what = if stop.shelter == Some(false) { format!("{matched}; {}", word("net-stops-shelterless")) } else { matched };
    let details: Vec<String> = stop.no_area.iter().chain(&stop.short).chain(&stop.narrow).map(say).collect();
    if !details.is_empty() {
        what = format!("{}. {}", what.trim_end_matches('.'), details.join(" "));
    }
    tr("net-stops-line", &Args::new().str("stop", named(&stop.name)).str("what", what))
}

/// How a place is told to a screen reader: what it is, what it needs, whether it is changed, and what it
/// opens, one sentence after another.
fn label(i18n: &I18n, units: Units, what: String, (ok, failing, edited): (bool, &[Said], bool), opens: &str) -> String {
    let mut sentences = vec![what];
    if !ok {
        let failing = all_said(i18n, units, failing).join(", ").to_lowercase();
        sentences.push(i18n.tr("map-needs-attention", &Args::new().str("failing", failing)));
    }
    if edited {
        sentences.push(i18n.tr("map-changed", &Args::new()));
    }
    sentences.push(i18n.tr(opens, &Args::new()));
    sentences.join(" ")
}

/// The junction's control, named by the junction's message for it.
fn control(n: &NodeView, lower: bool) -> Arg {
    let key = n.control.unwrap_or("jn-control-uncontrolled");
    if lower { Arg::MsgLower(key) } else { Arg::Msg(key) }
}

/// How a junction on the map is told to a screen reader.
pub fn junction_label(n: &NodeView, i18n: &I18n, units: Units) -> String {
    let what = said::say(
        i18n,
        units,
        &Said::new("map-label-junction").with("name", Arg::Said(Box::new(n.name.clone()))).with("control", control(n, true)).with("streets", streets(n.arms)),
    );
    label(i18n, units, what, (n.ok, &n.failing, n.edited), "map-opens-junction")
}

/// Which design of the streets the map draws in plan from `style::PIECES_MIN_ZOOM`, and its text says: the street as
/// imported from OpenStreetMap (the report's Before) or as it is now. Chosen for the page alone: nothing is stored.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Design {
    Before,
    #[default]
    After,
}

impl Design {
    pub const ALL: [Design; 2] = [Design::Before, Design::After];

    /// The message that names it.
    pub fn key(self) -> &'static str {
        match self {
            Design::Before => "map-design-before",
            Design::After => "map-design-after",
        }
    }
}

/// A street's pieces, stretch by stretch, in `design`.
pub fn stretches(e: &EdgeView, design: Design) -> &[PieceStretch] {
    match design {
        Design::Before => &e.imported,
        Design::After => &e.stretches,
    }
}

/// The parts of a street's traffic-calming elements in `design`.
pub fn calming(e: &EdgeView, design: Design) -> &[MapCalming] {
    match design {
        Design::Before => &e.imported_calming_mm,
        Design::After => &e.calming_mm,
    }
}

/// How a street on the map is told to a screen reader, its pieces as `design` has them.
pub fn street_label(e: &EdgeView, i18n: &I18n, units: Units, design: Design) -> String {
    let what = said::say(i18n, units, &{
        street_said(["map-label-street", "map-label-street-zones", "map-label-street-programme", "map-label-street-zones-programme"], e)
            .with("street", Arg::Said(Box::new(e.called.clone())))
            .with("ends", Arg::Said(Box::new(e.ends.clone())))
            .with("width", Arg::Text(units.length_in(e.row_mm, i18n.locale())))
    });
    let what = [what].into_iter().chain(pieces_named(e, i18n, design)).chain(calming_named(e, i18n, units, design)).collect::<Vec<_>>().join(" ");
    label(i18n, units, what, (e.ok, &e.failing, e.edited), "map-opens-street")
}

/// The sentence that names a street's pieces in `design` from left to right, stretch by stretch, saying when they are
/// the ones before the change; none when it has none.
fn pieces_named(e: &EdgeView, i18n: &I18n, design: Design) -> Option<String> {
    let name = |p: &PieceView| i18n.tr(&kind_key(p.kind), &Args::new());
    let stretches: Vec<String> =
        stretches(e, design).iter().filter(|s| !s.pieces.is_empty()).map(|s| s.pieces.iter().map(name).collect::<Vec<_>>().join(", ")).collect();
    let key = if design == Design::Before { "map-label-pieces-before" } else { "map-label-pieces" };
    (!stretches.is_empty()).then(|| i18n.tr(key, &Args::new().str("pieces", stretches.join("; "))))
}

/// Each traffic-calming element a street draws, in words: its kind and where it runs from the street's first end, once
/// however many parts it is drawn in (a chicane's build-outs, the two sides of a zone boundary), in order along it.
fn calming_items(e: &EdgeView, i18n: &I18n, units: Units, design: Design) -> Vec<String> {
    let mut elements: Vec<(usize, CalmingKind, (i32, i32))> = Vec::new();
    for c in calming(e, design) {
        if !elements.iter().any(|(element, ..)| *element == c.element) {
            elements.push((c.element, c.kind, c.element_mm));
        }
    }
    elements.sort_by_key(|(_, _, (from, _))| *from);
    let length = |mm: i32| units.length_in(mm, i18n.locale());
    elements
        .into_iter()
        .map(|(_, kind, (from, to))| {
            let args = Args::new().str("kind", i18n.tr(kind.name_key(), &Args::new())).str("from", length(from)).str("to", length(to));
            i18n.tr("map-place-calming-item", &args)
        })
        .collect()
}

/// The sentence that names a street's traffic calming and where each element lies; none when it draws none.
fn calming_named(e: &EdgeView, i18n: &I18n, units: Units, design: Design) -> Option<String> {
    let items = calming_items(e, i18n, units, design);
    (!items.is_empty()).then(|| i18n.tr("map-label-calming", &Args::new().str("elements", items.join(", "))))
}

/// The pieces of one stretch of a street, as the details list them.
#[derive(Clone, Debug, PartialEq)]
pub struct PieceList {
    /// Where the stretch runs along the street; none where the street is one stretch.
    pub heading: Option<String>,
    /// Each piece and its width, from left to right.
    pub items: Vec<String>,
}

/// The street page of street `uid`, in `project` where the map is opened in one, read-only where the map is
/// (`project_id::link_in`).
pub fn street_href(uid: u32, project: Option<&str>, read_only: bool) -> String {
    link_in(&format!("street.html?street={uid}"), project, read_only)
}

/// The junction page of junction `uid`, in `project` where the map is opened in one, read-only where the map is.
pub fn junction_href(uid: u32, project: Option<&str>, read_only: bool) -> String {
    link_in(&format!("intersection.html?junction={uid}"), project, read_only)
}

// ---- what the view binds to ----------------------------------------------------------------

/// An announcer that keeps the last thing said through it.
struct LastSaid {
    inner: Rc<dyn crate::shared::ports::Announcer>,
    last: RefCell<Option<String>>,
}

impl crate::shared::ports::Announcer for LastSaid {
    fn say(&self, text: &str) {
        *self.last.borrow_mut() = Some(text.to_string());
        self.inner.say(text);
    }
}

/// What the map's details show, one level at a time under a path from the city.
#[derive(Clone, Debug, PartialEq)]
pub enum MapLevel {
    /// The city: its checks and changes.
    City,
    /// The place a press shows (`s-<uid>` or `j-<uid>`).
    Place(String),
    /// The area rules: the list, an outline being drawn or named, and the selected area's form.
    Areas,
    /// One network check (its `Check` id) and its findings.
    Check(String),
    /// The places changed, each with whether it still works.
    Changes,
    /// The streets selected, the change to try on them, its review and Apply.
    Selection,
    /// The presentation of the project: its words and its places.
    Presentation,
}

/// The presentation panel as the map reaches it. The panel is another slice's, so the composition root (`lib.rs`)
/// hands the map one of these.
pub trait PresentationPanel {
    /// The panel's level is shown.
    fn shown(&self);
    /// The level is shown to add the place kept under `key` to the presentation; none for a place with no key.
    fn add(&self, key: Option<&str>);
    /// How many places the presentation holds, for the city's row, watched.
    fn summary(&self) -> String;
}

/// The transit facts of the map's area as the map reaches them. They are another slice's, so the composition root
/// (`lib.rs`) hands the map one of these.
pub trait MapTransit {
    /// That there is no timetable, in the page's language, where there is none; watched.
    fn notice(&self) -> Option<String>;

    /// The transit routes that run on the area's roads, for the checks that follow them; watched.
    fn routes(&self) -> Rc<Vec<RouteRead>>;
    /// Whether there is a timetable; not so before the facts come. Watched.
    fn timetable(&self) -> bool;
    /// The bus routes of the street `uid`; none where nothing is known of it. Watched.
    fn street(&self, uid: u32) -> Option<MapStreet>;
}

/// A place to open: in a list, or as a link on the map. Its name and small print are data, worded by the view
/// in the language of the page.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaceRow {
    pub href: String,
    /// What the map and the list highlight together: `j-3` or `s-7`.
    pub hot: String,
    pub name: Said,
    pub sub: Said,
    pub tag: Option<StateTag>,
}

/// How far a change to the selected streets has got: nothing asked, a review of it shown, or it made.
#[derive(Clone, Debug, PartialEq)]
pub enum Stage {
    Idle,
    Reviewing(Plan),
    Done(Report),
}

/// One street of a review or a report, as the panel shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct CorridorRow {
    pub street: u32,
    pub name: String,
    pub ready: bool,
    /// What the panel says of it: that it can be changed, or why not.
    pub text: String,
}

/// How a place stands, where it needs saying: the key of the words, and whether it is bad news.
#[derive(Clone, Debug, PartialEq)]
pub struct StateTag {
    pub key: &'static str,
    pub bad: bool,
}

/// A place in the notes: a link and one line about it.
#[derive(Clone, Debug, PartialEq)]
pub struct NoteItem {
    pub href: String,
    pub name: String,
    pub detail: String,
}

/// A street inside an area, and what it has that the area's rule does not allow.
#[derive(Clone, Debug, PartialEq)]
pub struct AreaStreet {
    /// The area's id.
    pub area: String,
    pub uid: u32,
    pub href: String,
    /// The street and where it runs, as the notes name it.
    pub name: Said,
    pub rule: Rule,
    pub conflicts: Vec<Conflict>,
    /// A speed limit the street has no speed to check by.
    pub speed_unknown: bool,
}

/// How many findings of a check the panel lists, and how many places of a finding it links: the rest are counted.
pub const NETWORK_SHOWN: usize = 50;
pub const NETWORK_PLACES: usize = 8;

/// A place a network finding concerns: a link and its name.
#[derive(Clone, Debug, PartialEq)]
pub struct NetworkPlace {
    pub href: String,
    /// `s-7` or `j-3`, as the map highlights them.
    pub hot: String,
    pub name: String,
}

/// A network finding as the panel lists it, worded.
#[derive(Clone, Debug, PartialEq)]
pub struct NetworkItem {
    pub rule: &'static str,
    pub severity: &'static str,
    /// The word for the severity, so it is not told by a mark alone.
    pub severity_word: String,
    pub text: String,
    /// The places the finding concerns, the first `NETWORK_PLACES` of them.
    pub places: Vec<NetworkPlace>,
    /// `and 5 more streets`, when places are left out.
    pub more_places: Option<String>,
}

/// A route as a route check lists it: its figures, and for the stops check its stops in order.
#[derive(Clone, Debug, PartialEq)]
pub struct RouteLine {
    pub text: String,
    pub stops: Vec<String>,
}

/// One of the network checks and what it found.
#[derive(Clone, Debug, PartialEq)]
pub struct NetworkCheck {
    pub id: &'static str,
    /// The check's id in the sources registry.
    pub source: &'static str,
    pub label: String,
    pub count: usize,
    /// `no findings`, `1 finding`, `3 findings`.
    pub count_text: String,
    pub items: Vec<NetworkItem>,
    /// `12 more findings are not shown.`, when findings are left out (`count` is still all of them).
    pub more: Option<String>,
    /// For the route checks, a line for each route; empty for the others.
    pub routes: Vec<RouteLine>,
    /// The ids of the figures the rule reads that the standards profile in force sets apart from the built-in ones, so
    /// its source note says the profile set it.
    pub profile_figures: Vec<&'static str>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Status {
    pub text: String,
    pub bad: bool,
}

/// The junction rows and the street rows, each with its folded text (see `MapVm::worded_rows`).
type WordedRows = (Vec<(PlaceRow, String)>, Vec<(PlaceRow, String)>);

/// The streets inside every area, with the city view and the areas they were found from (see `MapVm::all_findings`).
type AreaFindings = (Rc<CityView>, Vec<Restriction>, Rc<Vec<AreaStreet>>);

/// `WordedRows`, for the city view, language and units they were worded for.
struct Worded {
    view: Rc<CityView>,
    locale: Locale,
    units: Units,
    rows: Rc<WordedRows>,
}

/// The network report last made, with the city view and the routes it was made of.
type NetworkMemo = (Rc<CityView>, Rc<Vec<RouteRead>>, Rc<NetworkReport>);

/// The shapes where streets meet, each with the streets that meet there.
type Meetings = Rc<Vec<(String, Vec<String>)>>;

pub struct MapVm {
    me: Weak<MapVm>,
    core: Core<CityModel>,
    store: CityStore,
    ports: Ports,
    i18n: Rc<I18n>,
    /// The product's version, which the report names.
    version: &'static str,
    camera: ArcRwSignal<Camera>,
    canvas: ArcRwSignal<CanvasState>,
    /// Whether the map has drawn the places it was first sent.
    drawn: ArcRwSignal<bool>,
    why_no_roads: ArcRwSignal<Option<Said>>,
    moved: Cell<bool>,
    /// The part of the map the panels leave open, once the map has said it.
    viewport: Cell<Option<[f64; 4]>>,
    /// The places the open view makes editable, as last sent to the map; `None` until there is a view.
    editable: RefCell<Option<Vec<String>>>,
    /// The shapes where streets meet and their streets (`overlay::meetings`), for the city view they were made from:
    /// the view changes with the city, not with every move of the map.
    meetings: RefCell<Option<(Rc<CityView>, Meetings)>>,
    /// The curbside uses and the stops as last sent to the map, as (layers, data): they are sent only when they change.
    sent_curbside: RefCell<(String, String)>,
    /// The same for the streets' pieces and traffic calming: the city view and the design they were made for.
    sent_pieces: RefCell<Option<(Rc<CityView>, Design)>>,
    /// The design of the streets drawn in plan and named in their text.
    design: ArcRwSignal<Design>,
    /// The map's zoom level, as it last said it; none until it has.
    zoom: ArcRwSignal<Option<f64>>,
    sent_stops: RefCell<(String, String)>,
    /// The same for the Transit layer.
    sent_transit: RefCell<(String, String)>,
    hot: ArcRwSignal<Option<String>>,
    search: ArcRwSignal<String>,
    /// The result the arrow keys have moved to, by index into `results`.
    active: ArcRwSignal<Option<usize>>,
    /// The places worded for the search, until the city, the language or the units change.
    worded: RefCell<Option<Worded>>,
    /// The area restrictions: the area rules' level of the details, and what the map shows of them.
    areas: Rc<AreasVm>,
    /// The planning goal chosen (#72): it marks network checks and offers a change to review, and changes nothing.
    goal: crate::shared::goals::GoalChoice,
    /// The goals and checks the page offers, and its title: set once, before the page is mounted.
    tools: RefCell<Tools>,
    /// The streets selected on the map, and in the Selected streets panel.
    selection: Rc<SelectionVm>,
    /// The change picked for the selected streets, and how far it has got.
    corridor_op: ArcRwSignal<Op>,
    corridor: ArcRwSignal<Stage>,
    /// The level of the details chosen: the city, the place a press shows (a second press on it, or Open, opens
    /// it), the area rules, a network check or the selected streets. An outline being drawn shows the area rules
    /// whatever this is.
    shown: ArcRwSignal<MapLevel>,
    /// The presentation panel, once the page has made it (`set_presentation`), and the signal that says it has.
    presentation: RefCell<Option<Rc<dyn PresentationPanel>>>,
    presentation_made: ArcRwSignal<bool>,
    /// The transit facts, once they are made (`set_transit`), and the signal that says they are.
    transit: RefCell<Option<Rc<dyn MapTransit>>>,
    transit_made: ArcRwSignal<bool>,
    /// The Transit layer's switch and period (`transit.rs`).
    layer: transit::Layer,
    /// The announcer the map speaks through, which keeps what it said last (`say_again`).
    said: Rc<LastSaid>,
    /// The last change made to the selected streets, which can be taken back as one step while this page is open.
    undoable: ArcRwSignal<Option<(Op, corridor::Undo)>>,
    /// The network findings for the city view they were made from: the rules run again only when the city changes.
    network: RefCell<Option<NetworkMemo>>,
    /// The streets inside every area, for the city view and the areas they were found from: the status line, the
    /// checks lead and the city's Area rules row all count them, and they are found again only when either changes.
    area_findings: RefCell<Option<AreaFindings>>,
    /// Whether a report is being written: a second request meanwhile is ignored.
    report_running: Cell<bool>,
    /// Whether the last report attempt failed: the page shows `map-report-failed` until the next attempt or a dismissal.
    report_failed: ArcRwSignal<bool>,
    /// The roads around the place, as `[lon, lat]` lines, once they have come: drawn as context, read by nothing else.
    context: RefCell<Vec<Vec<[f64; 2]>>>,
    /// In the tests: how many streets were read to check them against an area's rule.
    #[cfg(test)]
    editors_read: Cell<usize>,
}

impl MapVm {
    /// The city of the area chosen, saying what it says in the language of `i18n` (the one the shell
    /// switches). When that area's roads could not be had it is a city of no places, named after the area.
    /// `version` is the product's, which the report names.
    pub fn new(ports: Ports, i18n: Rc<I18n>, version: &'static str) -> Rc<MapVm> {
        let store = CityStore::current(ports.storage.clone(), crate::project::context::area_of(&*ports.storage));
        MapVm::over(store, ports, i18n, version)
    }

    /// In the tests: the page over the hand-made city they are written against.
    #[cfg(test)]
    pub fn on_sample(ports: Ports, i18n: Rc<I18n>) -> Rc<MapVm> {
        let store = CityStore::sample(ports.storage.clone());
        MapVm::over(store, ports, i18n, "9.9.9")
    }

    fn over(store: CityStore, ports: Ports, i18n: Rc<I18n>, version: &'static str) -> Rc<MapVm> {
        // Everything the map, its selection and its area rules say goes through one announcer that keeps the last.
        let said = Rc::new(LastSaid { inner: ports.announcer.clone(), last: RefCell::new(None) });
        let ports = Ports { announcer: said.clone(), ..ports };
        // The standards profile the street page uses, in force before the city is read: the map's network checks, and
        // the junction checks behind its status (both today's design and the one first laid out), follow it.
        crate::standards::store::activate(ports.storage.clone());
        let has_roads = store.has_network();
        let model = CityModel { city: store.open(), region: store.region() };
        let core = Core::new(model);
        let world = World::round(core.view_now().bounds_mm);
        let canvas = if has_roads { CanvasState::Waiting } else { CanvasState::Unavailable(NO_ROADS) };
        let areas = AreasVm::new(ports.clone(), i18n.clone());
        let selection = SelectionVm::new(ports.clone(), i18n.clone());
        Rc::new_cyclic(|me| MapVm {
            me: me.clone(),
            core,
            store,
            goal: crate::shared::goals::GoalChoice::new(ports.storage.clone()),
            tools: RefCell::new(Tools::all()),
            layer: transit::Layer::new(ports.storage.clone()),
            ports,
            i18n,
            version,
            camera: ArcRwSignal::new(Camera::new(world, 800.0, 520.0)),
            canvas: ArcRwSignal::new(canvas),
            drawn: ArcRwSignal::new(false),
            why_no_roads: ArcRwSignal::new(None),
            moved: Cell::new(false),
            viewport: Cell::new(None),
            editable: RefCell::new(None),
            meetings: RefCell::new(None),
            sent_curbside: RefCell::new((String::new(), String::new())),
            sent_pieces: RefCell::new(None),
            design: ArcRwSignal::new(Design::After),
            zoom: ArcRwSignal::new(None),
            sent_stops: RefCell::new((String::new(), String::new())),
            sent_transit: RefCell::new((String::new(), String::new())),
            hot: ArcRwSignal::new(None),
            search: ArcRwSignal::new(String::new()),
            active: ArcRwSignal::new(None),
            worded: RefCell::new(None),
            areas,
            selection,
            corridor_op: ArcRwSignal::new(Op::ALL[0]),
            corridor: ArcRwSignal::new(Stage::Idle),
            shown: ArcRwSignal::new(MapLevel::City),
            presentation: RefCell::new(None),
            presentation_made: ArcRwSignal::new(false),
            transit: RefCell::new(None),
            transit_made: ArcRwSignal::new(false),
            said,
            undoable: ArcRwSignal::new(None),
            network: RefCell::new(None),
            area_findings: RefCell::new(None),
            report_running: Cell::new(false),
            report_failed: ArcRwSignal::new(false),
            context: RefCell::new(Vec::new()),
            #[cfg(test)]
            editors_read: Cell::new(0),
        })
    }

    // ---- properties ----

    pub fn view(&self) -> Rc<CityView> {
        self.core.view()
    }

    pub fn units(&self) -> Units {
        self.core.units()
    }

    /// The page's words, which the shell switches.
    pub fn i18n(&self) -> &Rc<I18n> {
        &self.i18n
    }

    /// The ports the map works through, for what is put beside it on its page.
    pub fn ports(&self) -> Ports {
        self.ports.clone()
    }

    /// The project the map is opened in; none outside a project (the About page's city).
    pub fn project(&self) -> Option<String> {
        self.ports.storage.project()
    }

    /// Whether the map shows its project read-only (`Storage::read_only`): the selected streets cannot be changed and
    /// no area drawn, renamed or deleted (each command refuses and says so); choosing, searching, moving the map, the
    /// checks and the report go on, and the places it opens open read-only.
    pub fn read_only(&self) -> bool {
        self.ports.storage.read_only()
    }

    /// Says so, and is true, when the map shows its project read-only: the command that asks changes nothing.
    fn refuse_read_only(&self) -> bool {
        let read_only = self.read_only();
        if read_only {
            self.ports.announcer.say(&self.i18n.tr_now("read-only-refused", &Args::new()));
        }
        read_only
    }

    /// The message `key`, for a view: drawn again when the language is switched.
    pub fn word(&self, key: &str) -> String {
        self.i18n.tr(key, &Args::new())
    }

    /// What the city says, for a view: drawn again when the language or the units change.
    pub fn say(&self, said: &Said) -> String {
        said::say(&self.i18n, self.units(), said)
    }

    pub fn title(&self) -> String {
        self.view().name.to_string()
    }

    fn junctions(v: &CityView) -> Vec<&NodeView> {
        let mut j: Vec<&NodeView> = v.nodes.iter().filter(|n| n.junction).collect();
        j.sort_by_key(|n| n.number);
        j
    }

    /// `9 junctions, 32 streets`.
    pub fn counts(&self) -> String {
        let v = self.view();
        let junctions = Said::new("map-junction-count").with("n", Arg::Num(Self::junctions(&v).len() as i64));
        self.say(&Said::new("map-counts").with("junctions", Arg::Said(Box::new(junctions))).with("streets", streets(v.edges.len())))
    }

    pub fn places(&self) -> usize {
        self.view().places
    }

    /// A city with nothing in it: an area whose roads could not be had, or that has none.
    fn has_no_places(&self) -> bool {
        self.places() == 0
    }

    pub fn changes(&self) -> usize {
        self.view().edited
    }

    fn tag(ok: bool, edited: bool) -> Option<StateTag> {
        if !ok { Some(StateTag { key: "map-state-bad", bad: true }) } else { edited.then_some(StateTag { key: "map-state-changed", bad: false }) }
    }

    /// The junctions, in the order of their numbers, as rows to open.
    pub fn junction_rows(&self) -> Vec<PlaceRow> {
        let (v, project, read_only) = (self.view(), self.project(), self.read_only());
        Self::junctions(&v).into_iter().map(|n| Self::junction_row(n, project.as_deref(), read_only)).collect()
    }

    fn junction_row(n: &NodeView, project: Option<&str>, read_only: bool) -> PlaceRow {
        PlaceRow {
            href: junction_href(n.uid, project, read_only),
            hot: format!("j-{}", n.uid),
            name: n.name.clone(),
            sub: Said::new("map-junction-sub").with("control", control(n, false)).with("streets", streets(n.arms)),
            tag: Self::tag(n.ok, n.edited),
        }
    }

    /// The streets, as rows to open. The width in the small print is written in the units and with the
    /// decimal mark of the page now; the rows are made again when either changes.
    pub fn street_rows(&self) -> Vec<PlaceRow> {
        let (v, project, read_only) = (self.view(), self.project(), self.read_only());
        v.edges.iter().map(|e| self.street_row(e, project.as_deref(), read_only)).collect()
    }

    fn street_row(&self, e: &EdgeView, project: Option<&str>, read_only: bool) -> PlaceRow {
        PlaceRow {
            href: street_href(e.uid, project, read_only),
            hot: format!("s-{}", e.uid),
            name: e.called.clone(),
            sub: street_said(["map-street-sub", "map-street-sub-zones", "map-street-sub-programme", "map-street-sub-zones-programme"], e)
                .with("ends", Arg::Said(Box::new(e.ends.clone())))
                .with("width", Arg::Text(self.units().length_in(e.row_mm, self.i18n.locale()))),
            tag: Self::tag(e.ok, e.edited),
        }
    }

    // ---- search ----

    /// What was typed in the search box.
    pub fn search_text(&self) -> String {
        self.search.get()
    }

    pub fn set_search(&self, text: &str) {
        self.search.set(text.to_string());
        self.active.set(None);
    }

    /// The places the search finds: the junctions, then the streets.
    pub fn results(&self) -> Vec<PlaceRow> {
        if self.terms().is_empty() {
            return Vec::new();
        }
        let (j, s) = self.narrowed();
        j.into_iter().chain(s).collect()
    }

    /// How many results the dropdown shows before it says how many more there are.
    pub const SHOWN: usize = 8;

    /// The result the arrow keys are on.
    pub fn active_result(&self) -> Option<usize> {
        self.active.get()
    }

    /// Moves down (1) or up (-1) the results shown, and stops at the ends.
    pub fn move_active(&self, by: i32) {
        let n = self.results().len().min(Self::SHOWN) as i32;
        if n == 0 {
            return;
        }
        let at = self.active.get_untracked().map_or(-1, |i| i as i32);
        self.active.set(Some((at + by).clamp(0, n - 1) as usize));
    }

    /// The words searched for, lower case.
    fn terms(&self) -> Vec<String> {
        fold(&self.search.get()).split_whitespace().map(String::from).collect()
    }

    /// The junction rows and the street rows, each with the folded text the page shows for it, worded once
    /// for the city, the language and the units they were worded for. Reading it is tracked, so a closure
    /// that reads it draws again when any of the three changes; typing does not word the places again.
    fn worded_rows(&self) -> Rc<WordedRows> {
        let (view, locale, units) = (self.view(), self.i18n.locale(), self.units());
        if let Some(w) = &*self.worded.borrow()
            && Rc::ptr_eq(&w.view, &view)
            && w.locale == locale
            && w.units == units
        {
            return w.rows.clone();
        }
        let word = |rows: Vec<PlaceRow>| -> Vec<(PlaceRow, String)> {
            rows.into_iter()
                .map(|r| {
                    let text = fold(&format!("{} {}", self.say(&r.name), self.say(&r.sub)));
                    (r, text)
                })
                .collect()
        };
        let rows = Rc::new((word(self.junction_rows()), word(self.street_rows())));
        *self.worded.borrow_mut() = Some(Worded { view, locale, units, rows: rows.clone() });
        rows
    }

    /// The junctions and the streets that the search leaves. The whole phrase is
    /// looked for in a place's name and small print first, so that "junction 4"
    /// finds Junction 4 and the streets that end there and not every junction of
    /// four streets; when that finds nothing, each word is looked for on its own.
    /// What is looked in is the text the page shows, in its language, worded by
    /// `worded_rows`, so the results follow a switch of language or units.
    fn narrowed(&self) -> (Vec<PlaceRow>, Vec<PlaceRow>) {
        let terms = self.terms();
        let worded = self.worded_rows();
        let (junctions, streets) = (&worded.0, &worded.1);
        let phrase = terms.join(" ");
        let keep =
            |rows: &[(PlaceRow, String)], found: &dyn Fn(&str) -> bool| rows.iter().filter(|(_, t)| found(t)).map(|(r, _)| r.clone()).collect::<Vec<_>>();
        let by_phrase = |t: &str| t.contains(&phrase);
        let by_words = |t: &str| terms.iter().all(|w| t.contains(w.as_str()));
        let (j, st) = (keep(junctions, &by_phrase), keep(streets, &by_phrase));
        if j.is_empty() && st.is_empty() { (keep(junctions, &by_words), keep(streets, &by_words)) } else { (j, st) }
    }

    /// Whether something is searched for: the dropdown is open then, with the places or with what to do.
    pub fn searching(&self) -> bool {
        !self.terms().is_empty()
    }

    /// How the search came out, or nothing when nothing is searched for.
    pub fn search_note(&self) -> Option<String> {
        if self.terms().is_empty() {
            return None;
        }
        if self.has_no_places() {
            return Some(self.word("map-search-no-places"));
        }
        let n = self.results().len();
        let i18n = &self.i18n;
        Some(if n == 0 {
            i18n.tr("map-search-none", &Args::new().str("query", self.search.get().trim()).num("places", self.places() as i64))
        } else if n > Self::SHOWN {
            i18n.tr("map-search-found-more", &Args::new().num("n", n as i64).num("shown", Self::SHOWN as i64))
        } else {
            i18n.tr("map-search-found", &Args::new().num("n", n as i64))
        })
    }

    /// The result Enter acts on: the one the arrow keys are on, else the first.
    fn chosen(&self) -> Option<PlaceRow> {
        let at = self.active.get_untracked().unwrap_or(0).min(Self::SHOWN - 1);
        self.results().into_iter().nth(at)
    }

    /// Where pressing Enter goes.
    pub fn chosen_href(&self) -> Option<String> {
        self.chosen().map(|r| r.href)
    }

    /// Shift+Enter in the search: the chosen result joins the selection instead of opening. Nothing found, nothing done.
    pub fn toggle_chosen(&self) {
        if let Some(row) = self.chosen() {
            self.toggle_selected(Some(&row.hot));
        }
    }

    /// How a junction is told on the map.
    #[cfg(any(test, feature = "testing"))]
    pub fn junction_label(&self, uid: u32) -> String {
        let units = self.units();
        self.view().nodes.iter().find(|n| n.uid == uid).map(|n| junction_label(n, &self.i18n, units)).unwrap_or_default()
    }

    /// How a street is told to a screen reader (the selected streets, their announcements, the review of a change to
    /// them): its pieces in the design the map draws, which says when they are the ones before the change.
    pub fn street_label(&self, uid: u32) -> String {
        let units = self.units();
        self.view().edges.iter().find(|e| e.uid == uid).map(|e| street_label(e, &self.i18n, units, self.design())).unwrap_or_default()
    }

    /// Every place, as the notes list them: junctions, then streets. Each is its link, its name still
    /// unworded (only the places a note lists need words, see `note_item`), whether it works, whether it
    /// was changed and what fails.
    fn places_for_notes<'a>(&self, v: &'a CityView) -> Vec<(String, Said, bool, bool, &'a [Said])> {
        let mut all = Vec::new();
        let project = self.project();
        for n in Self::junctions(v) {
            all.push((junction_href(n.uid, project.as_deref(), self.read_only()), n.name.clone(), n.ok, n.edited, n.failing.as_slice()));
        }
        for e in &v.edges {
            let name = street_note(e.called.clone(), e.ends.clone());
            all.push((street_href(e.uid, project.as_deref(), self.read_only()), name, e.ok, e.edited, e.failing.as_slice()));
        }
        all
    }

    /// A place of `places_for_notes` as a line of a note, its name worded in the language now.
    fn note_item(&self, href: String, name: &Said) -> NoteItem {
        NoteItem { href, name: self.say(name), detail: String::new() }
    }

    /// The places that need attention, with what is wrong.
    pub fn failing_items(&self) -> Vec<NoteItem> {
        let v = self.view();
        self.places_for_notes(&v)
            .into_iter()
            .filter(|p| !p.2)
            .map(|(href, name, _, _, f)| {
                let mut i = self.note_item(href, &name);
                i.detail = all_said(&self.i18n, self.units(), f).join("; ");
                i
            })
            .collect()
    }

    // ---- the design review report ----

    /// The design review report as data, worded in the language the page is in now: from the city view and the
    /// network findings already worked out, with no rule run again.
    pub fn report_data(&self) -> cityloom_report::ReportData {
        let v = self.core.view_now();
        let network = self.network_report_of(v.clone(), untrack(|| self.transit_routes()));
        let by = |severity| network.findings.iter().filter(|f| f.severity == severity).count();
        let facts = report::Facts {
            area: v.name.to_string(),
            streets: v.edges.len(),
            junctions: v.nodes.iter().filter(|n| n.junction).count(),
            places: v.places,
            edited: v.edited,
            failing: v.failing,
            problems: by(Severity::Problem),
            notices: by(Severity::Notice),
            standard: said::say_now(&self.i18n, self.units(), &crate::standards::model::in_force()),
            profile_figures: crate::standards::model::set_apart(&crate::standards::model::Field::FORM),
            ..Default::default()
        };
        let (place_pages, left_out, feeds) = self.core.read(|m| report::place_pages(&m.city, &v, m.region, &self.i18n, self.units()));
        let units = self.units();
        let areas: Vec<_> = self.areas.list_now().into_iter().map(|r| (r.clone(), self.findings_in(&v, &[r]))).collect();
        // The area rules follow the network checks on one page: a city with none declared would leave a page nearly empty.
        let network_and_areas = [report_review::network_page(&network, &self.i18n, units), report_review::area_page(&areas, &self.i18n, units)].concat();
        let review_pages = vec![network_and_areas];
        let facts = report::Facts { place_pages, left_out, feeds, review_pages, ..facts };
        report::build(&facts, self.version, self.ports.storage.now_ms(), &self.i18n)
    }

    /// Writes the report as a PDF and gives it to the person to keep; says so when it cannot. A request made while
    /// one is under way is ignored.
    pub fn download_report(&self) {
        if self.report_running.replace(true) {
            return;
        }
        self.report_failed.set(false);
        let data = self.report_data();
        let name = format!("cityloom-{}.pdf", report::slug(&self.core.view_now().name));
        let Ok(json) = serde_json::to_string(&data) else {
            self.report_running.set(false);
            self.report_failure();
            return;
        };
        let me = self.me.clone();
        self.ports.pdf.write(
            json,
            Box::new(move |result| {
                let Some(vm) = me.upgrade() else { return };
                vm.report_running.set(false);
                let saved = match result {
                    Ok(bytes) => vm.ports.downloads.save(&name, "application/pdf", bytes),
                    Err(e) => Err(e),
                };
                if saved.is_err() {
                    vm.report_failure();
                }
            }),
        );
    }

    /// Says a report failed: to a screen reader and, until the next attempt or a dismissal, on the page.
    fn report_failure(&self) {
        self.report_failed.set(true);
        self.ports.announcer.say(&self.i18n.tr_now("map-report-failed", &Args::new()));
    }

    /// Whether the notice of a failed report is shown (tracked, for a view).
    pub fn report_failed(&self) -> bool {
        self.report_failed.get()
    }

    /// Closes the notice of a failed report.
    pub fn dismiss_report_notice(&self) {
        self.report_failed.set(false);
    }

    // ---- the network checks ----
    //
    // Findings that span the loaded streets, counted apart from the places' own checks (the status line and the
    // checks lead do not count them). They are worked out from the city as the map read it, so an edit made on a
    // street or junction page shows when the map reads the city again (it does when the page is shown, or when
    // another tab writes).

    /// Every finding of the network checks, found again when the city changes.
    fn network_report(&self) -> Rc<NetworkReport> {
        self.network_report_of(self.view(), self.transit_routes())
    }

    /// The same for a view already in hand (a command reads it untracked).
    fn network_report_of(&self, view: Rc<CityView>, routes: Rc<Vec<RouteRead>>) -> Rc<NetworkReport> {
        if let Some((seen, seen_routes, found)) = &*self.network.borrow()
            && Rc::ptr_eq(seen, &view)
            && (Rc::ptr_eq(seen_routes, &routes) || *seen_routes == routes)
        {
            return found.clone();
        }
        let found = Rc::new(network::check(&self.core.read(|m| m.city.network_read(m.region)), &routes));
        *self.network.borrow_mut() = Some((view, routes, found.clone()));
        found
    }

    /// How many findings the network checks have in all.
    #[cfg(any(test, feature = "testing"))]
    pub fn network_count(&self) -> usize {
        self.network_report().findings.len()
    }

    fn count_text(&self, n: usize) -> String {
        let key = match n {
            0 => "net-count-none",
            1 => "net-count-one",
            _ => "net-count",
        };
        self.i18n.tr(key, &Args::new().num("n", n as i64))
    }

    /// The one line above the network checks: how many findings the page's checks have and, on a page that checks crossings,
    /// how many junctions could not be read.
    pub fn network_lead(&self) -> String {
        if self.has_no_places() {
            return self.word("net-no-places");
        }
        let report = self.network_report();
        let checks = &self.tools.borrow().checks;
        let n = report.findings.iter().filter(|f| checks.contains(&f.rule)).count();
        let mut lead = if n == 0 { self.word("net-page-lead-none") } else { self.i18n.tr("net-page-lead", &Args::new().num("n", n as i64)) };
        if report.unreadable > 0 && checks.contains(&Check::Crossings) {
            lead.push(' ');
            lead.push_str(&self.i18n.tr("net-unreadable", &Args::new().num("n", report.unreadable as i64)));
        }
        lead
    }

    /// Which standard the checks use, as the street page's Profiles row says it. Read with the city view, which
    /// `reload` makes anew after activating the profile kept, so a view of it follows a profile chosen elsewhere.
    pub fn standard_in_force(&self) -> String {
        let _ = self.view();
        self.say(&crate::standards::model::in_force())
    }

    /// The page's checks, each with its count and its findings (the first `NETWORK_SHOWN` of them), in a fixed order.
    /// None when the city has no places.
    pub fn network_rules(&self) -> Vec<NetworkCheck> {
        self.tools.borrow().checks.iter().filter_map(|&rule| self.network_check(rule)).collect()
    }

    /// The check `rule` with what it found in the city; none in a city with no places, which offers no checks. The
    /// rows and a check's own level are both made here, so they count the same findings.
    fn network_check(&self, rule: Check) -> Option<NetworkCheck> {
        if self.has_no_places() {
            return None;
        }
        let report = self.network_report();
        if !report.judged(rule) {
            return None;
        }
        Some(self.check_of(rule, report.findings.iter().filter(|f| f.rule == rule).collect()))
    }

    /// The lines of the routes a route check lists, worded only for the check shown: a row does not list them.
    fn route_lines(&self, rule: Check) -> Vec<RouteLine> {
        let report = self.network_report();
        match rule {
            Check::Routes => report.routes.iter().map(|r| RouteLine { text: self.route_line(r), stops: Vec::new() }).collect(),
            Check::RouteStops => report.route_stops.iter().map(|r| self.stops_line(r)).collect(),
            _ => Vec::new(),
        }
    }

    /// One check with its count (all the findings) and the first of them.
    fn check_of(&self, rule: Check, found: Vec<&NetworkFinding>) -> NetworkCheck {
        let hidden = found.len().saturating_sub(NETWORK_SHOWN);
        NetworkCheck {
            id: rule.id(),
            source: rule.rule(),
            label: self.check_label(rule.id()),
            count: found.len(),
            count_text: self.count_text(found.len()),
            items: found.into_iter().take(NETWORK_SHOWN).map(|f| self.network_item(f)).collect(),
            more: (hidden > 0).then(|| self.i18n.tr("net-more-findings", &Args::new().num("n", hidden as i64))),
            profile_figures: crate::standards::model::set_apart(rule.fields()),
            routes: Vec::new(),
        }
    }

    fn route_line(&self, r: &RouteCoverage) -> String {
        let key = if r.agency.is_empty() { "net-routes-row-no-agency" } else { "net-routes-row" };
        let args = Args::new()
            .str("route", r.name.clone())
            .str("agency", r.agency.clone())
            .str("length", self.units().length_whole_in(r.length_clamped_mm(), self.i18n.locale()))
            .num("after", r.percent(r.lane_mm))
            .num("before", r.percent(r.imported_mm));
        self.i18n.tr(key, &args)
    }

    fn stops_line(&self, r: &RouteStops) -> RouteLine {
        let key = if r.agency.is_empty() { "net-stops-row-no-agency" } else { "net-stops-row" };
        let n = |v: usize| v as i64;
        let judged = |tally: &StopTally, v: usize| if tally.judged() { v.to_string() } else { self.word("net-stops-unjudged") };
        let args = Args::new()
            .str("route", r.name.clone())
            .str("agency", r.agency.clone())
            .num("stops", n(r.after.stops))
            .str("shelter", judged(&r.after, r.after.no_shelter))
            .str("shelterbefore", judged(&r.before, r.before.no_shelter))
            .str("size", judged(&r.after, r.after.short_or_narrow))
            .str("sizebefore", judged(&r.before, r.before.short_or_narrow))
            .num("unmatched", n(r.after.unmatched))
            .num("unmatchedbefore", n(r.before.unmatched));
        RouteLine { text: self.i18n.tr(key, &args), stops: r.stops.iter().map(|s| stop_line(s, &|k, a| self.i18n.tr(k, a), &|d| self.say(d))).collect() }
    }

    fn network_item(&self, f: &NetworkFinding) -> NetworkItem {
        let (severity, key) = match f.severity {
            Severity::Problem => ("problem", "net-severity-problem"),
            Severity::Notice => ("notice", "net-severity-notice"),
        };
        let (places, more_places) = self.place_links(&f.places);
        NetworkItem { rule: f.rule.id(), severity, severity_word: self.word(key), text: self.say(&f.said), places, more_places }
    }

    /// The first `NETWORK_PLACES` of a finding's places as links, and `and 5 more places` for the rest.
    fn place_links(&self, places: &[Place]) -> (Vec<NetworkPlace>, Option<String>) {
        let hidden = places.len().saturating_sub(NETWORK_PLACES);
        let project = self.project();
        let links = places
            .iter()
            .take(NETWORK_PLACES)
            .map(|p| match p.kind {
                PlaceKind::Street => {
                    NetworkPlace { href: street_href(p.uid, project.as_deref(), self.read_only()), hot: format!("s-{}", p.uid), name: self.say(&p.name) }
                }
                PlaceKind::Junction => {
                    NetworkPlace { href: junction_href(p.uid, project.as_deref(), self.read_only()), hot: format!("j-{}", p.uid), name: self.say(&p.name) }
                }
            })
            .collect();
        (links, (hidden > 0).then(|| self.i18n.tr("net-more-places", &Args::new().num("n", hidden as i64))))
    }

    /// How many streets break the rule of an area they are inside (a speed limit never does).
    fn streets_in_conflict(&self) -> usize {
        let mut uids: Vec<u32> = self.all_findings().iter().filter(|f| !f.conflicts.is_empty()).map(|f| f.uid).collect();
        uids.sort_unstable();
        uids.dedup();
        uids.len()
    }

    pub fn checks_lead(&self) -> String {
        if self.has_no_places() {
            return self.word("map-checks-no-places");
        }
        let v = self.view();
        let all = self.places_for_notes(&v);
        let failing = all.iter().filter(|p| !p.2).count();
        let streets = self.streets_in_conflict();
        if failing == 0 && streets > 0 {
            self.i18n.tr("map-checks-conflicts", &Args::new().num("streets", streets as i64))
        } else if failing > 0 {
            self.i18n.tr("map-checks-failing", &Args::new().num("n", failing as i64))
        } else {
            self.i18n.tr("map-checks-pass", &Args::new().num("n", all.len() as i64))
        }
    }

    /// The places that have been changed, and whether each still works.
    pub fn changed_items(&self) -> Vec<NoteItem> {
        let v = self.view();
        self.places_for_notes(&v)
            .into_iter()
            .filter(|p| p.3)
            .map(|(href, name, ok, _, f)| {
                let mut i = self.note_item(href, &name);
                i.detail = if ok {
                    self.word("map-still-works")
                } else {
                    let failing = all_said(&self.i18n, self.units(), f).join("; ").to_lowercase();
                    self.i18n.tr("map-detail-needs-attention", &Args::new().str("failing", failing))
                };
                i
            })
            .collect()
    }

    pub fn changes_lead(&self) -> String {
        if self.has_no_places() {
            return self.word("map-changes-no-places");
        }
        let n = self.places_for_notes(&self.view()).iter().filter(|p| p.3).count();
        if n > 0 { self.i18n.tr("map-changes-some", &Args::new().num("n", n as i64)) } else { self.word("map-changes-none") }
    }

    /// Whether the city works, in one line. A page without verdicts claims no more than the places' own checks, and
    /// says where the ones that need attention are listed.
    pub fn status(&self) -> Status {
        if self.has_no_places() {
            // Nothing works, since there is nothing: not a tick.
            return Status { text: self.word("map-nothing-to-show"), bad: true };
        }
        let verdicts = self.tools.borrow().verdicts;
        let v = self.view();
        let bad: Vec<String> = self.places_for_notes(&v).into_iter().filter(|p| !p.2).map(|p| self.say(&p.1)).collect();
        let streets = self.streets_in_conflict();
        if bad.is_empty() && streets > 0 {
            return Status { text: self.i18n.tr("map-status-conflicts", &Args::new().num("n", v.places as i64).num("streets", streets as i64)), bad: true };
        }
        if bad.is_empty() {
            let key = if verdicts { "map-status-ok" } else { "map-status-ok-own" };
            return Status { text: self.i18n.tr(key, &Args::new().num("n", v.places as i64)), bad: false };
        }
        let key = if bad.len() > 3 { "map-status-bad-more" } else { "map-status-bad" };
        let names = bad.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
        let mut text = self.i18n.tr(key, &Args::new().num("n", bad.len() as i64).str("names", names));
        if !verdicts {
            text.push(' ');
            text.push_str(&self.i18n.tr("map-status-listed", &Args::new().num("n", bad.len() as i64)));
        }
        Status { text, bad: true }
    }

    pub fn camera(&self) -> Camera {
        self.camera.get()
    }

    pub fn view_box(&self) -> String {
        self.camera.get().view_box()
    }

    /// The place the pointer or the focus is on, which the map and the lists show together.
    #[cfg(any(test, feature = "testing", target_arch = "wasm32"))]
    pub fn hot(&self) -> Option<String> {
        self.hot.get()
    }

    // ---- commands ----

    pub fn set_hot(&self, hot: Option<String>) {
        if self.hot.get_untracked() != hot {
            self.hot.set(hot);
        }
    }

    pub fn set_region(&self, region: usize) {
        self.core.edit(|m| m.region = region);
    }

    /// The region the city is shown in, by index into the catalogue.
    pub fn region(&self) -> usize {
        self.core.read(|m| m.region)
    }

    /// The city is read again from where it is kept: another tab wrote it, the
    /// page is shown again, or it was started over.
    pub fn reload(&self) {
        // A profile chosen on another page since shows here when the page is shown again.
        crate::standards::store::activate(self.ports.storage.clone());
        let city = self.store.open();
        self.core.edit(|m| m.city = city);
    }

    /// The city is opened again because its roads have arrived since this view-model was made (the About page is
    /// built before the area's roads are read): it is read again and the camera is put on the whole of it.
    pub fn reopen(&self) {
        self.reload();
        let world = World::round(self.core.view_now().bounds_mm);
        self.update_camera(|c| {
            c.world = world;
            c.moved = false;
            c.fit();
        });
    }

    fn update_camera(&self, f: impl FnOnce(&mut Camera)) {
        self.camera.update(f);
    }

    /// The window the map fills changed size.
    #[cfg(any(test, feature = "testing", target_arch = "wasm32"))]
    pub fn resize(&self, width: f64, height: f64) {
        self.update_camera(|c| c.resize(width, height));
    }

    // ---- the map ----

    pub fn canvas_state(&self) -> CanvasState {
        self.canvas.get()
    }

    /// Whether the streets are still to be drawn on a map that may yet draw them.
    #[cfg(any(test, feature = "testing", target_arch = "wasm32"))]
    pub fn loading(&self) -> bool {
        match self.canvas.get() {
            CanvasState::Waiting => true,
            CanvasState::Ready => !self.drawn.get(),
            CanvasState::Unavailable(_) => false,
        }
    }

    /// Why the page's load could not have the area's roads (`place::why_no_roads`), for a map that has none.
    pub fn set_why_no_roads(&self, why: Option<Said>) {
        self.why_no_roads.set(why);
    }

    /// The reason the note shows: the load's, where the map cannot be drawn for want of roads.
    fn shown_reason(&self) -> Option<Said> {
        (self.canvas.get() == CanvasState::Unavailable(NO_ROADS)).then(|| self.why_no_roads.get()).flatten()
    }

    /// What the note over the map says while the map cannot be drawn; none while it can, or may yet.
    pub fn canvas_note(&self) -> Option<String> {
        match self.canvas_state() {
            CanvasState::Unavailable(key) => Some(self.shown_reason().map_or_else(|| self.word(key), |why| self.say(&why))),
            _ => None,
        }
    }

    /// Whether a screen reader has yet to be told what the note says: the page's load announces its own reason
    /// (`project::loading::prepare_city`), so the note that shows it is not a live region.
    pub fn canvas_note_is_news(&self) -> bool {
        self.shown_reason().is_none()
    }

    /// Where the city lies on the earth: known once its area's roads are.
    pub fn projection(&self) -> Option<Projection> {
        crate::city::projection::for_store(&self.store, self.core.view_now().origin_m)
    }

    /// Listens to what the map says, and tells it the units. Called once, by the page that has a map.
    pub fn attach(&self) {
        let me = self.me.clone();
        self.ports.mapper.listen(Box::new(move |event| {
            if let Some(vm) = me.upgrade() {
                vm.on_map_event(event);
            }
        }));
        self.ports.mapper.set_imperial(matches!(self.core.units(), Units::Feet));
    }

    /// What the map says. While an outline is drawn a press is always a corner of it (or closes it, on its first
    /// corner), whatever lies under it; while one is named a press does nothing. Otherwise a press on a place opens
    /// it, even inside an area, and a press elsewhere selects the area there, or none. A corner dragged is the
    /// areas'; the map tells of no press for the click that ends it.
    fn on_map_event(&self, event: MapEvent) {
        match event {
            MapEvent::Ready => self.canvas_ready(),
            MapEvent::Failed => self.give_up(MISSING),
            MapEvent::Drawn => self.drawn.set(true),
            MapEvent::Press { at, hot, area, vertex } => match self.areas.draw_now() {
                Draw::Drawing(_) => self.areas.on_press(at, vertex),
                Draw::Naming(_) => {}
                Draw::Idle => self.press_idle(hot.as_deref(), area.as_deref()),
            },
            MapEvent::Vertex { area, index, at, done } => self.areas.drag_vertex(&area, index, at, done),
            // A press with Shift held is a press all the same while an outline is drawn.
            MapEvent::Toggle { at, hot, vertex } => match self.areas.draw_now() {
                Draw::Drawing(_) => self.areas.on_press(at, vertex),
                Draw::Naming(_) => {}
                Draw::Idle => self.toggle_selected(hot.as_deref()),
            },
            MapEvent::Hover { hot } => self.set_hot(hot),
            MapEvent::Moved => self.moved.set(true),
            MapEvent::View { bounds } => {
                self.viewport.set(Some(bounds));
                self.sync_editable();
            }
            MapEvent::Zoom { zoom } => {
                if self.zoom.get_untracked() != Some(zoom) {
                    self.zoom.set(Some(zoom));
                }
                // Before is in force only while its switch is there to say so and take it back
                if zoom < f64::from(style::PIECES_MIN_ZOOM) {
                    self.choose_design(Design::After);
                }
            }
        }
    }

    /// A press while no outline is drawn: on a place it may open (`hot`, if the map lets it be edited), it shows
    /// that place, or opens it when it is shown already; otherwise it chooses the `area` pressed, or none.
    fn press_idle(&self, hot: Option<&str>, area: Option<&str>) {
        let place = hot.filter(|h| self.can_edit(h));
        match place.and_then(|hot| href_of(hot, self.project().as_deref(), self.read_only()).map(|href| (hot, href))) {
            // A first press shows the place in the details; a second on it opens it.
            Some((hot, href)) => {
                if self.shown.get_untracked() == MapLevel::Place(hot.to_string()) {
                    self.ports.navigator.go(&href);
                } else {
                    self.show_place(hot);
                }
            }
            None => {
                // A refused press on a place (muted, outside every outline) is not a press on nothing: it
                // lets no selected area go.
                let refused = hot.is_some() && place.is_none();
                if refused && area.is_none() {
                    return self.say_not_editable();
                }
                // A press on nothing goes back from a place to the city; with the area rules or a check
                // shown it keeps them (and lets a selected area go).
                if hot.is_none() && matches!(self.shown.get_untracked(), MapLevel::Place(_)) {
                    self.set_shown(MapLevel::City);
                }
                // An area pressed is shown with the area rules, its form open: the level first, then the
                // area chosen is said (see set_shown).
                if area.is_some() {
                    self.show_areas();
                }
                let before = self.areas.selected_id_now();
                self.areas.select(area);
                if refused && self.areas.selected_id_now() == before {
                    self.say_not_editable();
                }
            }
        }
    }

    // ---- the place a press shows ----

    /// Says again what the map said last. Showing the details presses the shell's own toggle, which announces
    /// itself and so speaks over what the press had just said; the view says that again after it.
    #[cfg(any(test, feature = "testing", target_arch = "wasm32"))]
    pub fn say_again(&self) {
        if let Some(text) = self.said.last.borrow().clone() {
            self.said.inner.say(&text);
        }
    }

    /// The place shown in the details, watched.
    pub fn picked(&self) -> Option<String> {
        match self.shown.get() {
            MapLevel::Place(hot) => Some(hot),
            _ => None,
        }
    }

    /// Shows a place in the details, or none (the city's level).
    pub fn pick(&self, hot: Option<&str>) {
        match hot {
            Some(hot) => self.set_shown(MapLevel::Place(hot.to_string())),
            None => self.show_city(),
        }
    }

    /// Chooses the level of the details. A new level forgets what the map said last, so that opening the details
    /// for it says again only what was said for it (`say_again`), never what was said for the one before. So a
    /// command that changes the level does so before it says anything about what it shows.
    fn set_shown(&self, level: MapLevel) {
        if self.shown.get_untracked() != level {
            self.said.last.borrow_mut().take();
            self.shown.set(level);
        }
    }

    /// What the details show, watched: an outline being drawn or named is always shown with the area rules.
    pub fn level(&self) -> MapLevel {
        if !matches!(self.areas.draw(), Draw::Idle) {
            return MapLevel::Areas;
        }
        self.shown.get()
    }

    /// Goes back to the city's level. A selected area is let go, since its form is no longer shown.
    pub fn show_city(&self) {
        self.set_shown(MapLevel::City);
        self.areas.select(None);
    }

    /// Shows the area rules.
    pub fn show_areas(&self) {
        self.set_shown(MapLevel::Areas);
    }

    /// Shows the network check `id` and its findings; an id that is no check of the page changes nothing.
    pub fn show_check(&self, id: &str) {
        if self.tools.borrow().checks.iter().any(|c| c.id() == id) {
            self.set_shown(MapLevel::Check(id.to_string()));
        }
    }

    /// The name of the network check `id`, as its row and its level give it.
    pub fn check_label(&self, id: &str) -> String {
        self.word(&format!("net-rule-{id}"))
    }

    /// The network check shown, with its findings. Watched.
    pub fn shown_check(&self) -> Option<NetworkCheck> {
        let MapLevel::Check(id) = self.shown.get() else { return None };
        let rule = Check::ALL.into_iter().find(|c| c.id() == id)?;
        let check = self.network_check(rule)?;
        Some(NetworkCheck { routes: self.route_lines(rule), ..check })
    }

    /// Whether the path may lead away from the area rules: not while an outline is drawn or named, which is finished,
    /// saved or cancelled there first. Watched.
    pub fn can_leave_areas(&self) -> bool {
        matches!(self.areas.draw(), Draw::Idle)
    }

    /// The row of the place shown: its name, small print, state and the address of its editor.
    pub fn picked_row(&self) -> Option<PlaceRow> {
        let hot = parse_hot(&self.picked()?)?;
        let (v, project, read_only) = (self.view(), self.project(), self.read_only());
        match hot {
            Hot::Street(uid) => v.edges.iter().find(|e| e.uid == uid).map(|e| self.street_row(e, project.as_deref(), read_only)),
            Hot::Junction(uid) => v.nodes.iter().find(|n| n.uid == uid && n.junction).map(|n| Self::junction_row(n, project.as_deref(), read_only)),
        }
    }

    /// The checks the place shown fails, worded as the map's notes word them.
    pub fn picked_failing(&self) -> Vec<Said> {
        let Some(hot) = self.picked().as_deref().and_then(parse_hot) else { return Vec::new() };
        let v = self.view();
        match hot {
            Hot::Street(uid) => v.edges.iter().find(|e| e.uid == uid).map(|e| e.failing.clone()).unwrap_or_default(),
            Hot::Junction(uid) => v.nodes.iter().find(|n| n.uid == uid).map(|n| n.failing.clone()).unwrap_or_default(),
        }
    }

    /// The pieces of the street shown and their widths, stretch by stretch, in the design the map draws; none for a
    /// junction. Watched.
    pub fn picked_pieces(&self) -> Vec<PieceList> {
        let Some(Hot::Street(uid)) = self.picked().as_deref().and_then(parse_hot) else { return Vec::new() };
        let (v, units, locale) = (self.view(), self.units(), self.i18n.locale());
        let Some(e) = v.edges.iter().find(|e| e.uid == uid) else { return Vec::new() };
        let length = |mm: i32| units.length_in(mm, locale);
        let heading = |s: &PieceStretch| self.i18n.tr("map-place-stretch", &Args::new().str("from", length(s.from_mm)).str("to", length(s.to_mm)));
        let item = |p: &PieceView| self.i18n.tr("map-place-piece", &Args::new().str("kind", self.word(&kind_key(p.kind))).str("width", length(p.width_mm)));
        let shown = stretches(e, self.design());
        shown.iter().map(|s| PieceList { heading: (shown.len() > 1).then(|| heading(s)), items: s.pieces.iter().map(item).collect() }).collect()
    }

    /// The heading of the picked street's pieces, which says when they are the ones before the change. Watched.
    pub fn pieces_heading(&self) -> String {
        self.word(if self.design() == Design::Before { "map-place-pieces-before" } else { "map-place-pieces" })
    }

    /// The traffic calming of the street shown, each element where it lies (from the street's first end, as the map
    /// lays it, also one under a junction's ground, which the map does not draw); none for a junction.
    /// Watched.
    pub fn picked_calming(&self) -> Vec<String> {
        let Some(Hot::Street(uid)) = self.picked().as_deref().and_then(parse_hot) else { return Vec::new() };
        let v = self.view();
        v.edges.iter().find(|e| e.uid == uid).map(|e| calming_items(e, &self.i18n, self.units(), self.design())).unwrap_or_default()
    }

    /// A first press on a place: show it, and say how to open it.
    fn show_place(&self, hot: &str) {
        self.pick(Some(hot));
        let name = self.picked_row().map(|r| self.say_now(&r.name)).unwrap_or_default();
        self.ports.announcer.say(&self.i18n.tr_now("map-picked", &Args::new().str("name", name)));
    }

    fn say_not_editable(&self) {
        self.ports.announcer.say(&self.i18n.tr_now("map-not-editable", &Args::new()));
    }

    /// There will be no map, unless the page never had one to wait for (which has said why already).
    fn give_up(&self, key: &'static str) {
        if self.store.has_network() {
            self.canvas.set(CanvasState::Unavailable(key));
        }
    }

    fn canvas_ready(&self) {
        if !self.store.has_network() {
            return;
        }
        self.canvas.set(CanvasState::Ready);
        self.sync_places();
        self.send_context();
        self.fit();
        self.sync_areas();
    }

    /// Sends the places to the map, once there is a map to show them on; a street that breaks the rule of an area it
    /// is inside is marked.
    pub fn sync_places(&self) {
        let Some(projection) = self.projection() else { return };
        let area = self.store.area();
        if self.canvas.get_untracked() != CanvasState::Ready {
            return;
        }
        let view = self.core.view_now();
        let in_conflict: BTreeSet<u32> =
            self.findings_in(&view, &self.areas.list_now()).into_iter().filter(|s| !s.conflicts.is_empty()).map(|s| s.uid).collect();
        self.ports.mapper.set_places(&style::layers(area.lat), &overlay::places(&view, &projection, &in_conflict));
        self.sync_pieces(&view, &projection);
        let curbside = (style::curbside_layers(), overlay::curbside(&view, &projection));
        if *self.sent_curbside.borrow() != curbside {
            self.ports.mapper.set_curbside(&curbside.0, &curbside.1);
            *self.sent_curbside.borrow_mut() = curbside;
        }
        let stops = (style::stop_layers(), overlay::stops(&view, &projection));
        if *self.sent_stops.borrow() != stops {
            self.ports.mapper.set_stops(&stops.0, &stops.1);
            *self.sent_stops.borrow_mut() = stops;
        }
        // untracked: this is also called by commands; the effect that follows the places asks for the lines itself
        let lines = untrack(|| self.transit_lines());
        let transit = (style::transit_layers(self.store.area().lat), overlay::transit(&view, &projection, &lines));
        if *self.sent_transit.borrow() != transit {
            self.ports.mapper.set_transit(&transit.0, &transit.1);
            *self.sent_transit.borrow_mut() = transit;
        }
        self.ports.mapper.set_zone_ticks(&style::zone_tick_layers(), &overlay::zone_ticks(&view, &projection));
        self.sync_editable();
    }

    /// Sends the streets' pieces in the design chosen. Many polygons to a street: made only for a city view or a design
    /// they were not yet made for.
    fn sync_pieces(&self, view: &Rc<CityView>, projection: &Projection) {
        let design = self.design.get_untracked();
        if self.sent_pieces.borrow().as_ref().is_some_and(|(sent, was)| Rc::ptr_eq(sent, view) && *was == design) {
            return;
        }
        // many polygons to a street: made only for a city view or a design they were not yet made for
        self.ports.mapper.set_pieces(&style::piece_layers(self.store.area().lat), &overlay::pieces(view, projection, design));
        self.ports.mapper.set_calming(&style::calming_layers(), &overlay::calming(view, projection, design));
        *self.sent_pieces.borrow_mut() = Some((view.clone(), design));
    }

    /// The design of the streets the map draws in plan and their text names. Watched.
    pub fn design(&self) -> Design {
        self.design.get()
    }

    /// Draws the streets in `design`, and names their pieces as it has them. Changes nothing stored, so a read-only map
    /// can do it too.
    pub fn choose_design(&self, design: Design) {
        if self.design.get_untracked() == design {
            return;
        }
        self.design.set(design);
        if self.canvas.get_untracked() == CanvasState::Ready
            && let Some(projection) = self.projection()
        {
            self.sync_pieces(&self.core.view_now(), &projection);
        }
    }

    /// Whether the page offers the choice of design: only from the zoom where the streets are drawn as their pieces.
    /// Farther out the design goes back to After. Watched.
    pub fn offers_design(&self) -> bool {
        self.zoom.get().is_some_and(|z| z >= f64::from(style::PIECES_MIN_ZOOM))
    }

    /// The roads around the place, as `[lon, lat]` lines, to be drawn under the places as context: kept for the page's
    /// life and sent to the map once it is ready. They are neither places nor part of the city: nothing else reads them.
    pub fn show_context(&self, lines: Vec<Vec<[f64; 2]>>) {
        if lines.is_empty() {
            return;
        }
        *self.context.borrow_mut() = lines;
        if self.canvas.get_untracked() == CanvasState::Ready {
            self.send_context();
        }
    }

    /// Sends the context kept, if there is any, to the map: once, which holds it across a new style.
    fn send_context(&self) {
        let lines = self.context.borrow();
        if !lines.is_empty() {
            self.ports.mapper.set_context(&style::context_layers(), &overlay::context(&lines));
        }
    }

    /// Sends the place the pointer or the focus is on to the map.
    #[cfg(any(test, feature = "testing", target_arch = "wasm32"))]
    pub fn sync_highlight(&self) {
        self.ports.mapper.highlight(self.hot.get_untracked().as_deref());
    }

    /// Whether the place `hot` can be opened: always, until the map has said which part of it is open.
    fn can_edit(&self, hot: &str) -> bool {
        self.editable.borrow().as_ref().is_none_or(|set| set.iter().any(|h| h == hot))
    }

    /// The shapes where streets meet in `city` and their streets, made once for each city view.
    fn meetings_of(&self, city: &Rc<CityView>) -> Meetings {
        if let Some((at, made)) = &*self.meetings.borrow()
            && Rc::ptr_eq(at, city)
        {
            return made.clone();
        }
        let made = Rc::new(overlay::meetings(city));
        *self.meetings.borrow_mut() = Some((city.clone(), made.clone()));
        made
    }

    /// Tells the map which places the open view makes editable, when that is not what it was last told.
    fn sync_editable(&self) {
        let Some(view) = self.viewport.get() else { return };
        let Some(projection) = self.projection() else { return };
        if self.canvas.get_untracked() != CanvasState::Ready {
            return;
        }
        let city = self.core.view_now();
        let now = editable::with_meetings(editable::editable(&overlay::place_boxes(&city, &projection), view), &self.meetings_of(&city));
        if self.editable.borrow().as_ref() == Some(&now) {
            return;
        }
        self.ports.mapper.set_editable(&now);
        *self.editable.borrow_mut() = Some(now);
    }

    /// Fits the places in what the panels leave of the map, and gives the view back to the page.
    pub fn fit(&self) {
        self.moved.set(false);
        let Some(projection) = self.projection() else { return };
        if self.canvas.get_untracked() != CanvasState::Ready {
            return;
        }
        let Some(bounds) = overlay::bounds(&self.core.view_now(), &projection) else { return };
        let i = self.camera.get_untracked().insets;
        self.ports.mapper.fit(bounds, [i.top, i.right, i.bottom, i.left]);
    }

    /// The colours the places are drawn in, and what each says.
    pub fn status_key(&self) -> Vec<(&'static str, String)> {
        [("ok", "map-state-works"), ("changed", "map-state-changed"), ("bad", "map-state-bad"), ("conflict", "restriction-legend-conflict")]
            .into_iter()
            .map(|(id, key)| (id, self.word(key)))
            .collect()
    }

    // ---- what the page is given ----

    /// Gives the page its goals, checks and title. Called before the page is mounted, so nothing watches it.
    pub fn set_tools(&self, tools: Tools) {
        *self.tools.borrow_mut() = tools;
    }

    /// What the page is given.
    pub fn tools(&self) -> Tools {
        self.tools.borrow().clone()
    }

    /// The goal the page shows: the one kept, if the page offers it. Watched.
    pub fn shown_goal(&self) -> Option<crate::shared::goals::Goal> {
        self.goal.get().filter(|g| self.tools.borrow().goals.contains(g))
    }

    // ---- the selected streets ----

    /// The planning goal chosen.
    pub fn goal(&self) -> &crate::shared::goals::GoalChoice {
        &self.goal
    }

    /// The selected streets' view-model.
    pub fn selection(&self) -> &Rc<SelectionVm> {
        &self.selection
    }

    /// Adds the street `hot` names to the selection, or drops it when it is selected. A junction is
    /// refused, and so is a street not wholly in view (as it is not opened), each saying why; a street already
    /// selected can always be dropped.
    pub fn toggle_selected(&self, hot: Option<&str>) {
        let Some(hot) = hot else { return };
        let Some(uid) = hot.strip_prefix("s-").and_then(|u| u.parse::<u32>().ok()) else {
            return self.ports.announcer.say(&self.i18n.tr_now("sel-not-a-street", &Args::new()));
        };
        if !self.selection.contains(uid) && !self.can_edit(&format!("s-{uid}")) {
            return self.say_not_editable();
        }
        // Shown first: a change of level forgets what the map said, and the street added is what it says now.
        if !self.selection.contains(uid) {
            self.show_selected_streets();
        }
        self.selection.toggle(uid, &self.street_label(uid));
        self.show_selection();
        self.corridor.set(Stage::Idle);
    }

    /// The change a goal offers, chosen for the selected streets (the goal guide's button): it is shown where it is
    /// reviewed and applied, with the selected streets.
    pub fn choose_goal_change(&self, id: &str) {
        self.set_corridor_op(id);
        self.show_selected_streets();
    }

    /// Shows the selected streets in the details.
    pub fn show_selected_streets(&self) {
        self.set_shown(MapLevel::Selection);
    }

    // ---- the presentation ----

    /// Gives the map its presentation panel.
    pub fn set_presentation(&self, panel: Rc<dyn PresentationPanel>) {
        *self.presentation.borrow_mut() = Some(panel);
        self.presentation_made.set(true);
    }

    fn panel(&self) -> Option<Rc<dyn PresentationPanel>> {
        self.presentation.borrow().clone()
    }

    /// The city's row to the presentation: how many places it holds. Watched; empty before the panel is made.
    pub fn presentation_summary(&self) -> String {
        self.presentation_made.track();
        self.panel().map(|p| p.summary()).unwrap_or_default()
    }

    /// Shows the presentation in the details.
    pub fn show_presentation(&self) {
        self.set_shown(MapLevel::Presentation);
        if let Some(panel) = self.panel() {
            panel.shown();
        }
    }

    /// The key the place shown is kept under; none where none is shown or it has no key of its own.
    pub fn picked_key(&self) -> Option<String> {
        let hot = parse_hot(&self.picked()?)?;
        self.core.read(|m| match hot {
            Hot::Street(uid) => m.city.street_key(uid),
            Hot::Junction(uid) => m.city.junction_key(uid),
        })
    }

    /// Adds the place shown to the presentation and shows the presentation.
    pub fn add_to_presentation(&self) {
        if self.picked().is_none() {
            return;
        }
        let key = self.picked_key();
        // the level first, then what is said of it (see `set_shown`)
        self.set_shown(MapLevel::Presentation);
        if let Some(panel) = self.panel() {
            panel.add(key.as_deref());
        }
    }

    // ---- the transit facts ----

    /// Gives the map the transit facts of its area.
    pub fn set_transit(&self, transit: Rc<dyn MapTransit>) {
        *self.transit.borrow_mut() = Some(transit);
        self.transit_made.set(true);
    }

    /// The routes of the transit facts; none before they are made. Like the context, they are no part of the city and
    /// are never stored. Watched.
    fn transit_routes(&self) -> Rc<Vec<RouteRead>> {
        self.transit_made.track();
        self.transit.borrow().as_ref().map(|transit| transit.routes()).unwrap_or_default()
    }

    /// That there is no timetable, where there is none. Watched; none before the facts are made.
    pub fn transit_notice(&self) -> Option<String> {
        self.transit_made.track();
        self.transit.borrow().as_ref().and_then(|transit| transit.notice())
    }

    /// Shows the places changed in the details.
    pub fn show_changes(&self) {
        self.set_shown(MapLevel::Changes);
    }

    /// The city's row to the changes: how many places are changed. Watched.
    pub fn changes_summary(&self) -> String {
        match self.changes() {
            0 => self.word("map-changes-row-none"),
            n => self.i18n.tr("map-changes-row", &Args::new().num("n", n as i64)),
        }
    }

    /// The city's row to the selected streets: how many there are. Watched.
    pub fn selection_summary(&self) -> String {
        match self.selection.streets().len() {
            0 => self.word("map-selection-none"),
            n => self.i18n.tr("map-selection-summary", &Args::new().num("n", n as i64)),
        }
    }

    /// Drops one street from the selection (the panel's button).
    pub fn deselect(&self, uid: u32) {
        self.selection.remove(uid, &self.street_label(uid));
        self.show_selection();
        self.corridor.set(Stage::Idle);
    }

    pub fn clear_selection(&self) {
        self.selection.clear();
        self.show_selection();
        self.corridor.set(Stage::Idle);
    }

    // ---- changing the selected streets ----

    pub fn corridor_op(&self) -> Op {
        self.corridor_op.get()
    }

    /// Picks the change by its id; a review made for another change goes.
    pub fn set_corridor_op(&self, id: &str) {
        if let Some(op) = Op::from_id(id) {
            self.corridor_op.set(op);
            self.corridor.set(Stage::Idle);
        }
    }

    pub fn corridor_stage(&self) -> Stage {
        self.corridor.get()
    }

    /// Tries the picked change on every selected street, on copies, and shows which can take it and which cannot,
    /// with the reason. Nothing is changed. Nothing is selected, nothing to review.
    pub fn review_corridor(&self) {
        if self.refuse_read_only() {
            return;
        }
        let streets = self.selection.streets_now();
        if streets.is_empty() {
            return;
        }
        let plan = corridor::plan(&self.store.open(), self.store.region(), self.corridor_op.get_untracked(), &streets);
        let said = self.i18n.tr_now(
            "corridor-review",
            &Args::new().str("name", self.say_now(&plan.op.name())).num("ready", plan.ready().len() as i64).num("refused", plan.refused().len() as i64),
        );
        self.corridor.set(Stage::Reviewing(plan));
        self.ports.announcer.say(&said);
    }

    /// Makes the reviewed change on the streets that can take it; the others are left as they are. The map shows
    /// the result. Only from a review.
    pub fn apply_corridor(&self) {
        if self.refuse_read_only() {
            return;
        }
        let Stage::Reviewing(plan) = self.corridor.get_untracked() else { return };
        // Only what was reviewed as ready is made; what the review refused stays in the report as it was said.
        let mut report = corridor::apply(&self.store, plan.op, &plan.ready());
        report.refused.splice(0..0, plan.refused());
        self.reload();
        self.sync_places();
        self.ports.announcer.say(&self.say_now(&report.said()));
        if !report.changed.is_empty() {
            self.undoable.set(Some((report.op, report.undo.clone())));
        }
        self.corridor.set(Stage::Done(report));
    }

    /// What the button that takes the last change back says, while there is one to take back.
    pub fn corridor_undo_label(&self) -> Option<String> {
        self.undoable.with(|u| {
            u.as_ref().map(|(op, undo)| self.i18n.tr("corridor-undo-button", &Args::new().str("name", self.say_op(*op)).num("count", undo.len() as i64)))
        })
    }

    /// Takes the last change back, all of it or none: refused, and said so, when a street it changed was edited
    /// since (here or on its own page, by sync or another tab).
    pub fn undo_corridor(&self) {
        if self.refuse_read_only() {
            return;
        }
        let Some((op, undo)) = self.undoable.get_untracked() else { return };
        let name = self.say_now(&op.name());
        let said = match corridor::undo(&self.store, &undo) {
            corridor::Undone::Restored(streets) => {
                self.undoable.set(None);
                self.corridor.set(Stage::Idle);
                self.i18n.tr_now("corridor-undone", &Args::new().str("name", name).num("count", streets.len() as i64))
            }
            // A street edited since can never be put back as it was: the button goes, with the reason said.
            corridor::Undone::Refused(streets) => {
                self.undoable.set(None);
                self.i18n.tr_now("corridor-undo-refused", &Args::new().num("count", streets.len() as i64))
            }
            // What was put back is no longer to be undone: only the streets that are still as the change left them.
            corridor::Undone::NotKept(streets) => {
                let mut left = undo.clone();
                left.keep_only(&streets);
                self.undoable.set(Some((op, left)));
                self.i18n.tr_now("corridor-undo-failed", &Args::new().num("count", streets.len() as i64))
            }
        };
        self.reload();
        self.sync_places();
        self.ports.announcer.say(&said);
    }

    /// Leaves the review or the report.
    pub fn cancel_corridor(&self) {
        self.corridor.set(Stage::Idle);
    }

    /// The streets of a review or report, each with what to say of it, in the language of the page.
    pub fn corridor_rows(&self) -> Vec<CorridorRow> {
        let units = self.units();
        let say = |s: &Said| said::say(&self.i18n, units, s);
        let row = |street: u32, ready: bool, text: String| CorridorRow { street, name: self.street_label(street), ready, text };
        match self.corridor.get() {
            Stage::Idle => Vec::new(),
            Stage::Reviewing(plan) => plan
                .rows
                .iter()
                .map(|r| match &r.outcome {
                    Outcome::Ready => row(r.street, true, self.word("corridor-row-ready")),
                    Outcome::Refused(why) => row(r.street, false, say(why)),
                })
                .collect(),
            Stage::Done(report) => report
                .changed
                .iter()
                .map(|&s| row(s, true, self.word("corridor-row-changed")))
                .chain(report.refused.iter().map(|(s, why)| row(*s, false, say(why))))
                .chain(report.not_kept.iter().map(|&s| row(s, false, self.word("corridor-row-not-kept"))))
                .collect(),
        }
    }

    /// How many streets of the review can be changed.
    pub fn corridor_ready(&self) -> usize {
        match self.corridor.get() {
            Stage::Reviewing(plan) => plan.ready().len(),
            _ => 0,
        }
    }

    /// An operation's name, in the language of the page (tracked).
    pub fn say_op(&self, op: Op) -> String {
        said::say(&self.i18n, self.units(), &op.name())
    }

    /// The button that makes the reviewed change: how many streets it will change.
    pub fn corridor_apply_label(&self, count: usize) -> String {
        self.i18n.tr("corridor-apply", &Args::new().num("count", count as i64))
    }

    fn say_now(&self, said: &Said) -> String {
        said::say_now(&self.i18n, self.units(), said)
    }

    /// The Selected streets panel's lead for `count` streets.
    pub fn selection_lead(&self, count: usize) -> String {
        self.i18n.tr("sel-lead", &Args::new().num("count", count as i64))
    }

    /// What a street's button in the panel is called, for a screen reader.
    pub fn selection_remove_label(&self, name: &str) -> String {
        self.i18n.tr("sel-remove", &Args::new().str("name", name))
    }

    /// Tells the map which streets are selected.
    fn show_selection(&self) {
        self.ports.mapper.set_selected(&self.selection.hot());
    }

    // ---- area restrictions ----

    /// The area rules' view-model.
    pub fn areas(&self) -> &Rc<AreasVm> {
        &self.areas
    }

    /// Whether an area can be drawn: there is a map to draw it on, the document is not a newer build's and the map does
    /// not show its project read-only.
    pub fn can_declare(&self) -> bool {
        self.canvas.get() == CanvasState::Ready && !self.areas.is_future() && !self.read_only()
    }

    /// What the panel says first: why nothing can be drawn where there is no map, else the areas' own lead.
    pub fn areas_lead(&self) -> String {
        if !self.areas.is_future() && matches!(self.canvas.get(), CanvasState::Unavailable(_)) {
            return self.word("restriction-lead-no-map");
        }
        self.areas.lead()
    }

    /// The city's row to the area rules: how many there are and how many streets break their rule. Watched.
    pub fn areas_summary(&self) -> String {
        let areas = self.areas.list().len();
        if areas == 0 {
            return self.word("map-areas-none");
        }
        let breaking = self.streets_in_conflict();
        self.i18n.tr("map-areas-summary", &Args::new().num("areas", areas as i64).num("breaking", breaking as i64))
    }

    /// Sends the areas and the outline being drawn to the map, once there is a map to show them on.
    pub fn sync_areas(&self) {
        if self.canvas.get_untracked() == CanvasState::Ready {
            self.areas.sync();
        }
    }

    /// The streets of `v` inside each of `list`, area by area, with what each has that the area's rule does not
    /// allow. A street inside several areas is found once for each.
    fn findings_in(&self, v: &CityView, list: &[Restriction]) -> Vec<AreaStreet> {
        let Some(p) = self.projection() else { return Vec::new() };
        let project = self.project();
        let mut found = Vec::new();
        for r in list {
            for e in v.edges.iter().filter(|e| r.holds(&e.shape_mm, &p)) {
                #[cfg(test)]
                self.editors_read.set(self.editors_read.get() + 1);
                let Some(street) = self.core.read(|m| m.city.street_editor(e.uid, m.region).map(|e| e.snapshot())) else { continue };
                let conflicts = conflicts(r.rule, &street);
                let speed_unknown = speed_unknown(r.rule, &street);
                let name = street_note(e.called.clone(), e.ends.clone());
                found.push(AreaStreet {
                    area: r.id.clone(),
                    uid: e.uid,
                    href: street_href(e.uid, project.as_deref(), self.read_only()),
                    name,
                    rule: r.rule,
                    conflicts,
                    speed_unknown,
                });
            }
        }
        found
    }

    /// Every street inside an area, for a view: found again when the city or the areas change.
    #[cfg(any(test, feature = "testing"))]
    pub fn findings(&self) -> Vec<AreaStreet> {
        self.all_findings().as_ref().clone()
    }

    /// The streets inside every area, found once for a city view and a list of areas.
    fn all_findings(&self) -> Rc<Vec<AreaStreet>> {
        let (view, list) = (self.view(), self.areas.list());
        if let Some((seen, areas, found)) = &*self.area_findings.borrow()
            && Rc::ptr_eq(seen, &view)
            && *areas == list
        {
            return found.clone();
        }
        let found = Rc::new(self.findings_in(&view, &list));
        *self.area_findings.borrow_mut() = Some((view, list, found.clone()));
        found
    }

    /// The streets inside the area `id`.
    pub fn area_streets(&self, id: &str) -> Vec<AreaStreet> {
        let Some(r) = self.areas.find(id) else { return Vec::new() };
        self.findings_in(&self.view(), &[r])
    }

    /// An area's small print in the panel: its rule, and how many streets are inside and in conflict.
    pub fn area_row_sub(&self, r: &Restriction) -> String {
        let streets = self.area_streets(&r.id);
        let inside = streets.len() as i64;
        let in_conflict = streets.iter().filter(|s| !s.conflicts.is_empty()).count() as i64;
        let summary = if inside == 0 {
            Said::new("restriction-summary-none")
        } else {
            Said::new("restriction-summary").with("inside", Arg::Num(inside)).with("conflicts", Arg::Num(in_conflict))
        };
        self.say(&Said::new("restriction-row-sub").with("rule", Arg::Said(Box::new(r.rule.said()))).with("summary", Arg::Said(Box::new(summary))))
    }

    /// How a street inside an area stands, in words.
    pub fn street_detail(&self, s: &AreaStreet) -> String {
        if s.speed_unknown {
            return self.word("restriction-check-speed-unknown");
        }
        if s.conflicts.is_empty() {
            return self.word("restriction-street-keeps");
        }
        s.conflicts.iter().map(|c| self.say(&c.said(s.rule))).collect::<Vec<_>>().join(" ")
    }

    /// What floats over the map, in pixels from each edge: the whole city is fitted in what is left, until
    /// the person moves the map themselves.
    #[cfg(any(test, feature = "testing", target_arch = "wasm32"))]
    pub fn set_insets(&self, insets: Insets) {
        self.update_camera(|c| c.set_insets(insets));
        let i = self.camera.get_untracked().insets;
        self.ports.mapper.set_insets([i.top, i.right, i.bottom, i.left]);
        if !self.moved.get() {
            self.fit();
        }
    }

    pub fn set_units(&self, units: Units) {
        self.core.set_units(units);
        self.ports.mapper.set_imperial(matches!(units, Units::Feet));
    }

    pub fn zoom_in(&self) {
        self.moved.set(true);
        self.ports.mapper.zoom_by(ZOOM_STEP);
    }

    pub fn zoom_out(&self) {
        self.moved.set(true);
        self.ports.mapper.zoom_by(1.0 / ZOOM_STEP);
    }

    #[cfg(any(test, feature = "testing", target_arch = "wasm32"))]
    fn pan(&self, dx: f64, dy: f64) {
        self.moved.set(true);
        self.ports.mapper.pan_by(dx, dy);
    }

    /// The whole city fits the window again: the hero's camera, and the map.
    pub fn fit_camera(&self) {
        self.update_camera(|c| c.fit());
        self.fit();
    }

    /// What a key does to the map; says whether the key was one of its own.
    #[cfg(any(test, feature = "testing", target_arch = "wasm32"))]
    pub fn press_key(&self, key: &str) -> bool {
        match key {
            "ArrowLeft" => self.pan(-PAN_PX, 0.0),
            "ArrowRight" => self.pan(PAN_PX, 0.0),
            "ArrowUp" => self.pan(0.0, -PAN_PX),
            "ArrowDown" => self.pan(0.0, PAN_PX),
            "+" | "=" => self.zoom_in(),
            "-" | "_" => self.zoom_out(),
            "0" => self.fit_camera(),
            _ => return false,
        }
        true
    }
}

impl crate::shell::Target for MapVm {
    fn set_units(&self, units: Units) {
        MapVm::set_units(self, units);
    }
    fn project(&self) -> Option<String> {
        MapVm::project(self)
    }

    fn apply_region(&self, region: usize) -> bool {
        self.set_region(region);
        true
    }

    fn region_id(&self) -> String {
        crate::shared::catalogue::REGIONS[self.region()].id.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::model::tools::Tools;
    use crate::map::vm::camera::Insets;
    use crate::restriction::draw::Draw;
    use crate::restriction::fixtures::{bent_midpoint, square};
    use crate::restriction::model::Conflict;
    use crate::restriction::store::RestrictionStore;
    use crate::shared::area::Area;
    use crate::shared::goals::{GOAL_KEY, Goal};
    use crate::shared::i18n::Locale;
    use crate::shared::ports::{FakeMapper, MapCall, MapEvent, MemoryStorage, Ports, RecordingAnnouncer, RecordingNavigator, Storage, test_ports};
    use crate::shared::said::say_now;
    use cityloom_streetsmodel::{
        Control, Direction, Edge, Junction, Lane, LaneKind, Network, NodeId, NodeRef, Point, Provenance, Road, RoadId, RoadType, WayRef, Zone,
    };

    fn vm() -> (Rc<MapVm>, Rc<RecordingAnnouncer>, Rc<MemoryStorage>) {
        vm_in(Locale::En)
    }

    fn vm_in(locale: Locale) -> (Rc<MapVm>, Rc<RecordingAnnouncer>, Rc<MemoryStorage>) {
        let (ports, said, storage) = test_ports();
        (MapVm::on_sample(ports, crate::shared::testing::i18n_for(locale)), said, storage)
    }

    /// What the page shows of a place's name or small print, in its language now.
    fn shown(vm: &MapVm, said: &Said) -> String {
        say_now(vm.i18n(), vm.units(), said)
    }

    fn name_of(vm: &MapVm, r: &PlaceRow) -> String {
        shown(vm, &r.name)
    }

    fn sub_of(vm: &MapVm, r: &PlaceRow) -> String {
        shown(vm, &r.sub)
    }

    /// Another page writes a street of the city into the shared storage.
    fn nudge_street(storage: &Rc<MemoryStorage>, street: u32, mm: i32) {
        let store = CityStore::sample(storage.clone());
        let mut e = store.open().street_editor(street, 0).unwrap();
        let u = e.view().segments[0].uid;
        assert!(e.set_width(u, e.view().segments[0].width_mm + mm), "{mm}");
        assert!(store.write_street(street, e.snapshot()));
    }

    fn names(vm: &MapVm) -> Vec<String> {
        vm.results().iter().map(|r| name_of(vm, r)).collect()
    }

    /// The map's region is only how the city is shown (the person's preference): the shell lets it be chosen even
    /// on a map shown read-only.
    #[test]
    fn the_map_s_region_is_no_part_of_the_design() {
        use crate::shell::Target;
        let (vm, ..) = vm();
        assert!(!vm.region_is_design());
        assert!(vm.apply_region(3));
        assert_eq!(vm.region_id(), "united-kingdom");
    }

    #[test]
    fn nothing_is_found_until_something_is_searched_for_and_the_places_list_is_whole() {
        let (vm, ..) = vm();
        assert_eq!(vm.search_text(), "");
        assert!(vm.results().is_empty());
        assert_eq!(vm.search_note(), None);
        vm.set_search("avenue");
        assert_eq!(vm.junction_rows().len() + vm.street_rows().len(), vm.places(), "the places list is not narrowed");
    }

    #[test]
    fn a_search_finds_places_by_name_and_by_the_small_print() {
        let (vm, ..) = vm();
        vm.set_search("avenue");
        assert!(!vm.results().is_empty() && names(&vm).iter().all(|n| n.to_lowercase().contains("avenue")));
        vm.set_search("signal");
        let found = vm.results();
        assert!(!found.is_empty() && found.iter().all(|r| sub_of(&vm, r).to_lowercase().contains("traffic signal")));
    }

    #[test]
    fn what_a_search_finds_follows_a_switch_of_language() {
        let (vm, ..) = vm();
        vm.set_search("jonction 4");
        let owner = Owner::new();
        owner.set();
        let v = StoredValue::new_local(vm.clone());
        let found = Memo::new(move |_| v.with_value(|vm| vm.results().len()));
        assert_eq!(found.get(), 0, "nothing is called a jonction in English");
        vm.i18n().set(Locale::FrCa);
        assert!(found.get() > 0, "the results are worked out again from the French the page now shows");
    }

    #[test]
    fn the_places_are_worded_once_until_the_city_the_language_or_the_units_change() {
        let (vm, _, storage) = vm();
        let first = vm.worded_rows();
        vm.set_search("avenue");
        assert!(Rc::ptr_eq(&first, &vm.worded_rows()), "typing does not word the places again");
        vm.set_search("avenue 1");
        let _ = (vm.results(), vm.search_note());
        assert!(Rc::ptr_eq(&first, &vm.worded_rows()));
        vm.i18n().set(Locale::FrCa);
        let french = vm.worded_rows();
        assert!(!Rc::ptr_eq(&first, &french), "a switch of language words them again");
        assert!(Rc::ptr_eq(&french, &vm.worded_rows()));
        vm.set_units(Units::Feet);
        let feet = vm.worded_rows();
        assert!(!Rc::ptr_eq(&french, &feet), "so does a change of units");
        nudge_street(&storage, vm.view().edges[0].uid, -100);
        vm.reload();
        assert!(!Rc::ptr_eq(&feet, &vm.worded_rows()), "and an edit of the city");
    }

    #[test]
    fn the_dropdown_is_open_exactly_when_something_is_searched_for() {
        let (vm, ..) = vm();
        assert!(!vm.searching());
        vm.set_search("   ");
        assert!(!vm.searching() && vm.search_note().is_none());
        vm.set_search("zzz");
        assert!(vm.searching() && vm.search_note().is_some());
    }

    #[test]
    fn folding_makes_the_typed_and_the_typographic_characters_one() {
        assert_eq!(fold("Bout d\u{2019}Une RUE"), "bout d'une rue");
        assert_eq!(fold("12,0\u{a0}m \u{202f}x"), "12,0 m  x");
    }

    #[test]
    fn a_search_ignores_case_and_spaces_looks_for_the_phrase_first_and_then_for_each_word() {
        let (vm, ..) = vm();
        vm.set_search("  JUNCTION   4 ");
        let found = vm.results();
        assert!(found.iter().any(|r| name_of(&vm, r) == "Junction 4"));
        assert!(found.iter().all(|r| format!("{} {}", name_of(&vm, r), sub_of(&vm, r)).contains("Junction 4")), "not every junction of four streets");
        vm.set_search("avenue junction 5");
        let found = vm.results();
        assert!(!found.is_empty() && found.iter().all(|r| name_of(&vm, r).to_lowercase().contains("avenue") && sub_of(&vm, r).contains("Junction 5")));
    }

    #[test]
    fn the_note_counts_the_matches_and_says_what_to_do_when_there_are_none() {
        let (vm, ..) = vm();
        vm.set_search("Junction 1 stop");
        assert_eq!(vm.search_note().as_deref(), Some("1 place matches"));
        vm.set_search("zzz");
        assert_eq!(vm.search_note(), Some(format!("No places match \u{201c}zzz\u{201d}. Clear the search to see all {}.", vm.places())));
        vm.set_search("sample");
        assert!(vm.search_note().unwrap().ends_with(&format!("showing the first {}", MapVm::SHOWN)));
    }

    #[test]
    fn the_arrow_keys_move_down_the_results_and_stop_at_the_ends() {
        let (vm, ..) = vm();
        vm.set_search("junction");
        assert_eq!(vm.active_result(), None);
        vm.move_active(-1);
        assert_eq!(vm.active_result(), Some(0));
        vm.move_active(1);
        vm.move_active(1);
        assert_eq!(vm.active_result(), Some(2));
        for _ in 0..20 {
            vm.move_active(1);
        }
        assert_eq!(vm.active_result(), Some(MapVm::SHOWN - 1));
        vm.set_search("junction 4");
        assert_eq!(vm.active_result(), None, "a new search starts again");
        vm.set_search("zzz");
        vm.move_active(1);
        assert_eq!(vm.active_result(), None);
    }

    #[test]
    fn enter_opens_the_result_the_arrows_are_on_or_else_the_first_and_nothing_when_there_is_none() {
        let (vm, ..) = vm();
        vm.set_search("junction");
        assert_eq!(vm.chosen_href(), vm.results().first().map(|r| r.href.clone()));
        vm.move_active(1);
        vm.move_active(1);
        assert_eq!(vm.chosen_href(), vm.results().get(1).map(|r| r.href.clone()));
        vm.set_search("avenue");
        assert!(vm.chosen_href().unwrap().starts_with("street.html?street="));
        vm.set_search("zzz");
        assert_eq!(vm.chosen_href(), None);
    }

    #[test]
    fn clearing_the_search_finds_nothing_and_says_nothing() {
        let (vm, ..) = vm();
        vm.set_search("avenue");
        vm.set_search("");
        assert_eq!(vm.search_note(), None);
        assert_eq!(vm.chosen_href(), None);
    }

    #[test]
    fn what_floats_over_the_map_makes_the_whole_city_fit_in_the_open_part() {
        let (vm, ..) = vm();
        vm.resize(1000.0, 600.0);
        let open = vm.camera().fit_k;
        vm.set_insets(Insets { left: 376.0, top: 88.0, right: 376.0, bottom: 72.0 });
        assert!(vm.camera().fit_k < open);
        assert_eq!(vm.camera().k, vm.camera().fit_k);
        vm.zoom_in();
        vm.fit_camera();
        assert_eq!(vm.camera().k, vm.camera().fit_k, "whole city fits the open part again");
    }

    #[test]
    fn a_search_matches_the_words_the_page_shows_in_its_language() {
        let (vm, ..) = vm_in(Locale::FrCa);
        vm.set_search("jonction 4");
        let found = vm.results();
        assert!(found.iter().any(|r| name_of(&vm, r) == "Jonction 4"), "{:?}", names(&vm));
        assert!(found.iter().all(|r| format!("{} {}", name_of(&vm, r), sub_of(&vm, r)).contains("Jonction 4")), "{:?}", names(&vm));
        vm.set_search("junction 4");
        assert_eq!(names(&vm), Vec::<String>::new(), "the English names are not shown, so not found");
        assert_eq!(vm.search_note().as_deref(), Some("Aucun lieu ne correspond à «\u{a0}junction 4\u{a0}». Effacez la recherche pour revoir les 32 lieux."));
    }

    #[test]
    fn a_switch_of_language_rewords_what_the_search_finds_on_the_same_page() {
        let (vm, ..) = vm();
        vm.set_search("jonction 4");
        assert!(vm.results().is_empty(), "nothing in English says jonction");
        vm.i18n().set(Locale::FrCa);
        assert!(names(&vm).iter().any(|n| n == "Jonction 4"), "{:?}", names(&vm));
        vm.set_search("junction 4");
        assert!(vm.results().is_empty());
        vm.i18n().set(Locale::En);
        assert!(names(&vm).iter().any(|n| n == "Junction 4"), "{:?}", names(&vm));
    }

    #[test]
    fn the_title_and_counts_describe_the_city() {
        let (vm, ..) = vm();
        let owner = Owner::new();
        owner.set();
        let v = vm.view();
        assert_eq!(vm.title(), v.name);
        assert_eq!(vm.counts(), format!("{} junctions, {} streets", v.nodes.iter().filter(|n| n.junction).count(), v.edges.len()));
        assert_eq!((vm.places(), vm.changes()), (v.places, 0));
    }

    #[test]
    fn the_junctions_are_listed_in_the_order_of_their_numbers_with_a_link_to_each() {
        let (vm, ..) = vm();
        let rows = vm.junction_rows();
        let view = vm.view();
        let numbers: Vec<u32> = rows.iter().map(|r| view.nodes.iter().find(|n| n.name == r.name).unwrap().number).collect();
        let mut sorted = numbers.clone();
        sorted.sort_unstable();
        assert_eq!(numbers, sorted);
        assert!(rows[0].href.starts_with("intersection.html?junction=") && rows[0].hot.starts_with("j-"));
        assert!(sub_of(&vm, &rows[0]).contains(" street"));
        assert_eq!(rows[0].tag, None);
    }

    #[test]
    fn the_streets_are_listed_with_where_they_run_and_how_wide_in_the_units_shown() {
        let (vm, ..) = vm();
        let rows = vm.street_rows();
        assert_eq!(rows.len(), vm.view().edges.len());
        let e = &vm.view().edges[0];
        assert_eq!(rows[0].href, format!("street.html?street={}", e.uid));
        assert_eq!(rows[0].hot, format!("s-{}", e.uid));
        assert_eq!(sub_of(&vm, &rows[0]), format!("{} \u{b7} {}", shown(&vm, &e.ends), Units::Metres.length(e.row_mm)));
        vm.set_units(Units::Feet);
        assert!(sub_of(&vm, &vm.street_rows()[0]).ends_with(&Units::Feet.length(e.row_mm)));
    }

    #[test]
    fn a_place_tells_a_screen_reader_what_it_is_and_what_it_opens() {
        let (vm, ..) = vm();
        let (n, e) = (vm.view().nodes.iter().find(|n| n.junction).unwrap().uid, vm.view().edges[0].uid);
        let j = vm.junction_label(n);
        assert!(j.ends_with(" Opens the junction plan.") && j.contains("street"), "{j}");
        let s = vm.street_label(e);
        assert!(s.contains(" wide. Pieces, left to right: ") && s.ends_with(". Opens the street cross-section."), "{s}");
        assert_eq!(vm.junction_label(9_999), "");
    }

    #[test]
    fn a_street_changed_by_another_page_shows_as_changed_after_the_map_reads_again() {
        let (vm, _, storage) = vm();
        let e = vm.view().edges[0].uid;
        assert_eq!(vm.changes(), 0);
        nudge_street(&storage, e, -100);
        assert_eq!(vm.changes(), 0, "not until it is read again");
        vm.reload();
        assert_eq!(vm.changes(), 1);
        assert_eq!(vm.street_rows()[0].tag, Some(StateTag { key: "map-state-changed", bad: false }));
        assert!(vm.street_label(e).contains(" Changed."));
        let items = vm.changed_items();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].detail, "Still works");
        assert_eq!(vm.changes_lead(), "1 place changed from the city as first laid out.");
    }

    #[test]
    fn a_street_that_no_longer_works_is_flagged_everywhere_it_is_listed() {
        let (vm, _, storage) = vm();
        let e = vm.view().edges.iter().find(|e| !e.freeway).unwrap().uid;
        nudge_street(&storage, e, 1_000);
        vm.reload();
        assert!(!vm.status().text.starts_with(&format!("{} places", vm.places())));
        let st = vm.status();
        assert!(st.bad && st.text.starts_with("1 place needs attention: "), "{}", st.text);
        let row = vm.street_rows().into_iter().find(|r| r.hot == format!("s-{e}")).unwrap();
        assert_eq!(row.tag, Some(StateTag { key: "map-state-bad", bad: true }));
        assert!(vm.street_label(e).contains(" Needs attention: "));
        assert_eq!(vm.failing_items().len(), 1);
        assert!(vm.checks_lead().starts_with("1 place needs attention. Open one"));
        assert!(vm.changed_items()[0].detail.starts_with("Needs attention: "));
    }

    #[test]
    fn a_city_that_works_says_so_for_every_place() {
        let (vm, ..) = vm();
        let st = vm.status();
        assert_eq!(st, Status { text: format!("{} places. Every check passes.", vm.places()), bad: false });
        assert_eq!(vm.checks_lead(), format!("Every check passes in all {} places.", vm.places()));
        assert!(vm.failing_items().is_empty());
        assert_eq!(vm.changes_lead(), "Nothing changed yet. Open a street or a junction to change it.");
    }

    #[test]
    fn the_status_names_three_places_and_says_there_are_more() {
        let (vm, _, storage) = vm();
        let streets: Vec<u32> = vm.view().edges.iter().filter(|e| !e.freeway).map(|e| e.uid).take(4).collect();
        for s in streets {
            nudge_street(&storage, s, 1_000);
        }
        vm.reload();
        let st = vm.status();
        assert!(st.text.starts_with("4 places need attention: ") && st.text.ends_with(" and more."), "{}", st.text);
        let named = vm.failing_items();
        for item in &named[..3] {
            assert!(st.text.contains(&item.name), "{} in {}", item.name, st.text);
        }
        assert!(!st.text.contains(&named[3].name) || named[3].name == named[0].name);
    }

    #[test]
    fn a_page_without_verdicts_says_each_place_passes_its_own_checks_in_both_languages() {
        let (vm, ..) = vm();
        vm.set_tools(Tools::only(&[], &["cycling"], "map-page-title"));
        let n = vm.places();
        assert_eq!(vm.status(), Status { text: format!("{n} places. Every street and junction passes its own checks."), bad: false });
        vm.i18n().set(Locale::FrCa);
        assert_eq!(vm.status().text, format!("{n} lieux. Chaque rue et chaque jonction réussit ses propres vérifications."));
    }

    #[test]
    fn a_page_without_verdicts_says_streets_lists_the_places_that_need_attention_in_both_languages() {
        let (vm, _, storage) = vm();
        vm.set_tools(Tools::only(&[], &["cycling"], "map-page-title"));
        let streets: Vec<u32> = vm.view().edges.iter().filter(|e| !e.freeway).map(|e| e.uid).take(4).collect();
        nudge_street(&storage, streets[0], 1_000);
        vm.reload();
        let st = vm.status();
        assert!(st.bad && st.text.starts_with("1 place needs attention: ") && st.text.ends_with(". Streets lists it."), "{}", st.text);
        vm.i18n().set(Locale::FrCa);
        let fr = vm.status().text;
        assert!(fr.starts_with("1 lieu à corriger") && fr.ends_with(". La page Rues l’énumère."), "{fr}");
        vm.i18n().set(Locale::En);
        for &s in &streets[1..] {
            nudge_street(&storage, s, 1_000);
        }
        vm.reload();
        let st = vm.status();
        assert!(st.text.starts_with("4 places need attention: ") && st.text.ends_with(" and more. Streets lists them."), "{}", st.text);
        vm.i18n().set(Locale::FrCa);
        let fr = vm.status().text;
        assert!(fr.starts_with("4 lieux à corriger") && fr.ends_with(" et d’autres. La page Rues les énumère."), "{fr}");
    }

    /// Another page writes a junction of the city with `edit` applied to its editor.
    fn edit_junction(storage: &Rc<MemoryStorage>, node: u32, edit: impl FnOnce(&mut crate::junction::model::Junction)) {
        let store = CityStore::sample(storage.clone());
        let mut j = store.open().junction_editor(node, 0).unwrap();
        edit(&mut j);
        assert!(store.write_junction(node, j.snapshot()));
    }

    fn found(vm: &MapVm, id: &str) -> NetworkCheck {
        vm.network_rules().into_iter().find(|r| r.id == id).unwrap()
    }

    use crate::map::model::network::{RouteRun, RouteStop};

    /// Transit facts that are these routes.
    struct Routes(Vec<RouteRead>);

    impl MapTransit for Routes {
        fn notice(&self) -> Option<String> {
            None
        }

        fn routes(&self) -> Rc<Vec<RouteRead>> {
            Rc::new(self.0.clone())
        }

        fn timetable(&self) -> bool {
            true
        }

        fn street(&self, _: u32) -> Option<MapStreet> {
            None
        }
    }

    fn show_routes(vm: &MapVm, routes: Vec<RouteRead>) {
        vm.set_transit(Rc::new(Routes(routes)));
    }

    /// A route along street 10 both ways.
    fn route_12() -> RouteRead {
        RouteRead {
            turns: Vec::new(),
            name: "12".into(),
            agency: "STM".into(),
            runs: vec![RouteRun { street: 10, forward: true }, RouteRun { street: 10, forward: false }],
            stops: Vec::new(),
        }
    }

    /// The check `id` as its level shows it, with its routes.
    fn level(vm: &MapVm, id: &str) -> NetworkCheck {
        vm.show_check(id);
        vm.shown_check().expect("the check shown")
    }

    #[test]
    fn with_routes_the_map_lists_each_with_its_share_in_the_route_check() {
        let (vm, ..) = vm();
        assert!(vm.network_rules().iter().all(|r| r.id != "routes"), "with no route known there is no check to pass");
        show_routes(&vm, vec![route_12()]);
        assert!(found(&vm, "routes").routes.is_empty(), "a row words no route line");
        let check = level(&vm, "routes");
        assert_eq!((check.label.as_str(), check.count), ("Transit lanes along routes", 0));
        assert_eq!(check.routes.len(), 1);
        assert!(check.routes[0].text.starts_with("Route 12 (STM): a transit lane along 0 % (before: 0 %) of "), "{}", check.routes[0].text);
        show_routes(&vm, Vec::new());
        assert!(vm.network_rules().iter().all(|r| r.id != "routes"));
    }

    #[test]
    fn the_route_stops_check_lists_each_route_s_stops_under_its_counts() {
        let (vm, ..) = vm();
        let stop = RouteStop { street: 10, forward: true, at_mm: 1_000, name: "Main / First".into() };
        show_routes(&vm, vec![RouteRead { stops: vec![stop], ..route_12() }]);
        let check = level(&vm, "route-stops");
        assert_eq!((check.label.as_str(), check.count), ("Stops along routes", 1));
        assert_eq!(check.routes.len(), 1);
        assert!(check.routes[0].text.starts_with("Route 12 (STM): 1 stop"), "{}", check.routes[0].text);
        assert_eq!(check.routes[0].stops, ["Main / First: no CityLoom stop"]);
        // with no CityLoom stop, as imported or now, there is nothing whose shelter or boarding area could be judged
        assert!(
            check.routes[0]
                .text
                .contains("without a shelter not known (before: not known); boarding area unusable, short or narrow not known (before: not known)"),
            "{}",
            check.routes[0].text
        );
        assert!(check.items[0].text.contains("Main / First"), "{}", check.items[0].text);
        vm.i18n().set(Locale::FrCa);
        assert_eq!(level(&vm, "route-stops").routes[0].stops, ["Main / First\u{a0}: aucun arrêt CityLoom"]);
    }

    #[test]
    fn a_route_with_no_agency_is_named_by_its_number_alone() {
        let (vm, ..) = vm();
        show_routes(&vm, vec![RouteRead { agency: String::new(), ..route_12() }]);
        assert!(level(&vm, "routes").routes[0].text.starts_with("Route 12: "), "{}", level(&vm, "routes").routes[0].text);
    }

    #[test]
    fn with_no_routes_the_network_checks_are_six_rules_with_a_count_each_and_the_hand_made_city_passes_them() {
        let (vm, ..) = vm();
        let rules = vm.network_rules();
        assert_eq!(rules.iter().map(|r| r.id).collect::<Vec<_>>(), ["cycling", "access", "crossings", "lanes", "transit", "walking"]);
        assert!(rules.iter().all(|r| r.count == 0 && r.items.is_empty() && r.count_text == "no findings"));
        assert_eq!(vm.network_count(), 0);
        assert_eq!(vm.network_lead(), "The checks on this page found nothing across the streets and junctions.");
        assert_eq!(rules[2].label, "Crossings");
    }

    /// Takes the sidewalks off a street of the hand-made city, as a street edit kept for the map to read; and puts one back.
    fn set_sidewalks(storage: &Rc<MemoryStorage>, street: u32, on: bool) {
        let store = CityStore::sample(storage.clone());
        let mut e = store.open().street_editor(street, 0).unwrap();
        let sidewalk = crate::shared::catalogue::kind_index("sidewalk").unwrap();
        if on {
            e.add(sidewalk, 0);
        } else {
            let uids: Vec<u32> = e.view().segments.iter().filter(|s| s.kind == sidewalk).map(|s| s.uid).collect();
            for u in uids {
                assert!(e.remove(u));
            }
        }
        assert!(store.write_street(street, e.snapshot()));
    }

    /// A profile called `name`, kept and chosen in `storage`, with the access width `access_mm`.
    fn keep_profile(storage: &Rc<MemoryStorage>, name: &str, access_mm: i32) {
        let profiles = crate::standards::store::StandardsStore::new(storage.clone());
        let id = profiles.create(name).unwrap();
        let standards = crate::standards::model::Standards { access_lane_mm: access_mm, ..Default::default() };
        assert!(profiles.update(&id, standards).is_ok() && profiles.select(Some(&id)).is_ok());
    }

    #[test]
    fn the_map_reads_the_stored_profile_and_its_access_width_changes_what_the_network_finds() {
        let _restore = crate::standards::model::Restore;
        let (vm, _, storage) = vm();
        assert_eq!(vm.standard_in_force(), "The checks use the built-in standards.");
        // street 5 made a pedestrian street of planting, then one 4 m sidewalk: room for the built-in 3 m lane
        let store = CityStore::sample(storage.clone());
        let mut e = store.open().street_editor(5, 0).unwrap();
        let kind = |id| crate::shared::catalogue::kind_index(id).unwrap();
        assert!(e.make_pedestrian(kind("planting")));
        for u in e.view().segments.iter().filter(|s| s.kind == kind("sidewalk")).map(|s| s.uid).collect::<Vec<_>>() {
            assert!(e.remove(u));
        }
        e.add(kind("sidewalk"), 0);
        let walk = e.view().segments.iter().find(|s| s.kind == kind("sidewalk")).map(|s| s.uid).unwrap();
        assert!(e.set_width(walk, 4_000));
        assert!(store.write_street(5, e.snapshot()));
        vm.reload();
        assert_eq!(found(&vm, "access").count, 0, "{:?}", found(&vm, "access"));
        assert!(found(&vm, "access").profile_figures.is_empty());
        // a profile asking for a wider lane than it has is read on the next reload (the page shown again, or a write)
        keep_profile(&storage, "Wide", 6_000);
        vm.reload();
        assert_eq!(vm.standard_in_force(), "The checks use the standard \"Wide\".");
        let access = found(&vm, "access");
        assert_eq!(access.count, 1, "{access:?}");
        assert!(access.items[0].text.contains("6.0 m"), "the profile's width, not 3.0 m: {:?}", access.items[0].text);
        assert_eq!(access.profile_figures, ["access-lane"]);
        assert!(found(&vm, "walking").profile_figures.is_empty(), "the profile leaves the longest block as it was");
    }

    #[test]
    fn a_profile_s_longest_block_changes_what_the_map_finds_and_its_source_says_so() {
        use crate::standards::model::{Field, Standards};
        let _restore = crate::standards::model::Restore;
        let (vm, _, storage) = vm();
        let blocks = |vm: &MapVm| vm.network_report().findings.iter().filter(|f| f.said.key == "net-walking-block").count();
        assert_eq!(blocks(&vm), 0, "no block of the hand-made city is over 250 m");
        let profiles = crate::standards::store::StandardsStore::new(storage.clone());
        let id = profiles.create("Short blocks").unwrap();
        let mut standards = Standards::default();
        assert!(standards.set_figure(Field::BlockLength, 125_000));
        assert!(profiles.update(&id, standards).is_ok() && profiles.select(Some(&id)).is_ok());
        vm.reload();
        assert!(blocks(&vm) > 0, "its longest is 240 m");
        let walking = found(&vm, "walking");
        assert_eq!(walking.profile_figures, ["block-length"]);
        assert!(walking.items.iter().any(|i| i.text.contains("longer than the 125.0 m maximum for a block")), "{:?}", walking.items);
        for other in ["crossings", "lanes"] {
            assert!(found(&vm, other).profile_figures.is_empty(), "{other}");
        }
    }

    #[test]
    fn the_report_names_the_stored_profile_and_marks_the_rules_whose_figures_it_sets() {
        let _restore = crate::standards::model::Restore;
        let (vm, _, storage) = vm();
        let text = |vm: &MapVm| format!("{:?}", vm.report_data().pages);
        let set_by = "Source: set by the standards profile";
        assert!(text(&vm).contains("The checks use the built-in standards.") && !text(&vm).contains(set_by));
        keep_profile(&storage, "Wide", 4_000);
        vm.reload();
        let report = text(&vm);
        assert!(report.contains(r#"The checks use the standard \"Wide\"."#), "on the cover");
        let access = &report[report.find("Room for emergency vehicles").expect("the access rule's sources")..];
        assert!(access[..access.find("Heading").unwrap_or(access.len())].contains(set_by), "{access}");
    }

    #[test]
    fn a_map_opened_on_a_stored_profile_checks_by_it_from_the_start() {
        let _restore = crate::standards::model::Restore;
        let (ports, _, storage) = test_ports();
        keep_profile(&storage, "Opened", 4_000);
        crate::standards::model::set_active(None);
        let vm = MapVm::on_sample(ports, crate::shared::testing::i18n_for(Locale::En));
        assert_eq!(crate::standards::model::active_name(), Some(crate::shared::said::Arg::Text("Opened".into())));
        assert_eq!(vm.standard_in_force(), "The checks use the standard \"Opened\".");
    }

    #[test]
    fn streets_without_sidewalks_cut_a_walking_route_and_a_fix_on_one_street_drops_the_findings() {
        let (vm, _, storage) = vm();
        assert_eq!(found(&vm, "walking").count, 0, "the hand-made city has walkable routes: {:?}", found(&vm, "walking"));
        // street 7 runs from the edge of the map to junction 1, where streets 5 and 8 meet it; with neither of those
        // walkable, its sidewalk stops at the junction and it is cut off from the rest of the network
        set_sidewalks(&storage, 5, false);
        set_sidewalks(&storage, 8, false);
        vm.reload();
        let walking = found(&vm, "walking");
        assert_eq!(walking.items.iter().filter(|i| i.text.contains("cannot walk")).count(), 1, "{walking:?}");
        assert!(walking.items.iter().all(|i| i.places.iter().any(|p| p.hot == "s-7")), "{walking:?}");
        assert!(walking.items.iter().any(|i| i.text.contains("the sidewalk of")), "{walking:?}");
        assert!(walking.items.iter().all(|i| i.places.iter().any(|p| p.hot == "j-3")), "the junction is named: {walking:?}");
        assert_eq!(vm.network_count(), walking.count, "only the walking check found anything");
        // a sidewalk put back on street 5 is the fix: the route goes on and the findings go
        set_sidewalks(&storage, 5, true);
        vm.reload();
        assert_eq!(found(&vm, "walking").count, 0, "{:?}", found(&vm, "walking"));
        assert_eq!(vm.network_count(), 0);
    }

    #[test]
    fn a_crossing_taken_away_is_found_naming_the_street_and_the_junction_and_the_map_counts_stay_apart() {
        let (vm, _, storage) = vm();
        let before = (vm.status(), vm.checks_lead(), vm.failing_items());
        let (node, arm) = {
            let city = CityStore::sample(storage.clone()).open();
            let j = city.junction_editor(2, 0).unwrap();
            (2, j.snapshot().arms.iter().find(|a| a.crossing.is_some()).map(|a| a.uid).unwrap())
        };
        edit_junction(&storage, node, |j| assert!(j.set_crossing(arm, false)));
        vm.reload();
        let crossings = found(&vm, "crossings");
        assert_eq!(crossings.count, 1, "{crossings:?}");
        assert_eq!(crossings.count_text, "1 finding");
        let item = &crossings.items[0];
        assert_eq!((item.severity, item.severity_word.as_str()), ("problem", "Problem"));
        assert_eq!(item.text, "This street takes traffic into the junction and has no pedestrian crossing.");
        assert_eq!(item.places.len(), 2);
        assert!(item.places[0].href.starts_with("street.html?street=") && item.places[1].href == "intersection.html?junction=2");
        assert_eq!(item.places[1].hot, "j-2");
        assert!(vm.network_lead().starts_with("The checks on this page found 1 finding"));
        // the places' own checks do not count it
        let after = (vm.status(), vm.checks_lead(), vm.failing_items());
        assert_eq!(before.0.bad, after.0.bad);
        assert_eq!(before.2, after.2);
        // put back, the finding clears
        edit_junction(&storage, node, |j| assert!(j.set_crossing(arm, true)));
        vm.reload();
        assert_eq!(found(&vm, "crossings").count, 0);
    }

    #[test]
    fn a_check_lists_the_first_findings_and_counts_the_rest_and_a_finding_links_the_first_places() {
        let (vm, ..) = vm();
        let place = |uid: u32| network::Place { kind: PlaceKind::Street, uid, name: Said::new("map-note-street") };
        let finding = |n: u32| NetworkFinding {
            rule: Check::Cycling,
            severity: Severity::Problem,
            said: Said::new("net-cycling-island").with("n", Arg::Num(n as i64)),
            places: (1..=n).map(place).collect(),
        };
        let all: Vec<NetworkFinding> = (0..NETWORK_SHOWN as u32 + 12).map(|_| finding(11)).collect();
        let check = vm.check_of(Check::Cycling, all.iter().collect());
        assert_eq!(check.count, NETWORK_SHOWN + 12, "the count is all of them");
        assert_eq!(check.count_text, format!("{} findings", NETWORK_SHOWN + 12));
        assert_eq!(check.items.len(), NETWORK_SHOWN);
        assert_eq!(check.more.as_deref(), Some("12 more findings are not listed."));
        assert_eq!(check.items[0].places.len(), NETWORK_PLACES);
        assert_eq!(check.items[0].more_places.as_deref(), Some("and 3 more places"));
        assert_eq!(check.items[0].rule, "cycling");
        let few = vm.check_of(Check::Cycling, vec![&finding(2)]);
        assert!(few.more.is_none() && few.items[0].more_places.is_none());
    }

    #[test]
    fn the_lead_speaks_of_the_checks_on_this_page_in_both_languages() {
        for tools in [Tools::all(), Tools::only(&[], &["cycling"], "map-page-title")] {
            let (vm, ..) = vm();
            vm.set_tools(tools);
            let said = |findings: usize| {
                let finding = NetworkFinding { rule: Check::Cycling, severity: Severity::Problem, said: Said::new("net-cycling-island"), places: Vec::new() };
                *vm.network.borrow_mut() = Some((
                    vm.view(),
                    vm.transit_routes(),
                    Rc::new(NetworkReport { findings: vec![finding; findings], unreadable: 0, ..NetworkReport::default() }),
                ));
                vm.network_lead()
            };
            assert_eq!(said(0), "The checks on this page found nothing across the streets and junctions.");
            assert_eq!(said(1), "The checks on this page found 1 finding across the streets and junctions.");
            assert_eq!(said(2), "The checks on this page found 2 findings across the streets and junctions.");
            vm.i18n().set(Locale::FrCa);
            assert_eq!(said(0), "Les vérifications de cette page n’ont rien trouvé dans l’ensemble des rues et des jonctions.");
            assert_eq!(said(1), "Les vérifications de cette page ont trouvé 1 constat dans l’ensemble des rues et des jonctions.");
            assert_eq!(said(2), "Les vérifications de cette page ont trouvé 2 constats dans l’ensemble des rues et des jonctions.");
        }
    }

    #[test]
    fn junctions_that_could_not_be_read_are_said_and_not_taken_for_nothing_found() {
        let (vm, ..) = vm();
        *vm.network.borrow_mut() =
            Some((vm.view(), vm.transit_routes(), Rc::new(NetworkReport { findings: Vec::new(), unreadable: 1, routes: vec![], route_stops: vec![] })));
        assert_eq!(
            vm.network_lead(),
            "The checks on this page found nothing across the streets and junctions. 1 junction could not be read, so its crossings are not checked."
        );
        *vm.network.borrow_mut() =
            Some((vm.view(), vm.transit_routes(), Rc::new(NetworkReport { findings: Vec::new(), unreadable: 3, routes: vec![], route_stops: vec![] })));
        assert!(vm.network_lead().ends_with("3 junctions could not be read, so their crossings are not checked."));
        vm.i18n().set(Locale::FrCa);
        assert!(vm.network_lead().contains("3 jonctions n’ont pas pu être lues"), "{}", vm.network_lead());
    }

    #[test]
    fn a_page_without_the_crossings_check_says_nothing_of_the_junctions_that_could_not_be_read() {
        let (vm, ..) = vm();
        vm.set_tools(Tools::only(&[], &["cycling"], "map-page-title"));
        *vm.network.borrow_mut() =
            Some((vm.view(), vm.transit_routes(), Rc::new(NetworkReport { findings: Vec::new(), unreadable: 3, ..NetworkReport::default() })));
        assert_eq!(vm.network_lead(), "The checks on this page found nothing across the streets and junctions.");
    }

    #[test]
    fn only_the_checks_given_are_rows_counted_and_shown() {
        let (vm, _, _) = vm();
        vm.set_tools(Tools::only(&[], &["cycling"], "map-page-title"));
        assert_eq!(vm.network_rules().iter().map(|r| r.id).collect::<Vec<_>>(), ["cycling"]);
        vm.show_check("transit");
        assert_eq!(vm.level(), MapLevel::City, "a check the page lacks is not shown");
    }

    #[test]
    fn the_lead_counts_only_the_findings_of_the_checks_given() {
        let (vm, ..) = vm();
        let finding = |rule| NetworkFinding { rule, severity: Severity::Problem, said: Said::new("net-cycling-island"), places: Vec::new() };
        let findings = [Check::Cycling, Check::Transit, Check::Cycling, Check::Walking].map(finding).to_vec();
        *vm.network.borrow_mut() = Some((vm.view(), vm.transit_routes(), Rc::new(NetworkReport { findings, unreadable: 0, ..NetworkReport::default() })));
        vm.set_tools(Tools::only(&[], &["cycling"], "map-page-title"));
        assert_eq!(vm.network_lead(), "The checks on this page found 2 findings across the streets and junctions.");
        vm.set_tools(Tools::only(&[], &["access"], "map-page-title"));
        assert_eq!(vm.network_lead(), "The checks on this page found nothing across the streets and junctions.");
    }

    #[test]
    fn the_report_keeps_every_check_on_a_page_given_only_some() {
        let (vm, ..) = vm();
        let all = format!("{:?}", vm.report_data().pages);
        vm.set_tools(Tools::only(&[], &["cycling"], "map-page-title"));
        assert_eq!(format!("{:?}", vm.report_data().pages), all);
    }

    #[test]
    fn a_goal_the_page_does_not_offer_is_shown_as_none_and_kept() {
        let (vm, _, storage) = vm();
        vm.goal().set(Some(Goal::Buses));
        assert_eq!(vm.shown_goal(), Some(Goal::Buses), "every goal is offered until the page says which");
        vm.set_tools(Tools::without(&["buses"], &["transit"]));
        assert_eq!(vm.shown_goal(), None);
        assert_eq!(storage.recall(GOAL_KEY).as_deref(), Some("buses"));
    }

    #[test]
    fn a_city_with_no_places_has_no_network_checks_only_its_lead() {
        let (ports, ..) = test_ports();
        let vm = MapVm::new(ports, crate::shared::testing::i18n_for(Locale::En), "9.9.9"); // the default area, whose roads are not kept: no places
        assert!(vm.network_rules().is_empty());
        assert_eq!(vm.network_lead(), "There is no network to check.");
    }

    #[test]
    fn the_findings_follow_the_language_and_are_worked_out_once_per_city() {
        let (vm, _, storage) = vm();
        let (node, arm) = {
            let j = CityStore::sample(storage.clone()).open().junction_editor(2, 0).unwrap();
            (2, j.snapshot().arms.iter().find(|a| a.crossing.is_some()).map(|a| a.uid).unwrap())
        };
        edit_junction(&storage, node, |j| assert!(j.set_crossing(arm, false)));
        vm.reload();
        let first = vm.network_report();
        assert!(Rc::ptr_eq(&first, &vm.network_report()));
        vm.i18n().set(Locale::FrCa);
        assert_eq!(found(&vm, "crossings").label, "Passages pour piétons");
        assert!(found(&vm, "crossings").items[0].text.contains("passage pour piétons"));
        vm.reload();
        assert!(!Rc::ptr_eq(&first, &vm.network_report()));
    }

    #[test]
    fn the_region_is_read_from_storage_and_can_be_changed() {
        let (ports, ..) = test_ports();
        ports.storage.remember(crate::city::store::REGION_KEY, "united-kingdom");
        let vm = MapVm::on_sample(ports, crate::shared::testing::i18n_for(Locale::En));
        assert_eq!(vm.region(), 3);
        vm.set_region(0);
        assert_eq!(vm.region(), 0);
    }

    #[test]
    fn the_hot_place_is_set_and_cleared_by_the_view() {
        let (vm, ..) = vm();
        assert_eq!(vm.hot(), None);
        vm.set_hot(Some("s-3".into()));
        assert_eq!(vm.hot().as_deref(), Some("s-3"));
        vm.set_hot(None);
        assert_eq!(vm.hot(), None);
    }

    /// A city of one street that bends, kept for an area that the page opens.
    pub(super) fn area_vm() -> (Rc<MapVm>, Rc<FakeMapper>, Rc<RecordingNavigator>, Rc<MemoryStorage>) {
        let (vm, mapper, navigator, _, storage) = area_vm_all();
        (vm, mapper, navigator, storage)
    }

    /// `area_vm` with the announcer it was built over.
    fn area_vm_said() -> (Rc<MapVm>, Rc<FakeMapper>, Rc<RecordingNavigator>, Rc<RecordingAnnouncer>) {
        let (vm, mapper, navigator, said, _) = area_vm_all();
        (vm, mapper, navigator, said)
    }

    fn area_vm_all() -> (Rc<MapVm>, Rc<FakeMapper>, Rc<RecordingNavigator>, Rc<RecordingAnnouncer>, Rc<MemoryStorage>) {
        area_vm_over(|_| {})
    }

    /// `area_vm_all`, after `before` has changed the stored city.
    fn area_vm_over(before: impl FnOnce(&CityStore)) -> (Rc<MapVm>, Rc<FakeMapper>, Rc<RecordingNavigator>, Rc<RecordingAnnouncer>, Rc<MemoryStorage>) {
        let node = |id: u32, x_m, y_m| Junction {
            id: NodeId(id),
            provenance: Provenance::of_nodes([NodeRef::new(id as i64)]),
            position: Point::new(x_m, y_m),
            junction: false,
            control: Control::None,
        };
        let lane = |way| Lane {
            tracks: Vec::new(),
            ways: Vec::new(),
            kind: LaneKind::Driving,
            direction: way,
            width_m: 3.0,
            buffer_type: None,
            windows: vec![],
            shape: vec![],
        };
        let network = Network {
            ways: Vec::new(),
            left_hand: false,
            corridors: vec![],
            junctions: vec![node(1, 0.0, 0.0), node(2, 100.0, 50.0)],
            roads: vec![Road {
                edge: Edge { id: RoadId(1), from: NodeId(1), to: NodeId(2) },
                provenance: Provenance::of_ways([WayRef::new(7)]),
                against: Vec::new(),
                name: "Bend Street".into(),
                road_type: RoadType::Local,
                zones: vec![Zone::whole(vec![lane(Direction::Forward), lane(Direction::Backward)])],
                points: vec![Point::new(0.0, 0.0), Point::new(80.0, 0.0), Point::new(100.0, 50.0)],
            }],
        };
        vm_on(network, before, test_ports())
    }

    /// A map view-model over `network`, kept for Bendville and opened there, after `before` has changed the stored city.
    fn vm_on(
        network: Network,
        before: impl FnOnce(&CityStore),
        (ports, said, storage): (Ports, Rc<RecordingAnnouncer>, Rc<MemoryStorage>),
    ) -> (Rc<MapVm>, Rc<FakeMapper>, Rc<RecordingNavigator>, Rc<RecordingAnnouncer>, Rc<MemoryStorage>) {
        let area = Area::new("Bendville", 45.5, -73.6);
        let stored = CityStore::for_area(storage.clone(), area.clone());
        // kept as this build's tiles make it, so what `before` writes is fresh
        assert!(stored.keep_network_from(&network, Some(&cityloom_streetsmodel::with_importer("test"))));
        before(&stored);
        assert!(CityStore::choose(&*storage, &area));
        let (mapper, navigator) = (Rc::new(FakeMapper::default()), Rc::new(RecordingNavigator::default()));
        let ports = Ports { mapper: mapper.clone(), navigator: navigator.clone(), ..ports };
        let vm = MapVm::new(ports, crate::shared::testing::i18n_for(Locale::En), "9.9.9");
        vm.attach();
        mapper.take(); // the scale's units, said when it attached
        (vm, mapper, navigator, said, storage)
    }

    /// The map is there.
    const COVERING: MapEvent = MapEvent::Ready;

    /// The box of the one street `area_vm` holds (`s-1`).
    fn street_box(vm: &MapVm) -> [f64; 4] {
        let boxes = overlay::place_boxes(&vm.core.view_now(), &vm.projection().unwrap());
        assert_eq!(boxes[0].0, "s-1");
        boxes[0].1
    }

    /// A view with the street well inside it, and one that cuts the street in half but is bigger than it.
    fn around(b: [f64; 4]) -> [f64; 4] {
        let (w, h) = (b[2] - b[0], b[3] - b[1]);
        [b[0] - w, b[1] - h, b[2] + w, b[3] + h]
    }
    fn clipping(b: [f64; 4]) -> [f64; 4] {
        let (w, h) = (b[2] - b[0], b[3] - b[1]);
        [b[0] + w / 2.0, b[1] - h, b[2] + 3.0 * w, b[3] + h]
    }
    fn press(hot: &str) -> MapEvent {
        MapEvent::Press { at: [-73.6, 45.5], hot: Some(hot.into()), area: None, vertex: None }
    }

    #[test]
    fn the_open_view_makes_the_street_in_it_editable_and_the_set_is_sent_only_when_it_changes() {
        let (vm, mapper, ..) = area_vm();
        mapper.say(COVERING);
        mapper.take();
        let b = street_box(&vm);
        mapper.say(MapEvent::View { bounds: around(b) });
        assert_eq!(mapper.take(), vec![MapCall::Editable(vec!["s-1".into()])]);
        mapper.say(MapEvent::View { bounds: around(b).map(|v| v + 1e-6) });
        assert!(mapper.take().is_empty(), "the same set is not sent again");
        mapper.say(MapEvent::View { bounds: clipping(b) });
        assert_eq!(mapper.take(), vec![MapCall::Editable(vec![])]);
    }

    #[test]
    fn where_three_streets_meet_the_shape_between_them_is_editable_with_all_of_them_and_not_with_one_cut() {
        // three streets from one node not marked a junction, east, north and west, 100 m each
        let node = |id: u32, x_m, y_m| Junction {
            id: NodeId(id),
            provenance: Provenance::of_nodes([NodeRef::new(id as i64)]),
            position: Point::new(x_m, y_m),
            junction: false,
            control: Control::None,
        };
        let lane = |way| Lane {
            tracks: Vec::new(),
            ways: Vec::new(),
            kind: LaneKind::Driving,
            direction: way,
            width_m: 3.0,
            buffer_type: None,
            windows: vec![],
            shape: vec![],
        };
        let arm = |id: u32, x_m: f64, y_m: f64| Road {
            edge: Edge { id: RoadId(id), from: NodeId(1), to: NodeId(id) },
            provenance: Provenance::of_ways([WayRef::new(id as i64 + 10)]),
            against: Vec::new(),
            name: format!("Arm {id}"),
            road_type: RoadType::Local,
            zones: vec![Zone::whole(vec![lane(Direction::Forward), lane(Direction::Backward)])],
            points: vec![Point::new(0.0, 0.0), Point::new(x_m, y_m)],
        };
        let network = Network {
            ways: Vec::new(),
            left_hand: false,
            corridors: vec![],
            junctions: vec![node(1, 0.0, 0.0), node(2, 100.0, 0.0), node(3, 0.0, 100.0), node(4, -100.0, 0.0)],
            roads: vec![arm(2, 100.0, 0.0), arm(3, 0.0, 100.0), arm(4, -100.0, 0.0)],
        };
        let (vm, mapper, ..) = vm_on(network, |_| {}, test_ports());
        mapper.say(COVERING);
        mapper.take();
        let city = vm.core.view_now();
        let [(meeting, streets)] = &overlay::meetings(&city)[..] else { panic!("one meeting: {:?}", overlay::meetings(&city)) };
        assert_eq!(streets.len(), 3);
        let boxes = overlay::place_boxes(&city, &vm.projection().unwrap());
        let all = boxes.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |[w, s, e, n], (_, b)| [w.min(b[0]), s.min(b[1]), e.max(b[2]), n.max(b[3])]);
        mapper.say(MapEvent::View { bounds: around(all) });
        let sent = mapper.take();
        assert!(matches!(&sent[..], [MapCall::Editable(ids)] if ids.contains(meeting) && streets.iter().all(|s| ids.contains(s))), "{sent:?}");
        // the east street cut by the view: it is muted, and the shape under its end with it
        let cut = [all[0] - 1.0, all[1] - 1.0, (all[0] + all[2]) / 2.0 + (all[2] - all[0]) / 4.0, all[3] + 1.0];
        mapper.say(MapEvent::View { bounds: cut });
        let sent = mapper.take();
        assert!(matches!(&sent[..], [MapCall::Editable(ids)] if !ids.contains(meeting) && ids.len() == 2), "{sent:?}");
    }

    #[test]
    fn a_street_longer_than_the_view_is_editable_while_the_view_crosses_it() {
        let (vm, mapper, ..) = area_vm();
        mapper.say(COVERING);
        mapper.take();
        let [w, s, e, n] = street_box(&vm);
        let mid = (w + e) / 2.0;
        let thin = (e - w) / 10.0;
        mapper.say(MapEvent::View { bounds: [mid - thin, s - 1.0, mid + thin, n + 1.0] });
        assert_eq!(mapper.take(), vec![MapCall::Editable(vec!["s-1".into()])], "the view is narrower than the street and crosses it");
        mapper.say(MapEvent::View { bounds: [e + thin, s - 1.0, e + 3.0 * thin, n + 1.0] });
        assert_eq!(mapper.take(), vec![MapCall::Editable(vec![])], "and no longer once it misses it");
    }

    #[test]
    fn in_a_project_every_place_the_map_opens_is_opened_in_that_project() {
        let (ports, ..) = test_ports();
        let navigator = Rc::new(RecordingNavigator::default());
        let mapper = Rc::new(FakeMapper::default());
        let ports = crate::shared::scoped::in_project(Ports { navigator: navigator.clone(), mapper: mapper.clone(), ..ports }, "p1");
        let vm = MapVm::on_sample(ports, crate::shared::testing::i18n_for(Locale::En));
        let (streets, junctions) = (vm.street_rows(), vm.junction_rows());
        assert!(!streets.is_empty() && !junctions.is_empty());
        for row in streets.iter().chain(&junctions) {
            assert!(row.href.ends_with("&project=p1"), "{}", row.href);
        }
        vm.attach();
        mapper.say(MapEvent::Ready);
        let hot = format!("s-{}", vm.view().edges[0].uid);
        // a first press shows the place; a second on it opens it
        mapper.say(press(&hot));
        mapper.say(press(&hot));
        assert_eq!(navigator.take(), vec![format!("street.html?street={}&project=p1", vm.view().edges[0].uid)]);
    }

    #[test]
    fn a_press_on_a_place_outside_the_open_view_opens_nothing_and_says_why() {
        let (vm, mapper, navigator, said) = area_vm_said();
        mapper.say(COVERING);
        // a first press shows the place; a second on it opens it
        mapper.say(press("s-1"));
        mapper.say(press("s-1"));
        assert_eq!(navigator.take(), vec!["street.html?street=1".to_string()], "no view yet: nothing is held back");
        said.take(); // the first press said the place's name
        let b = street_box(&vm);
        mapper.say(MapEvent::View { bounds: clipping(b) });
        mapper.say(press("s-1"));
        assert!(navigator.take().is_empty());
        assert_eq!(said.take(), vec!["Not all of this place is in view. Move the map so all of it shows, then try again.".to_string()]);
        mapper.say(MapEvent::View { bounds: around(b) });
        // the place is still the one shown (the refused press kept it), so this press opens it
        mapper.say(press("s-1"));
        assert_eq!(navigator.take(), vec!["street.html?street=1".to_string()]);
        assert!(said.take().is_empty());
    }

    #[test]
    fn a_press_on_a_muted_place_inside_an_area_outline_selects_the_area_and_says_nothing_until_it_is_selected() {
        let (vm, mapper, navigator, said, _) = car_free_bendville_said();
        mapper.say(MapEvent::View { bounds: clipping(street_box(&vm)) });
        vm.areas().select(None);
        said.take();
        let inside = MapEvent::Press { at: [-73.6, 45.5], hot: Some("s-1".into()), area: Some("r1".into()), vertex: None };
        mapper.say(inside.clone());
        assert_eq!(vm.areas().selected_id_now().as_deref(), Some("r1"));
        assert!(navigator.take().is_empty());
        let heard = said.take();
        assert!(heard.iter().all(|m| !m.contains("Not all of this place")), "the press chose the area: {heard:?}");
        mapper.say(inside);
        assert!(navigator.take().is_empty());
        assert_eq!(said.take(), vec!["Not all of this place is in view. Move the map so all of it shows, then try again.".to_string()]);
    }

    #[test]
    fn a_press_on_a_muted_place_outside_every_outline_says_why_and_keeps_the_selected_area() {
        let (vm, mapper, _, said, _) = car_free_bendville_said();
        mapper.say(MapEvent::View { bounds: clipping(street_box(&vm)) });
        vm.areas().select(Some("r1"));
        said.take();
        mapper.say(press("s-1"));
        assert_eq!(said.take(), vec!["Not all of this place is in view. Move the map so all of it shows, then try again.".to_string()]);
        assert_eq!(vm.areas().selected_id_now().as_deref(), Some("r1"), "refused, so the selection stays");
        mapper.say(MapEvent::Press { at: [-73.6, 45.5], hot: None, area: None, vertex: None });
        assert_eq!(vm.areas().selected_id_now(), None, "a press on nothing still lets the area go");
    }

    #[test]
    fn sending_the_places_again_does_not_send_an_unchanged_editable_set_again() {
        let (vm, mapper, ..) = area_vm();
        mapper.say(COVERING);
        mapper.say(MapEvent::View { bounds: around(street_box(&vm)) });
        mapper.take();
        vm.sync_places();
        let calls = mapper.take();
        assert_eq!(calls.len(), 1, "{calls:?}");
        assert!(matches!(calls[0], MapCall::Places { .. }), "{calls:?}");
    }

    #[test]
    fn the_insets_are_told_to_the_map_before_the_places_are_fitted_in_what_is_left() {
        let (vm, mapper, ..) = area_vm();
        mapper.say(COVERING);
        mapper.take();
        vm.set_insets(Insets { left: 100.0, top: 50.0, right: 20.0, bottom: 10.0 });
        let calls = mapper.take();
        assert_eq!(calls[0], MapCall::Insets([50.0, 20.0, 10.0, 100.0]));
        assert!(matches!(calls[1], MapCall::Fit { .. }), "{calls:?}");
    }

    /// The map page on the area chosen (here the default one), whose roads were never kept.
    fn roadless_map_vm() -> (Rc<MapVm>, Rc<FakeMapper>, Rc<MemoryStorage>) {
        let (ports, _, storage) = test_ports();
        let mapper = Rc::new(FakeMapper::default());
        let vm = MapVm::new(Ports { mapper: mapper.clone(), ..ports }, crate::shared::testing::i18n_for(Locale::En), "9.9.9");
        vm.attach();
        mapper.take();
        (vm, mapper, storage)
    }

    #[test]
    fn the_map_page_of_an_area_whose_roads_were_not_had_shows_no_places_and_names_the_area() {
        let (vm, mapper, _) = roadless_map_vm();
        let owner = Owner::new();
        owner.set();
        assert_eq!(vm.canvas_state(), CanvasState::Unavailable(NO_ROADS));
        assert!(!vm.loading(), "no streets will come: the loader goes");
        assert_eq!(vm.title(), crate::shared::area::default_area().name, "the area that could not be loaded");
        assert!(vm.junction_rows().is_empty() && vm.street_rows().is_empty());
        assert_eq!((vm.places(), vm.changes()), (0, 0));
        assert_eq!(vm.counts(), "0 junctions, 0 streets");
        assert_eq!(vm.status(), Status { text: "No roads to show.".to_string(), bad: true });
        assert!(vm.failing_items().is_empty() && vm.changed_items().is_empty());
        assert_eq!(vm.checks_lead(), "There are no places to check.");
        assert_eq!(vm.changes_lead(), "There are no places to change.");
        vm.set_search("avenue");
        assert!(vm.results().is_empty());
        assert_eq!(vm.search_note().as_deref(), Some("There are no places to search."));
        assert!(vm.projection().is_none());
        // the camera the page keeps for the panels has a box round nothing, not an inside-out one
        vm.resize(1000.0, 600.0);
        vm.set_insets(Insets { left: 300.0, ..Insets::default() });
        assert!(vm.camera().fit_k.is_finite() && vm.camera().fit_k > 0.0);
        assert!(matches!(mapper.take()[..], [MapCall::Insets(_)]), "the insets are told, and nothing is fitted");
        mapper.say(COVERING);
        mapper.say(MapEvent::Failed);
        assert_eq!(vm.canvas_state(), CanvasState::Unavailable(NO_ROADS), "the reason stays the roads");
        assert!(mapper.take().is_empty(), "nothing is drawn");
    }

    fn gone() -> Said {
        Said::new("place-area-gone").with("area", Arg::Text("Rimouski".into()))
    }

    #[test]
    fn a_map_with_no_roads_says_why_where_the_page_knows_and_in_the_page_s_language() {
        let (vm, ..) = roadless_map_vm();
        let owner = Owner::new();
        owner.set();
        let general = "The roads of this place could not be loaded, so there is no map to show.";
        assert_eq!((vm.canvas_note().as_deref(), vm.canvas_note_is_news()), (Some(general), true));
        vm.set_why_no_roads(Some(gone()));
        let why = "The streets of Rimouski as they were when this project was made are no longer available. Open Projects to use the current ones.";
        assert_eq!((vm.canvas_note().as_deref(), vm.canvas_note_is_news()), (Some(why), false), "the page's load has said it");
        vm.i18n().set(Locale::FrCa);
        let note = vm.canvas_note().unwrap();
        assert!(note.contains("Rimouski") && note.contains("Projets"), "{note}");
        vm.set_why_no_roads(None);
        assert!(vm.canvas_note().unwrap().starts_with("Les rues de ce lieu n’ont pas pu être chargées"));
    }

    #[test]
    fn a_map_with_roads_has_no_note_whatever_the_last_load_found() {
        let (vm, mapper, ..) = area_vm();
        vm.set_why_no_roads(Some(gone()));
        assert_eq!(vm.canvas_note(), None);
        mapper.say(COVERING);
        assert_eq!(vm.canvas_note(), None);
        // a map that could not be started keeps its own reason, which nothing else has said
        let (vm, mapper, ..) = area_vm();
        vm.set_why_no_roads(Some(gone()));
        mapper.say(MapEvent::Failed);
        assert!(vm.canvas_note().is_some_and(|note| note.starts_with("The map could not be started")));
        assert!(vm.canvas_note_is_news());
    }

    #[test]
    fn the_map_page_reads_nothing_back_from_another_city_s_keys_when_the_city_is_read_again() {
        let (vm, _, storage) = roadless_map_vm();
        nudge_street(&storage, 1, -100); // under the keys of no area
        vm.reload();
        assert_eq!((vm.places(), vm.changes()), (0, 0));
        assert_eq!(vm.title(), crate::shared::area::default_area().name);
    }

    #[test]
    fn the_map_page_of_an_area_whose_roads_were_had_shows_them() {
        let (vm, ..) = area_vm();
        assert_eq!((vm.title().as_str(), vm.street_rows().len()), ("Bendville", 1));
    }

    #[test]
    fn the_map_waits_until_it_is_there_and_then_shows_the_places_and_fits_them() {
        let (vm, mapper, ..) = area_vm();
        assert_eq!(vm.canvas_state(), CanvasState::Waiting);
        assert!(mapper.take().is_empty(), "nothing is shown before the map is there");
        mapper.say(COVERING);
        assert_eq!(vm.canvas_state(), CanvasState::Ready);
        let calls = mapper.take();
        assert!(matches!(&calls[0], MapCall::Places { layers, data } if layers.contains("places-street") && data.contains("\"s-1\"")), "{calls:?}");
        assert!(matches!(&calls[1], MapCall::Fit { bounds, insets } if bounds[0] < bounds[2] && bounds[1] < bounds[3] && *insets == [0.0; 4]), "{calls:?}");
        assert!(matches!(&calls[2], MapCall::Restrictions { .. }) && matches!(&calls[3], MapCall::Draft { .. }), "{calls:?}");
    }

    #[test]
    fn the_map_is_loading_until_it_has_drawn_the_places() {
        let (vm, mapper, ..) = area_vm();
        assert!(vm.loading());
        mapper.say(MapEvent::Ready);
        assert!(vm.loading(), "the places are sent, not yet drawn");
        mapper.say(MapEvent::Drawn);
        assert!(!vm.loading());
    }

    #[test]
    fn a_map_that_cannot_start_is_not_loading() {
        let (vm, mapper, ..) = area_vm();
        mapper.say(MapEvent::Failed);
        assert!(!vm.loading());
    }

    #[test]
    fn a_map_that_could_not_start_says_so() {
        let (vm, mapper, ..) = area_vm();
        mapper.say(MapEvent::Failed);
        assert_eq!(vm.canvas_state(), CanvasState::Unavailable(MISSING));
    }

    #[test]
    fn a_first_press_shows_a_place_and_a_second_on_it_opens_it_and_a_press_on_nothing_goes_back_to_the_city() {
        let (vm, mapper, navigator, said) = area_vm_said();
        mapper.say(COVERING);
        said.take();
        mapper.say(press("s-1"));
        assert!(navigator.take().is_empty(), "a first press does not leave the map");
        assert_eq!(vm.picked().as_deref(), Some("s-1"));
        let heard = said.take();
        assert_eq!(heard.len(), 1, "{heard:?}");
        assert!(heard[0].ends_with("Press it again, or Open, to edit it."), "{heard:?}");
        let row = vm.picked_row().expect("the place's row");
        assert_eq!(row.hot, "s-1");
        mapper.say(press("j-3"));
        assert!(navigator.take().is_empty());
        assert_eq!(vm.picked().as_deref(), Some("j-3"), "another place is shown in its stead");
        mapper.say(press("j-3"));
        assert_eq!(navigator.take(), vec!["intersection.html?junction=3".to_string()], "a second press on it opens it");
        mapper.say(press("s-1"));
        mapper.say(MapEvent::Press { at: [-73.6, 45.5], hot: None, area: None, vertex: None });
        assert_eq!(vm.picked(), None, "a press on nothing goes back to the city");
        // Open (the place pane's link to the row's address) goes where a second press goes
        vm.pick(Some("s-1"));
        let open = vm.picked_row().expect("the place's row").href;
        mapper.say(press("s-1"));
        assert_eq!(navigator.take(), vec![open]);
    }

    #[test]
    fn the_last_thing_the_map_said_can_be_said_again_for_when_the_shell_spoke_over_it() {
        let (vm, mapper, _, said) = area_vm_said();
        mapper.say(COVERING);
        said.take();
        vm.say_again();
        assert!(said.take().is_empty(), "nothing was said yet");
        mapper.say(press("s-1"));
        let picked = said.take();
        vm.say_again();
        assert_eq!(said.take(), picked, "the place shown");
        vm.toggle_selected(Some("s-1"));
        let selected = said.take();
        assert_eq!(selected.len(), 1, "{selected:?}");
        vm.say_again();
        assert_eq!(said.take(), selected, "the selection's own words, through the same announcer");
        vm.show_areas();
        vm.areas().start();
        let drawing = said.take();
        vm.say_again();
        assert_eq!(said.take().last(), drawing.last(), "and the area rules'");
    }

    #[test]
    fn the_place_shown_and_the_check_shown_are_the_rows_and_the_check_their_lists_give() {
        let (vm, mapper, _, _) = area_vm_said();
        mapper.say(COVERING);
        for row in vm.street_rows().into_iter().chain(vm.junction_rows()) {
            vm.pick(Some(&row.hot));
            assert_eq!(vm.picked_row(), Some(row));
        }
        let plain = vm.view().nodes.iter().find(|n| !n.junction).map(|n| format!("j-{}", n.uid));
        if let Some(plain) = plain {
            vm.pick(Some(&plain));
            assert_eq!(vm.picked_row(), None, "a node that is no junction is no place");
        }
        for check in vm.network_rules() {
            vm.show_check(check.id);
            assert_eq!(vm.check_label(check.id), check.label);
            assert_eq!(vm.shown_check(), Some(check));
        }
    }

    #[test]
    fn the_goal_s_change_is_chosen_where_the_selected_streets_are_reviewed() {
        let (vm, mapper, _, _) = area_vm_said();
        mapper.say(COVERING);
        vm.toggle_selected(Some("s-1"));
        vm.show_city();
        vm.choose_goal_change("bus-corridor");
        assert_eq!(vm.corridor_op().id(), "bus-corridor");
        assert_eq!(vm.level(), MapLevel::Selection, "the change, its review and Apply are with the selected streets");
        assert!(matches!(vm.corridor_stage(), Stage::Idle), "nothing is reviewed until the person asks");
    }

    #[test]
    fn a_level_shown_with_nothing_said_has_nothing_said_again() {
        let (vm, mapper, _, said, _) = car_free_bendville_said();
        mapper.say(COVERING);
        vm.show_areas();
        vm.areas().select(Some("r1"));
        let street = vm.street_rows().into_iter().next().expect("a street").hot;
        mapper.say(MapEvent::Press { at: [-73.6, 45.5], hot: Some(street), area: None, vertex: None });
        said.take();
        // the area, still selected, pressed again: the area rules are shown, and nothing new is said
        mapper.say(MapEvent::Press { at: [-73.6, 45.5], hot: None, area: Some("r1".into()), vertex: None });
        assert_eq!(vm.level(), MapLevel::Areas);
        said.take();
        vm.say_again();
        assert!(said.take().is_empty(), "the street's words are not said over the area rules");
        // a street added shows the selection and its words are said again
        vm.toggle_selected(Some("s-1"));
        let added = said.take();
        vm.say_again();
        assert_eq!(said.take(), added);
        // an area pressed from the city is said, and said again when the details open for it
        vm.show_city();
        said.take();
        mapper.say(MapEvent::Press { at: [-73.6, 45.5], hot: None, area: Some("r1".into()), vertex: None });
        let chosen = said.take();
        assert_eq!(chosen.len(), 1, "the area chosen is said: {chosen:?}");
        vm.say_again();
        assert_eq!(said.take(), chosen);
    }

    #[test]
    fn the_changes_are_a_level_the_city_counts_and_leads_to() {
        let (vm, _, storage) = vm();
        assert_eq!(vm.changes_summary(), "None yet");
        vm.show_changes();
        assert_eq!(vm.level(), MapLevel::Changes);
        vm.show_city();
        assert_eq!(vm.level(), MapLevel::City);
        nudge_street(&storage, 1, 300);
        vm.reload();
        assert_eq!(vm.changes(), 1);
        assert_eq!(vm.changes_summary(), "One place");
    }

    #[test]
    fn the_selected_streets_are_a_level_that_a_street_added_shows() {
        let (vm, mapper, _, _) = area_vm_said();
        mapper.say(COVERING);
        assert_eq!(vm.level(), MapLevel::City);
        vm.toggle_selected(Some("j-3"));
        assert_eq!(vm.level(), MapLevel::City, "a junction is refused, and nothing is shown");
        vm.toggle_selected(Some("s-1"));
        assert_eq!(vm.level(), MapLevel::Selection, "a street added shows the selection");
        vm.deselect(1);
        assert_eq!(vm.level(), MapLevel::Selection, "emptied, it stays where its lead and Undo are");
        vm.show_city();
        assert_eq!(vm.level(), MapLevel::City);
        vm.show_selected_streets();
        assert_eq!(vm.level(), MapLevel::Selection, "reached from the city's row");
        assert_eq!(vm.selection_summary(), "None yet");
        vm.toggle_selected(Some("s-1"));
        assert_eq!(vm.selection_summary(), "One street");
    }

    #[test]
    fn a_network_check_is_a_level_of_its_own_that_a_press_on_nothing_keeps() {
        let (vm, mapper, _, _) = area_vm_said();
        mapper.say(COVERING);
        vm.show_check("cycling");
        assert_eq!(vm.level(), MapLevel::Check("cycling".into()));
        let shown = vm.shown_check().expect("the check shown");
        assert_eq!(shown.id, "cycling");
        assert_eq!(shown.label, "Cycling links");
        mapper.say(MapEvent::Press { at: [-73.6, 45.5], hot: None, area: None, vertex: None });
        assert_eq!(vm.level(), MapLevel::Check("cycling".into()), "a press on nothing keeps the check");
        // a place it names is shown at its own level, and the city is a step back from there
        vm.pick(Some("s-1"));
        assert_eq!(vm.level(), MapLevel::Place("s-1".into()));
        vm.show_check("no-such-check");
        assert_eq!(vm.level(), MapLevel::Place("s-1".into()), "a check there is not changes nothing");
        vm.show_city();
        assert_eq!(vm.level(), MapLevel::City);
        assert_eq!(vm.shown_check(), None);
    }

    #[test]
    fn the_area_rules_are_a_level_of_the_details_that_an_area_pressed_or_drawn_shows() {
        let (vm, mapper, _, _, _) = car_free_bendville_said();
        mapper.say(COVERING);
        vm.areas().select(None);
        vm.show_city();
        assert_eq!(vm.level(), MapLevel::City);
        vm.show_areas();
        assert_eq!(vm.level(), MapLevel::Areas, "reached from the city's row");
        vm.show_city();
        assert_eq!(vm.level(), MapLevel::City);
        // an area pressed on the map is shown at the area rules' level, its form open
        mapper.say(MapEvent::Press { at: [-73.6, 45.5], hot: None, area: Some("r1".into()), vertex: None });
        assert_eq!(vm.areas().selected_id_now().as_deref(), Some("r1"));
        assert_eq!(vm.level(), MapLevel::Areas);
        // a press on nothing lets the area go and stays with the area rules
        mapper.say(MapEvent::Press { at: [-73.6, 45.5], hot: None, area: None, vertex: None });
        assert_eq!(vm.areas().selected_id_now(), None);
        assert_eq!(vm.level(), MapLevel::Areas);
        // a place pressed is shown in their stead; a press on nothing then goes back to the city
        let street = vm.street_rows().into_iter().next().expect("a street").hot;
        mapper.say(MapEvent::Press { at: [-73.6, 45.5], hot: Some(street.clone()), area: None, vertex: None });
        assert_eq!(vm.level(), MapLevel::Place(street.clone()));
        mapper.say(MapEvent::Press { at: [-73.6, 45.5], hot: None, area: None, vertex: None });
        assert_eq!(vm.level(), MapLevel::City);
        // the city lets a selected area go: its form is no longer shown
        vm.areas().select(Some("r1"));
        vm.show_city();
        assert_eq!(vm.areas().selected_id_now(), None);
        // an outline being drawn or named is always shown with the area rules, where Finish, Save and Cancel are
        vm.show_areas();
        vm.areas().start();
        vm.pick(Some(&street));
        assert_eq!(vm.level(), MapLevel::Areas, "even were a place picked meanwhile");
        assert!(!vm.can_leave_areas(), "the outline is finished or cancelled first");
        vm.areas().cancel();
        assert!(vm.can_leave_areas());
        vm.show_areas();
        assert_eq!(vm.level(), MapLevel::Areas);
    }

    #[test]
    fn pressing_a_place_opens_it_and_the_pointer_over_one_makes_it_hot() {
        let (vm, mapper, navigator, _) = area_vm();
        let press = |hot: Option<&str>| MapEvent::Press { at: [-73.6, 45.5], hot: hot.map(String::from), area: None, vertex: None };
        // a first press shows a place; a second on it opens it
        mapper.say(press(Some("s-1")));
        mapper.say(press(Some("s-1")));
        mapper.say(press(Some("j-3")));
        mapper.say(press(Some("j-3")));
        mapper.say(press(Some("nonsense")));
        mapper.say(press(None));
        assert_eq!(navigator.take(), vec!["street.html?street=1".to_string(), "intersection.html?junction=3".to_string()]);
        mapper.say(MapEvent::Hover { hot: Some("s-1".into()) });
        assert_eq!(vm.hot().as_deref(), Some("s-1"));
        mapper.say(MapEvent::Hover { hot: None });
        assert_eq!(vm.hot(), None);
    }

    #[test]
    fn a_shift_press_adds_the_street_to_the_selection_and_another_drops_it_and_the_map_is_told() {
        let (vm, mapper, navigator, said) = area_vm_said();
        mapper.say(MapEvent::Toggle { at: [-73.6, 45.5], hot: Some("s-1".into()), vertex: None });
        assert_eq!(vm.selection().streets(), vec![1]);
        assert_eq!(mapper.take().into_iter().filter(|c| matches!(c, MapCall::Selected(_))).collect::<Vec<_>>(), vec![MapCall::Selected(vec!["s-1".into()])]);
        assert!(said.take().iter().any(|s| s.contains("added to the selection. One street selected.")));
        mapper.say(MapEvent::Toggle { at: [-73.6, 45.5], hot: Some("s-1".into()), vertex: None });
        assert!(vm.selection().streets().is_empty());
        assert_eq!(mapper.take(), vec![MapCall::Selected(vec![])]);
        assert!(navigator.take().is_empty(), "a shift press opens nothing");
    }

    #[test]
    fn only_a_street_that_can_be_edited_is_selected_and_anything_else_says_why() {
        let (vm, mapper, _, said) = area_vm_said();
        mapper.say(COVERING);
        mapper.take();
        said.take();
        mapper.say(MapEvent::Toggle { at: [-73.6, 45.5], hot: Some("j-3".into()), vertex: None });
        mapper.say(MapEvent::Toggle { at: [-73.6, 45.5], hot: None, vertex: None });
        assert_eq!(said.take(), vec!["Only streets can be selected.".to_string()], "a junction is refused, nothing at all is not worth saying");
        // a street the open view does not hold is muted: it is no more selected than opened
        mapper.say(MapEvent::View { bounds: clipping(street_box(&vm)) });
        mapper.take();
        said.take();
        mapper.say(MapEvent::Toggle { at: [-73.6, 45.5], hot: Some("s-1".into()), vertex: None });
        assert!(vm.selection().streets().is_empty());
        assert_eq!(said.take(), vec!["Not all of this place is in view. Move the map so all of it shows, then try again.".to_string()]);
        assert!(mapper.take().is_empty());
    }

    #[test]
    fn a_shift_press_while_an_outline_is_drawn_is_still_a_corner_and_selects_nothing() {
        let (vm, mapper, ..) = area_vm();
        mapper.say(COVERING);
        mapper.take();
        assert!(vm.areas().start());
        mapper.say(MapEvent::Toggle { at: [-73.6, 45.5], hot: Some("s-1".into()), vertex: None });
        assert!(vm.selection().streets().is_empty());
        assert!(matches!(vm.areas().draw_now(), Draw::Drawing(corners) if corners.len() == 1), "the press went to the outline as its first corner");
    }

    // ---- changing the selected streets ----

    fn sample_vm() -> (Rc<MapVm>, Rc<RecordingAnnouncer>) {
        let (ports, said, _) = test_ports();
        (MapVm::on_sample(ports, crate::shared::testing::i18n_for(Locale::En)), said)
    }

    /// A street of the sample city that takes the Greenway; the freeway (23) takes no template.
    fn greenway_street(vm: &MapVm) -> u32 {
        let city = vm.store.open();
        (1..=22u32).find(|&s| corridor::plan(&city, 0, Op::Template(crate::street::model::Template::Greenway), &[s]).ready() == vec![s]).unwrap()
    }

    #[test]
    fn nothing_selected_has_nothing_to_review() {
        let (vm, said) = sample_vm();
        vm.review_corridor();
        assert_eq!(vm.corridor_stage(), Stage::Idle);
        assert!(said.take().is_empty());
    }

    #[test]
    fn a_review_says_which_selected_streets_can_take_the_change_and_changes_none() {
        let (vm, said) = sample_vm();
        let ok = greenway_street(&vm);
        let before = vm.store.open().street_editor(ok, 0).unwrap().snapshot();
        vm.toggle_selected(Some(&format!("s-{ok}")));
        vm.toggle_selected(Some("s-23"));
        said.take();
        vm.set_corridor_op("greenway");
        vm.review_corridor();
        assert_eq!(said.take(), vec!["Neighbourhood greenway: 1 street can be changed. 1 street cannot, and will be left as it is.".to_string()]);
        let rows = vm.corridor_rows();
        assert_eq!((rows[0].ready, rows[0].text.as_str()), (true, "Can be changed."));
        assert!(!rows[1].ready && rows[1].text.contains("freeway"), "{:?}", rows[1]);
        assert_eq!(vm.corridor_ready(), 1);
        assert_eq!(vm.store.open().street_editor(ok, 0).unwrap().snapshot(), before, "a review writes nothing");
    }

    #[test]
    fn applying_changes_the_reviewed_streets_says_what_was_done_and_leaves_the_refused_alone() {
        let (vm, said) = sample_vm();
        let ok = greenway_street(&vm);
        let before = vm.store.open().street_editor(ok, 0).unwrap().snapshot();
        let free = vm.store.open().street_editor(23, 0).unwrap().snapshot();
        vm.toggle_selected(Some(&format!("s-{ok}")));
        vm.toggle_selected(Some("s-23"));
        vm.set_corridor_op("greenway");
        vm.apply_corridor();
        assert_eq!(vm.corridor_stage(), Stage::Idle, "nothing is made that was not reviewed");
        vm.review_corridor();
        said.take();
        vm.apply_corridor();
        assert_eq!(said.take(), vec!["Neighbourhood greenway: 1 street changed. 1 was left as it was.".to_string()]);
        assert!(matches!(vm.corridor_stage(), Stage::Done(r) if r.changed == vec![ok]));
        assert_ne!(vm.store.open().street_editor(ok, 0).unwrap().snapshot(), before);
        assert_eq!(vm.store.open().street_editor(23, 0).unwrap().snapshot(), free);
        assert_eq!(vm.selection().streets(), vec![ok, 23], "the selection stays");
    }

    #[test]
    fn a_review_goes_when_the_selection_or_the_change_does() {
        let (vm, _) = sample_vm();
        let ok = greenway_street(&vm);
        vm.toggle_selected(Some(&format!("s-{ok}")));
        vm.review_corridor();
        assert!(matches!(vm.corridor_stage(), Stage::Reviewing(_)));
        vm.toggle_selected(Some("s-23"));
        assert_eq!(vm.corridor_stage(), Stage::Idle);
        vm.review_corridor();
        vm.set_corridor_op("pedestrian");
        assert_eq!(vm.corridor_stage(), Stage::Idle);
        vm.review_corridor();
        vm.clear_selection();
        assert_eq!(vm.corridor_stage(), Stage::Idle);
    }

    fn change_two_streets(vm: &MapVm) -> [u32; 2] {
        let city = vm.store.open();
        let ready: Vec<u32> = (1..=22u32)
            .filter(|&s| corridor::plan(&city, 0, Op::Template(crate::street::model::Template::Greenway), &[s]).ready() == vec![s])
            .take(2)
            .collect();
        for s in &ready {
            vm.toggle_selected(Some(&format!("s-{s}")));
        }
        vm.set_corridor_op("greenway");
        vm.review_corridor();
        vm.apply_corridor();
        [ready[0], ready[1]]
    }

    #[test]
    fn a_change_can_be_undone_from_the_map_even_after_the_selection_is_cleared() {
        let (vm, said) = sample_vm();
        assert_eq!(vm.corridor_undo_label(), None, "nothing to undo before a change");
        let [a, b] = change_two_streets(&vm);
        let (changed_a, changed_b) = (vm.store.open().street_editor(a, 0).unwrap().snapshot(), vm.store.open().street_editor(b, 0).unwrap().snapshot());
        assert_eq!(vm.corridor_undo_label().as_deref(), Some("Undo: Neighbourhood greenway on 2 streets"));
        vm.clear_selection();
        said.take();
        vm.undo_corridor();
        assert_eq!(said.take(), vec!["Undone: Neighbourhood greenway. 2 streets are as they were.".to_string()]);
        assert_eq!(vm.corridor_undo_label(), None, "it is undone once");
        assert_ne!(vm.store.open().street_editor(a, 0).unwrap().snapshot(), changed_a);
        assert_ne!(vm.store.open().street_editor(b, 0).unwrap().snapshot(), changed_b);
    }

    #[test]
    fn an_undo_is_refused_when_a_street_was_edited_since_and_nothing_is_restored() {
        let (vm, said) = sample_vm();
        let [a, b] = change_two_streets(&vm);
        let mut e = vm.store.open().street_editor(b, 0).unwrap();
        let u = e.view().segments[0].uid;
        assert!(e.set_width(u, e.view().segments[0].width_mm + 100));
        assert!(vm.store.write_street(b, e.snapshot()));
        let (now_a, now_b) = (vm.store.open().street_editor(a, 0).unwrap().snapshot(), vm.store.open().street_editor(b, 0).unwrap().snapshot());
        said.take();
        vm.undo_corridor();
        assert_eq!(said.take(), vec!["Nothing was undone: 1 street has been edited since the change.".to_string()]);
        assert_eq!(vm.store.open().street_editor(a, 0).unwrap().snapshot(), now_a);
        assert_eq!(vm.store.open().street_editor(b, 0).unwrap().snapshot(), now_b);
        assert_eq!(vm.corridor_undo_label(), None, "it can never succeed now, so the button goes");
    }

    #[test]
    fn a_new_change_replaces_the_one_that_can_be_undone() {
        let (vm, _) = sample_vm();
        change_two_streets(&vm);
        vm.cancel_corridor();
        vm.set_corridor_op("pedestrian");
        vm.review_corridor();
        vm.apply_corridor();
        let label = vm.corridor_undo_label().unwrap();
        assert!(label.starts_with("Undo: Make pedestrian"), "{label}");
    }

    #[test]
    fn the_hot_place_is_sent_to_the_map() {
        let (vm, mapper, ..) = area_vm();
        vm.set_hot(Some("s-1".into()));
        vm.sync_highlight();
        vm.set_hot(None);
        vm.sync_highlight();
        assert_eq!(mapper.take(), vec![MapCall::Highlight(Some("s-1".into())), MapCall::Highlight(None)]);
    }

    #[test]
    fn the_buttons_and_keys_move_the_map_through_the_port() {
        let (vm, mapper, ..) = area_vm();
        mapper.say(COVERING);
        mapper.take();
        vm.zoom_in();
        vm.zoom_out();
        assert!(vm.press_key("+") && vm.press_key("=") && vm.press_key("-") && vm.press_key("_"));
        assert!(vm.press_key("ArrowLeft") && vm.press_key("ArrowRight") && vm.press_key("ArrowUp") && vm.press_key("ArrowDown"));
        assert!(!vm.press_key("a"));
        assert!(vm.press_key("0"));
        let calls = mapper.take();
        let (zin, zout) = (1.4, 1.0 / 1.4);
        assert_eq!(
            calls[..10],
            [
                MapCall::Zoom(zin),
                MapCall::Zoom(zout),
                MapCall::Zoom(zin),
                MapCall::Zoom(zin),
                MapCall::Zoom(zout),
                MapCall::Zoom(zout),
                MapCall::Pan(-80.0, 0.0),
                MapCall::Pan(80.0, 0.0),
                MapCall::Pan(0.0, -80.0),
                MapCall::Pan(0.0, 80.0),
            ]
        );
        assert!(matches!(calls[10], MapCall::Fit { .. }), "{calls:?}");
    }

    #[test]
    fn the_places_are_fitted_in_what_floats_over_the_map_until_the_person_moves_it() {
        let (vm, mapper, ..) = area_vm();
        mapper.say(COVERING);
        mapper.take();
        vm.set_insets(Insets { left: 100.0, top: 50.0, right: 20.0, bottom: 10.0 });
        assert!(
            matches!(mapper.take()[..], [MapCall::Insets(_), MapCall::Fit { insets, .. }] if insets == [50.0, 20.0, 10.0, 100.0]),
            "top, right, bottom, left"
        );
        mapper.say(MapEvent::Moved);
        vm.set_insets(Insets { left: 200.0, ..Insets::default() });
        assert_eq!(mapper.take(), vec![MapCall::Insets([0.0, 0.0, 0.0, 200.0])], "the person's view is kept: only the insets are told");
        vm.fit_camera();
        assert!(matches!(mapper.take()[..], [MapCall::Fit { insets, .. }] if insets == [0.0, 0.0, 0.0, 200.0]));
        vm.set_insets(Insets::default());
        assert_eq!(mapper.take().len(), 2, "the insets, and fitting gave the view back to the page");
    }

    #[test]
    fn the_units_are_told_to_the_scale() {
        let (vm, mapper, ..) = area_vm();
        vm.set_units(Units::Feet);
        assert_eq!(mapper.take(), vec![MapCall::Imperial(true)]);
        vm.set_units(Units::Metres);
        assert_eq!(mapper.take(), vec![MapCall::Imperial(false)]);
    }

    #[test]
    fn the_key_says_what_the_colours_of_the_places_mean() {
        let (vm, ..) = vm();
        assert_eq!(
            vm.status_key(),
            vec![
                ("ok", "Works".to_string()),
                ("changed", "Changed".to_string()),
                ("bad", "Needs attention".to_string()),
                ("conflict", "Conflicts with an area rule".to_string())
            ]
        );
    }

    #[test]
    fn the_hero_camera_follows_the_window_and_the_view_box_follows_it() {
        let (vm, ..) = vm();
        let o = Owner::new();
        o.set();
        vm.resize(1000.0, 600.0);
        let fit = vm.camera();
        assert_eq!((fit.width, fit.height), (1000.0, 600.0));
        let before = vm.view_box();
        vm.resize(500.0, 600.0);
        assert_ne!(vm.view_box(), before);
    }

    /// Bendville's map, ready, with a car-free area declared round its street's midpoint.
    fn car_free_bendville() -> (Rc<MapVm>, Rc<FakeMapper>, Rc<RecordingNavigator>, Rc<MemoryStorage>) {
        let (vm, mapper, navigator, _, storage) = car_free_bendville_said();
        (vm, mapper, navigator, storage)
    }

    /// `car_free_bendville` with the announcer it was built over.
    fn car_free_bendville_said() -> (Rc<MapVm>, Rc<FakeMapper>, Rc<RecordingNavigator>, Rc<RecordingAnnouncer>, Rc<MemoryStorage>) {
        let (vm, mapper, navigator, said, storage) = area_vm_all();
        mapper.say(COVERING);
        mapper.take();
        let (_, mid) = bent_midpoint(&CityStore::current(storage.clone(), crate::project::context::area_of(&*storage)));
        let a = vm.areas();
        assert!(a.start());
        for p in square(mid, 0.0005) {
            assert!(a.add_at(p));
        }
        assert!(a.close());
        a.set_form_name("Car zone");
        assert!(a.save());
        said.take();
        (vm, mapper, navigator, said, storage)
    }

    #[test]
    fn a_street_inside_a_car_free_area_with_driving_lanes_is_found_tinted_and_summed_up() {
        let (vm, mapper, ..) = car_free_bendville();
        let found = vm.findings();
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].area.as_str(), found[0].uid, found[0].href.as_str()), ("r1", 1, "street.html?street=1"));
        assert_eq!(found[0].conflicts, vec![Conflict::Pieces { kind: "travel", pieces: 2 }]);
        assert_eq!(vm.say(&found[0].name), "Bend Street, through the city");
        assert_eq!(vm.street_detail(&found[0]), "It has 2 driving lanes.");
        let r = vm.areas().find_now("r1").unwrap();
        assert_eq!(vm.area_row_sub(&r), "Car-free · One street inside; one conflicts with the rule.");
        vm.sync_places();
        assert!(matches!(&mapper.take()[0], MapCall::Places { data, .. } if data.contains("\"conflict\":true")));
        assert!(vm.areas().set_rule("r1", Rule::SpeedLimit { kmh: 30 }));
        assert_eq!(vm.area_row_sub(&vm.areas().find_now("r1").unwrap()), "Speed limit of 30 km/h · One street inside; none conflicts with the rule.");
        assert_eq!(vm.street_detail(&vm.findings()[0]), "Speed not known: OpenStreetMap gives none and none is set.");
        vm.sync_places();
        assert!(matches!(&mapper.take()[0], MapCall::Places { data, .. } if data.contains("\"conflict\":false")), "a speed limit flags nothing");
    }

    #[test]
    fn a_street_that_keeps_to_the_rule_of_its_area_is_said_to_and_is_not_tinted() {
        let (vm, mapper, ..) = car_free_bendville();
        assert!(vm.areas().set_rule("r1", Rule::NoParkingOrLoading));
        let found = vm.findings();
        assert_eq!((found.len(), found[0].conflicts.is_empty()), (1, true));
        assert_eq!(vm.street_detail(&found[0]), "Keeps to the rule.");
        assert_eq!(vm.area_row_sub(&vm.areas().find_now("r1").unwrap()), "No parking or loading · One street inside; none conflicts with the rule.");
        vm.sync_places();
        assert!(matches!(&mapper.take()[0], MapCall::Places { data, .. } if data.contains("\"conflict\":false")));
    }

    #[test]
    fn an_area_s_small_print_is_said_in_french() {
        let (vm, ..) = car_free_bendville();
        vm.i18n().set(Locale::FrCa);
        let r = vm.areas().find_now("r1").unwrap();
        assert_eq!(vm.area_row_sub(&r), "Zone sans voitures · 1 rue à l’intérieur; une est en conflit avec la règle.");
        assert_eq!(vm.status_key()[3], ("conflict", "En conflit avec une règle de zone".to_string()));
    }

    #[test]
    fn a_press_while_drawing_places_a_corner_instead_of_opening_the_place_and_naming_ignores_presses() {
        let (vm, mapper, navigator, _) = area_vm();
        mapper.say(COVERING);
        assert!(vm.areas().start());
        let press = |at: [f64; 2], hot: Option<&str>, vertex: Option<usize>| MapEvent::Press { at, hot: hot.map(String::from), area: None, vertex };
        mapper.say(press([-73.600, 45.500], Some("s-1"), None));
        mapper.say(press([-73.599, 45.500], None, None));
        mapper.say(press([-73.599, 45.501], None, None));
        assert_eq!(vm.areas().draw_now().corners().len(), 3);
        mapper.say(press([-73.600, 45.500], Some("s-1"), Some(0)));
        assert!(matches!(vm.areas().draw_now(), Draw::Naming(_)));
        mapper.say(press([-73.6, 45.5], Some("s-1"), None));
        assert!(matches!(vm.areas().draw_now(), Draw::Naming(c) if c.len() == 3), "naming: a press adds nothing");
        assert!(navigator.take().is_empty(), "no place is opened while an area is drawn or named");
    }

    #[test]
    fn a_press_on_an_area_selects_it_a_press_on_nothing_lets_it_go_and_a_drag_moves_its_corner() {
        let (vm, mapper, navigator, _) = car_free_bendville();
        vm.areas().select(None);
        mapper.say(MapEvent::Press { at: [-73.6, 45.5], hot: None, area: Some("r1".into()), vertex: None });
        assert_eq!(vm.areas().selected_id_now().as_deref(), Some("r1"));
        let corner = vm.areas().find_now("r1").unwrap().ring[0];
        let to = [corner[0] - 0.0001, corner[1]];
        mapper.say(MapEvent::Vertex { area: "r1".into(), index: 0, at: to, done: false });
        mapper.say(MapEvent::Vertex { area: "r1".into(), index: 0, at: to, done: true });
        assert_eq!(vm.areas().find_now("r1").unwrap().ring[0], to);
        mapper.say(MapEvent::Press { at: [-73.6, 45.5], hot: None, area: None, vertex: None });
        assert_eq!(vm.areas().selected_id_now(), None);
        // a first press shows the place; a second on it opens it
        mapper.say(MapEvent::Press { at: [-73.6, 45.5], hot: Some("s-1".into()), area: Some("r1".into()), vertex: None });
        mapper.say(MapEvent::Press { at: [-73.6, 45.5], hot: Some("s-1".into()), area: Some("r1".into()), vertex: None });
        assert_eq!(navigator.take(), ["street.html?street=1"], "a place in an area opens the place");
    }

    #[test]
    fn a_corner_pressed_and_let_go_without_a_move_moves_nothing_and_the_next_press_opens_the_street() {
        let (vm, mapper, navigator, storage) = car_free_bendville();
        let corner = vm.areas().find_now("r1").unwrap().ring[0];
        let kept = storage.recall(crate::restriction::store::RESTRICTIONS_KEY);
        // What the map tells of a corner clicked: the drop alone (it swallows the click that follows).
        mapper.say(MapEvent::Vertex { area: "r1".into(), index: 0, at: corner, done: true });
        assert!(navigator.take().is_empty(), "a drop opens nothing");
        assert_eq!(vm.areas().selected_id_now().as_deref(), Some("r1"), "and the area stays selected");
        assert_eq!(storage.recall(crate::restriction::store::RESTRICTIONS_KEY), kept, "nothing moved");
        // a first press shows the place; a second on it opens it
        mapper.say(MapEvent::Press { at: corner, hot: Some("s-1".into()), area: Some("r1".into()), vertex: None });
        mapper.say(MapEvent::Press { at: corner, hot: Some("s-1".into()), area: Some("r1".into()), vertex: None });
        assert_eq!(navigator.take(), ["street.html?street=1"]);
    }

    #[test]
    fn a_press_while_drawing_right_after_a_corner_drop_is_a_corner_and_opens_nothing() {
        let (vm, mapper, navigator, _) = car_free_bendville();
        let corner = vm.areas().find_now("r1").unwrap().ring[0];
        let to = [corner[0] - 0.0001, corner[1]];
        mapper.say(MapEvent::Vertex { area: "r1".into(), index: 0, at: to, done: false });
        mapper.say(MapEvent::Vertex { area: "r1".into(), index: 0, at: to, done: true });
        assert!(vm.areas().start());
        mapper.say(MapEvent::Press { at: corner, hot: Some("s-1".into()), area: Some("r1".into()), vertex: None });
        assert_eq!(vm.areas().draw_now().corners(), &[corner], "a press while drawing is always a corner");
        assert!(navigator.take().is_empty());
    }

    #[test]
    fn the_areas_are_sent_only_to_a_ready_map_and_declaring_needs_one() {
        let (vm, mapper, ..) = area_vm();
        vm.sync_areas();
        assert!(mapper.take().is_empty() && !vm.can_declare(), "the map has not said it is there");
        mapper.say(COVERING);
        mapper.take();
        assert!(vm.can_declare());
        vm.sync_areas();
        assert!(matches!(mapper.take()[..], [MapCall::Restrictions { .. }, MapCall::Draft { .. }]));
    }

    #[test]
    fn declaring_needs_a_document_this_build_can_write() {
        let (vm, mapper, _, storage) = area_vm();
        storage.remember(crate::restriction::store::RESTRICTIONS_KEY, r#"{"version":2,"restrictions":{}}"#);
        vm.areas().reload();
        mapper.say(COVERING);
        assert!(!vm.can_declare());
        assert!(vm.areas_lead().starts_with("These area rules were saved by a newer version"));
    }

    #[test]
    fn an_area_away_from_the_loaded_streets_holds_none_and_a_roadless_city_finds_nothing() {
        let (vm, mapper, _, storage) = area_vm();
        mapper.say(COVERING);
        let (_, mid) = bent_midpoint(&CityStore::current(storage.clone(), crate::project::context::area_of(&*storage)));
        let far = RestrictionStore::new(storage.clone()).add("Far", Rule::CarFree, square([mid[0] + 0.05, mid[1]], 0.001)).unwrap();
        vm.areas().reload();
        assert!(vm.area_streets(&far.id).is_empty());
        assert_eq!(vm.area_row_sub(&far), "Car-free · No loaded street is inside.");
        assert_eq!(vm.areas_lead(), "One area rule. Select one to see the streets inside it.");
        let (roadless, ..) = roadless_map_vm();
        assert!(roadless.findings().is_empty());
        assert!(!roadless.can_declare());
        assert_eq!(roadless.areas_lead(), "An area is drawn on the map, and there is no map here.");
    }

    /// Bendville with its street's speed set to `kmh` and a 30 km/h area over it.
    fn slow_bendville(kmh: Option<u16>) -> (Rc<MapVm>, Rc<FakeMapper>) {
        let (vm, mapper, _, _, storage) = area_vm_over(|store| {
            let mut street = store.open().street_editor(1, 0).unwrap().snapshot();
            street.speed = crate::street::model::Speed::from_kmh(kmh);
            assert!(store.write_street(1, street));
        });
        mapper.say(COVERING);
        mapper.take();
        let (_, mid) = bent_midpoint(&CityStore::current(storage.clone(), crate::project::context::area_of(&*storage)));
        assert!(vm.areas().start());
        for p in square(mid, 0.0005) {
            assert!(vm.areas().add_at(p));
        }
        assert!(vm.areas().close());
        assert!(vm.areas().save());
        assert!(vm.areas().set_rule("r1", Rule::SpeedLimit { kmh: 30 }));
        mapper.take();
        (vm, mapper)
    }

    #[test]
    fn a_speed_limit_area_tints_the_streets_over_its_limit() {
        let (vm, mapper) = slow_bendville(Some(50));
        vm.sync_places();
        assert!(matches!(&mapper.take()[0], MapCall::Places { data, .. } if data.contains("\"conflict\":true")));
        assert_eq!(vm.findings()[0].conflicts, vec![Conflict::Speed { kmh: 50 }]);
        assert_eq!(vm.street_detail(&vm.findings()[0]), "Speed limit 50 km/h, over the area\u{2019}s 30 km/h.");

        let (vm, mapper) = slow_bendville(None);
        vm.sync_places();
        assert!(matches!(&mapper.take()[0], MapCall::Places { data, .. } if data.contains("\"conflict\":false")));
        assert_eq!(vm.street_detail(&vm.findings()[0]), "Speed not known: OpenStreetMap gives none and none is set.");
    }

    #[test]
    fn a_speed_limit_area_counts_its_breaking_streets_in_the_status_and_the_lead() {
        let (vm, _) = slow_bendville(Some(50));
        let owner = Owner::new();
        owner.set();
        assert_eq!(vm.status(), Status { text: "1 place. One street conflicts with an area rule.".to_string(), bad: true });
        assert_eq!(vm.area_row_sub(&vm.areas().find_now("r1").unwrap()), "Speed limit of 30 km/h · One street inside; one conflicts with the rule.");

        let (vm, _) = slow_bendville(None);
        assert_eq!(vm.status(), Status { text: "1 place. Every check passes.".to_string(), bad: false });
        assert_eq!(vm.checks_lead(), "Every check passes in the one place.");
    }

    #[test]
    fn the_streets_breaking_the_area_rules_are_found_once_for_a_city_view_and_each_counted_once() {
        let (vm, _, _, storage) = car_free_bendville();
        let (_, mid) = bent_midpoint(&CityStore::current(storage.clone(), crate::project::context::area_of(&*storage)));
        RestrictionStore::new(storage.clone()).add("Twin", Rule::CarFree, square(mid, 0.001)).unwrap();
        vm.areas().reload();
        assert_eq!(vm.findings().len(), 2, "the street is inside both areas");
        assert_eq!(vm.areas_summary(), "2 areas · one street breaks its rule", "a street is one street, however many areas hold it");
        vm.editors_read.set(0);
        vm.findings();
        vm.areas_summary();
        vm.status();
        vm.checks_lead();
        assert_eq!(vm.editors_read.get(), 0, "the city view and the areas are as they were: nothing is read again");
    }

    #[test]
    fn the_streets_of_one_area_are_found_without_checking_the_others() {
        let (vm, _, _, storage) = car_free_bendville();
        let (_, mid) = bent_midpoint(&CityStore::current(storage.clone(), crate::project::context::area_of(&*storage)));
        let far = RestrictionStore::new(storage.clone()).add("Far", Rule::CarFree, square([mid[0] + 0.05, mid[1]], 0.001)).unwrap();
        vm.areas().reload();
        vm.editors_read.set(0);
        assert!(vm.area_streets(&far.id).is_empty());
        assert_eq!(vm.editors_read.get(), 0, "the street inside the other area is not read");
        assert_eq!(vm.area_streets("r1").len(), 1);
        assert_eq!(vm.editors_read.get(), 1);
        assert!(vm.area_streets("r9").is_empty(), "no such area");
    }

    #[test]
    fn a_street_in_conflict_with_an_area_rule_is_not_a_city_where_every_check_passes() {
        let (vm, ..) = car_free_bendville();
        let owner = Owner::new();
        owner.set();
        let before = vm.status();
        assert!(!vm.findings().is_empty() && vm.findings().iter().any(|f| !f.conflicts.is_empty()));
        assert_eq!(before, Status { text: "1 place. One street conflicts with an area rule.".to_string(), bad: true });
        assert_eq!(vm.checks_lead(), "One street conflicts with an area rule. The Area rules row above lists it.");
        assert!(vm.failing_items().is_empty(), "the design checks are what that list is of");
        vm.i18n().set(Locale::FrCa);
        assert_eq!(vm.status().text, "1 lieu. Une rue est en conflit avec une règle de zone.");
        assert_eq!(vm.checks_lead(), "Une rue est en conflit avec une règle de zone. La ligne Règles de zone, plus haut, la liste.");
    }

    #[test]
    fn a_speed_limit_area_leaves_the_status_and_the_lead_as_they_were() {
        let (vm, ..) = car_free_bendville();
        let owner = Owner::new();
        owner.set();
        assert!(vm.areas().set_rule("r1", Rule::SpeedLimit { kmh: 30 }));
        assert_eq!(vm.status(), Status { text: "1 place. Every check passes.".to_string(), bad: false });
        assert_eq!(vm.checks_lead(), "Every check passes in the one place.");
    }

    #[test]
    fn the_map_sends_the_ticks_with_the_places() {
        let (vm, mapper, ..) = area_vm();
        mapper.say(COVERING);
        let (layers, data) = mapper.zone_ticks();
        assert_eq!(layers, style::zone_tick_layers());
        assert!(serde_json::from_str::<serde_json::Value>(&data).unwrap()["features"].as_array().unwrap().is_empty(), "no zones, no ticks");
        drop(vm);

        let (vm, mapper, ..) = area_vm_over(|store| {
            let city = store.open();
            let shape = city.street_shape(1).unwrap();
            let length = shape.windows(2).map(|w| ((w[1][0] - w[0][0]) as f64).hypot((w[1][1] - w[0][1]) as f64)).sum::<f64>().round() as i32;
            let street = crate::street::model::zoned(city.street_editor(1, 0).unwrap().snapshot(), &[0, length / 2], length);
            assert!(store.write_street(1, street));
        });
        mapper.say(COVERING);
        let (layers, data) = mapper.zone_ticks();
        assert_eq!(layers, style::zone_tick_layers());
        let fc: serde_json::Value = serde_json::from_str(&data).unwrap();
        assert_eq!(fc["features"].as_array().unwrap().len(), 1, "{data}");
        assert_eq!(fc["features"][0]["properties"]["street"], "s-1");
        drop(vm);
    }

    /// `area_vm` whose one street has a parking lane and a use on it, and a bulb stop.
    fn programme_vm() -> (Rc<MapVm>, Rc<FakeMapper>, Rc<RecordingNavigator>, Rc<RecordingAnnouncer>) {
        let (vm, mapper, navigator, said, _) = area_vm_over(|store| {
            let city = store.open();
            let mut street = city.street_editor(1, 0).unwrap().snapshot();
            let parking = crate::shared::catalogue::kind_index("parking").unwrap();
            street.segments.last_mut().unwrap().kind = parking;
            let shape = city.street_shape(1).unwrap();
            street.length_mm = Some(shape.windows(2).map(|w| ((w[1][0] - w[0][0]) as f64).hypot((w[1][1] - w[0][1]) as f64)).sum::<f64>().round() as i32);
            street.curb = vec![crate::street::model::Instance {
                side: crate::shared::catalogue::Side::Right,
                from_mm: 10_000,
                length_mm: 6_000,
                use_: crate::street::model::Use::Parking,
            }];
            street.stops = vec![crate::street::model::Stop {
                side: crate::shared::catalogue::Side::Right,
                from_mm: 30_000,
                length_mm: 12_000,
                kind: crate::street::model::StopKind::Bulb,
                shelter: false,
                name: Some("Rue Bend".into()),
            }];
            assert!(store.write_street(1, street));
        });
        (vm, mapper, navigator, said)
    }

    #[test]
    fn places_sync_sends_the_curbside_and_the_stops() {
        let (vm, mapper, ..) = programme_vm();
        mapper.say(COVERING);
        let view = vm.core.view_now();
        let projection = vm.projection().unwrap();
        let (layers, data) = mapper.curbside();
        assert_eq!(layers, style::curbside_layers());
        assert_eq!(data, overlay::curbside(&view, &projection));
        let fc: serde_json::Value = serde_json::from_str(&data).unwrap();
        assert_eq!(fc["features"].as_array().unwrap().len(), 1, "{data}");
        assert_eq!(fc["features"][0]["properties"]["use"], "parking");
        let (layers, data) = mapper.stops();
        assert_eq!((layers, data.as_str()), (style::stop_layers(), overlay::stops(&view, &projection).as_str()));
        let fc: serde_json::Value = serde_json::from_str(&data).unwrap();
        let parts: Vec<&str> = fc["features"].as_array().unwrap().iter().map(|f| f["properties"]["part"].as_str().unwrap()).collect();
        assert_eq!(parts, ["platform", "dot"], "{data}");
        assert_eq!(fc["features"][1]["properties"]["name"], "Rue Bend");
    }

    #[test]
    fn the_same_data_is_not_sent_twice() {
        let (vm, mapper, ..) = programme_vm();
        mapper.say(COVERING);
        assert_eq!((mapper.curbside_sent(), mapper.stops_sent()), (1, 1));
        vm.sync_places();
        vm.sync_places();
        assert_eq!((mapper.curbside_sent(), mapper.stops_sent()), (1, 1), "nothing changed");
    }

    #[test]
    fn a_changed_curbside_is_sent_again() {
        let (vm, mapper, ..) = programme_vm();
        mapper.say(COVERING);
        assert_eq!((mapper.curbside_sent(), mapper.stops_sent()), (1, 1));
        let before = mapper.curbside().1;
        let mut street = vm.store.open().street_editor(1, 0).unwrap().snapshot();
        street.curb.clear();
        assert!(vm.store.write_street(1, street));
        vm.reload();
        vm.sync_places();
        assert_eq!((mapper.curbside_sent(), mapper.stops_sent()), (2, 1), "only the curbside changed");
        let after = mapper.curbside().1;
        assert_ne!(after, before);
        assert!(serde_json::from_str::<serde_json::Value>(&after).unwrap()["features"].as_array().unwrap().is_empty());
    }

    #[test]
    fn a_press_on_a_muted_streets_use_says_not_editable() {
        let (vm, mapper, navigator, said) = programme_vm();
        mapper.say(COVERING);
        mapper.say(MapEvent::View { bounds: clipping(street_box(&vm)) });
        said.take();
        mapper.say(press("s-1"));
        assert!(navigator.take().is_empty());
        assert_eq!(said.take(), vec!["Not all of this place is in view. Move the map so all of it shows, then try again.".to_string()]);
    }

    #[test]
    fn a_press_on_a_use_opens_its_street() {
        let (_vm, mapper, navigator, _) = programme_vm();
        mapper.say(COVERING);
        // a first press shows the place; a second on it opens it
        mapper.say(press("s-1"));
        mapper.say(press("s-1"));
        assert_eq!(navigator.take(), vec!["street.html?street=1".to_string()]);
    }

    fn zoned_street_vm() -> Rc<MapVm> {
        let (vm, ..) = area_vm_over(|store| {
            let city = store.open();
            let shape = city.street_shape(1).unwrap();
            let length = shape.windows(2).map(|w| ((w[1][0] - w[0][0]) as f64).hypot((w[1][1] - w[0][1]) as f64)).sum::<f64>().round() as i32;
            let street = crate::street::model::zoned(city.street_editor(1, 0).unwrap().snapshot(), &[0, length / 2], length);
            assert!(store.write_street(1, street));
        });
        vm
    }

    /// Bend Street with a driving lane and parking, then, past its middle, a bike lane 2.5 m wide beside a wider
    /// driving lane.
    fn two_layouts_vm() -> (Rc<MapVm>, Rc<FakeMapper>) {
        let (vm, mapper, ..) = area_vm_over(two_layouts);
        (vm, mapper)
    }

    fn two_layouts(store: &CityStore) {
        let kind = |id| crate::shared::catalogue::kind_index(id).unwrap();
        let city = store.open();
        let mut street = city.street_editor(1, 0).unwrap().snapshot();
        street.segments[1].kind = kind("parking");
        let mut second = street.segments.clone();
        (second[0].kind, second[0].width_mm, second[1].kind, second[1].width_mm) = (kind("bike"), 2_500, kind("travel"), 3_500);
        let length = city.view(0).edges[0].length_mm;
        let mut street = crate::street::model::zoned(street, &[0, 60_000], length);
        street.zones[1].segments = Some(second);
        assert!(store.write_street(1, street));
    }

    #[test]
    fn places_sync_sends_the_pieces_once_until_they_change() {
        let (vm, mapper) = two_layouts_vm();
        mapper.say(COVERING);
        let (view, projection) = (vm.core.view_now(), vm.projection().unwrap());
        assert_eq!(mapper.pieces(), (style::piece_layers(vm.store.area().lat), overlay::pieces(&view, &projection, Design::After)));
        assert!(mapper.pieces().1.contains("\"bike\""));
        assert_eq!(mapper.pieces_sent(), 1);
        vm.sync_places();
        vm.set_units(Units::Feet);
        vm.i18n().set(Locale::FrCa);
        vm.sync_places();
        assert_eq!(mapper.pieces_sent(), 1, "nothing changed");
        let before = mapper.pieces().1;
        let mut street = vm.store.open().street_editor(1, 0).unwrap().snapshot();
        street.segments[0].kind = crate::shared::catalogue::kind_index("bus").unwrap();
        assert!(vm.store.write_street(1, street));
        vm.reload();
        vm.sync_places();
        assert_eq!(mapper.pieces_sent(), 2);
        assert_ne!(mapper.pieces().1, before);
        assert!(mapper.pieces().1.contains("\"bus\""));
    }

    /// Bend Street with a raised table 20 m from node `a`, 7 m long, a modal filter at 60 m, 2 m long, and a chicane of
    /// three build-outs from 90 m to 114 m.
    fn calmed(store: &CityStore) {
        use crate::street::model::CalmingKind;
        let mut editor = store.open().street_editor(1, 0).unwrap();
        editor.add_calming(CalmingKind::Table, 20_000, 7_000).unwrap();
        editor.add_calming(CalmingKind::ModalFilter, 60_000, 2_000).unwrap();
        editor.add_calming(CalmingKind::Chicane, 90_000, 24_000).unwrap();
        assert!(store.write_street(1, editor.snapshot()));
    }

    fn calmed_vm() -> (Rc<MapVm>, Rc<FakeMapper>) {
        let (vm, mapper, ..) = area_vm_over(calmed);
        (vm, mapper)
    }

    #[test]
    fn places_sync_sends_the_calming_once_until_it_changes() {
        let (vm, mapper) = calmed_vm();
        mapper.say(COVERING);
        let (view, projection) = (vm.core.view_now(), vm.projection().unwrap());
        assert_eq!(mapper.calming(), (style::calming_layers(), overlay::calming(&view, &projection, Design::After)));
        assert!(mapper.calming().1.contains("\"table\"") && mapper.calming().1.contains("\"modal_filter\""), "{}", mapper.calming().1);
        assert_eq!(mapper.calming_sent(), 1);
        vm.sync_places();
        vm.set_units(Units::Feet);
        vm.i18n().set(Locale::FrCa);
        vm.sync_places();
        assert_eq!(mapper.calming_sent(), 1, "nothing changed");
        let mut street = vm.store.open().street_editor(1, 0).unwrap().snapshot();
        street.calming.remove(1);
        assert!(vm.store.write_street(1, street));
        vm.reload();
        vm.sync_places();
        assert_eq!(mapper.calming_sent(), 2);
        assert!(!mapper.calming().1.contains("\"modal_filter\""));
        // a street with none sends none
        let (vm, mapper, ..) = area_vm_all();
        mapper.say(COVERING);
        assert_eq!(mapper.calming().1, overlay::calming(&vm.core.view_now(), &vm.projection().unwrap(), Design::After));
        assert!(!mapper.calming().1.contains("slab"));
    }

    #[test]
    fn before_the_change_the_calming_drawn_listed_and_named_is_the_streets_as_imported() {
        let (vm, mapper) = calmed_vm();
        mapper.say(COVERING);
        zoomed(&mapper, 18.0);
        vm.pick(Some("s-1"));
        let (view, projection) = (vm.core.view_now(), vm.projection().unwrap());
        let after = overlay::calming(&view, &projection, Design::After);
        assert!(after.contains("slab") && vm.street_label(1).contains("Traffic calming: ") && vm.picked_calming().len() == 3);
        vm.choose_design(Design::Before);
        assert_eq!(mapper.calming().1, overlay::calming(&view, &projection, Design::Before));
        assert!(!mapper.calming().1.contains("slab"), "none as imported: {}", mapper.calming().1);
        assert!(vm.picked_calming().is_empty());
        assert!(!vm.street_label(1).contains("Traffic calming"), "{}", vm.street_label(1));
        vm.choose_design(Design::After);
        assert_eq!(mapper.calming().1, after);
        assert_eq!(vm.picked_calming().len(), 3);
    }

    #[test]
    fn the_picked_street_lists_each_calming_element_where_it_lies() {
        let (vm, mapper) = calmed_vm();
        mapper.say(COVERING);
        assert_eq!(vm.picked_calming(), Vec::<String>::new(), "nothing picked");
        vm.pick(Some("s-1"));
        // a chicane drawn as three build-outs is one element, from its start to its end
        assert_eq!(vm.picked_calming(), ["Raised table from 20.0 m to 27.0 m", "Modal filter from 60.0 m to 62.0 m", "Chicane from 90.0 m to 114.0 m"]);
        vm.set_units(Units::Feet);
        assert_eq!(vm.picked_calming()[0], "Raised table from 65.6 ft to 88.6 ft", "in the units shown");
        // a street with none, and a junction, have none
        let (vm, ..) = area_vm_all();
        vm.pick(Some("s-1"));
        assert_eq!(vm.picked_calming(), Vec::<String>::new());
        let (vm, ..) = self::vm();
        let junction = vm.view().nodes.iter().find(|n| n.junction).unwrap().uid;
        vm.pick(Some(&format!("j-{junction}")));
        assert_eq!(vm.picked_calming(), Vec::<String>::new());
    }

    #[test]
    fn a_streets_label_names_its_calming_after_its_pieces() {
        let (vm, _) = calmed_vm();
        let label = vm.street_label(1);
        let pieces = "Pieces, left to right: Driving lane, Driving lane.";
        let calming = "Traffic calming: Raised table from 20.0 m to 27.0 m, Modal filter from 60.0 m to 62.0 m, Chicane from 90.0 m to 114.0 m.";
        assert!(label.contains(&format!("{pieces} {calming} ")), "{label}");
        let (vm, ..) = area_vm_all();
        assert!(!vm.street_label(1).contains("Traffic calming"), "nothing to name");
    }

    #[test]
    fn the_calming_is_listed_and_named_in_french() {
        let (vm, _) = calmed_vm();
        vm.i18n().set(Locale::FrCa);
        vm.pick(Some("s-1"));
        assert_eq!(vm.picked_calming()[0], "Plateau surélevé de 20,0\u{a0}m à 27,0\u{a0}m");
        assert_eq!(vm.word("map-place-calming"), "Apaisement de la circulation");
        let label = vm.street_label(1);
        assert!(label.contains("Apaisement de la circulation\u{a0}: Plateau surélevé de 20,0\u{a0}m à 27,0\u{a0}m, Filtre modal de 60,0\u{a0}m à 62,0\u{a0}m, Chicane de 90,0\u{a0}m à 114,0\u{a0}m."), "{label}");
    }

    #[test]
    fn the_picked_street_lists_each_piece_and_its_width_by_stretch() {
        let (vm, mapper) = two_layouts_vm();
        mapper.say(COVERING);
        assert_eq!(vm.picked_pieces(), Vec::new(), "nothing picked");
        vm.pick(Some("s-1"));
        let list = |heading: &str, items: [&str; 2]| PieceList { heading: Some(heading.into()), items: items.map(String::from).to_vec() };
        let length = Units::Metres.length(vm.view().edges[0].length_mm);
        assert_eq!(
            vm.picked_pieces(),
            [
                list("From 0.0 m to 60.0 m", ["Driving lane: 3.0 m", "Parking: 3.0 m"]),
                list(&format!("From 60.0 m to {length}"), ["Bike lane: 2.5 m", "Driving lane: 3.5 m"])
            ]
        );
        vm.set_units(Units::Feet);
        assert_eq!(vm.picked_pieces()[1].items, ["Bike lane: 8.2 ft", "Driving lane: 11.5 ft"], "in the units shown");
        // one stretch has no heading; a junction no pieces
        let (vm, ..) = area_vm_all();
        vm.pick(Some("s-1"));
        assert_eq!(vm.picked_pieces(), [PieceList { heading: None, items: vec!["Driving lane: 3.0 m".into(); 2] }]);
        let (vm, ..) = self::vm();
        let junction = vm.view().nodes.iter().find(|n| n.junction).unwrap().uid;
        vm.pick(Some(&format!("j-{junction}")));
        assert_eq!(vm.picked_pieces(), Vec::new());
    }

    #[test]
    fn a_streets_label_names_its_pieces_stretch_by_stretch() {
        let (vm, _) = two_layouts_vm();
        let label = vm.street_label(1);
        let pieces = " wide, 2 zones. Pieces, left to right: Driving lane, Parking; Bike lane, Driving lane. Changed. Opens the street cross-section.";
        assert!(label.ends_with(pieces), "{label}");
        let mut e = vm.store.open().view(0).edges.remove(0);
        e.stretches.iter_mut().for_each(|s| s.pieces.clear());
        assert!(!street_label(&e, vm.i18n(), Units::Metres, Design::After).contains("Pieces"), "nothing to name");
    }

    #[test]
    fn the_pieces_are_listed_and_named_in_french() {
        let (vm, _) = two_layouts_vm();
        vm.i18n().set(Locale::FrCa);
        vm.pick(Some("s-1"));
        let lists = vm.picked_pieces();
        assert_eq!(lists[0].heading.as_deref(), Some("De 0,0\u{a0}m à 60,0\u{a0}m"));
        assert_eq!(lists[1].items, ["Piste cyclable\u{a0}: 2,5\u{a0}m", "Voie de circulation\u{a0}: 3,5\u{a0}m"]);
        assert_eq!(vm.word("map-place-pieces"), "Éléments, de gauche à droite");
        let label = vm.street_label(1);
        assert!(label.contains("Éléments, de gauche à droite\u{a0}: Voie de circulation, Stationnement; Piste cyclable, Voie de circulation."), "{label}");
    }

    /// The map at zoom `zoom`.
    fn zoomed(mapper: &FakeMapper, zoom: f64) {
        mapper.say(MapEvent::Zoom { zoom });
    }

    #[test]
    fn the_design_is_after_and_offered_only_from_the_zoom_where_pieces_are_drawn() {
        let (vm, mapper) = two_layouts_vm();
        assert_eq!(vm.design(), Design::After);
        assert!(!vm.offers_design(), "the map has said no zoom yet");
        for (zoom, offered) in [(16.99, false), (17.0, true), (19.5, true), (12.0, false)] {
            zoomed(&mapper, zoom);
            assert_eq!(vm.offers_design(), offered, "zoom {zoom}");
        }
    }

    #[test]
    fn zooming_out_past_the_pieces_goes_back_to_after() {
        let (vm, mapper) = two_layouts_vm();
        mapper.say(COVERING);
        zoomed(&mapper, 18.0);
        vm.choose_design(Design::Before);
        zoomed(&mapper, 17.5);
        assert_eq!(vm.design(), Design::Before, "still where the switch is");
        zoomed(&mapper, 16.9);
        assert_eq!(vm.design(), Design::After);
        let (view, projection) = (vm.core.view_now(), vm.projection().unwrap());
        assert_eq!(mapper.pieces().1, overlay::pieces(&view, &projection, Design::After));
        zoomed(&mapper, 18.0);
        assert_eq!(vm.design(), Design::After, "not chosen again by zooming in");
    }

    #[test]
    fn the_selected_streets_their_announcements_and_the_review_name_the_pieces_of_the_design_shown() {
        let (vm, mapper, _, said, _) = area_vm_over(two_layouts);
        mapper.say(COVERING);
        zoomed(&mapper, 18.0);
        vm.choose_design(Design::Before);
        said.take();
        let before = vm.street_label(1);
        assert!(before.contains("Pieces before the change, left to right: "), "{before}");
        let heard = |what: &str| {
            let said = said.take();
            assert!(said.iter().any(|s| s.contains(what)), "{said:?}");
        };
        vm.toggle_selected(Some("s-1"));
        heard(&before);
        vm.review_corridor();
        let rows = vm.corridor_rows();
        assert!(!rows.is_empty() && rows.iter().all(|r| r.name == before), "{rows:?}");
        vm.deselect(1);
        heard(&before);
        vm.choose_design(Design::After);
        let now = vm.street_label(1);
        assert!(now.contains(" Pieces, left to right: Driving lane, Parking; Bike lane, Driving lane.") && !now.contains("before"), "{now}");
        vm.toggle_selected(Some("s-1"));
        heard(&now);
        vm.review_corridor();
        assert!(vm.corridor_rows().iter().all(|r| r.name == now));
        vm.deselect(1);
        heard(&now);
    }

    #[test]
    fn choosing_before_sends_the_imported_pieces_and_after_the_current_ones() {
        let (vm, mapper) = two_layouts_vm();
        mapper.say(COVERING);
        let (view, projection) = (vm.core.view_now(), vm.projection().unwrap());
        let after = overlay::pieces(&view, &projection, Design::After);
        let before = overlay::pieces(&view, &projection, Design::Before);
        assert_ne!(after, before);
        assert!(!before.contains("\"bike\""), "Bend Street had no bike lane as imported");
        assert_eq!((mapper.pieces().1, mapper.pieces_sent()), (after.clone(), 1));
        vm.choose_design(Design::Before);
        assert_eq!(vm.design(), Design::Before);
        assert_eq!((mapper.pieces().1, mapper.pieces_sent()), (before, 2));
        vm.choose_design(Design::Before);
        vm.sync_places();
        assert_eq!(mapper.pieces_sent(), 2, "nothing changed");
        vm.choose_design(Design::After);
        assert_eq!((mapper.pieces().1, mapper.pieces_sent()), (after, 3));
    }

    #[test]
    fn a_design_chosen_before_the_map_is_ready_is_the_one_it_is_first_sent() {
        let (vm, mapper) = two_layouts_vm();
        vm.choose_design(Design::Before);
        assert_eq!(mapper.pieces_sent(), 0);
        mapper.say(COVERING);
        let (view, projection) = (vm.core.view_now(), vm.projection().unwrap());
        assert_eq!((mapper.pieces().1, mapper.pieces_sent()), (overlay::pieces(&view, &projection, Design::Before), 1));
    }

    #[test]
    fn the_picked_streets_pieces_and_label_follow_the_design() {
        let (vm, mapper) = two_layouts_vm();
        mapper.say(COVERING);
        vm.pick(Some("s-1"));
        assert_eq!(vm.picked_pieces().len(), 2);
        assert_eq!(vm.pieces_heading(), "Pieces, left to right");
        vm.choose_design(Design::Before);
        assert_eq!(vm.picked_pieces(), [PieceList { heading: None, items: vec!["Driving lane: 3.0 m".into(); 2] }]);
        assert_eq!(vm.pieces_heading(), "Pieces before the change, left to right");
        let label = vm.street_label(1);
        assert!(
            label.ends_with(" wide, 2 zones. Pieces before the change, left to right: Driving lane, Driving lane. Changed. Opens the street cross-section."),
            "{label}"
        );
        vm.choose_design(Design::After);
        assert_eq!(vm.picked_pieces().len(), 2);
        assert!(vm.street_label(1).contains(" Pieces, left to right: Driving lane, Parking; Bike lane, Driving lane."));
    }

    #[test]
    fn the_design_is_named_in_french() {
        let (vm, _) = two_layouts_vm();
        vm.i18n().set(Locale::FrCa);
        let words: Vec<String> = [Design::Before.key(), Design::After.key(), "map-design"].iter().map(|k| vm.word(k)).collect();
        assert_eq!(words, ["Avant", "Après", "Aménagement des rues"]);
        vm.choose_design(Design::Before);
        assert_eq!(vm.pieces_heading(), "Éléments avant le changement, de gauche à droite");
        assert!(vm.street_label(1).contains("Éléments avant le changement, de gauche à droite\u{a0}: Voie de circulation, Voie de circulation."));
    }

    #[test]
    fn a_street_with_several_zones_says_how_many_in_its_label_and_row() {
        let vm = zoned_street_vm();
        let uid = vm.view().edges[0].uid;
        assert_eq!(vm.view().edges[0].zones, 2);
        let label = vm.street_label(uid);
        assert!(label.contains(", 2 zones.") && label.ends_with(" Opens the street cross-section."), "{label}");
        assert!(sub_of(&vm, &vm.street_rows()[0]).ends_with(" \u{b7} 2 zones"));
        vm.i18n().set(Locale::FrCa);
        let label = vm.street_label(uid);
        assert!(label.contains(" de large, en 2 zones."), "{label}");
        assert!(sub_of(&vm, &vm.street_rows()[0]).ends_with(" \u{b7} en 2 zones"));
    }

    #[test]
    fn a_street_with_one_zone_is_worded_as_before() {
        let (vm, ..) = area_vm_all();
        // The 0.26.0 wording, word for word, with the pieces since.
        assert_eq!(
            vm.street_label(vm.view().edges[0].uid),
            "Bend Street, through the city, 6.0 m wide. Pieces, left to right: Driving lane, Driving lane. Opens the street cross-section."
        );
        assert_eq!(sub_of(&vm, &vm.street_rows()[0]), "through the city \u{b7} 6.0 m");
        for (i, e) in vm.view().edges.iter().enumerate() {
            assert_eq!(e.zones, 1);
            let width = Units::Metres.length(e.row_mm);
            assert_eq!(
                vm.street_label(e.uid),
                format!(
                    "{}, {}, {width} wide. Pieces, left to right: Driving lane, Driving lane. Opens the street cross-section.",
                    shown(&vm, &e.called),
                    shown(&vm, &e.ends)
                )
            );
            assert_eq!(sub_of(&vm, &vm.street_rows()[i]), format!("{} \u{b7} {width}", shown(&vm, &e.ends)));
        }
    }

    /// `area_vm` whose one street has a parking lane, `uses` uses on it and `stops` bulb stops, in `zones`
    /// zones.
    fn counted_vm(uses: usize, stops: usize, zones: usize) -> Rc<MapVm> {
        let (vm, ..) = area_vm_over(|store| {
            let city = store.open();
            let mut street = city.street_editor(1, 0).unwrap().snapshot();
            let parking = crate::shared::catalogue::kind_index("parking").unwrap();
            street.segments.last_mut().unwrap().kind = parking;
            let shape = city.street_shape(1).unwrap();
            let length = shape.windows(2).map(|w| ((w[1][0] - w[0][0]) as f64).hypot((w[1][1] - w[0][1]) as f64)).sum::<f64>().round() as i32;
            street.length_mm = Some(length);
            street.curb = (0..uses as i32)
                .map(|i| crate::street::model::Instance {
                    side: crate::shared::catalogue::Side::Right,
                    from_mm: 10_000 + i * 8_000,
                    length_mm: 6_000,
                    use_: crate::street::model::Use::Parking,
                })
                .collect();
            street.stops = (0..stops as i32)
                .map(|i| crate::street::model::Stop {
                    side: crate::shared::catalogue::Side::Right,
                    from_mm: 30_000 + i * 15_000,
                    length_mm: 12_000,
                    kind: crate::street::model::StopKind::Bulb,
                    shelter: false,
                    name: None,
                })
                .collect();
            if zones > 1 {
                street = crate::street::model::zoned(street, &[0, length / 2], length);
            }
            assert!(store.write_street(1, street));
        });
        vm
    }

    #[test]
    fn a_street_with_uses_and_a_stop_says_so_in_its_row_and_label() {
        let vm = counted_vm(2, 1, 1);
        let e = &vm.view().edges[0];
        assert_eq!((e.curb_count, e.stop_count), (2, 1));
        let label = vm.street_label(e.uid);
        assert!(label.contains(" wide, 2 curbside uses, 1 stop.") && label.ends_with(" Opens the street cross-section."), "{label}");
        assert!(sub_of(&vm, &vm.street_rows()[0]).ends_with(" \u{b7} 2 curbside uses, 1 stop"));
        let (vm_uses, vm_stops) = (counted_vm(1, 0, 1), counted_vm(0, 3, 1));
        assert!(sub_of(&vm_uses, &vm_uses.street_rows()[0]).ends_with(" \u{b7} 1 curbside use"));
        assert!(sub_of(&vm_stops, &vm_stops.street_rows()[0]).ends_with(" \u{b7} 3 stops"));
    }

    #[test]
    fn the_same_in_french() {
        let vm = counted_vm(2, 1, 1);
        vm.i18n().set(Locale::FrCa);
        let uid = vm.view().edges[0].uid;
        let label = vm.street_label(uid);
        assert!(label.contains(" de large, 2 usages du bord de rue, 1 arrêt d\u{2019}autobus."), "{label}");
        assert!(sub_of(&vm, &vm.street_rows()[0]).ends_with(" \u{b7} 2 usages du bord de rue, 1 arrêt d\u{2019}autobus"));
    }

    #[test]
    fn a_street_without_any_says_what_it_said() {
        let (vm, ..) = area_vm_all();
        for (i, e) in vm.view().edges.iter().enumerate() {
            assert_eq!((e.curb_count, e.stop_count), (0, 0));
            let width = Units::Metres.length(e.row_mm);
            assert_eq!(
                vm.street_label(e.uid),
                format!(
                    "{}, {}, {width} wide. Pieces, left to right: Driving lane, Driving lane. Opens the street cross-section.",
                    shown(&vm, &e.called),
                    shown(&vm, &e.ends)
                )
            );
            assert_eq!(sub_of(&vm, &vm.street_rows()[i]), format!("{} \u{b7} {width}", shown(&vm, &e.ends)));
        }
    }

    #[test]
    fn zones_and_programme_compose() {
        let vm = counted_vm(1, 0, 2);
        let e = &vm.view().edges[0];
        assert_eq!((e.zones, e.curb_count), (2, 1));
        let label = vm.street_label(e.uid);
        assert!(label.contains(" wide, 2 zones, 1 curbside use."), "{label}");
        assert!(sub_of(&vm, &vm.street_rows()[0]).ends_with(" \u{b7} 2 zones \u{b7} 1 curbside use"));
        vm.i18n().set(Locale::FrCa);
        let label = vm.street_label(e.uid);
        assert!(label.contains(" de large, en 2 zones, 1 usage du bord de rue."), "{label}");
        assert!(sub_of(&vm, &vm.street_rows()[0]).ends_with(" \u{b7} en 2 zones \u{b7} 1 usage du bord de rue"));
    }

    // ---- the roads around the place ----

    /// Two roads around Bendville, as the place's loader gives them.
    fn context_lines() -> Vec<Vec<[f64; 2]>> {
        vec![vec![[-73.61, 45.49], [-73.605, 45.495]], vec![[-73.59, 45.51], [-73.585, 45.512], [-73.58, 45.515]]]
    }

    /// The context the map was sent with `lines`.
    fn context_call(lines: &[Vec<[f64; 2]>]) -> MapCall {
        MapCall::Context { layers: style::context_layers(), data: overlay::context(lines) }
    }

    fn is_context(call: &MapCall) -> bool {
        matches!(call, MapCall::Context { .. })
    }

    /// Every key the storage holds, with its value.
    fn stored(storage: &MemoryStorage) -> Vec<(String, Option<String>)> {
        let mut keys = storage.keys();
        keys.sort();
        keys.into_iter().map(|k| (k.clone(), storage.recall(&k))).collect()
    }

    #[test]
    fn the_places_are_sent_without_waiting_for_the_context_and_the_context_when_it_arrives() {
        let (vm, mapper, ..) = area_vm();
        mapper.say(COVERING);
        let calls = mapper.take();
        assert!(calls.iter().any(|c| matches!(c, MapCall::Places { .. })), "{calls:?}");
        assert!(!calls.iter().any(is_context), "no context yet: {calls:?}");
        let lines = context_lines();
        vm.show_context(lines.clone());
        assert_eq!(mapper.take(), vec![context_call(&lines)]);
    }

    #[test]
    fn context_that_arrives_before_the_map_is_ready_is_sent_just_after_the_places() {
        let (vm, mapper, ..) = area_vm();
        let lines = context_lines();
        vm.show_context(lines.clone());
        assert!(mapper.take().is_empty(), "no map to send it to");
        mapper.say(COVERING);
        let calls = mapper.take();
        let places = calls.iter().position(|c| matches!(c, MapCall::Places { .. })).unwrap_or_else(|| panic!("the places: {calls:?}"));
        let contexts: Vec<usize> = calls.iter().enumerate().filter(|(_, c)| is_context(c)).map(|(i, _)| i).collect();
        assert_eq!(contexts.len(), 1, "sent once: {calls:?}");
        assert!(contexts[0] > places, "after the places: {calls:?}");
        assert_eq!(calls[contexts[0]], context_call(&lines));
    }

    #[test]
    fn no_context_sends_nothing() {
        let (vm, mapper, ..) = area_vm();
        vm.show_context(vec![]);
        mapper.say(COVERING);
        let calls = mapper.take();
        assert!(!calls.iter().any(is_context), "{calls:?}");
        vm.show_context(vec![]);
        assert!(mapper.take().is_empty());
    }

    #[test]
    fn the_context_is_not_sent_again_with_the_places() {
        let (vm, mapper, ..) = area_vm();
        mapper.say(COVERING);
        vm.show_context(context_lines());
        assert_eq!(mapper.take().iter().filter(|c| is_context(c)).count(), 1);
        vm.sync_places();
        let calls = mapper.take();
        assert!(calls.iter().any(|c| matches!(c, MapCall::Places { .. })), "{calls:?}");
        assert!(!calls.iter().any(is_context), "the map keeps it: {calls:?}");
    }

    #[test]
    fn a_press_on_nothing_with_the_context_shown_goes_back_to_the_city_and_opens_nothing() {
        let (vm, mapper, navigator, _) = area_vm();
        mapper.say(COVERING);
        mapper.say(press("s-1"));
        assert_eq!(vm.level(), MapLevel::Place("s-1".into()));
        vm.show_context(context_lines());
        // on a context road: the map finds no place there
        mapper.say(MapEvent::Press { at: [-73.6075, 45.4925], hot: None, area: None, vertex: None });
        assert_eq!(vm.level(), MapLevel::City);
        assert!(navigator.take().is_empty());
    }

    #[test]
    fn the_context_changes_neither_the_city_its_checks_its_report_its_selection_nor_storage() {
        let (vm, mapper, _, storage) = area_vm();
        mapper.say(COVERING);
        mapper.say(MapEvent::View { bounds: around(street_box(&vm)) });
        vm.toggle_selected(Some("s-1"));
        mapper.take();
        let (view, count, lead, report, selection, kept) =
            (vm.view(), vm.network_count(), vm.network_lead(), vm.report_data(), vm.selection().streets_now(), stored(&storage));
        vm.show_context(context_lines());
        assert!(Rc::ptr_eq(&vm.view(), &view), "the same city view");
        assert_eq!((vm.network_count(), vm.network_lead()), (count, lead));
        assert_eq!(vm.report_data(), report);
        assert_eq!(vm.selection().streets_now(), selection);
        assert_eq!(selection, vec![1]);
        let calls = mapper.take();
        assert!(!calls.iter().any(|c| matches!(c, MapCall::Editable(_))), "{calls:?}");
        assert_eq!(stored(&storage), kept, "nothing kept");
    }
}

/// The map of a project shown read-only (`Storage::read_only`, a page opened with `project_id::VIEW`): the selected
/// streets cannot be changed and nothing reaches the city or the sync; choosing, searching and moving the map go on.
#[cfg(test)]
mod read_only_tests {
    use super::*;
    use crate::shared::i18n::Locale;
    use crate::shared::ports::{FakeMapper, MapEvent, MemoryStorage, RecordingAnnouncer, RecordingNavigator, Storage, test_ports};
    use crate::shared::scoped::ScopedStorage;

    fn stored(storage: &MemoryStorage) -> Vec<(String, Option<String>)> {
        let mut keys = storage.keys();
        keys.sort();
        keys.into_iter().map(|k| (k.clone(), storage.recall(&k))).collect()
    }

    struct Rig {
        vm: Rc<MapVm>,
        said: Rc<RecordingAnnouncer>,
        storage: Rc<MemoryStorage>,
        navigator: Rc<RecordingNavigator>,
        mapper: Rc<FakeMapper>,
    }

    /// The sample city of project `p1`, on a page that views the project read-only, in `locale`.
    fn rig_in(locale: Locale) -> Rig {
        let (ports, said, storage) = test_ports();
        let (navigator, mapper) = (Rc::new(RecordingNavigator::default()), Rc::new(FakeMapper::default()));
        let view: Rc<dyn Storage> = Rc::new(ScopedStorage::new(storage.clone(), "p1").only_to_read());
        let vm =
            MapVm::on_sample(Ports { storage: view, navigator: navigator.clone(), mapper: mapper.clone(), ..ports }, crate::shared::testing::i18n_for(locale));
        Rig { vm, said, storage, navigator, mapper }
    }

    const REFUSED: &str = "This design is open read-only: nothing can be changed.";

    /// A street of the sample city that takes the Greenway.
    fn greenway_street(vm: &MapVm) -> u32 {
        let city = vm.store.open();
        (1..=22u32).find(|&s| corridor::plan(&city, 0, Op::Template(crate::street::model::Template::Greenway), &[s]).ready() == vec![s]).unwrap()
    }

    #[test]
    fn the_map_says_it_is_read_only_and_one_opened_to_edit_is_not() {
        assert!(rig_in(Locale::En).vm.read_only());
        let (ports, ..) = test_ports();
        assert!(!MapVm::on_sample(ports, crate::shared::testing::i18n_for(Locale::En)).read_only());
    }

    #[test]
    fn a_read_only_map_sends_and_lists_the_same_pieces() {
        let r = rig_in(Locale::En);
        let (ports, ..) = test_ports();
        let editing = MapVm::on_sample(ports, crate::shared::testing::i18n_for(Locale::En));
        for vm in [&r.vm, &editing] {
            vm.pick(Some("s-1"));
        }
        assert!(!r.vm.picked_pieces().is_empty());
        assert_eq!(r.vm.picked_pieces(), editing.picked_pieces());
        assert_eq!(r.vm.street_label(1), editing.street_label(1));
    }

    #[test]
    fn a_read_only_map_switches_the_design_and_writes_nothing() {
        let r = rig_in(Locale::En);
        r.vm.attach();
        r.mapper.say(MapEvent::Ready);
        r.mapper.say(MapEvent::Zoom { zoom: 18.0 });
        let kept = stored(&r.storage);
        assert!(r.vm.offers_design());
        r.vm.pick(Some("s-1"));
        r.vm.choose_design(Design::Before);
        assert_eq!((r.vm.design(), r.vm.pieces_heading().as_str()), (Design::Before, "Pieces before the change, left to right"));
        assert!(!r.vm.picked_pieces().is_empty() && r.vm.street_label(1).contains("Pieces before the change"));
        r.vm.choose_design(Design::After);
        assert_eq!(r.vm.design(), Design::After);
        assert!(!r.said.take().iter().any(|s| s == REFUSED), "not refused");
        assert_eq!(stored(&r.storage), kept);
    }

    #[test]
    fn a_read_only_map_sends_and_lists_the_same_calming() {
        use crate::street::model::CalmingKind;
        // the street of the sample city that first takes a raised crossing 5 m from its anchored end
        let calm = |storage: Rc<dyn Storage>| {
            let store = CityStore::sample(storage);
            let city = store.open();
            let uid = city.view(0).edges.iter().map(|e| e.uid).find(|&uid| {
                let mut editor = city.street_editor(uid, 0).unwrap();
                editor.add_calming(CalmingKind::Crossing, 5_000, 7_000).is_ok() && store.write_street(uid, editor.snapshot())
            });
            uid.expect("a street that takes a raised crossing")
        };
        let r = rig_in(Locale::En);
        let uid = calm(Rc::new(ScopedStorage::new(r.storage.clone(), "p1")));
        r.vm.reload();
        let (ports, _, storage) = test_ports();
        assert_eq!(calm(storage), uid);
        let editing = MapVm::on_sample(ports, crate::shared::testing::i18n_for(Locale::En));
        for vm in [&r.vm, &editing] {
            vm.pick(Some(&format!("s-{uid}")));
        }
        assert!(r.vm.read_only() && !editing.read_only());
        assert_eq!(r.vm.picked_calming(), ["Raised crossing from 5.0 m to 12.0 m"]);
        assert_eq!(r.vm.picked_calming(), editing.picked_calming());
        assert_eq!(r.vm.street_label(uid), editing.street_label(uid));
        // drawn read-only too (the sample city lies nowhere on the earth, so its marks are not made)
        let drawn = |vm: &MapVm| vm.view().edges.iter().find(|e| e.uid == uid).unwrap().calming_mm.clone();
        assert!(!drawn(&r.vm).is_empty());
        assert_eq!(drawn(&r.vm), drawn(&editing));
    }

    #[test]
    fn the_selected_streets_can_be_chosen_but_not_reviewed_changed_or_changed_back() {
        let r = rig_in(Locale::En);
        let before = stored(&r.storage);
        let ok = greenway_street(&r.vm);
        let street = r.vm.store.open().street_editor(ok, 0).unwrap().snapshot();
        r.vm.toggle_selected(Some(&format!("s-{ok}")));
        assert_eq!(r.vm.selection().streets(), vec![ok], "choosing works");
        r.vm.set_corridor_op("greenway");
        r.said.take();
        r.vm.review_corridor();
        assert_eq!(r.said.take(), [REFUSED]);
        assert_eq!(r.vm.corridor_stage(), Stage::Idle, "no review to apply");
        r.vm.apply_corridor();
        assert_eq!(r.said.take(), [REFUSED]);
        r.vm.undo_corridor();
        assert_eq!(r.said.take(), [REFUSED]);
        assert_eq!(r.vm.corridor_undo_label(), None);
        assert_eq!(r.vm.store.open().street_editor(ok, 0).unwrap().snapshot(), street);
        assert_eq!(stored(&r.storage), before, "nothing written, nothing marked for the sync");
    }

    #[test]
    fn no_area_can_be_declared_and_every_place_opens_read_only() {
        let r = rig_in(Locale::En);
        r.vm.attach();
        r.mapper.say(MapEvent::Ready);
        assert!(!r.vm.can_declare(), "the map is ready, but nothing can be drawn");
        for row in r.vm.street_rows().iter().chain(&r.vm.junction_rows()) {
            assert!(row.href.ends_with("&project=p1&view=1"), "{}", row.href);
        }
        let hot = format!("s-{}", r.vm.view().edges[0].uid);
        r.mapper.say(MapEvent::Press { at: [0.0, 0.0], hot: Some(hot.clone()), area: None, vertex: None });
        r.mapper.say(MapEvent::Press { at: [0.0, 0.0], hot: Some(hot), area: None, vertex: None });
        assert_eq!(r.navigator.take(), vec![format!("street.html?street={}&project=p1&view=1", r.vm.view().edges[0].uid)]);
    }

    #[test]
    fn looking_still_works_and_writes_nothing() {
        let r = rig_in(Locale::En);
        let before = stored(&r.storage);
        r.vm.set_search("a");
        assert!(!r.vm.results().is_empty());
        r.vm.move_active(1);
        assert!(r.vm.press_key("ArrowLeft") && r.vm.press_key("+"));
        r.vm.show_areas();
        r.vm.show_city();
        assert_eq!(stored(&r.storage), before);
    }

    #[test]
    fn the_refusal_is_said_in_the_language_of_the_page() {
        let r = rig_in(Locale::FrCa);
        r.vm.toggle_selected(Some("s-1"));
        r.said.take();
        r.vm.review_corridor();
        assert_eq!(r.said.take(), ["Cet aménagement est ouvert en lecture seule\u{a0}: rien ne peut y être modifié."]);
    }
}
