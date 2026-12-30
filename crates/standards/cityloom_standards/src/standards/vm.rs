//! The Profiles section of the street page: the browser's standards profiles, to create, edit, choose, export, import
//! and remove. The view binds to this and decides nothing. It reads and writes `cityloom-standards` (no project's
//! storage, no sync) and tells the page, through `on_change`, when what is in force may have changed.

use std::rc::Rc;

use leptos::prelude::*;

#[cfg(any(test, feature = "testing"))]
use crate::standards::model::SPEED_RANGE_KMH;
use crate::standards::model::{Field, Group, MAX_NAME, Measure, Refusal, Standards, WidthRange};
use crate::standards::per_project::{self, Kept, OwnCopy, Read};
use crate::standards::shipped::{self, shipped};
use crate::standards::store::{MAX_PROFILES, Profile, StandardsStore};
use crate::standards::text::say_now;
use cityloom_util_ports_model::ports::Ports;
use cityloom_util_ports_model::ports::Storage;
use cityloom_util_text_model::catalogue::{KINDS, StreetClass, class_key, kind_index};
use cityloom_util_text_model::i18n::{Args, I18n, Locale};
use cityloom_util_text_model::said::{Arg, Said};
use cityloom_util_text_model::units::{Units, parse_area_mm2, parse_length_mm, parse_number};

/// A profile as the list shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub id: String,
    pub name: String,
    pub in_force: bool,
}

/// A profile that comes with CityLoom, as its list shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShippedRow {
    pub id: &'static str,
    /// Its name in the page's language.
    pub name: String,
    pub in_force: bool,
}

/// What the person typed in the form of a profile, as typed.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Form {
    pub name: String,
    /// Every one-value figure, in `Field::FORM` order: a length or an area in the page's units, a speed in kilometres an
    /// hour.
    pub lengths: Vec<String>,
    /// The speed limits offered, separated by commas, in kilometres an hour.
    pub speeds: String,
    /// The target speed of each class, in `StreetClass::ALL` order; blank for none.
    pub targets: Vec<String>,
}

/// A one-value figure's field of the form: a length, a speed or an area.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LengthField {
    pub field: Field,
    /// The group of the form it is shown in.
    pub group: Group,
    pub value: String,
    /// The built-in figure, for the hint.
    pub builtin: Said,
}

/// A class's target field of the form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TargetField {
    pub class: &'static str,
    /// The message naming the class.
    pub class_key: &'static str,
    pub value: String,
}

/// A kind of piece whose widths the profile sets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WidthRow {
    pub kind: &'static str,
    pub said: Said,
}

/// The form of the profile being edited, filled with what it holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormView {
    pub id: String,
    pub name: String,
    pub lengths: Vec<LengthField>,
    pub speeds: String,
    pub targets: Vec<TargetField>,
    pub widths: Vec<WidthRow>,
    /// What this profile makes looser than the built-in standards.
    pub warnings: Vec<Said>,
}

/// The menu's value for the project's copy of a profile kept elsewhere (the view's `#standards-in-force`).
pub const FOREIGN: &str = "foreign";

/// A one-value figure of `s` as its field shows it, in the page's units.
fn shown(s: &Standards, field: Field, units: Units, locale: Locale) -> String {
    let value = s.figure(field).unwrap_or(0);
    match field.measure() {
        Measure::Length | Measure::Pace => units.fixed_in(value as i32, 2, locale),
        Measure::Area => units.area_fixed_in(value, 2, locale),
        Measure::Speed | Measure::Seconds | Measure::Count | Measure::Angle => value.to_string(),
    }
}

/// What is typed in a one-value figure's field, in the figure's own unit.
fn parsed(field: Field, typed: &str, units: Units) -> Option<i64> {
    match field.measure() {
        Measure::Length => parse_length_mm(typed, units).map(i64::from),
        Measure::Speed | Measure::Seconds | Measure::Count | Measure::Angle => {
            parse_number(typed).filter(|n| n.fract() == 0.0 && *n >= 0.0 && *n <= f64::from(u16::MAX)).map(|n| n as i64)
        }
        Measure::Area => parse_area_mm2(typed, units),
        // `1,2 m/s` as `1,2`: the length walked in a second.
        Measure::Pace => parse_length_mm(typed.trim().trim_end_matches("/s"), units).map(i64::from),
    }
}

