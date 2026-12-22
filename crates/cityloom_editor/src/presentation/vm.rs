//! The presentation panel of the map: the project's presentation and the city it names places in. The view binds to
//! this and decides nothing. It works on the PROJECT's storage (`project::context::enter`).

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use leptos::prelude::*;

use crate::city::model::City;
use crate::presentation::model::{Presentation, Refused, Step, too_long_to_speak};
use crate::presentation::store::{PresentationStore, RECORD};
use crate::presentation::text::{gone_name, language_code, unread_name};
use crate::shared::i18n::{Args, I18n, Locale};
use crate::shared::ports::Ports;
use crate::shared::project_id::{link_for, wire_key};
use crate::shared::said::{self, Said};
use crate::shared::units::Units;
use crate::sync::hub;
use crate::sync::model::{Change, Id, Kind, Origin};

/// One step as the panel shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepRow {
    pub index: usize,
    /// What names the row's elements: the place's key, made distinct where a document holds it twice.
    pub id: String,
    /// The street's or junction's key in the city.
    pub key: String,
    pub place_name: Said,
    pub title: String,
    pub line: String,
    pub photos: Vec<String>,
    /// The city has no such place any longer: the step is left out of the presentation.
    pub gone: bool,
    /// The place has no scenario by the name chosen as After.
    pub lacks_scenario: bool,
}

/// What names each step's row: its place's key, made distinct where a document holds a place twice. A command names a
/// step by it, so it acts on that place whatever the order has become.
fn row_ids(steps: &[Step]) -> Vec<String> {
    steps
        .iter()
        .enumerate()
        .map(|(i, step)| match steps[..i].iter().filter(|s| s.place == step.place).count() {
            0 => step.place.clone(),
            nth => format!("{}-{nth}", step.place),
        })
        .collect()
}

/// Where the city the places are in comes from; none where its roads cannot be read.
type CitySource = Rc<dyn Fn() -> Option<City>>;

pub struct PanelVm {
    ports: Ports,
    i18n: Rc<I18n>,
    store: PresentationStore,
    source: CitySource,
    /// The city as last read: read again after `refresh`.
    city: RefCell<Option<Rc<Option<City>>>>,
    /// Changed whenever the presentation or the city may have: read by the getters so the view follows.
    version: ArcRwSignal<u32>,
    /// Whether the panel's level has been shown: nothing is drawn before, so the city is not read for a hidden panel.
    seen: ArcRwSignal<bool>,
}

impl PanelVm {
    /// The panel of the project whose storage `ports` has, over the city `city` gives.
    pub fn new(ports: Ports, i18n: Rc<I18n>, city: CitySource) -> Rc<PanelVm> {
        let vm = Rc::new(PanelVm {
            store: PresentationStore::new(ports.storage.clone()),
            ports,
            i18n,
            source: city,
            city: RefCell::new(None),
            version: ArcRwSignal::new(0),
            seen: ArcRwSignal::new(false),
        });
        // What a sync brings or takes (the presentation changed elsewhere, a place changed) shows at once.
        let me: Weak<PanelVm> = Rc::downgrade(&vm);
        hub::register(
            || {},
            move |changes| {
                if let Some(vm) = me.upgrade() {
                    vm.synced(changes);
                }
            },
        );
        vm
    }

    /// Shows what a sync changed, and says so where it replaced a change of this device's to the presentation.
    fn synced(&self, changes: &[Change]) {
        self.refresh();
        let key = self.ports.storage.project().map_or_else(|| RECORD.to_string(), |project| wire_key(&project, RECORD));
        let own = Id::new(Kind::Presentation, &key);
        if changes.iter().any(|c| c.id == own && c.origin == Origin::Replaced) {
            self.say("presentation-replaced", &Args::new());
        }
    }

    pub fn i18n(&self) -> Rc<I18n> {
        self.i18n.clone()
    }

    /// The message `key`, for a view: drawn again when the language is switched.
    pub fn word(&self, key: &str) -> String {
        self.i18n.tr(key, &Args::new())
    }

