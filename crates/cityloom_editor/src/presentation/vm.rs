//! The presentation panel of the map: the project's presentation and the city it names places in. The view binds to
//! this and decides nothing. It works on the PROJECT's storage (`project::context::enter`).

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::{Rc, Weak};
use std::sync::Arc;

use leptos::prelude::*;

use crate::city::model::City;
use crate::presentation::model::PHOTO_MIME;
use crate::presentation::model::{MAX_ALT_CHARS, MAX_PHOTOS_PER_STEP, Presentation, Refused, Step, too_long_to_speak};
use crate::presentation::offline::Readiness;
use crate::presentation::offline_vm::OfflineVm;
use crate::presentation::photos::photo_id;
use crate::presentation::store::{PresentationStore, RECORD};
use crate::presentation::text::{gone_name, language_code, unread_name};
use crate::shared::area::Area;
use crate::shared::i18n::{Args, I18n, Locale};
use crate::shared::ports::{Photo, PhotoError, Ports};
use crate::shared::project_id::photo_key;
use crate::shared::project_id::{FIRST, link_for, wire_key};
use crate::shared::said::{self, Said};
use crate::shared::units::Units;
use crate::sync::hub;
use crate::sync::model::{Change, Id, Kind, Loaded, Origin, SyncDoc, load, mark, removal_waits};

/// A picture chosen for a step, which waits for its description.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingPhoto {
    /// The row id of the step.
    pub step: String,
    bytes: Vec<u8>,
}

/// What a step says about the last photo asked of it, where something went wrong: a message key and its number, if any.
#[derive(Clone, Copy)]
struct PhotoTrouble {
    key: &'static str,
    n: usize,
}

const ALT_EMPTY: &str = "presentation-alt-empty";
const ALT_TOO_LONG: &str = "presentation-alt-too-long";

impl PhotoTrouble {
    /// Whether it is the typed description that is refused.
    fn of_alt(&self) -> bool {
        matches!(self.key, ALT_EMPTY | ALT_TOO_LONG)
    }

    fn new(key: &'static str) -> PhotoTrouble {
        PhotoTrouble { key, n: 0 }
    }

    /// Why the picture was not chosen or kept; none where the person only closed the chooser.
    fn of(error: PhotoError) -> Option<PhotoTrouble> {
        Some(PhotoTrouble::new(match error {
            PhotoError::Unavailable => "presentation-photo-unavailable",
            PhotoError::Full => "presentation-photo-no-room",
            PhotoError::NotAnImage => "presentation-photo-not-an-image",
            PhotoError::TooLarge => "presentation-photo-too-large",
            PhotoError::Cancelled => return None,
        }))
    }

    /// Why the presentation takes no photo.
    fn refused(refused: Refused) -> PhotoTrouble {
        match refused {
            Refused::TooMany => PhotoTrouble { key: "presentation-photo-step-full", n: MAX_PHOTOS_PER_STEP },
            other => PhotoTrouble::new(other.said().key),
        }
    }

    fn args(&self) -> Args {
        Args::new().num("n", self.n as i64)
    }
}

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

/// Whether any step names the photo `id`.
fn held(p: &Presentation, id: &str) -> bool {
    p.steps.iter().any(|step| step.photos.iter().any(|photo| photo == id))
}

/// Where the city the places are in comes from; none where its roads cannot be read.
type CitySource = Rc<dyn Fn() -> Option<City>>;

/// Whether the project is a copy of a shared design, asked when it matters.
pub type Copied = Rc<dyn Fn() -> bool>;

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
    /// The photos read from the store, by id; `None` for one that is not on this device.
    photos: RefCell<HashMap<String, Option<Arc<Photo>>>>,
    /// The ids of the photos asked of the store that it has not answered for.
    asked: RefCell<HashSet<String>>,
    pending: RefCell<Option<PendingPhoto>>,
    /// The step (its row id) something went wrong for, and what.
    trouble: RefCell<Option<(String, PhotoTrouble)>>,
    /// For the answers of the photo ports, which may come later.
    me: Weak<PanelVm>,
    offline: Rc<OfflineVm>,
    copied: Copied,
}