/// `value`, or the limit of the figure's range it is the rounded words of: a refusal says "1.6 ft/s" of 500 mm/s, and
/// 1.6 ft/s is 488 mm/s, so typing the limit it names would be refused again.
fn at_limit(field: Field, value: i64, units: Units) -> i64 {
    let Some((lo, hi)) = field.range().filter(|(lo, hi)| value < *lo || value > *hi) else { return value };
    let worded = |limit: i64| match field.measure() {
        Measure::Length | Measure::Pace => parse_length_mm(&units.fine_in(limit as i32, Locale::En), units).map(i64::from),
        Measure::Area => parse_area_mm2(units.area_in(limit, Locale::En).trim_end_matches(units.area_word()), units),
        Measure::Speed | Measure::Seconds | Measure::Count | Measure::Angle => None,
    };
    [lo, hi].into_iter().find(|limit| worded(*limit) == Some(value)).unwrap_or(value)
}

pub struct StandardsVm {
    /// The page's ports: their storage is scoped to the page's project, whose profile a choice sets (CLM-113), or the
    /// root storage where the page is in none (a choice is then the browser's).
    ports: Ports,
    /// The browser's whole storage: an edit of an own profile reaches every project's copy of it there.
    root: Rc<dyn Storage>,
    /// Whether a project id is the person's own (not a copy of a shared design, which stays as it was shared).
    owned: Rc<dyn Fn(&str) -> bool>,
    i18n: Rc<I18n>,
    store: StandardsStore,
    /// The units lengths are typed and shown in; read tracked by a view.
    units: Rc<dyn Fn() -> Units>,
    /// Called when what is in force, or what a profile in force holds, may have changed.
    on_change: Rc<dyn Fn()>,
    version: ArcRwSignal<u32>,
    editing: ArcRwSignal<Option<String>>,
    removing: ArcRwSignal<Option<String>>,
    /// The file of the profile just exported: its name and text.
    exported: ArcRwSignal<Option<(String, String)>>,
    error: ArcRwSignal<Option<Said>>,
    /// A copy opened the form: the view moves the focus into it once (`take_form_focus`).
    form_focus: std::cell::Cell<bool>,
}

impl StandardsVm {
    /// The section over `ports.storage` (the key is the browser's, whichever project the storage is scoped to).
    #[cfg(any(test, feature = "testing"))]
    pub fn new(ports: Ports, i18n: Rc<I18n>, units: Rc<dyn Fn() -> Units>, on_change: Rc<dyn Fn()>) -> Rc<StandardsVm> {
        let root = ports.storage.clone();
        StandardsVm::new_in(ports, root, Rc::new(|_: &str| true), i18n, units, on_change)
    }

    /// The section over `ports.storage`, scoped to the page's project (CLM-113), with the browser's `root` storage and
    /// what tells the person's own projects (`owned`) apart, for the copies an edit of an own profile reaches.
    pub fn new_in(
        ports: Ports,
        root: Rc<dyn Storage>,
        owned: Rc<dyn Fn(&str) -> bool>,
        i18n: Rc<I18n>,
        units: Rc<dyn Fn() -> Units>,
        on_change: Rc<dyn Fn()>,
    ) -> Rc<StandardsVm> {
        let store = StandardsStore::new(ports.storage.clone());
        Rc::new(StandardsVm {
            ports,
            root,
            owned,
            i18n,
            store,
            units,
            on_change,
            version: ArcRwSignal::new(0),
            editing: ArcRwSignal::new(None),
            removing: ArcRwSignal::new(None),
            exported: ArcRwSignal::new(None),
            error: ArcRwSignal::new(None),
            form_focus: std::cell::Cell::new(false),
        })
    }

    pub fn i18n(&self) -> Rc<I18n> {
        self.i18n.clone()
    }