    /// A place's name in words, for a view.
    pub fn place_text(&self, place: &Said) -> String {
        said::say(&self.i18n, Units::default(), place)
    }

    /// What a step whose place has no scenario by the chosen name says of itself, for a view.
    pub fn lacks_text(&self) -> String {
        let name = self.after().unwrap_or_default();
        self.i18n.tr("presentation-step-lacks", &Args::new().str("name", name))
    }

    /// The message `key` about step number `index + 1`, at `place`, for a view.
    pub fn named(&self, key: &str, index: usize, place: &Said) -> String {
        let place = self.place_text(place);
        self.i18n.tr(key, &Args::new().num("n", index as i64 + 1).str("place", place))
    }

    /// Reads the presentation and the city again: another tab, the sync or another page changed them.
    pub fn refresh(&self) {
        self.city.borrow_mut().take();
        self.version.update(|v| *v = v.wrapping_add(1));
    }

    /// The panel's level is shown: what it holds is drawn, as it is now.
    pub fn shown(&self) {
        self.refresh();
        self.seen.set(true);
    }

    /// Whether the panel's level has been shown; tracked.
    pub fn seen(&self) -> bool {
        self.seen.get()
    }

    fn city(&self) -> Rc<Option<City>> {
        self.city.borrow_mut().get_or_insert_with(|| Rc::new((self.source)())).clone()
    }

    /// The presentation as kept; tracked.
    fn presentation(&self) -> Presentation {
        self.version.track();
        self.store.load()
    }

    // ---- what the panel shows ----

    pub fn title(&self) -> String {
        self.presentation().title
    }

    pub fn presenter(&self) -> String {
        self.presentation().presenter
    }

    pub fn closing(&self) -> String {
        self.presentation().closing
    }

