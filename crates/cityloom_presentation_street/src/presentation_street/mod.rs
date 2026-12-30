//! A street's step: two maps in plan, said piece by piece, and the report's 2.5D figures where no map can be drawn.

use cityloom_plugin::{Plugin, PluginKind, Words};

#[cfg(any(test, feature = "testing"))]
pub use seen::Seen;
#[cfg(not(any(test, feature = "testing")))]
use seen::Seen;

use crate::city::model::City;
use crate::presentation::step::{At, FIGURE_H, FIGURE_W, Figures, Picture, StepKind};
use crate::street::drawing;
use crate::street::model::claims::claims as offers;
use crate::street::model::{Editor, View};
use cityloom_util_design_model::claims::{Choice, Claim};
use cityloom_util_text_model::i18n::Args;
use cityloom_util_text_model::said;
use cityloom_util_text_model::units::Units;

/// Private in the shipped build: a test above this slice makes a `Seen` of its own.
mod seen {
    use crate::street::model::{CalmingKind, CalmingKindExt, Editor};
    use cityloom_util_text_model::catalogue::{KINDS, Side};
    use cityloom_util_text_model::said::{Arg, Said};

    /// What a street's map draws, as far as words tell two designs apart: each stretch's pieces in order and the raised
    /// elements along the street.
    #[derive(PartialEq)]
    pub struct Seen {
        /// The stretch's name where the street has more than one, and its pieces.
        pub stretches: Vec<(Option<Said>, Vec<SeenPiece>)>,
        /// Where each raised element starts and ends, what it is and the side a chicane starts on.
        pub raised: Vec<(i32, i32, CalmingKind, Option<Side>)>,
    }

    #[derive(PartialEq)]
    pub struct SeenPiece {
        kind: usize,
        width_mm: i32,
        /// Not said, but two pieces that differ by these are not the same.
        direction: Option<&'static str>,
        tram: bool,
    }

    impl Seen {
        pub(super) fn of(mut editor: Editor) -> Seen {
            let whole = editor.view();
            let several = whole.zones.zones.len() > 1;
            let mut stretches = Vec::new();
            for zone in 0..whole.zones.zones.len().max(1) {
                // a stretch past the loaded end of the street cannot be chosen, and is not drawn
                if several && !editor.select_zone(zone) {
                    continue;
                }
                let view = editor.view();
                let pieces = view.segments.iter().map(|s| SeenPiece { kind: s.kind, width_mm: s.width_mm, direction: s.direction, tram: s.tram }).collect();
                stretches.push((several.then(|| view.zones.zones[zone].label.clone()), pieces));
            }
            let raised = whole.calming.iter().map(|c| (c.from_mm, c.length_mm, c.kind, c.first)).collect();
            Seen { stretches, raised }
        }

        /// "{ name }, seen from above: { pieces }." A list is put together from `say`'s words, two at a time.
        pub fn said(&self, name: &Said, say: impl Fn(&Said) -> String) -> Said {
            let joined = |key, items: Vec<String>| {
                items.into_iter().reduce(|first, next| say(&Said::new(key).with("first", Arg::Text(first)).with("next", Arg::Text(next)))).unwrap_or_default()
            };
            let stretch = |(label, pieces): &(Option<Said>, Vec<SeenPiece>)| {
                let piece = |p: &SeenPiece| {
                    say(&Said::new("presentation-map-piece").with("kind", Arg::KindLower(KINDS[p.kind].id)).with("width", Arg::Length(p.width_mm)))
                };
                let pieces = joined("presentation-map-list", pieces.iter().map(piece).collect());
                match label {
                    Some(label) => say(&Said::new("presentation-map-stretch").with("stretch", Arg::Text(say(label))).with("pieces", Arg::Text(pieces))),
                    None => pieces,
                }
            };
            let stretches = joined("presentation-map-stretches", self.stretches.iter().map(stretch).collect());
            let raised = self.raised.iter().map(|(.., kind, _)| say(&Said::new("presentation-map-raised").with("kind", Arg::MsgLower(kind.name_key()))));
            let pieces = joined("presentation-map-list", (!stretches.is_empty()).then_some(stretches).into_iter().chain(raised).collect());
            Said::new("presentation-map-alt").with("name", Arg::Text(say(name))).with("pieces", Arg::Text(pieces))
        }
    }
}