    /// The units, tracked.
    pub fn units(&self) -> Units {
        (self.units)()
    }

    fn units_now(&self) -> Units {
        untrack(|| (self.units)())
    }

    pub fn word(&self, key: &str) -> String {
        self.i18n.tr(key, &Args::new())
    }

    pub fn named(&self, key: &str, name: &str) -> String {
        self.i18n.tr(key, &Args::new().str("name", name.to_string()))
    }

    fn say(&self, key: &str, name: &str) {
        self.ports.announcer.say(&self.named_now(key, name));
    }

    fn named_now(&self, key: &str, name: &str) -> String {
        self.i18n.tr_now(key, &Args::new().str("name", name.to_string()))
    }

    /// Records and announces why something was refused; false.
    fn refuse(&self, refusal: &Refusal) -> bool {
        let said = refusal.said();
        self.ports.announcer.say(&say_now(&self.i18n, self.units_now(), &said));
        self.error.set(Some(said));
        false
    }

    fn changed(&self) {
        self.version.update(|v| *v = v.wrapping_add(1));
        self.error.set(None);
        (self.on_change)();
    }

    // ---- what is shown ----

    /// The profiles, in creation order; tracked.
    pub fn rows(&self) -> Vec<Row> {
        self.version.track();
        let active = self.in_force_now();
        self.store.list().into_iter().map(|p| Row { in_force: active.as_deref() == Some(p.id.as_str()), id: p.id, name: p.name }).collect()
    }

    /// The profiles that come with CityLoom, in their order; tracked.
    pub fn shipped_rows(&self) -> Vec<ShippedRow> {
        self.version.track();
        let active = self.in_force_now();
        shipped::all().iter().map(|s| ShippedRow { id: s.id, name: self.word(s.name), in_force: active.as_deref() == Some(s.id) }).collect()
    }

    /// The id of the profile in force, if any; tracked.
    pub fn in_force(&self) -> Option<String> {
        self.version.track();
        self.in_force_now()
    }

    /// What the page's project keeps; None on a page in no project.
    fn project_read(&self) -> Option<Read> {
        self.ports.storage.project().map(|_| per_project::read(&*self.ports.storage))
    }

    /// The browser's own profile a project's copy was made from, here: the one whose source it names.
    fn source_profile(&self, copy: &OwnCopy) -> Option<String> {
        let source = copy.source.as_deref()?;
        self.store.list().into_iter().map(|p| p.id).find(|id| self.store.source_known(id).as_deref() == Some(source))
    }

    /// The id of the profile in force: the project's (none for the built-in figures, an unreadable document or a copy
    /// from elsewhere), else, for a project from before CLM-113 or a page in no project, the browser's choice.
    fn in_force_now(&self) -> Option<String> {
        match self.project_read() {
            None | Some(Read::Legacy) => self.store.active_id(),
            Some(Read::Unreadable | Read::Kept(Kept::Builtin)) => None,
            Some(Read::Kept(Kept::Shipped(id))) => Some(id),
            Some(Read::Kept(Kept::Own(copy))) => self.source_profile(&copy),
        }
    }

    /// The name of the standard in force, none for the built-in figures.
    fn in_force_name(&self) -> Option<Arg> {
        match self.project_read() {
            None | Some(Read::Legacy) => self.store.chosen().map(|c| c.name),
            Some(Read::Unreadable) => None,
            Some(Read::Kept(kept)) => kept.active().map(|a| a.name),
        }
    }

    /// The sentence saying which standard the checks use; tracked.
    pub fn in_force_text(&self) -> String {
        self.version.track();
        match self.in_force_name() {
            Some(name) => crate::standards::text::say(&self.i18n, self.units(), &Said::new("standards-active-profile").with("name", name)),
            None => self.word("standards-active-builtin"),
        }
    }

    /// Whether the page's project keeps no profile of its own yet (made before CLM-113: it follows the browser's
    /// choice until one is chosen); tracked.
    pub fn legacy(&self) -> bool {
        self.version.track();
        self.project_read() == Some(Read::Legacy)
    }

