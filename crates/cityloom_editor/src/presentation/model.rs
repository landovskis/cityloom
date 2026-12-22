//! What a presentation holds and the edits it takes. No I/O, no wording: a refusal is data and says its message by key.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::shared::i18n::Locale;
use crate::shared::said::Said;

/// The longest a presentation's title, its presenter or a step's title may be, in characters.
pub const MAX_TITLE_CHARS: usize = 80;
/// The longest a step's line or the closing may be, in characters.
pub const MAX_LINE_CHARS: usize = 200;
/// The longest a photo's alternative text may be, in characters.
pub const MAX_ALT_CHARS: usize = 150;
/// The most photos one step may hold.
pub const MAX_PHOTOS_PER_STEP: usize = 3;
/// The most photos the whole presentation may hold, over all its steps.
pub const MAX_PHOTOS: usize = 12;
/// A hard limit, well past the soft one.
pub const MAX_STEPS: usize = 20;
/// More places than this and the panel warns that the talk may run long.
pub const WARN_STEPS: usize = 5;

/// A project's presentation, as the document keeps it (the store adds its `version`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Presentation {
    #[serde(with = "language")]
    pub language: Locale,
    pub title: String,
    pub presenter: String,
    pub closing: String,
    /// The name of the scenario every step shows as After; `None` for each place's baseline.
    pub after: Option<String>,
    pub steps: Vec<Step>,
}

/// One place of the presentation, with the advocate's own words and photos (by id).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Step {
    /// The street's or junction's key in the city (`w…` or `n…`).
    pub place: String,
    pub title: String,
    pub line: String,
    pub photos: Vec<String>,
    /// The fields a newer build added to the step, kept as they came.
    #[serde(flatten)]
    pub others: Map<String, Value>,
}

/// Why an edit was not taken. Data only: the words come later, as `Said`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    TooLong,
    TooMany,
    Duplicate,
    /// An index that is not a step, or a photo that is not the step's.
    Unknown,
    /// The stored document is damaged or a newer build's.
    Unusable,
    /// The project is open to read only.
    ReadOnly,
    /// The presentation already holds as many photos as it may.
    PhotoFull,
}

impl Refused {
    pub fn said(&self) -> Said {
        Said::new(match self {
            Refused::TooLong => "presentation-refused-too-long",
            Refused::TooMany => "presentation-refused-too-many",
            Refused::Duplicate => "presentation-refused-duplicate",
            Refused::Unknown => "presentation-refused-unknown",
            Refused::Unusable => "presentation-refused-unusable",
            Refused::ReadOnly => "presentation-refused-read-only",
            Refused::PhotoFull => "presentation-refused-photo-full",
        })
    }
}

/// The document names its language `en` or `fr`; any French is Canadian French here.
mod language {
    use serde::{Deserialize, Deserializer, Serializer};

    use crate::shared::i18n::Locale;

    pub fn serialize<S: Serializer>(locale: &Locale, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(match locale {
            Locale::En => "en",
            Locale::FrCa => "fr",
        })
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Locale, D::Error> {
        Ok(Locale::parse(&String::deserialize(deserializer)?))
    }
}

/// `text` trimmed, if it is at most `max` characters.
fn clean(text: &str, max: usize) -> Result<String, Refused> {
    let text = text.trim();
    if text.chars().count() > max { Err(Refused::TooLong) } else { Ok(text.to_string()) }
}

impl Presentation {
    pub fn set_title(&mut self, title: &str) -> Result<(), Refused> {
        self.title = clean(title, MAX_TITLE_CHARS)?;
        Ok(())
    }

    pub fn set_presenter(&mut self, presenter: &str) -> Result<(), Refused> {
        self.presenter = clean(presenter, MAX_TITLE_CHARS)?;
        Ok(())
    }

    pub fn set_closing(&mut self, closing: &str) -> Result<(), Refused> {
        self.closing = clean(closing, MAX_LINE_CHARS)?;
        Ok(())
    }

