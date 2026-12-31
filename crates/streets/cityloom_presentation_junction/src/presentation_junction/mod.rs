//! A junction's step: its two 2.5D figures.

use cityloom_plugin::{Plugin, PluginKind};

use crate::city::model::City;
use crate::junction::figure;
use crate::junction::model::claims::claims as offers;
use crate::presentation::step::{At, FIGURE_H, FIGURE_W, Figures, Picture, StepKind};
use cityloom_util_design_model::claims::{Choice, Claim};
use cityloom_util_text_model::units::Units;

/// It says nothing of its own: a junction's figures are said by the junction's words.
pub struct PresentationJunctionPlugin;

/// The one `PresentationJunctionPlugin`.
pub const PLUGIN: PresentationJunctionPlugin = PresentationJunctionPlugin;

impl Plugin for PresentationJunctionPlugin {
    fn id(&self) -> &'static str {
        "presentation_junction"
    }

    fn kind(&self) -> PluginKind {
        PluginKind::Extension("presentation")
    }
}

pub struct JunctionStep;

impl JunctionStep {
    /// The junction's scenario of the chosen name, where it has one whose design can be drawn.
    fn scenario(&self, at: &At<'_>, uid: u32) -> Option<u32> {
        let id = at.city.junction_scenario_named(uid, at.after?)?;
        at.city.junction_editor_in(uid, at.region, Some(id)).map(|_| id)
    }
}

impl StepKind for JunctionStep {
    fn find(&self, city: &City, key: &str) -> Option<u32> {
        city.junction_uid(key)
    }

    fn figures(&self, at: &At<'_>, uid: u32) -> Option<Figures> {
        let before = at.city.junction_editor_today(uid, at.region)?.view();
        let after = at.city.junction_editor_in(uid, at.region, self.scenario(at, uid))?.view();
        // the present page has no choice of units: metres, as a page starts
        let (before_figure, after_figure) = figure::figures(&before, &after, at.i18n, Units::default(), FIGURE_W, FIGURE_H);
        let picture = |figure, view| Picture { figure, alt: figure::alt(view, at.i18n) };
        Some(Figures { before: picture(before_figure, &before), after: picture(after_figure, &after) })
    }

    fn claims(&self, at: &At<'_>, uid: u32) -> (Vec<Claim>, Option<Choice>) {
        let scenario = self.scenario(at, uid);
        let (Some(before), Some(after)) = (at.city.junction_editor_today(uid, at.region), at.city.junction_editor_in(uid, at.region, scenario)) else {
            return Default::default();
        };
        let (before, after) = (before.view(), after.view());
        let choice = at.city.junction_claims(uid, scenario);
        let kept = choice.as_ref().and_then(|c| c.transit.as_ref()?.junction.as_ref());
        // the kept figures name the streets the buses arrive by with their keys
        let arm_keys = after.arms.iter().filter_map(|a| Some((a.uid, at.city.street_key(a.edge)?))).collect();
        (offers(&before, &after, kept, &arm_keys), choice)
    }

    fn has_scenario(&self, at: &At<'_>, uid: u32) -> bool {
        self.scenario(at, uid).is_some()
    }
}