    /// The menu's value for what is in force: `FOREIGN` for the project's copy of a profile kept elsewhere, a profile's
    /// id, or empty for the built-in standards; tracked.
    pub fn menu_value(&self) -> String {
        if self.foreign().is_some() {
            return FOREIGN.to_string();
        }
        self.in_force().unwrap_or_default()
    }

    /// The name of the project's copy of an own profile this browser does not keep (made in another browser, or one
    /// removed here since), offered to add to the person's profiles; tracked.
    pub fn foreign(&self) -> Option<String> {
        self.version.track();
        self.foreign_copy().map(|c| c.name)
    }

    fn foreign_copy(&self) -> Option<OwnCopy> {
        match self.project_read() {
            Some(Read::Kept(Kept::Own(copy))) if self.source_profile(&copy).is_none() => Some(*copy),
            _ => None,
        }
    }

    /// Whether the page shows its project read-only: nothing is chosen for it.
    pub fn read_only(&self) -> bool {
        self.ports.storage.read_only()
    }

    /// The reason the last command was refused, in words; tracked.
    pub fn error(&self) -> Option<String> {
        self.error.get().map(|said| crate::standards::text::say(&self.i18n, self.units(), &said))
    }

    /// The profile being edited; tracked.
    #[cfg(any(test, feature = "testing"))]
    pub fn editing(&self) -> Option<String> {
        self.editing.get()
    }

    /// The profile a question asks about removing; tracked.
    pub fn removing(&self) -> Option<String> {
        self.removing.get()
    }

    /// The file just exported: the profile's name and the text of the file; tracked.
    pub fn exported(&self) -> Option<(String, String)> {
        self.exported.get()
    }

    /// The form of the profile being edited, filled with what it holds; tracked.
    pub fn form(&self) -> Option<FormView> {
        self.version.track();
        let id = self.editing.get()?;
        let profile = self.store.get(&id)?;
        Some(self.form_of(&profile))
    }

    fn form_of(&self, profile: &Profile) -> FormView {
        let (units, locale) = (self.units(), self.i18n.locale());
        let s = &profile.standards;
        let builtin = |field: Field| {
            let measure = field.measure();
            let key = match measure {
                Measure::Length | Measure::Area | Measure::Count => "standards-builtin-hint",
                Measure::Speed => "standards-builtin-hint-speed",
                Measure::Pace => "standards-builtin-hint-pace",
                Measure::Seconds => "standards-builtin-hint-seconds",
                Measure::Angle => "standards-builtin-hint-angle",
            };
            Said::new(key).with("value", measure.arg(field.builtin().unwrap_or(0)))
        };
        let shown = |field: Field| shown(s, field, units, locale);
        FormView {
            id: profile.id.clone(),
            name: profile.name.clone(),
            lengths: Group::ALL
                .iter()
                .flat_map(|&group| group.fields().iter().map(move |&field| (group, field)))
                .map(|(group, field)| LengthField { field, group, value: shown(field), builtin: builtin(field) })
                .collect(),
            speeds: s.speed_choices.iter().map(u16::to_string).collect::<Vec<_>>().join(", "),
            targets: StreetClass::ALL
                .iter()
                .map(|c| TargetField { class: c.id(), class_key: class_key(*c), value: s.target_kmh.get(c.id()).map(u16::to_string).unwrap_or_default() })
                .collect(),
            widths: s
                .kind_widths
                .iter()
                .filter_map(|(id, r)| {
                    let k = &KINDS[kind_index(id)?];
                    Some(WidthRow {
                        kind: k.id,
                        said: Said::new("standards-width-row")
                            .with("kind", Arg::Kind(k.id))
                            .with("min", Arg::Length(r.min_mm))
                            .with("max", Arg::Length(r.max_mm))
                            .with("builtin_min", Arg::Length(k.min_mm))
                            .with("builtin_max", Arg::Length(k.max_mm)),
                    })
                })
                .collect(),
            warnings: s.warnings(),
        }
    }

    // ---- commands ----