/// What a street's maps are said to draw, in both languages.
pub const RESOURCES: Words = Words { en: include_str!("i18n/en.ftl"), fr: include_str!("i18n/fr.ftl") };

pub struct PresentationStreetPlugin;

/// The one `PresentationStreetPlugin`.
pub const PLUGIN: PresentationStreetPlugin = PresentationStreetPlugin;

impl Plugin for PresentationStreetPlugin {
    fn id(&self) -> &'static str {
        "presentation_street"
    }

    fn kind(&self) -> PluginKind {
        PluginKind::Extension("presentation")
    }

    fn words(&self) -> Words {
        RESOURCES
    }
}

pub struct StreetStep;

impl StreetStep {
    /// The street's editors as it is today and with the chosen scenario, where it has it.
    fn editors(&self, at: &At<'_>, uid: u32) -> Option<(Editor, Editor)> {
        let before = at.city.street_editor_today(uid, at.region)?;
        let scenario = at.after.and_then(|name| at.city.street_scenario_named(uid, name));
        Some((before, at.city.street_editor_in(uid, at.region, scenario)?))
    }
}

impl StepKind for StreetStep {
    fn find(&self, city: &City, key: &str) -> Option<u32> {
        city.street_uid(key)
    }

    fn plan_box(&self, uid: u32) -> Option<String> {
        Some(format!("s-{uid}"))
    }

    /// The pieces in order, seen from above. Where After draws the same as Before it says that instead.
    fn alts(&self, at: &At<'_>, uid: u32) -> Option<[String; 2]> {
        let (before, after) = self.editors(at, uid)?;
        let name = before.view().name;
        let (before, after) = (Seen::of(before), Seen::of(after));
        let say = |said: &said::Said| said::say_now(at.i18n, Units::default(), said);
        let words = |seen: &Seen| say(&seen.said(&name, say));
        let after_words = if after == before { at.i18n.tr_now("presentation-map-same", &Args::new()) } else { words(&after) };
        Some([words(&before), after_words])
    }

    /// The street's two designs as the report draws them.
    fn figures(&self, at: &At<'_>, uid: u32) -> Option<Figures> {
        let (before, after) = self.editors(at, uid)?;
        let (before, after) = (before.view(), after.view());
        let (before_figure, after_figure) = drawing::figures(&before, &after, at.i18n, FIGURE_W, FIGURE_H);
        let alt = |v: &View| drawing::alt(v, at.i18n, Units::default());
        Some(Figures { before: Picture { figure: before_figure, alt: alt(&before) }, after: Picture { figure: after_figure, alt: alt(&after) } })
    }

    fn claims(&self, at: &At<'_>, uid: u32) -> (Vec<Claim>, Option<Choice>) {
        let Some((before, after)) = self.editors(at, uid) else { return Default::default() };
        let scenario = at.after.and_then(|name| at.city.street_scenario_named(uid, name));
        let choice = at.city.street_claims(uid, scenario);
        let kept = choice.as_ref().and_then(|c| c.transit.as_ref()?.street.as_ref());
        let (before_street, after_street) = (before.snapshot(), after.snapshot());
        let offered = offers(&before.view(), &before_street, &after.view(), &after_street, kept);
        (offered, choice)
    }

    fn has_scenario(&self, at: &At<'_>, uid: u32) -> bool {
        at.after.is_some_and(|name| at.city.street_key(uid).is_some_and(|key| at.city.has_scenario(&key, name)))
    }
}
