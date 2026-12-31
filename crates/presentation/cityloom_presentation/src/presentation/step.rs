//! What a step shows of its place, as a port: each kind of place a presentation can walk through is a `StepKind`, and
//! `cityloom_editor`'s `lib.rs` hands the present page the ones there are.

use std::rc::Rc;

pub use cityloom_report::Figure;

use crate::city::model::City;
use cityloom_util_design_model::claims::{Choice, Claim};
use cityloom_util_text_model::i18n::I18n;

/// The box a step's figures are fitted into, each the same; the page scales the picture to its place.
pub const FIGURE_W: f32 = 800.0;
pub const FIGURE_H: f32 = 600.0;

/// One of a step's 2.5D figures, and what a screen reader is told it shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub figure: Figure,
    pub alt: String,
}

/// A step's two 2.5D figures: Before and After.
#[derive(Clone, Debug, PartialEq)]
pub struct Figures {
    pub before: Picture,
    pub after: Picture,
}

/// What a kind of step reads to say and draw a place: the city as the region reads it, the words of the
/// presentation's language and the scenario chosen as After.
pub struct At<'a> {
    pub city: &'a City,
    pub region: usize,
    pub i18n: &'a I18n,
    pub after: Option<&'a str>,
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

/// A kind of place a presentation walks through.
pub trait StepKind {
    /// The place of this kind that `key` names in `city`, by the id the city gives it.
    fn find(&self, city: &City, key: &str) -> Option<u32>;

    /// The id of the place's box among the city's plan drawing, where the step is shown as two maps in plan.
    fn plan_box(&self, _uid: u32) -> Option<String> {
        None
    }

    /// What a screen reader is told each of the two maps draws, Before and After.
    fn alts(&self, _at: &At<'_>, _uid: u32) -> Option<[String; 2]> {
        None
    }

    /// The place's two 2.5D figures: what the step shows, or what stands for its maps where none can be drawn.
    fn figures(&self, at: &At<'_>, uid: u32) -> Option<Figures>;

    /// What the place's After offers against Before, and the claims chosen for that design. A transit claim is made
    /// from the figures the design keeps, as the report's is.
    fn claims(&self, _at: &At<'_>, _uid: u32) -> (Vec<Claim>, Option<Choice>) {
        Default::default()
    }

    /// Whether the place has the scenario chosen as After, and can be drawn with it.
    fn has_scenario(&self, at: &At<'_>, uid: u32) -> bool;
}

/// The kinds of step there are, in the order a place's key is asked of them. A `model::Place` names its kind by its
/// index here.
pub type StepKinds = Rc<[Box<dyn StepKind>]>;