    /// The presentation's language, as `en` or `fr`; the page's where none is kept yet, as a new one takes it.
    pub fn language(&self) -> &'static str {
        self.version.track();
        language_code(if self.store.is_absent() { self.i18n.locale() } else { self.store.load().language })
    }

    /// The scenario every step shows as After; none for each place's design as it is now. In the city's spelling
    /// where the city has the name in another case, so it matches the choice listed for it.
    pub fn after(&self) -> Option<String> {
        let chosen = self.presentation().after?;
        let names = self.city().as_ref().as_ref().map(City::scenario_names).unwrap_or_default();
        Some(names.into_iter().find(|n| n.to_lowercase() == chosen.to_lowercase()).unwrap_or(chosen))
    }

    /// The scenario names that may be chosen as After: the city's, and the one chosen where no place has it.
    pub fn after_choices(&self) -> Vec<String> {
        let after = self.after();
        let mut names = self.city().as_ref().as_ref().map(City::scenario_names).unwrap_or_default();
        if let Some(chosen) = after
            && !names.contains(&chosen)
        {
            names.push(chosen);
        }
        names
    }

    /// The steps in order; tracked.
    pub fn steps(&self) -> Vec<StepRow> {
        let p = self.presentation();
        if p.steps.is_empty() {
            return Vec::new();
        }
        let city = self.city();
        let mut rows: Vec<StepRow> = Vec::with_capacity(p.steps.len());
        let ids = row_ids(&p.steps);
        for ((index, step), id) in p.steps.into_iter().enumerate().zip(ids) {
            let (place_name, gone, lacks_scenario) = match city.as_ref() {
                None => (unread_name(), false, false),
                Some(city) => match city.place_name(&step.place) {
                    None => (gone_name(), true, false),
                    Some(name) => (name, false, p.after.as_ref().is_some_and(|after| !city.has_scenario(&step.place, after))),
                },
            };
            rows.push(StepRow { index, id, key: step.place, place_name, title: step.title, line: step.line, photos: step.photos, gone, lacks_scenario });
        }
        rows
    }

    /// Whether the talk may run long; tracked.
    pub fn warns_length(&self) -> bool {
        too_long_to_speak(&self.presentation())
    }

    pub fn gone_count(&self) -> usize {
        self.steps().iter().filter(|s| s.gone).count()
    }

    pub fn lacking_count(&self) -> usize {
        self.steps().iter().filter(|s| s.lacks_scenario).count()
    }

    /// The notice for the places no longer in the city, while there are any; tracked.
    pub fn gone_notice(&self) -> Option<String> {
        let n = self.gone_count();
        (n > 0).then(|| self.i18n.tr("presentation-gone", &Args::new().num("n", n as i64)))
    }

    /// The notice for the places without the scenario chosen, while there are any; tracked.
    pub fn lacking_notice(&self) -> Option<String> {
        let n = self.lacking_count();
        let name = self.after()?;
        (n > 0).then(|| self.i18n.tr("presentation-lacking", &Args::new().num("n", n as i64).str("name", name)))
    }

    /// The warning past a talk's comfortable number of places; tracked.
    pub fn long_notice(&self) -> Option<String> {
        self.warns_length().then(|| self.i18n.tr("presentation-long", &Args::new().num("n", crate::presentation::model::WARN_STEPS as i64)))
    }

    /// Why the presentation cannot be changed at all, where a newer build wrote it; tracked.
    pub fn unusable_notice(&self) -> Option<String> {
        self.version.track();
        self.store.is_future().then(|| self.word("presentation-newer"))
    }

    /// That what is kept cannot be read, so the panel shows an empty presentation; tracked. A read-only page promises no
    /// new one, since every command there is refused.
    pub fn damaged_notice(&self) -> Option<String> {
        self.version.track();
        let key = if self.read_only() { "presentation-damaged-read-only" } else { "presentation-damaged" };
        self.store.is_damaged().then(|| self.word(key))
    }

    /// The city's row to the panel: how many places the presentation holds; tracked.
    pub fn summary(&self) -> String {
        let n = self.presentation().steps.len();
        self.i18n.tr("presentation-summary", &Args::new().num("n", n as i64))
    }

    pub fn read_only(&self) -> bool {
        self.ports.storage.read_only()
    }

    /// The address that presents this project, read-only where this page is. The panel links to it once the page is
    /// there (Part C).
    pub fn present_href(&self) -> String {
        link_for("present.html", &*self.ports.storage)
    }

    // ---- commands ----

    fn say(&self, key: &str, args: &Args) {
        self.ports.announcer.say(&self.i18n.tr_now(key, args));
    }

    fn name_now(&self, place: &Said) -> String {
        said::say_now(&self.i18n, Units::default(), place)
    }

    /// Says so, and is true, where the project is shown read-only: the command that asks changes nothing.
    fn refuse_read_only(&self) -> bool {
        let read_only = self.read_only();
        if read_only {
            self.say("read-only-refused", &Args::new());
        }
        read_only
    }

    fn refuse(&self, refused: Refused) {
        self.say(refused.said().key, &Args::new());
    }

    /// Makes `edit` and shows what is kept; says why where it is refused. True where it was taken.
    fn change(&self, edit: impl FnOnce(&mut Presentation) -> Result<(), Refused>) -> bool {
        if self.refuse_read_only() {
            return false;
        }
        match self.store.change_in(self.i18n.locale_now(), edit) {
            Ok(()) => {
                self.version.update(|v| *v = v.wrapping_add(1));
                true
            }
            Err(refused) => {
                self.refuse(refused);
                false
            }
        }
    }

    pub fn set_title(&self, title: &str) -> bool {
        self.change(|p| p.set_title(title))
    }

    pub fn set_presenter(&self, presenter: &str) -> bool {
        self.change(|p| p.set_presenter(presenter))
    }

    pub fn set_closing(&self, closing: &str) -> bool {
        self.change(|p| p.set_closing(closing))
    }

    /// The presentation's language, `en` or `fr`.
    pub fn set_language(&self, code: &str) -> bool {
        self.change(|p| {
            p.language = Locale::parse(code);
            Ok(())
        })
    }

    pub fn set_after(&self, after: Option<&str>) -> bool {
        self.change(|p| p.set_after(after))
    }

    /// `edit` on the step named `id` (a row's), at the place it has now; gives that place in the order. A step no
    /// longer there is left alone and the panel shows what is kept, naming no other step.
    fn change_step(&self, id: &str, edit: impl FnOnce(&mut Presentation, usize) -> Result<(), Refused>) -> Option<usize> {
        if self.refuse_read_only() {
            return None;
        }
        let (mut at, mut gone) = (None, false);
        let changed = self.store.change_in(self.i18n.locale_now(), |p| {
            let Some(i) = row_ids(&p.steps).iter().position(|row| row == id) else {
                gone = true;
                return Err(Refused::Unknown);
            };
            at = Some(i);
            edit(p, i)
        });
        match changed {
            Ok(()) => self.version.update(|v| *v = v.wrapping_add(1)),
            Err(_) if gone => self.refresh(),
            Err(refused) => self.refuse(refused),
        }
        changed.ok().and(at)
    }

    pub fn set_step_title(&self, id: &str, title: &str) -> bool {
        self.change_step(id, |p, i| p.set_step_title(i, title)).is_some()
    }

    pub fn set_step_line(&self, id: &str, line: &str) -> bool {
        self.change_step(id, |p, i| p.set_step_line(i, line)).is_some()
    }

    /// A step for the place picked on the map; a place with no key of its own cannot be kept.
    pub fn add_picked(&self, key: Option<&str>) -> bool {
        match key {
            Some(key) => self.add_place(key),
            None => {
                if !self.refuse_read_only() {
                    self.refuse(Refused::Unknown);
                }
                false
            }
        }
    }

    pub fn add_place(&self, key: &str) -> bool {
        if !self.change(|p| p.add_step(key)) {
            return false;
        }
        let steps = self.steps();
        if let Some(step) = steps.iter().find(|s| s.key == key) {
            let args = Args::new().str("place", self.name_now(&step.place_name)).num("n", step.index as i64 + 1).num("count", steps.len() as i64);
            self.say("presentation-added", &args);
        }
        true
    }

    /// The step named `id` one place earlier. True where it moved.
    pub fn move_up(&self, id: &str) -> bool {
        self.move_by(id, |i, _| i.checked_sub(1), "presentation-at-start")
    }

    /// The step named `id` one place later. True where it moved.
    pub fn move_down(&self, id: &str) -> bool {
        self.move_by(id, |i, len| Some(i + 1).filter(|to| *to < len), "presentation-at-end")
    }

    /// Moves the step where `to` says from its place and the number of steps; says `end` where it can go no further.
    fn move_by(&self, id: &str, to: impl FnOnce(usize, usize) -> Option<usize>, end: &str) -> bool {
        let mut moved_to = None;
        let done = self.change_step(id, |p, i| match to(i, p.steps.len()) {
            Some(to) => {
                moved_to = Some(to);
                p.move_step(i, to)
            }
            None => Ok(()),
        });
        let (Some(_), Some(to)) = (done, moved_to) else {
            if done.is_some() {
                self.say(end, &Args::new());
            }
            return false;
        };
        let steps = self.steps();
        if let Some(step) = steps.get(to) {
            let args = Args::new().str("place", self.name_now(&step.place_name)).num("n", to as i64 + 1).num("count", steps.len() as i64);
            self.say("presentation-moved", &args);
        }
        true
    }

    /// Removes the step named `id`. Where it was removed: the id of the row now in its place (else of the one before),
    /// or none where no step is left, which is where the focus belongs.
    pub fn remove(&self, id: &str) -> Option<Option<String>> {
        let name = self.steps().iter().find(|s| s.id == id).map(|s| self.name_now(&s.place_name));
        let i = self.change_step(id, |p, i| p.remove_step(i))?;
        let steps = self.steps();
        let args = Args::new().str("place", name.unwrap_or_default()).num("count", steps.len() as i64);
        self.say("presentation-removed", &args);
        Some(steps.get(i).or_else(|| steps.last()).map(|s| s.id.clone()))
    }
}