    /// Makes a profile named `name` with the built-in figures and opens it for editing. False, with the reason said, where refused.
    pub fn create(&self, name: &str) -> bool {
        match self.store.create(name) {
            Ok(id) => {
                let kept = self.store.get(&id).map(|p| p.name).unwrap_or_default();
                self.editing.set(Some(id));
                self.removing.set(None);
                self.changed();
                self.say("standards-said-created", &kept);
                true
            }
            Err(r) => self.refuse(&r),
        }
    }

    /// Chooses the profile in force (`None`: the built-in standards): the project's, kept with it (CLM-113), an own
    /// profile as a copy that names where it comes from; on a page in no project, the browser's.
    pub fn select(&self, id: Option<&str>) -> bool {
        let outcome = if self.ports.storage.project().is_some() { self.keep_for_project(id) } else { self.store.select(id).map(|()| None) };
        match outcome {
            Ok(added) => {
                self.changed();
                // One message: the page's live region keeps only the last one said.
                let in_force = self.said_in_force();
                let said = match added {
                    Some(name) => format!("{} {in_force}", self.named_now("standards-said-kept-foreign", &name)),
                    None => in_force,
                };
                self.ports.announcer.say(&said);
                true
            }
            Err(r) => self.refuse(&r),
        }
    }

    /// "The checks now use …", in words.
    fn said_in_force(&self) -> String {
        match untrack(|| self.in_force_name()) {
            Some(name) => say_now(&self.i18n, self.units_now(), &Said::new("standards-said-in-force").with("name", name)),
            None => self.word_now("standards-said-builtin"),
        }
    }

    /// Keeps the choice as the project's; the name of the copy kept elsewhere it added to the profiles first, if any.
    fn keep_for_project(&self, id: Option<&str>) -> Result<Option<String>, Refusal> {
        if self.read_only() {
            return Err(Refusal::ReadOnly);
        }
        if id.is_some_and(|id| shipped(id).is_none() && self.store.get(id).is_none()) {
            return Err(Refusal::Unknown);
        }
        // A copy kept elsewhere (another browser's, or of a profile removed here) is added to the person's profiles
        // before another choice replaces it, so its figures are never lost; where it cannot be, nothing is chosen.
        let added = match self.foreign_copy() {
            Some(copy) => match self.add_foreign(&copy)? {
                (id, true) => Some(self.store.get(&id).map_or(copy.name, |p| p.name)),
                (_, false) => None,
            },
            None => None,
        };
        let kept = match id {
            None => Kept::Builtin,
            Some(id) if shipped(id).is_some() => Kept::Shipped(id.to_string()),
            Some(id) => Kept::Own(Box::new(self.own_copy(id)?)),
        };
        self.keep_kept(&kept)?;
        Ok(added)
    }

    /// The project's copy of own profile `id`: its name, figures, source and uid (`StandardsStore::copy_uid`).
    fn own_copy(&self, id: &str) -> Result<OwnCopy, Refusal> {
        let p = self.store.get(id).ok_or(Refusal::Unknown)?;
        let uid = self.store.copy_uid(id).ok_or(Refusal::Storage)?;
        let source = self.store.source_of(id).ok_or(Refusal::Storage)?;
        Ok(OwnCopy { uid, name: p.name, standards: p.standards, source: Some(source) })
    }

    /// Keeps `kept` as the project's profile and puts it in force on the page.
    fn keep_kept(&self, kept: &Kept) -> Result<(), Refusal> {
        per_project::keep(&*self.ports.storage, kept)?;
        crate::standards::store::activate(self.ports.storage.clone());
        Ok(())
    }

    /// Keeps the profile a project from before CLM-113 shows (the browser's choice) as the project's own.
    pub fn keep_current(&self) -> bool {
        let active = self.store.active_id();
        self.select(active.as_deref())
    }

