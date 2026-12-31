//! The map's Transit layer: whether it is shown and for which period, a preference of the page kept for the next
//! visit, and the streets it draws from the transit facts (`MapTransit`).

use std::rc::Rc;

use leptos::prelude::*;
use serde_json::{Value, json};

use crate::map::vm::{Hot, MapVm, NetworkPlace, parse_hot, style};
use cityloom_map_plugin::network::{Place, PlaceKind};
use cityloom_transitmodel::map::{Band, Line, MapRoute, MapStreet, buses, line};
use cityloom_util_ports_model::keys::MAP_TRANSIT_KEY;
use cityloom_util_ports_model::ports::Storage;
use cityloom_util_text_model::i18n::{Args, Locale};
use cityloom_util_text_model::time::day_text;
use cityloom_util_text_model::units::Units;

/// How many periods there are (`cityloom_transitmodel::map`): a period is under this.
const PERIODS: u8 = 6;

/// The name of each period, in their order.
const PERIOD_KEYS: [&str; PERIODS as usize] = [
    "map-transit-weekday-am",
    "map-transit-weekday-midday",
    "map-transit-weekday-pm",
    "map-transit-weekday-evening",
    "map-transit-saturday",
    "map-transit-sunday",
];

/// The order the streets are listed in: the busiest first, and last those whose frequency is unknown.
pub(super) const LINES: [Line; 5] = [Line::Band(Band::From20), Line::Band(Band::From10), Line::Band(Band::From5), Line::Band(Band::Under5), Line::Unknown];

/// An entry of the layer's legend: a line's name and how the map draws it.
#[derive(Debug, Clone, PartialEq)]
pub struct TransitKey {
    /// The line's `band` in the map's data.
    pub band: &'static str,
    pub label: String,
    /// Its colour on the light theme and on the dark one.
    pub colour: (&'static str, &'static str),
    /// The colour of its border on each theme.
    pub casing: (&'static str, &'static str),
    /// Its width and its border's, on each side, in pixels.
    pub width: f64,
    pub border: f64,
    /// Its dash and gap in pixels; `None` for a solid line.
    pub dashes: Option<[f64; 2]>,
}

/// The streets of one line of the layer, as the text list gives them.
#[derive(Debug, Clone, PartialEq)]
pub struct TransitGroup {
    pub band: &'static str,
    pub label: String,
    pub places: Vec<NetworkPlace>,
    /// How many more there are than `places`, in words.
    pub more: Option<String>,
}

/// The bus routes of the street shown in the details.
#[derive(Debug, Clone, PartialEq)]
pub struct PickedTransit {
    /// The period the figures are of; `None` where no route has a timetable.
    pub period: Option<String>,
    /// All routes' buses per hour, or that no bus runs; `None` where no route has a timetable, or where none with
    /// one runs and another's frequency is unknown.
    pub total: Option<String>,
    pub routes: Vec<PickedRoute>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PickedRoute {
    pub reference: String,
    /// Its buses per hour, or why there is no figure.
    pub figure: String,
    /// Its agency and the day its feed was fetched, where known.
    pub source: Option<String>,
}

/// The name of a line in the legend and over its streets.
fn line_key(of: Line) -> &'static str {
    match of {
        Line::Band(Band::Under5) => "map-transit-under5",
        Line::Band(Band::From5) => "map-transit-from5",
        Line::Band(Band::From10) => "map-transit-from10",
        Line::Band(Band::From20) => "map-transit-from20",
        Line::Unknown => "map-transit-unknown",
    }
}

/// Buses per hour to one decimal, with the decimal mark of the language (`Units` writes a length in thousandths so).
fn per_hour(buses: f64, locale: Locale) -> String {
    Units::Metres.number_in((buses * 1000.0).round() as i32, locale)
}

/// What the person chose of the layer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Choice {
    on: bool,
    /// Under `PERIODS`.
    period: u8,
}

