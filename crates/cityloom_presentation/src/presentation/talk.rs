//! The talk: the presentation a project keeps, as its steps resolve in the city, and what each screen says and
//! shows. A way of delivering it (the present page) reads this and adds how one moves through it. It only reads the
//! project's storage.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use leptos::prelude::*;

use crate::city::model::City;
use crate::presentation::model::{Place, Presentation, Shown, shown};
use crate::presentation::step::{At, Figures, StepKind, StepKinds, Told};
use crate::presentation::store::PresentationStore;
use cityloom_util_design_model::claims::{Claim, shown as chosen_claims, with_meets};
use cityloom_util_ports_model::ports::{Photo, Ports};
use cityloom_util_ports_model::project_id::{FIRST, photo_key};
use cityloom_util_text_model::i18n::{Args, I18n};
use cityloom_util_text_model::said::{self, Arg, Said};
use cityloom_util_text_model::units::Units;

/// The most claims a screen lists: what a slide has room for, whatever a design's choice holds.
const SLIDE_CLAIMS: usize = 3;

pub struct Talk {
    ports: Ports,
    /// The words of the document's language, which is not necessarily the page's.
    i18n: Rc<I18n>,
    city: City,
    region: usize,
    kinds: StepKinds,
    presentation: Presentation,
    screens: Vec<Shown>,
    /// The key that says why the kept presentation is not the one shown, where it cannot be read.
    unreadable: Option<&'static str>,
    /// The photos found on this device, by id.
    photos: RefCell<HashMap<String, Arc<Photo>>>,
    photos_read: ArcRwSignal<u32>,
}

impl Talk {
    /// The presentation that `ports.storage`'s project keeps, over `city` as `region` reads it. `i18n` is in the
    /// presentation's language.
    pub fn new(ports: Ports, i18n: Rc<I18n>, city: City, region: usize, kinds: StepKinds) -> Rc<Talk> {
        let store = PresentationStore::new(ports.storage.clone());
        let unreadable =
            if store.is_future() { Some("presentation-newer-unpresentable") } else { store.is_damaged().then_some("presentation-damaged-read-only") };
        let presentation = store.load();
        let resolve = |key: &str| kinds.iter().enumerate().find_map(|(kind, step)| step.find(&city, key).map(|uid| Place { kind, uid }));
        let (screens, _) = shown(&presentation, &resolve);
        let talk =
            Rc::new(Talk { ports, i18n, city, region, kinds, presentation, screens, unreadable, photos: RefCell::default(), photos_read: ArcRwSignal::new(0) });
        talk.read_photos(Rc::downgrade(&talk));
        talk
    }

    /// Asks once for every photo the steps name. The store may answer late; one not on this device is not answered.
    fn read_photos(&self, me: Weak<Talk>) {
        let project = self.ports.storage.project().unwrap_or_else(|| FIRST.to_string());
        let wanted: HashMap<String, String> =
            self.presentation.steps.iter().flat_map(|step| &step.photos).map(|id| (photo_key(&project, id), id.clone())).collect();
        if wanted.is_empty() {
            return;
        }
        self.ports.photos.get_many(
            wanted.keys().cloned().collect(),
            Box::new(move |found| {
                let Some(talk) = me.upgrade() else { return };
                let found = found.into_iter().filter_map(|(key, photo)| Some((wanted.get(&key)?.clone(), Arc::new(photo))));
                talk.photos.borrow_mut().extend(found);
                talk.photos_read.update(|n| *n = n.wrapping_add(1));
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

    /// The screens in order: the title, the places that are still in the city, and the closing.
    pub fn screens(&self) -> &[Shown] {
        &self.screens
    }

    pub fn city(&self) -> &City {
        &self.city
    }

    pub fn region(&self) -> usize {
        self.region
    }

    /// The name of the scenario chosen as After, as the presentation keeps it.
    pub fn after(&self) -> Option<&str> {
        self.presentation.after.as_deref()
    }

    /// The title of `screen`; tracked.
    pub fn title_of(&self, screen: Shown) -> String {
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

    /// The first `SLIDE_CLAIMS` claims chosen for the design shown as After of `screen`'s place, in the advocate's
    /// order; none on another screen, nor for a place that cannot be drawn.
    pub fn claims_of(&self, screen: Shown) -> Vec<Told> {
        let Shown::Place { uid, .. } = screen else { return Vec::new() };
        let (offered, choice) = self.ask(uid, self.scenario().as_deref(), |step, at, uid| step.claims(at, uid));
        let told =
            |(claim, note): (Claim, String)| Told { text: self.say(&with_meets(&claim)), source: claim.source.as_ref().map(|source| self.say(source)), note };
        chosen_claims(&offered, choice.as_ref()).chosen.into_iter().take(SLIDE_CLAIMS).map(told).collect()
    }

    /// What `screen` says under its title: who presents, the place's line or the closing ask.
    pub fn line_of(&self, screen: Shown) -> String {
        match screen {
            Shown::Title => self.presentation.presenter.clone(),
            Shown::Closing => self.presentation.closing.clone(),
            Shown::Place { index, .. } => self.presentation.steps[index].line.clone(),
        }
    }

    /// The photos of `screen` that are on this device, in the step's order, each with its description; tracked.
    pub fn photos_of(&self, screen: Shown) -> Vec<Arc<Photo>> {
        self.photos_read.track();
        let Shown::Place { index, .. } = screen else { return Vec::new() };
        let photos = self.photos.borrow();
        self.presentation.steps[index].photos.iter().filter_map(|id| photos.get(id).cloned()).collect()
    }

    /// What the After side of `screen` is called: "After" and the scenario chosen, or the design as it is now where
    /// none is or the place does not have it.
    pub fn after_label_of(&self, screen: Shown) -> Said {
        let chosen = self.scenario();
        let name = match screen {
            Shown::Place { uid, .. } => chosen.filter(|name| self.ask(uid, Some(name), |step, at, uid| step.has_scenario(at, uid))),
            Shown::Title | Shown::Closing => chosen,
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

    /// Asks the kind of `place` about it, with `after` as the scenario chosen.
    fn ask<T>(&self, place: Place, after: Option<&str>, question: impl FnOnce(&dyn StepKind, &At<'_>, u32) -> T) -> T {
        let at = At { city: &self.city, region: self.region, i18n: &self.i18n, after };
        question(&*self.kinds[place.kind], &at, place.uid)
    }

    /// The id of the place's box, where `screen` is a place shown in plan.
    pub fn plan_box(&self, screen: Shown) -> Option<String> {
        let Shown::Place { uid, .. } = screen else { return None };
        self.kinds[uid.kind].plan_box(uid.uid)
    }

    /// What a screen reader is told each of `screen`'s maps draws.
    pub fn alts(&self, screen: Shown) -> Option<[String; 2]> {
        let Shown::Place { uid, .. } = screen else { return None };
        self.ask(uid, self.scenario().as_deref(), |step, at, uid| step.alts(at, uid))
    }

    /// The 2.5D figures of `screen`'s place.
    pub fn figures(&self, screen: Shown) -> Option<Figures> {
        let Shown::Place { uid, .. } = screen else { return None };
        self.ask(uid, self.scenario().as_deref(), |step, at, uid| step.figures(at, uid))
    }
}