    /// A scenario's name, or `None` (or a blank name) for the baseline.
    pub fn set_after(&mut self, after: Option<&str>) -> Result<(), Refused> {
        self.after = match after.map(|name| clean(name, MAX_TITLE_CHARS)).transpose()? {
            Some(name) if !name.is_empty() => Some(name),
            _ => None,
        };
        Ok(())
    }

    /// A new last step for `place`, which the presentation has not got yet.
    pub fn add_step(&mut self, place: &str) -> Result<(), Refused> {
        if place.trim().is_empty() {
            return Err(Refused::Unknown);
        }
        if self.steps.iter().any(|step| step.place == place) {
            return Err(Refused::Duplicate);
        }
        if self.steps.len() >= MAX_STEPS {
            return Err(Refused::TooMany);
        }
        self.steps.push(Step { place: place.to_string(), ..Step::default() });
        Ok(())
    }

    pub fn remove_step(&mut self, i: usize) -> Result<(), Refused> {
        if i >= self.steps.len() {
            return Err(Refused::Unknown);
        }
        self.steps.remove(i);
        Ok(())
    }

    /// Takes step `from` out and puts it at `to`, the others keeping their order.
    pub fn move_step(&mut self, from: usize, to: usize) -> Result<(), Refused> {
        if from >= self.steps.len() || to >= self.steps.len() {
            return Err(Refused::Unknown);
        }
        let step = self.steps.remove(from);
        self.steps.insert(to, step);
        Ok(())
    }

    pub fn set_step_title(&mut self, i: usize, title: &str) -> Result<(), Refused> {
        let title = clean(title, MAX_TITLE_CHARS)?;
        self.step(i)?.title = title;
        Ok(())
    }

    pub fn set_step_line(&mut self, i: usize, line: &str) -> Result<(), Refused> {
        let line = clean(line, MAX_LINE_CHARS)?;
        self.step(i)?.line = line;
        Ok(())
    }

    pub fn add_photo(&mut self, i: usize, id: &str) -> Result<(), Refused> {
        if id.trim().is_empty() {
            return Err(Refused::Unknown);
        }
        let held: usize = self.steps.iter().map(|step| step.photos.len()).sum();
        let step = self.step(i)?;
        if step.photos.iter().any(|photo| photo == id) {
            return Err(Refused::Duplicate);
        }
        if step.photos.len() >= MAX_PHOTOS_PER_STEP {
            return Err(Refused::TooMany);
        }
        if held >= MAX_PHOTOS {
            return Err(Refused::PhotoFull);
        }
        step.photos.push(id.to_string());
        Ok(())
    }

    pub fn remove_photo(&mut self, i: usize, id: &str) -> Result<(), Refused> {
        let step = self.step(i)?;
        let at = step.photos.iter().position(|photo| photo == id).ok_or(Refused::Unknown)?;
        step.photos.remove(at);
        Ok(())
    }

    fn step(&mut self, i: usize) -> Result<&mut Step, Refused> {
        self.steps.get_mut(i).ok_or(Refused::Unknown)
    }
}

/// Whether the presentation holds more places than a talk comfortably does.
pub fn too_long_to_speak(p: &Presentation) -> bool {
    p.steps.len() > WARN_STEPS
}

/// A place in the city, by the id the city gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Street(u32),
    Junction(u32),
}

/// One screen of the presentation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    Title,
    /// Step `index` of the presentation, at `uid`.
    Place {
        index: usize,
        uid: Place,
    },
    Closing,
}

/// What the presentation shows, in order, and the indices of the steps whose place `resolve` finds nothing for (a place
/// since removed from the city), which are left out.
pub fn shown(p: &Presentation, resolve: &dyn Fn(&str) -> Option<Place>) -> (Vec<Shown>, Vec<usize>) {
    let mut screens = vec![Shown::Title];
    let mut dropped = Vec::new();
    for (index, step) in p.steps.iter().enumerate() {
        match resolve(&step.place) {
            Some(uid) => screens.push(Shown::Place { index, uid }),
            None => dropped.push(index),
        }
    }
    screens.push(Shown::Closing);
    (screens, dropped)
}