impl Choice {
    /// The choice as it was kept, `{"on": bool, "period": u8}`; none where `stored` is anything else.
    fn read(stored: &str) -> Option<Choice> {
        let kept: Value = serde_json::from_str(stored).ok()?;
        let on = kept.get("on")?.as_bool()?;
        let period = u8::try_from(kept.get("period")?.as_u64()?).ok().filter(|p| *p < PERIODS)?;
        Some(Choice { on, period })
    }
}

/// The layer's choice, read when the page is made. It holds for the visit even where the storage keeps nothing.
pub(super) struct Layer {
    storage: Rc<dyn Storage>,
    choice: ArcRwSignal<Choice>,
}

impl Layer {
    /// The choice kept from before; off, in the first period, where there is none that makes sense.
    pub(super) fn new(storage: Rc<dyn Storage>) -> Layer {
        let choice = storage.recall(MAP_TRANSIT_KEY).and_then(|stored| Choice::read(&stored)).unwrap_or_default();
        Layer { storage, choice: ArcRwSignal::new(choice) }
    }

    fn change(&self, f: impl FnOnce(&mut Choice)) {
        self.choice.update(f);
        let Choice { on, period } = self.choice.get_untracked();
        self.storage.remember(MAP_TRANSIT_KEY, &json!({ "on": on, "period": period }).to_string());
    }
}

impl MapVm {
    /// Whether the layer can be shown: there is a timetable. Watched; not so before the facts are made.
    pub fn transit_available(&self) -> bool {
        self.transit_made.track();
        self.transit.borrow().as_ref().is_some_and(|transit| transit.timetable())
    }

    /// Whether the layer is shown: it was chosen and can be. Watched.
    pub fn transit_on(&self) -> bool {
        self.layer.choice.get().on && self.transit_available()
    }

    /// Shows the layer, or not, now and on the next visit.
    pub fn set_transit_on(&self, on: bool) {
        self.layer.change(|choice| choice.on = on);
    }

    /// The period the layer shows, an index under 6. Watched.
    pub fn transit_period(&self) -> usize {
        usize::from(self.layer.choice.get().period)
    }

    /// Chooses the period, now and for the next visit; one out of range is ignored.
    pub fn set_transit_period(&self, period: usize) {
        if let Some(period) = u8::try_from(period).ok().filter(|p| *p < PERIODS) {
            self.layer.change(|choice| choice.period = period);
        }
    }

    /// The line of each street that has one, by uid; none while the layer is not shown. Watched.
    pub fn transit_lines(&self) -> Vec<(u32, Line)> {
        if !self.transit_on() {
            return Vec::new();
        }
        let period = self.transit_period();
        let view = self.view();
        let transit = self.transit.borrow();
        let Some(transit) = transit.as_ref() else { return Vec::new() };
        view.edges.iter().filter_map(|e| Some((e.uid, line(&transit.street(e.uid)?, period)?))).collect()
    }

    /// Whether anything is known to say of transit: a timetable, or that there is none. Watched.
    pub fn transit_known(&self) -> bool {
        self.transit_made.track();
        self.transit.borrow().as_ref().is_some_and(|transit| transit.timetable() || transit.notice().is_some())
    }

    /// The name of each period, in their order. Watched.
    pub fn transit_periods(&self) -> Vec<String> {
        PERIOD_KEYS.iter().map(|key| self.word(key)).collect()
    }

    /// The legend of the layer, from the fewest buses up, unknown last: drawn as `style` draws the lines. Watched.
    pub fn transit_legend(&self) -> Vec<TransitKey> {
        LINES[..4]
            .iter()
            .rev()
            .chain(&LINES[4..])
            .map(|&of| {
                let width = style::transit_width(of);
                TransitKey {
                    band: style::transit_band(of),
                    label: self.word(line_key(of)),
                    colour: (style::transit_colour(of, false), style::transit_colour(of, true)),
                    casing: (style::TRANSIT_CASING_LIGHT, style::TRANSIT_CASING_DARK),
                    width,
                    border: style::TRANSIT_BORDER_PX,
                    dashes: (of == Line::Unknown).then(|| style::TRANSIT_DASHES.map(|d| d * width)),
                }
            })
            .collect()
    }