    /// Adds the project's copy of a profile kept elsewhere (`foreign`) to the person's profiles, named after it as a
    /// copy is where the name is taken, and makes the project's copy this browser's: the same profile (its uid), now
    /// reached by edits here.
    pub fn keep_foreign(&self) -> bool {
        if self.read_only() {
            return self.refuse(&Refusal::ReadOnly);
        }
        let Some(copy) = self.foreign_copy() else { return self.refuse(&Refusal::Unknown) };
        let outcome = self.add_foreign(&copy).and_then(|(id, added)| {
            let own = self.own_copy(&id)?;
            let name = own.name.clone();
            self.keep_kept(&Kept::Own(Box::new(own)))?;
            Ok((name, added))
        });
        match outcome {
            Ok((name, added)) => {
                self.changed();
                // A profile added already (from another project's copy) is only the project's again: say what is in force.
                if added {
                    self.say("standards-said-kept-foreign", &name);
                } else {
                    self.ports.announcer.say(&self.said_in_force());
                }
                true
            }
            Err(r) => self.refuse(&r),
        }
    }

    /// Adds the project's copy kept elsewhere to the person's profiles, named as a copy is where its name is taken, with
    /// its uid: the profile's id, and whether it was added. A profile already added from the same copy (another
    /// project's, as after a sync from another device) is that profile, not a second one.
    fn add_foreign(&self, copy: &OwnCopy) -> Result<(String, bool), Refusal> {
        if let Some(p) = self.store.list().into_iter().find(|p| p.uid.as_deref() == Some(copy.uid.as_str()) && p.standards == copy.standards) {
            return Ok((p.id, false));
        }
        let add = |name: &str| self.store.add_kept(name, copy.standards.clone(), &copy.uid);
        let id = if self.store.list().iter().any(|p| p.name.to_lowercase() == copy.name.to_lowercase()) {
            self.first_free(&copy.name, add)
        } else {
            add(&copy.name)
        }?;
        Ok((id, true))
    }

    /// Tries `attempt` with `from` named as a copy, in the page's language (the first of "(copy)", "(copy 2)", … that is
    /// not taken), the name cut where the whole would be longer than a name may be.
    fn first_free(&self, from: &str, attempt: impl Fn(&str) -> Result<String, Refusal>) -> Result<String, Refusal> {
        let named = |n: usize| {
            let with = |name: &str| {
                let args = Args::new().str("name", name.to_string());
                if n == 1 { self.i18n.tr_now("standards-copy-name", &args) } else { self.i18n.tr_now("standards-copy-name-n", &args.num("n", n as i64)) }
            };
            let over = with(from).chars().count().saturating_sub(MAX_NAME);
            let kept: String = from.chars().take(from.chars().count().saturating_sub(over)).collect();
            with(kept.trim_end())
        };
        let mut outcome = Err(Refusal::NameTaken);
        for n in 1..=MAX_PROFILES + 1 {
            outcome = attempt(&named(n));
            if outcome != Err(Refusal::NameTaken) {
                break;
            }
        }
        outcome
    }

    /// Carries own profile `id`'s name and figures to every project's copy made from it here, then puts the page's
    /// project's profile in force again. Says, after what the edit said, how many projects the browser refused to
    /// update (they keep the profile's previous figures until the next edit reaches them).
    /// The page is told of the change (`changed`) once the figures are in force, before anything is said.
    fn refresh(&self, id: &str, said: String) {
        let mut refused = 0;
        if let (Some(source), Some(p)) = (self.store.source_known(id), self.store.get(id)) {
            refused = per_project::refresh(&self.root, &*self.owned, &source, &p.name, &p.standards).1;
            crate::standards::store::activate(self.ports.storage.clone());
        }
        self.changed();
        // One message: the page's live region keeps only the last one said.
        let said = if refused > 0 {
            // Shown in the section's notice too: the edit itself was kept, but those projects were not.
            let refusal = Said::new("standards-said-copies-refused").with("n", Arg::Num(refused as i64));
            let words = say_now(&self.i18n, self.units_now(), &refusal);
            self.error.set(Some(refusal));
            format!("{said} {words}")
        } else {
            said
        };
        self.ports.announcer.say(&said);
    }

