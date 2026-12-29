//! A junction's step: its two 2.5D figures.

use cityloom_plugin::{Plugin, PluginKind, Words};

use crate::city::model::City;
use crate::junction::figure;
use crate::presentation::step::{At, FIGURE_H, FIGURE_W, Figures, Picture, StepKind};
use crate::shared::units::Units;

/// It says nothing of its own: a junction's figures are said by the junction's words.
pub const PLUGIN: Plugin = Plugin { id: "presentation_junction", kind: PluginKind::Extension("presentation"), words: Words::NONE, page: None };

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

    fn has_scenario(&self, at: &At<'_>, uid: u32) -> bool {
        self.scenario(at, uid).is_some()
    }
}