    /// `transit_list` in words: each line's streets as links, the first `NETWORK_PLACES` of them. Watched.
    pub fn transit_groups(&self) -> Vec<TransitGroup> {
        let view = self.view();
        self.transit_list()
            .into_iter()
            .map(|(of, streets)| {
                let places: Vec<Place> = streets
                    .iter()
                    .filter_map(|&uid| view.edges.iter().find(|e| e.uid == uid))
                    .map(|e| Place { kind: PlaceKind::Street, uid: e.uid, name: e.name() })
                    .collect();
                let (places, more) = self.place_links(&places);
                TransitGroup { band: style::transit_band(of), label: self.word(line_key(of)), places, more }
            })
            .collect()
    }

    /// The bus routes of the street shown, with their figures in the chosen period, whether or not the layer is on;
    /// none for a junction, or where no route is known. Watched.
    pub fn picked_transit(&self) -> Option<PickedTransit> {
        self.transit_made.track();
        let Hot::Street(uid) = parse_hot(&self.picked()?)? else { return None };
        let street = self.transit.borrow().as_ref()?.street(uid)?;
        if street.routes.is_empty() {
            return None;
        }
        let (period, locale) = (self.transit_period(), self.i18n.locale());
        let timetabled = street.routes.iter().any(|r| r.buses_per_hour.is_some());
        Some(PickedTransit {
            period: timetabled.then(|| self.word(PERIOD_KEYS[period])),
            total: self.picked_total(&street, period, locale),
            routes: street.routes.iter().map(|r| self.picked_route(r, period, locale)).collect(),
        })
    }

    /// A timetable's buses per hour in words.
    fn buses_figure(&self, buses: f64, locale: Locale) -> String {
        if buses > 0.0 { self.i18n.tr("map-transit-per-hour", &Args::new().str("n", per_hour(buses, locale))) } else { self.word("map-transit-no-bus") }
    }

    /// `PickedTransit::total`, of the sum that sets the street's band.
    fn picked_total(&self, street: &MapStreet, period: usize, locale: Locale) -> Option<String> {
        let timetabled = street.routes.iter().filter(|r| r.buses_per_hour.is_some()).count();
        if timetabled == 0 {
            return None;
        }
        let sum = buses(street, period);
        (sum > 0.0 || timetabled == street.routes.len()).then(|| self.buses_figure(sum, locale))
    }

    fn picked_route(&self, route: &MapRoute, period: usize, locale: Locale) -> PickedRoute {
        let figure = match route.buses_per_hour.map(|figures| figures[period]) {
            None => self.word("map-transit-unknown"),
            Some(buses) => self.buses_figure(buses, locale),
        };
        let fetched = route.fetched.as_deref().and_then(|date| day_text(&self.i18n, date));
        let agency = (!route.agency.is_empty()).then(|| route.agency.clone());
        let source = match (agency, fetched) {
            (Some(agency), Some(date)) => Some(self.i18n.tr("map-transit-source", &Args::new().str("agency", agency).str("date", date))),
            (None, Some(date)) => Some(self.i18n.tr("map-transit-source-date", &Args::new().str("date", date))),
            (agency, None) => agency,
        };
        let reference = if route.reference.is_empty() { self.word("map-transit-no-number") } else { route.reference.clone() };
        PickedRoute { reference, figure, source }
    }