    /// Copies profile `id` (one that comes with CityLoom or the browser's own) into a new profile of the browser's, named
    /// after it in the page's language (the first of "(copy)", "(copy 2)", … no profile has), and opens it for editing.
    pub fn copy(&self, id: &str) -> bool {
        let from = match shipped(id) {
            Some(s) => self.word_now(s.name),
            None => match self.store.get(id) {
                Some(p) => p.name,
                None => return self.refuse(&Refusal::Unknown),
            },
        };
        match self.first_free(&from, |name| self.store.copy(id, name)) {
            Ok(new) => {
                let kept = self.store.get(&new).map(|p| p.name).unwrap_or_default();
                self.form_focus.set(true);
                self.editing.set(Some(new));
                self.removing.set(None);
                self.changed();
                self.ports.announcer.say(&self.i18n.tr_now("standards-said-copied", &Args::new().str("from", from).str("name", kept)));
                true
            }
            Err(r) => self.refuse(&r),
        }
    }

    /// Whether the form just opened should take the focus (a copy opens it unasked); true once.
    #[cfg(any(target_arch = "wasm32", test, feature = "testing"))]
    pub fn take_form_focus(&self) -> bool {
        self.form_focus.replace(false)
    }

    fn word_now(&self, key: &str) -> String {
        self.i18n.tr_now(key, &Args::new())
    }

    /// Opens profile `id` for editing.
    pub fn begin_edit(&self, id: &str) {
        if self.store.get(id).is_some() {
            self.removing.set(None);
            self.error.set(None);
            self.editing.set(Some(id.to_string()));
        }
    }

    pub fn close_edit(&self) {
        self.editing.set(None);
        self.error.set(None);
    }

    /// Reads what was typed in the form against the profile `id` holds (its widths are kept), as the figures it names:
    /// every field is read as the page's units say, and the figures must be valid. None of it is kept.
    pub fn read_form(&self, id: &str, form: &Form) -> Result<(String, Standards), Refusal> {
        let profile = self.store.get(id).ok_or(Refusal::Unknown)?;
        let units = self.units_now();
        let mut s = profile.standards;
        let locale = self.i18n.locale_now();
        for (field, typed) in Field::FORM.iter().zip(&form.lengths) {
            // Left as it was shown: the figure as kept, not its rounded words read back (15 m in feet is 14 999 mm).
            if *typed == shown(&s, *field, units, locale) {
                continue;
            }
            let value = parsed(*field, typed, units).ok_or(Refusal::NotANumber)?;
            s.set_figure(*field, at_limit(*field, value, units));
        }
        let mut speeds = Vec::new();
        for word in form.speeds.split([',', ';', ' ']).map(str::trim).filter(|w| !w.is_empty()) {
            let n = parse_number(word).filter(|n| n.fract() == 0.0 && *n >= 0.0 && *n <= f64::from(u16::MAX)).ok_or(Refusal::NotANumber)?;
            speeds.push(n as u16);
        }
        speeds.sort_unstable();
        speeds.dedup();
        s.speed_choices = speeds;
        s.target_kmh.clear();
        for (class, typed) in StreetClass::ALL.iter().zip(&form.targets) {
            let typed = typed.trim();
            if typed.is_empty() {
                continue;
            }
            let n = parse_number(typed).filter(|n| n.fract() == 0.0 && *n >= 0.0 && *n <= f64::from(u16::MAX)).ok_or(Refusal::NotANumber)?;
            s.target_kmh.insert(class.id().to_string(), n as u16);
        }
        s.validate()?;
        let name = crate::standards::model::clean_name(&form.name)?;
        Ok((name, s))
    }

    /// Keeps what the form says, under its name, when all of it is valid. Says what was refused and keeps nothing
    /// otherwise; says what is looser than the built-in standards when it is kept.
    pub fn save(&self, id: &str, form: &Form) -> bool {
        let (name, standards) = match self.read_form(id, form) {
            Ok(read) => read,
            Err(r) => return self.refuse(&r),
        };
        let renamed = self.store.get(id).is_some_and(|p| p.name != name);
        if renamed && let Err(r) = self.store.rename(id, &name) {
            return self.refuse(&r);
        }
        match self.store.update(id, standards) {
            Ok(()) => {
                self.refresh(id, self.named_now("standards-said-saved", &name));
                true
            }
            Err(r) => self.refuse(&r),
        }
    }