impl PanelVm {
    /// Whether the presentation can run offline, which the panel shows.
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

    /// The panel of the project whose storage `ports` has, over the city `city` gives.
    pub fn new(ports: Ports, i18n: Rc<I18n>, city: CitySource, area: Area, copied: Copied) -> Rc<PanelVm> {
        let vm = Rc::new_cyclic(|me| PanelVm {
            photos: RefCell::default(),
            asked: RefCell::default(),
            pending: RefCell::new(None),
            trouble: RefCell::new(None),
            me: me.clone(),
            offline: OfflineVm::new(ports.clone(), i18n.clone(), area),
            copied,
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

    /// What names the button that removes photo number `p + 1`, described by `alt`, of the step number `index + 1` at
    /// `place`, for a view.
    pub fn photo_named(&self, p: usize, index: usize, place: &Said, alt: &str) -> String {
        let place = self.place_text(place);
        let args = Args::new().num("p", p as i64 + 1).num("n", index as i64 + 1).str("place", place).str("alt", alt);
        self.i18n.tr("presentation-photo-remove-named", &args)
    }

    /// How many more characters a photo's description may take after `typed`, in words, for a view.
    pub fn alt_left(&self, typed: &str) -> String {
        let left = MAX_ALT_CHARS.saturating_sub(typed.chars().count());
        self.i18n.tr("presentation-alt-left", &Args::new().num("n", left as i64))
    }

    /// Reads the presentation and the city again: another tab, the sync or another page changed them.
    pub fn refresh(&self) {
        self.city.borrow_mut().take();
        // a photo that was not on this device may be by now, and a read still out may answer for before it came
        self.photos.borrow_mut().retain(|_, photo| photo.is_some());
        self.asked.borrow_mut().clear();
        self.redraw();
    }

    /// Draws the panel again from what is kept, which may name photos not read yet, or no longer hold the step a
    /// question or a message is about.
    fn redraw(&self) {
        self.forget_gone_steps();
        self.version.update(|v| *v = v.wrapping_add(1));
        if self.seen.get_untracked() {
            self.load_photos();
        }
    }

    /// Lets go of the question and the message of a step that is no longer there, so that neither comes back if its
    /// place is added again.
    fn forget_gone_steps(&self) {
        if self.pending.borrow().is_none() && self.trouble.borrow().is_none() {
            return;
        }
        let rows = row_ids(&self.store.load().steps);
        self.pending.borrow_mut().take_if(|p| !rows.contains(&p.step));
        self.trouble.borrow_mut().take_if(|(step, _)| !rows.contains(step));
    }

    /// The panel's level is shown: what it holds is drawn, as it is now.
    pub fn shown(&self) {
        self.refresh();
        self.seen.set(true);
        self.offline.check();
        self.sweep_photos();
        self.load_photos();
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

    /// The picture that waits for its description, if any; tracked.
    pub fn pending_alt(&self) -> Option<PendingPhoto> {
        self.version.track();
        self.pending.borrow().clone()
    }

    /// The photo `id` as far as it is read: none while it is being read, `Some(None)` where this device does not have
    /// it. The view makes what it shows from the bytes. Tracked.
    pub fn thumb(&self, id: &str) -> Option<Option<Arc<Photo>>> {
        self.version.track();
        self.photos.borrow().get(id).cloned()
    }

    /// What stands for a photo that is not on this device; tracked.
    pub fn missing_photo(&self) -> String {
        // A copy of a shared design has what its link carried and no more.
        self.word(if (self.copied)() { "presentation-photo-not-carried" } else { "presentation-photo-missing" })
    }

    /// What went wrong with the last photo asked of the step `step`; tracked.
    pub fn photo_notice(&self, step: &str) -> Option<String> {
        self.version.track();
        let trouble = self.trouble.borrow();
        trouble.as_ref().filter(|(at, t)| at == step && !t.of_alt()).map(|(_, t)| self.i18n.tr(t.key, &t.args()))
    }

    /// What is wrong with the description typed for the step `step`, for the field's own error; tracked.
    pub fn alt_error(&self, step: &str) -> Option<String> {
        self.version.track();
        let trouble = self.trouble.borrow();
        trouble.as_ref().filter(|(at, t)| at == step && t.of_alt()).map(|(_, t)| self.i18n.tr(t.key, &t.args()))
    }

    // ---- photos ----

    /// The key of the photo `id` of this project in the photo store.
    fn photo_key(&self, id: &str) -> String {
        photo_key(&self.ports.storage.project().unwrap_or_else(|| FIRST.to_string()), id)
    }

    /// Reads the photos the steps name that have not been read, nor asked for.
    fn load_photos(&self) {
        let wanted: Vec<String> = {
            let (read, mut asked) = (self.photos.borrow(), self.asked.borrow_mut());
            let named = self.store.load().steps.into_iter().flat_map(|step| step.photos);
            named.filter(|id| !read.contains_key(id) && asked.insert(id.clone())).collect()
        };
        if wanted.is_empty() {
            return;
        }
        let keys = wanted.iter().map(|id| self.photo_key(id)).collect();
        let me = self.me.clone();
        self.ports.photos.get_many(
            keys,
            Box::new(move |found| {
                let Some(vm) = me.upgrade() else { return };
                let mut found: HashMap<String, Photo> = found.into_iter().collect();
                for id in wanted {
                    let photo = found.remove(&vm.photo_key(&id)).map(Arc::new);
                    vm.asked.borrow_mut().remove(&id);
                    let mut read = vm.photos.borrow_mut();
                    match photo {
                        Some(photo) => drop(read.insert(id, Some(photo))),
                        // a read that was overtaken never hides a photo a later one found
                        None => drop(read.entry(id).or_insert(None)),
                    }
                }
                vm.redraw();
            }),
        );
    }

    /// Whether the presentation kept here says which photos are in use. Where none is kept, or it cannot be read, a
    /// photo may belong to one this device does not have, or has not received yet.
    fn says_which_photos_are_used(&self) -> bool {
        !self.read_only() && self.store.is_usable() && !self.store.is_absent()
    }

    /// Removes this project's photos that no step names, from this device only: nothing is marked for the sync, so
    /// another device keeps them. A deletion is sent only where the person removes a photo. One the server holds stays:
    /// its removal comes as a tombstone, and once swept it would not be pulled again; so does one whose removal waits to
    /// be sent, which a later presentation may still take back. Where the sync document cannot be
    /// read, which those are is not known, and nothing is swept.
    fn sweep_photos(&self) {
        if !self.says_which_photos_are_used() {
            return;
        }
        let prefix = self.photo_key("");
        let me = self.me.clone();
        self.ports.photos.keys(
            &prefix.clone(),
            Box::new(move |keys| {
                // asked again: the presentation is read as it is once the keys are known
                let Some(vm) = me.upgrade().filter(|vm| vm.says_which_photos_are_used()) else { return };
                let p = vm.store.load();
                let doc = match load(&*vm.ports.storage) {
                    Loaded::Current(doc) => doc,
                    Loaded::Absent => SyncDoc::new(),
                    Loaded::Future | Loaded::Damaged(_) => return,
                };
                for key in keys {
                    if key.strip_prefix(&prefix).is_some_and(|id| !held(&p, id) && !vm.sync_needs(&doc, id)) {
                        vm.ports.photos.remove(&key, Box::new(|_| {}));
                    }
                }
            }),
        );
    }

    /// Whether the sync still needs this project's photo `id`: the server holds it, or its removal waits to be sent.
    fn sync_needs(&self, doc: &SyncDoc, id: &str) -> bool {
        let wire = self.ports.storage.project().map_or_else(|| id.to_string(), |project| wire_key(&project, id));
        let id = Id::new(Kind::Photo, &wire);
        doc.removal_waits(&id) || doc.entry(&id).is_some_and(|e| e.rev > 0 && !e.deleted)
    }

    /// Takes the photos `ids`, which the person removed, out of the panel, and marks them deleted for the sync. Where
    /// the removal has a server to reach, the bytes stay until it has (`sync::model::removal_waits`, and the sync removes
    /// them); else they go now. One the store could not remove is swept later.
    fn drop_photos(&self, ids: &[String]) {
        for id in ids {
            self.photos.borrow_mut().remove(id);
            mark(&*self.ports.storage, Kind::Photo, id, true);
            if !removal_waits(&*self.ports.storage, Kind::Photo, id) {
                self.ports.photos.remove(&self.photo_key(id), Box::new(|_| {}));
            }
        }
    }

    /// Says what went wrong, and keeps it shown at the step `step`.
    fn trouble(&self, step: &str, trouble: PhotoTrouble) {
        self.say(trouble.key, &trouble.args());
        self.refuse_alt(step, trouble);
    }

    /// Keeps `trouble` without saying it: a description's is read out by the field that shows it.
    fn refuse_alt(&self, step: &str, trouble: PhotoTrouble) {
        *self.trouble.borrow_mut() = Some((step.to_string(), trouble));
        self.redraw();
    }

    /// Whether the step `step` can take one more photo, as the presentation is kept now. Where it cannot, says why; a
    /// step no longer there is a silent refresh.
    fn has_room(&self, step: &str) -> bool {
        let mut p = self.store.load();
        let Some(i) = row_ids(&p.steps).iter().position(|row| row == step) else {
            self.refresh();
            return false;
        };
        // tried on a copy, with an id no photo has
        match p.add_photo(i, "new") {
            Ok(()) => true,
            Err(refused) => {
                self.trouble(step, PhotoTrouble::refused(refused));
                false
            }
        }
    }

    // ---- commands ----

    /// Asks for a picture for the step `step`, which then waits for its description (`pending_alt`). Call it from the
    /// person's press: a browser opens its chooser only then. It may never answer (see `PhotoPicker`). Where the step
    /// can take one, a picture that already waits, of this step or another, is let go first: one question is asked at
    /// a time.
    pub fn add_photo(&self, step: &str) {
        if self.refuse_read_only() {
            return;
        }
        self.trouble.borrow_mut().take();
        self.redraw();
        // asked first: a step that can take no more must not cost another step its waiting picture
        if !self.has_room(step) {
            return;
        }
        if self.pending.borrow().is_some() {
            self.cancel_alt();
            self.say("presentation-alt-dropped", &Args::new());
        }
        let (me, step) = (self.me.clone(), step.to_string());
        self.ports.photo_picker.pick(Box::new(move |picked| {
            let Some(vm) = me.upgrade() else { return };
            match picked {
                Ok(bytes) => {
                    *vm.pending.borrow_mut() = Some(PendingPhoto { step, bytes });
                    vm.redraw();
                }
                Err(error) => {
                    if let Some(trouble) = PhotoTrouble::of(error) {
                        vm.trouble(&step, trouble);
                    }
                }
            }
        }));
    }

    /// Keeps the picture that waits, described by `alt`: in the store first, then in the step, so a step never names a
    /// photo that could not be kept. False where nothing is waiting or it is not taken; a description that is empty or
    /// too long leaves the question asked.
    pub fn confirm_alt(&self, alt: &str) -> bool {
        if self.refuse_read_only() {
            return false;
        }
        let Some(step) = self.pending.borrow().as_ref().map(|p| p.step.clone()) else { return false };
        let alt = alt.trim().to_string();
        if alt.is_empty() {
            self.refuse_alt(&step, PhotoTrouble::new(ALT_EMPTY));
            return false;
        }
        if alt.chars().count() > MAX_ALT_CHARS {
            self.refuse_alt(&step, PhotoTrouble { key: ALT_TOO_LONG, n: MAX_ALT_CHARS });
            return false;
        }
        let Some(pending) = self.pending.borrow_mut().take() else { return false };
        self.trouble.borrow_mut().take();
        self.redraw();
        if !self.has_room(&step) {
            return false;
        }
        let Some(id) = self.ports.storage.random_hex().and_then(|hex| photo_id(&hex)) else {
            self.trouble(&step, PhotoTrouble::new("presentation-photo-unavailable"));
            return false;
        };
        let photo = Photo { id: id.clone(), alt, mime: PHOTO_MIME.to_string(), bytes: pending.bytes };
        let (me, key, kept) = (self.me.clone(), self.photo_key(&id), Arc::new(photo.clone()));
        self.ports.photos.put(
            &key,
            photo,
            Box::new(move |put| {
                let Some(vm) = me.upgrade() else { return };
                match put {
                    Ok(()) => vm.photo_kept(&step, kept),
                    Err(error) => {
                        if let Some(trouble) = PhotoTrouble::of(error) {
                            vm.trouble(&step, trouble);
                        }
                    }
                }
            }),
        );
        true
    }

    /// The store has `photo`: the step takes it, or it goes again where the step no longer can.
    fn photo_kept(&self, step: &str, photo: Arc<Photo>) {
        let id = photo.id.clone();
        self.photos.borrow_mut().insert(id.clone(), Some(photo));
        match self.try_step(step, |p, i| p.add_photo(i, &id)) {
            Ok(i) => {
                mark(&*self.ports.storage, Kind::Photo, &id, false);
                self.say_of_step("presentation-photo-added", i);
            }
            Err(refused) => {
                self.photos.borrow_mut().remove(&id);
                self.ports.photos.remove(&self.photo_key(&id), Box::new(|_| {}));
                if let Some(refused) = refused {
                    self.trouble(step, PhotoTrouble::refused(refused));
                }
            }
        }
    }

    /// Says `key` of the step number `i + 1` and its place.
    fn say_of_step(&self, key: &str, i: usize) {
        if let Some(step) = self.steps().get(i) {
            let args = Args::new().str("place", self.name_now(&step.place_name)).num("n", i as i64 + 1);
            self.say(key, &args);
        }
    }

    /// Lets go of the picture that waits: nothing is kept.
    pub fn cancel_alt(&self) {
        self.pending.borrow_mut().take();
        self.trouble.borrow_mut().take();
        self.redraw();
    }

    /// Removes the photo `photo` from the step `step`. Where it was removed: the id of the photo now in its place (else
    /// of the one before), or none where the step has no photo left, which is where the focus belongs.
    pub fn remove_photo(&self, step: &str, photo: &str) -> Option<Option<String>> {
        let (mut at, mut left, mut used) = (0, Vec::new(), false);
        let i = self.change_step(step, |p, i| {
            at = p.steps.get(i).and_then(|s| s.photos.iter().position(|id| id == photo)).unwrap_or_default();
            p.remove_photo(i, photo)?;
            left = p.steps[i].photos.clone();
            used = held(p, photo);
            Ok(())
        })?;
        self.trouble.borrow_mut().take();
        if !used {
            self.drop_photos(&[photo.to_string()]);
        }
        self.say_of_step("presentation-photo-removed", i);
        Some(left.get(at).or_else(|| left.last()).cloned())
    }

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
        // before an edit that may add a removed place again, which would bring its question back
        self.forget_gone_steps();
        match self.store.change_in(self.i18n.locale_now(), edit) {
            Ok(()) => {
                self.redraw();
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
        match self.try_step(id, edit) {
            Ok(at) => Some(at),
            Err(refused) => {
                if let Some(refused) = refused {
                    self.refuse(refused);
                }
                None
            }
        }
    }

    /// `change_step` for a caller that says the refusal itself: `None` for a step no longer there, which is not said.
    fn try_step(&self, id: &str, edit: impl FnOnce(&mut Presentation, usize) -> Result<(), Refused>) -> Result<usize, Option<Refused>> {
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
            Ok(()) => {
                self.redraw();
                at.ok_or(None)
            }
            Err(_) if gone => {
                self.refresh();
                Err(None)
            }
            Err(refused) => Err(Some(refused)),
        }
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
        let mut dropped = Vec::new();
        let i = self.change_step(id, |p, i| {
            let photos = p.steps.get(i).map(|step| step.photos.clone()).unwrap_or_default();
            p.remove_step(i)?;
            dropped = photos.into_iter().filter(|photo| !held(p, photo)).collect();
            Ok(())
        })?;
        self.drop_photos(&dropped);
        let steps = self.steps();
        let args = Args::new().str("place", name.unwrap_or_default()).num("count", steps.len() as i64);
        self.say("presentation-removed", &args);
        Some(steps.get(i).or_else(|| steps.last()).map(|s| s.id.clone()))
    }
}