    /// The streets of `transit_lines` grouped by their line, the busiest band first and `Unknown` last. Watched.
    pub fn transit_list(&self) -> Vec<(Line, Vec<u32>)> {
        let lines = self.transit_lines();
        LINES
            .into_iter()
            .map(|of| (of, lines.iter().filter(|(_, l)| *l == of).map(|(uid, _)| *uid).collect::<Vec<_>>()))
            .filter(|(_, streets)| !streets.is_empty())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use leptos::prelude::*;

    use crate::map::vm::tests::area_vm;
    use crate::map::vm::{MapTransit, MapVm};
    use cityloom_transitmodel::map::{Band, Line, MapRoute, MapStreet};
    use cityloom_util_ports_model::keys::MAP_TRANSIT_KEY;
    use cityloom_util_ports_model::ports::{FakeMapper, MapEvent, MemoryStorage, Ports, Storage, test_ports};
    use cityloom_util_ports_model::scoped::ScopedStorage;
    use cityloom_util_text_model::i18n::Locale;

    /// The transit facts: whether there is a timetable, and the streets with routes.
    struct Facts {
        timetable: bool,
        streets: Vec<(u32, MapStreet)>,
    }

    impl MapTransit for Facts {
        fn notice(&self) -> Option<String> {
            None
        }

        fn routes(&self) -> std::rc::Rc<Vec<cityloom_transitmodel::routes::RouteRead>> {
            Default::default()
        }

        fn timetable(&self) -> bool {
            self.timetable
        }

        fn street(&self, uid: u32) -> Option<MapStreet> {
            self.streets.iter().find(|(u, _)| *u == uid).map(|(_, s)| s.clone())
        }
    }

    /// A street with one route, running `first` buses an hour in the first period and `second` in the second.
    fn timetabled(first: f64, second: f64) -> MapStreet {
        let route = MapRoute {
            id: "1".into(),
            reference: "1".into(),
            agency: "Agency".into(),
            fetched: Some("2026-12-01".into()),
            buses_per_hour: Some([first, second, 0.0, 0.0, 0.0, 0.0]),
        };
        MapStreet { routes: vec![route], openstreetmap: false }
    }

    /// A street with a route only OpenStreetMap knows.
    fn mapped() -> MapStreet {
        let route = MapRoute { id: "2".into(), reference: "2".into(), agency: "Agency".into(), fetched: None, buses_per_hour: None };
        MapStreet { routes: vec![route], openstreetmap: true }
    }

    fn over(storage: Rc<dyn Storage>) -> Rc<MapVm> {
        let ports = Ports { storage, ..test_ports().0 };
        MapVm::on_sample(ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En))
    }

    /// The uids of the sample city's streets, in the order the view holds them.
    fn uids(vm: &MapVm) -> Vec<u32> {
        vm.view().edges.iter().map(|e| e.uid).collect()
    }

    /// Hands the map facts whose first street runs 12 buses an hour, then 3.
    fn hand_facts(vm: &MapVm, timetable: bool) -> u32 {
        let first = uids(vm)[0];
        vm.set_transit(Rc::new(Facts { timetable, streets: vec![(first, timetabled(12.0, 3.0))] }));
        first
    }

    fn kept(storage: &MemoryStorage) -> Option<serde_json::Value> {
        storage.recall(MAP_TRANSIT_KEY).map(|s| serde_json::from_str(&s).unwrap())
    }

    #[test]
    fn the_layer_is_off_at_first_and_draws_nothing() {
        let storage = Rc::new(MemoryStorage::default());
        let vm = over(storage.clone());
        hand_facts(&vm, true);
        assert!(vm.transit_available());
        assert!(!vm.transit_on());
        assert_eq!(vm.transit_period(), 0);
        assert!(vm.transit_lines().is_empty() && vm.transit_list().is_empty());
        assert_eq!(kept(&storage), None, "nothing is kept before a choice");
    }