    /// Sets the widths a kind of piece may take in profile `id`, typed in the page's units.
    pub fn set_widths(&self, id: &str, kind: &str, min: &str, max: &str) -> bool {
        let units = self.units_now();
        let (Some(min_mm), Some(max_mm)) = (parse_length_mm(min, units), parse_length_mm(max, units)) else {
            return self.refuse(&Refusal::NotANumber);
        };
        let Some(profile) = self.store.get(id) else { return self.refuse(&Refusal::Unknown) };
        let Some(k) = kind_index(kind) else { return self.refuse(&Refusal::UnknownKind(kind.to_string())) };
        let mut s = profile.standards;
        s.kind_widths.insert(KINDS[k].id.to_string(), WidthRange { min_mm, max_mm });
        match self.store.update(id, s) {
            Ok(()) => {
                self.refresh(id, say_now(&self.i18n, units, &Said::new("standards-said-widths").with("kind", Arg::KindLower(KINDS[k].id))));
                true
            }
            Err(r) => self.refuse(&r),
        }
    }

    /// Gives a kind of piece its built-in widths again in profile `id`.
    pub fn clear_widths(&self, id: &str, kind: &str) -> bool {
        let Some(profile) = self.store.get(id) else { return self.refuse(&Refusal::Unknown) };
        let Some(k) = kind_index(kind) else { return self.refuse(&Refusal::UnknownKind(kind.to_string())) };
        let mut s = profile.standards;
        s.kind_widths.remove(KINDS[k].id);
        match self.store.update(id, s) {
            Ok(()) => {
                self.refresh(id, say_now(&self.i18n, self.units_now(), &Said::new("standards-said-widths-reset").with("kind", Arg::KindLower(KINDS[k].id))));
                true
            }
            Err(r) => self.refuse(&r),
        }
    }

    /// Asks before removing profile `id`.
    pub fn ask_remove(&self, id: &str) {
        if self.store.get(id).is_some() {
            self.removing.set(Some(id.to_string()));
        }
    }

    pub fn cancel_remove(&self) {
        self.removing.set(None);
    }

    /// Removes profile `id`; the built-in standards are in force again if it was.
    pub fn remove(&self, id: &str) -> bool {
        let name = self.store.get(id).map(|p| p.name).unwrap_or_default();
        match self.store.remove(id) {
            Ok(()) => {
                self.removing.set(None);
                if self.editing.get_untracked().as_deref() == Some(id) {
                    self.editing.set(None);
                }
                if self.exported.get_untracked().as_ref().is_some_and(|(n, _)| *n == name) {
                    self.exported.set(None);
                }
                self.changed();
                self.say("standards-said-removed", &name);
                true
            }
            Err(r) => self.refuse(&r),
        }
    }

    /// Shows the file of profile `id`, to copy or download.
    pub fn export(&self, id: &str) -> bool {
        match (self.store.get(id), self.store.export(id)) {
            (Some(p), Some(text)) => {
                self.exported.set(Some((p.name, text)));
                self.error.set(None);
                true
            }
            _ => self.refuse(&Refusal::Unknown),
        }
    }

    pub fn close_export(&self) {
        self.exported.set(None);
    }

    /// Adds the profile an exported file holds, when it is valid. It is not put in force.
    pub fn import(&self, text: &str) -> bool {
        match self.store.import(text) {
            Ok(id) => {
                let kept = self.store.get(&id).map(|p| p.name).unwrap_or_default();
                self.changed();
                self.say("standards-said-imported", &kept);
                true
            }
            Err(r) => self.refuse(&r),
        }
    }

    /// The kinds of piece a profile can set widths for, by catalogue id.
    pub fn kinds(&self) -> Vec<&'static str> {
        KINDS.iter().map(|k| k.id).collect()
    }

    /// The range of speeds a target or a choice may take, for a hint.
    #[cfg(any(test, feature = "testing"))]
    pub fn speed_range(&self) -> (u16, u16) {
        SPEED_RANGE_KMH
    }
}