    #[test]
    fn a_layer_left_on_appears_when_the_facts_come() {
        let storage = Rc::new(MemoryStorage::default());
        storage.remember(MAP_TRANSIT_KEY, r#"{"on":true,"period":0}"#);
        let vm = over(storage);
        let owner = Owner::new();
        owner.set();
        let v = StoredValue::new_local(vm.clone());
        let available = Memo::new(move |_| v.with_value(|vm| vm.transit_available()));
        let on = Memo::new(move |_| v.with_value(|vm| vm.transit_on()));
        let lines = Memo::new(move |_| v.with_value(|vm| vm.transit_lines()));
        let list = Memo::new(move |_| v.with_value(|vm| vm.transit_list()));
        assert!(!available.get() && !on.get());
        assert!(lines.get().is_empty() && list.get().is_empty());

        let street = hand_facts(&vm, true);

        assert!(available.get() && on.get());
        assert_eq!(lines.get(), vec![(street, Line::Band(Band::From10))]);
        assert_eq!(list.get(), vec![(Line::Band(Band::From10), vec![street])]);
    }

    #[test]
    fn a_street_s_total_comes_with_late_facts() {
        let vm = over(Rc::new(MemoryStorage::default()));
        let street = uids(&vm)[0];
        vm.pick(Some(&format!("s-{street}")));
        let owner = Owner::new();
        owner.set();
        let v = StoredValue::new_local(vm.clone());
        let total = Memo::new(move |_| v.with_value(|vm| vm.picked_transit().and_then(|t| t.total)));
        assert_eq!(total.get(), None);
        hand_facts(&vm, true);
        assert_eq!(total.get().as_deref(), Some("12.0 buses per hour"));
    }

    #[test]
    fn what_is_drawn_follows_the_switch_and_the_period() {
        let vm = over(Rc::new(MemoryStorage::default()));
        let street = hand_facts(&vm, true);
        let owner = Owner::new();
        owner.set();
        let v = StoredValue::new_local(vm.clone());
        let lines = Memo::new(move |_| v.with_value(|vm| vm.transit_lines()));
        assert!(lines.get().is_empty());
        vm.set_transit_on(true);
        assert_eq!(lines.get(), vec![(street, Line::Band(Band::From10))]);
        vm.set_transit_period(1);
        assert_eq!(lines.get(), vec![(street, Line::Band(Band::Under5))]);
        vm.set_transit_period(2);
        assert!(lines.get().is_empty(), "no bus then");
        vm.set_transit_on(false);
        vm.set_transit_period(0);
        assert!(lines.get().is_empty());
    }

    #[test]
    fn with_no_timetable_the_layer_is_off_and_the_choice_is_left_alone() {
        let storage = Rc::new(MemoryStorage::default());
        let stored = r#"{"on":true,"period":4}"#;
        storage.remember(MAP_TRANSIT_KEY, stored);
        let vm = over(storage.clone());
        hand_facts(&vm, false);
        assert!(!vm.transit_available());
        assert!(!vm.transit_on());
        assert!(vm.transit_lines().is_empty() && vm.transit_list().is_empty());
        assert_eq!(storage.recall(MAP_TRANSIT_KEY).as_deref(), Some(stored));
    }

    #[test]
    fn a_stored_choice_that_makes_no_sense_is_off_in_the_first_period() {
        let garbage = [
            "",
            "nonsense",
            "true",
            "{}",
            r#"{"on":true}"#,
            r#"{"period":2}"#,
            r#"{"on":"yes","period":2}"#,
            r#"{"on":true,"period":-1}"#,
            r#"{"on":true,"period":1.5}"#,
            r#"{"on":true,"period":6}"#,
            r#"{"on":true,"period":9}"#,
            r#"{"on":true,"period":256}"#,
        ];
        for stored in garbage {
            let storage = Rc::new(MemoryStorage::default());
            storage.remember(MAP_TRANSIT_KEY, stored);
            let vm = over(storage.clone());
            hand_facts(&vm, true);
            assert!(!vm.transit_on(), "{stored}");
            assert_eq!(vm.transit_period(), 0, "{stored}");
            assert_eq!(storage.recall(MAP_TRANSIT_KEY).as_deref(), Some(stored), "reading writes nothing");
        }
    }

    #[test]
    fn a_period_out_of_range_is_ignored() {
        let storage = Rc::new(MemoryStorage::default());
        let vm = over(storage.clone());
        vm.set_transit_period(5);
        vm.set_transit_period(6);
        assert_eq!(vm.transit_period(), 5);
        assert_eq!(kept(&storage), Some(serde_json::json!({"on": false, "period": 5})));
    }

    #[test]
    fn the_choice_is_kept_for_the_next_visit() {
        let storage = Rc::new(MemoryStorage::default());
        let vm = over(storage.clone());
        vm.set_transit_on(true);
        vm.set_transit_period(3);
        assert_eq!(kept(&storage), Some(serde_json::json!({"on": true, "period": 3})));
        let next = over(storage);
        hand_facts(&next, true);
        assert!(next.transit_on());
        assert_eq!(next.transit_period(), 3);
    }

    #[test]
    fn a_read_only_project_still_switches_the_layer_and_its_period() {
        let storage = Rc::new(MemoryStorage::default());
        let vm = over(Rc::new(ScopedStorage::new(storage.clone(), "p1").only_to_read()));
        assert!(vm.read_only());
        hand_facts(&vm, true);
        vm.set_transit_on(true);
        vm.set_transit_period(1);
        assert!(vm.transit_on());
        assert_eq!(vm.transit_period(), 1);
        assert_eq!(kept(&storage), Some(serde_json::json!({"on": true, "period": 1})), "the person's, not the project's");
    }

    #[test]
    fn a_storage_that_keeps_nothing_still_switches_the_layer_for_this_visit() {
        let storage = Rc::new(MemoryStorage::default());
        storage.blocked(true);
        let vm = over(storage);
        hand_facts(&vm, true);
        vm.set_transit_on(true);
        assert!(vm.transit_on());
    }

    #[test]
    fn the_list_groups_the_streets_busiest_band_first_and_unknown_last() {
        let vm = over(Rc::new(MemoryStorage::default()));
        let u = uids(&vm);
        let streets = vec![
            (u[0], mapped()),
            (u[1], timetabled(4.0, 0.0)),
            (u[2], timetabled(25.0, 0.0)),
            (u[3], timetabled(5.0, 0.0)),
            (u[4], timetabled(10.0, 0.0)),
            (u[5], timetabled(30.0, 0.0)),
        ];
        vm.set_transit(Rc::new(Facts { timetable: true, streets }));
        vm.set_transit_on(true);
        assert_eq!(
            vm.transit_list(),
            vec![
                (Line::Band(Band::From20), vec![u[2], u[5]]),
                (Line::Band(Band::From10), vec![u[4]]),
                (Line::Band(Band::From5), vec![u[3]]),
                (Line::Band(Band::Under5), vec![u[1]]),
                (Line::Unknown, vec![u[0]]),
            ]
        );
    }

    /// Bendville's one street on a map that is there.
    fn on_a_map() -> (Rc<MapVm>, Rc<FakeMapper>) {
        let (vm, mapper, ..) = area_vm();
        mapper.say(MapEvent::Ready);
        (vm, mapper)
    }

    /// The `(hot, band)` of each line the map was last sent.
    fn lines_sent(mapper: &FakeMapper) -> Vec<(String, String)> {
        let data: serde_json::Value = serde_json::from_str(&mapper.transit().1).unwrap();
        let text = |v: &serde_json::Value| v.as_str().unwrap().to_string();
        data["features"].as_array().unwrap().iter().map(|f| (text(&f["properties"]["hot"]), text(&f["properties"]["band"]))).collect()
    }

    #[test]
    fn the_map_is_sent_an_empty_layer_when_transit_is_off() {
        let (vm, mapper) = on_a_map();
        assert_eq!(mapper.transit_sent(), 1, "with the places");
        assert!(mapper.transit().0.contains("transit-line-light"));
        assert!(lines_sent(&mapper).is_empty());
        hand_facts(&vm, true);
        vm.sync_places();
        assert!(lines_sent(&mapper).is_empty());
        assert_eq!(mapper.transit_sent(), 1, "not sent again unchanged");
    }

    #[test]
    fn the_map_is_sent_the_lines_again_when_the_facts_the_switch_or_the_period_change() {
        let (vm, mapper) = on_a_map();
        vm.set_transit_on(true);
        vm.sync_places();
        assert!(lines_sent(&mapper).is_empty(), "no facts yet");
        let hot = format!("s-{}", hand_facts(&vm, true));
        vm.sync_places();
        assert_eq!(lines_sent(&mapper), vec![(hot.clone(), "from10".to_string())]);
        vm.set_transit_period(1);
        vm.sync_places();
        assert_eq!(lines_sent(&mapper), vec![(hot, "under5".to_string())]);
        vm.set_transit_on(false);
        vm.sync_places();
        assert!(lines_sent(&mapper).is_empty());
    }
}
