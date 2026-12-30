//! The sources behind the design rules (#78): one table, read by every view and by the report, so a citation is
//! written once. A rule is named by its check id (`transition-room`, `crossing`, ...); the street and the junction page
//! share one namespace, so an id used by both pages (`stop-lane` is) must not be given an entry. A rule with no entry is a
//! synthetic placeholder, and says so: the registry never answers "nothing", so a rule cannot be shown unmarked.
//!
//! A rule names the figures it reads (`FIGURES`), and a figure is checked one by one: its `Verification` records the
//! document, where in it, its value there and the day. A rule is Verified only when every figure it reads is; until
//! then an entry that names a source records where a formula was taken from, not that CityLoom has checked its figures
//! against it (`Confidence::Unchecked`). A figure the standards profile in force sets makes its rules `Profile`.
//! Nothing of a document is kept here but the value and the number of the section.

use cityloom_util_text_model::i18n::{Args, I18n};
use cityloom_util_text_model::said::{Arg, Said, say, say_now};
use cityloom_util_text_model::units::Units;

/// How far a rule can be trusted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Confidence {
    /// A figure of CityLoom's own, with no source: it stands in until an authoritative one replaces it.
    Placeholder,
    /// A source is named, and the figures have not all been checked against it.
    Unchecked,
    /// Every figure the rule reads has been checked against a document, and none is set by a profile.
    Verified,
    /// The standards profile in force sets a figure the rule reads, so the figure is the person's, not a document's.
    Profile,
}

impl Confidence {
    /// The message that names it.
    pub fn key(self) -> &'static str {
        match self {
            Confidence::Placeholder => "src-confidence-placeholder",
            Confidence::Unchecked => "src-confidence-unchecked",
            Confidence::Verified => "src-confidence-verified",
            Confidence::Profile => "src-confidence-profile",
        }
    }
}

/// A document a rule is taken from. Titles and publishers are proper names and are not translated.
#[derive(Debug, PartialEq, Eq)]
pub struct Source {
    pub id: &'static str,
    pub title: &'static str,
    pub publisher: &'static str,
    /// The message that names where it applies (`src-jurisdiction-ca`, `-qc` or `-mtl`).
    pub jurisdiction: &'static str,
    /// A page that is known to hold it; `None` where no address has been confirmed.
    pub url: Option<&'static str>,
}

const fn doc(id: &'static str, title: &'static str, publisher: &'static str, jurisdiction: &'static str, url: Option<&'static str>) -> Source {
    Source { id, title, publisher, jurisdiction, url }
}

const MTQ: &str = "Ministère des Transports du Québec";
const QC: &str = "src-jurisdiction-qc";
const MTL: &str = "src-jurisdiction-mtl";
const VILLE: &str = "Ville de Montréal";

/// A sheet of the Ville de Montréal's Répertoire des pratiques d'aménagement de la rue, by its name and its path on the portal.
macro_rules! mtl {
    ($id:literal, $sheet:literal, $path:literal) => {
        doc(
            $id,
            concat!("Répertoire des pratiques d'aménagement de la rue, ", $sheet),
            VILLE,
            MTL,
            Some(concat!("https://montreal-amenagement-rues.powerappsportals.com", $path)),
        )
    };
}

pub const SOURCES: &[Source] = &[
    doc(
        "york-ds-100",
        "Design Standard DS-100, 2023 (lane-addition tapers, based on the TAC guide)",
        "Regional Municipality of York",
        "src-jurisdiction-ca",
        None,
    ),
    doc("mtq-t1-c1", "Conception routière, Tome I, chapitre 1, Classification fonctionnelle (2021-06-15)", MTQ, QC, None),
    doc("mtq-t1-c5", "Conception routière, Tome I, chapitre 5, Profils en travers (2019-06-15)", MTQ, QC, None),
    doc("mtq-t1-c7", "Conception routière, Tome I, chapitre 7, Distance de visibilité (2024-06-15)", MTQ, QC, None),
    doc("mtq-t1-c8", "Conception routière, Tome I, chapitre 8, Carrefours plans (2026-06-15)", MTQ, QC, None),
    doc("mtq-t1-c14", "Conception routière, Tome I, chapitre 14, Stationnement (2026-06-15)", MTQ, QC, None),
    doc(
        "mtq-t1-d14",
        "Conception routière, Tome I, chapitre 14, dessins normalisés 001 et 002, Stationnement sur rue en parallèle (2006-06-15)",
        MTQ,
        QC,
        None,
    ),
    doc("mtl-repertoire", "Répertoire des pratiques d'aménagement de la rue", VILLE, MTL, Some("https://montreal-amenagement-rues.powerappsportals.com/")),
    mtl!("mtl-velorue", "fiche Vélorue", "/Types/Velorue/"),
    mtl!("mtl-arret-bus", "fiche Arrêt d'autobus en bordure d'une voie cyclable", "/Composantes/Arr%C3%AAt-bus-voie-cyclable/"),
    mtl!("mtl-avancee", "fiche Avancées de trottoir", "/Composantes/Avanc%C3%A9es-de-trottoir/"),
    mtl!("mtl-cafe", "fiche Café-terrasse et placottoir", "/Composantes/Caf%C3%A9-terrasse-et-placottoir/"),
    mtl!("mtl-ilot", "fiche Îlot refuge", "/Composantes/ilot-refuge/"),
    mtl!("mtl-traversant", "fiche Trottoir et piste cyclable traversants", "/Composantes/Trottoir-traversant/"),
    mtl!("mtl-corridor", "outil de conception Largeur des corridors piétons", "/Outils/Corridor-pi%C3%A9ton/"),
    mtl!("mtl-degagement", "outil de conception Dégagement visuel minimal aux intersections", "/Outils/D%C3%A9gagement-visuel-minimal-aux-intersections/"),
    mtl!("mtl-plantations", "outil de conception Hauteur des plantations", "/Outils/Hauteur-des-plantations/"),
    mtl!("mtl-voies", "outil de conception Largeur de voies", "/Outils/Largeur-de-voies/"),
    mtl!("mtl-voie-cyclable", "fiche Voie cyclable", "/Composantes/Voie-cyclable/"),
    doc("mtq-t1-c15", "Conception routière, Tome I, chapitre 15, Voies cyclables (2026-06-15)", MTQ, QC, None),
    doc("tpa-toolbox", "Transit Priority Atlas, toolbox", "Marron Institute", "src-jurisdiction-none", Some("https://tpa.transitcosts.com/atlas/toolbox")),
];

/// The value of a figure, in the unit it is kept in. A value of another kind is another value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value {
    /// Millimetres.
    Length(i32),
    /// Kilometres an hour.
    Speed(i64),
    /// Square millimetres.
    Area(i64),
    /// Millimetres a second.
    Pace(i32),
    Seconds(i64),
    /// Degrees.
    Angle(i64),
    /// A count, a coefficient or a ratio, with no unit.
    Number(i64),
}

/// Where in its document a figure stands: a number at most, never the document's words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Section(&'static str),
    Table(&'static str),
    Drawing(&'static str),
    /// The table of recommended dimensions of a sheet that numbers none of its parts.
    Dimensions,
}

/// A day of the calendar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Day {
    pub year: u16,
    pub month: u8,
    pub day: u8,
}

/// The record that a figure was checked against a document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Verification {
    /// The id of the document, in `SOURCES`.
    pub source: &'static str,
    pub place: Place,
    /// The value the document gives, which CityLoom's must equal (`figures_guard.rs`).
    pub value: Value,
    pub checked: Day,
}

/// One figure a rule reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Figure {
    pub id: &'static str,
    /// The message that names it.
    pub label: &'static str,
    /// None until the figure has been checked against its document.
    pub verified: Option<Verification>,
}

const fn figure(id: &'static str, label: &'static str) -> Figure {
    Figure { id, label, verified: None }
}

/// A length checked on 2026-12-21 against a section of a document: the check of Tome I made for CLM-111, which both these
/// figures and the shipped Québec profile's widths (`standards::shipped`) record, so its day is written once.
pub const fn checked_on(source: &'static str, section: &'static str, mm: i32) -> Verification {
    Verification { source, place: Place::Section(section), value: Value::Length(mm), checked: Day { year: 2026, month: 12, day: 21 } }
}

/// A figure a standards profile can set, by the id `standards::model::Field::figure_id` gives.
macro_rules! field {
    ($id:literal) => {
        figure($id, concat!("standards-field-", $id))
    };
}

/// Every figure the design rules read. To verify one, give it its `Verification`; `figures_guard.rs` fails when the
/// value recorded is not the one CityLoom uses.
pub const FIGURES: &[Figure] = &[
    field!("access-lane"),
    // Both checked against Tome I (CLM-111): § 14.3.2.1 ends the last stall 5 m before the corner's curb return, which
    // CityLoom measures from the crossing; § 15.4.2.2 keeps 0.5 m between a bike lane and the parking.
    Figure { verified: Some(checked_on("mtq-t1-c14", "14.3.2.1", 5000)), ..field!("crossing-clearance") },
    Figure { verified: Some(checked_on("mtq-t1-c15", "15.4.2.2", 500)), ..field!("door-buffer") },
    field!("patio-walk"),
    field!("stop-min"),
    field!("boarding"),
    field!("shelter-depth"),
    field!("island-bike"),
    field!("stop-junction-clear"),
    field!("ramp"),
    field!("table-min"),
    field!("plateau-min"),
    field!("table-speed"),
    field!("calming-stop-clear"),
    field!("calming-junction-clear"),
    field!("chicane-buildout"),
    field!("chicane-gap"),
    field!("chicane-speed"),
    field!("filter-min"),
    field!("clear-path"),
    field!("sightline"),
    field!("bioswale-min"),
    field!("tree-spacing-s"),
    field!("tree-spacing-m"),
    field!("tree-spacing-l"),
    field!("tree-soil-s"),
    field!("tree-soil-m"),
    field!("tree-soil-l"),
    field!("transition-speed"),
    field!("crossing-stage"),
    field!("refuge-island"),
    field!("turn-speed"),
    field!("raised-turn-speed"),
    field!("corner-sidewalk"),
    field!("walk-speed"),
    field!("max-cycle"),
    field!("signal-arms"),
    field!("turbo-skew"),
    field!("crossing-width"),
    field!("block-length"),
    field!("lane-step"),
    // Only a profile sets a target: CityLoom has no figure of its own to verify.
    field!("target-speed"),
    figure("curb-parking", "curb-use-parking"),
    figure("curb-loading", "curb-use-loading"),
    figure("curb-tree", "curb-use-tree"),
    figure("curb-planting", "curb-use-planting"),
    figure("curb-rain-garden", "curb-use-rain-garden"),
    figure("curb-patio", "curb-use-patio"),
    figure("curb-bike-parking", "curb-use-bike-parking"),
    figure("curb-platform", "curb-use-platform"),
    figure("taper-merge-slow", "src-figure-taper-merge-slow"),
    figure("taper-merge-fast", "src-figure-taper-merge-fast"),
    figure("taper-added-50", "src-figure-taper-added-50"),
    figure("taper-added-60", "src-figure-taper-added-60"),
    figure("taper-added-over", "src-figure-taper-added-over"),
    figure("taper-bike", "src-figure-taper-bike"),
    figure("refuge-road", "src-figure-refuge-road"),
    // The junction's own ramp, which is not the street's `ramp`. It is drawn, and no rule reads it.
    figure("junction-ramp", "src-figure-junction-ramp"),
];

/// What is known of one rule.
struct Entry {
    rule: &'static str,
    /// The message that names the rule.
    label: &'static str,
    /// The message that says where the rule applies.
    applies: &'static str,
    sources: &'static [&'static str],
    /// The ids in `FIGURES` of every figure the rule reads; none for a rule that only looks at how a street is laid out,
    /// or that takes only names from its source. Such a rule is never Verified.
    figures: &'static [&'static str],
}

const fn entry(rule: &'static str, label: &'static str, applies: &'static str, sources: &'static [&'static str], figures: &'static [&'static str]) -> Entry {
    Entry { rule, label, applies, sources, figures }
}

const ENTRIES: &[Entry] = &[
    entry(
        "transition-room",
        "check-label-transition-room",
        "src-applies-transition",
        &["york-ds-100"],
        &["transition-speed", "taper-merge-slow", "taper-merge-fast", "taper-added-50", "taper-added-60", "taper-added-over", "taper-bike"],
    ),
    entry("lane-drop", "check-label-lane-drop", "src-applies-transition", &["york-ds-100"], &[]),
    entry(
        "curb-length",
        "check-label-curb-length",
        "src-applies-stall-length",
        &["mtq-t1-d14"],
        &["curb-parking", "curb-loading", "curb-tree", "curb-planting", "curb-rain-garden", "curb-patio", "curb-bike-parking", "curb-platform"],
    ),
    entry("calming-passage", "check-label-calming-passage", "src-applies-diverter", &["mtl-velorue"], &[]),
    entry("curb-bike", "check-label-curb-bike", "src-applies-door-buffer", &["mtq-t1-c15", "mtl-velorue", "mtl-voies"], &["door-buffer"]),
    entry(
        "curb-crossing",
        "check-label-curb-crossing",
        "src-applies-parking-setback",
        &["mtq-t1-c14", "mtq-t1-d14", "mtl-degagement"],
        &["crossing-clearance"],
    ),
    entry("curb-near", "jn-check-curb-near", "src-applies-parking-setback", &["mtq-t1-c14", "mtq-t1-d14", "mtl-degagement"], &["crossing-clearance"]),
    entry("crossing", "jn-check-crossing", "src-applies-refuge", &["mtq-t1-c8", "mtl-ilot"], &["crossing-stage", "refuge-island", "refuge-road"]),
    entry(
        "green-sightline",
        "check-label-green-sightline",
        "src-applies-sight-triangle",
        &["mtq-t1-c7", "mtl-degagement", "mtl-plantations", "mtl-avancee"],
        &["sightline"],
    ),
    entry("curb-sidewalk", "check-label-curb-sidewalk", "src-applies-patio-sidewalk", &["mtl-cafe"], &["patio-walk"]),
    entry("stop-length", "check-label-stop-length", "src-applies-stop-length", &["mtl-arret-bus"], &["stop-min"]),
    entry("stop-width", "check-label-stop-width", "src-applies-stop-width", &["mtl-arret-bus"], &["boarding"]),
    entry("stop-bike", "check-label-stop-bike", "src-applies-stop-bike", &["mtl-arret-bus"], &["island-bike"]),
    entry("green-clear-path", "check-label-green-clear-path", "src-applies-clear-path", &["mtl-corridor"], &["clear-path"]),
    entry("access", "check-label-access", "src-applies-pedestrian-access", &["mtl-corridor"], &["access-lane"]),
    entry(
        "calming-length",
        "check-label-calming-length",
        "src-applies-raised-crossing",
        &["mtl-traversant"],
        &["table-min", "plateau-min", "ramp", "chicane-buildout", "chicane-gap", "filter-min"],
    ),
    entry("atlas-measure", "st-transit-heading", "src-applies-atlas", &["tpa-toolbox"], &[]),
    entry("atlas-junction", "src-atlas-junction-label", "src-applies-atlas-junction", &["tpa-toolbox"], &[]),
];

/// The rule's source as a view reads it.
#[derive(Debug, PartialEq)]
pub struct SourceView {
    pub title: &'static str,
    pub publisher: &'static str,
    pub jurisdiction: Said,
    pub url: Option<&'static str>,
}

/// Everything a view or the report says about a rule's sources, as data.
#[derive(Debug, PartialEq)]
pub struct Citation {
    pub rule: &'static str,
    pub confidence: Confidence,
    pub applies: Said,
    pub sources: Vec<SourceView>,
    /// Of a Verified rule, where and when each figure was checked; of a Profile one, the figures the profile sets.
    pub figures: Vec<Said>,
}

/// The rules that name a source, each with the message that names it: what the report's Sources page lists.
pub fn cited() -> impl Iterator<Item = (&'static str, &'static str)> {
    ENTRIES.iter().map(|e| (e.rule, e.label))
}

/// The ids of the figures a rule reads; none for a rule that names no source.
pub fn figures_of(rule: &str) -> &'static [&'static str] {
    ENTRIES.iter().find(|e| e.rule == rule).map_or(&[], |e| e.figures)
}

fn source(id: &str) -> &'static Source {
    SOURCES.iter().find(|s| s.id == id).unwrap_or_else(|| panic!("the source {id:?} is not in SOURCES"))
}

/// The citation of a rule with no profile in force: its sources and where it applies, or the placeholder notice when
/// none is recorded.
pub fn citation(rule: &'static str) -> Citation {
    cite_in(FIGURES, rule, &[])
}

/// The citation of a rule read against `figures`, when the profile in force sets the figures `overridden` (ids).
pub(crate) fn cite_in(figures: &[Figure], rule: &'static str, overridden: &[&'static str]) -> Citation {
    let named = |id: &str| figures.iter().find(|f| f.id == id).unwrap_or_else(|| panic!("the figure {id:?} is not in FIGURES"));
    let entry = ENTRIES.iter().find(|e| e.rule == rule);
    // Every figure the rule reads, with its check; none when it reads none, or one is not checked.
    let checked: Option<Vec<Said>> = entry
        .filter(|e| !e.figures.is_empty())
        .and_then(|e| e.figures.iter().map(|id| named(id)).map(|f| f.verified.as_ref().map(|v| checked_line(f, v))).collect());
    let (confidence, figures) = match (entry, checked) {
        _ if !overridden.is_empty() => {
            let set = |id: &&'static str| Said::new("src-figure-profile").with("figure", Arg::Msg(named(id).label));
            (Confidence::Profile, overridden.iter().map(set).collect())
        }
        (None, _) => (Confidence::Placeholder, Vec::new()),
        (Some(_), Some(lines)) => (Confidence::Verified, lines),
        (Some(_), None) => (Confidence::Unchecked, Vec::new()),
    };
    let by_profile = confidence == Confidence::Profile;
    let applies = match entry {
        // The entry's words compare CityLoom's own figures with the source, so they say that they are not the profile's.
        Some(e) if by_profile => Said::new("src-applies-profile-cited").with("applies", Arg::Msg(e.applies)),
        Some(e) => Said::new(e.applies),
        None if by_profile => Said::new("src-applies-profile"),
        None => Said::new("src-applies-placeholder"),
    };
    let sources = entry.map_or(&[][..], |e| e.sources).iter().map(|id| {
        let s = source(id);
        SourceView { title: s.title, publisher: s.publisher, jurisdiction: Said::new(s.jurisdiction), url: s.url }
    });
    Citation { rule, confidence, applies, sources: sources.collect(), figures }
}

/// The titles of the documents the Verified figures of `rule` were checked against, each once, in figure order; none
/// for a rule that reads no figure or none checked.
pub(crate) fn verified_sources(figures: &[Figure], rule: &str) -> Vec<&'static str> {
    let mut titles: Vec<&'static str> = Vec::new();
    for id in figures_of(rule) {
        if let Some(v) = figures.iter().find(|f| f.id == *id).and_then(|f| f.verified) {
            let title = source(v.source).title;
            if !titles.contains(&title) {
                titles.push(title);
            }
        }
    }
    titles
}

/// A checked figure: its value in the document, where it stands there and the day it was checked.
fn checked_line(f: &Figure, v: &Verification) -> Said {
    let value = match v.value {
        Value::Length(mm) => Arg::Length(mm),
        Value::Speed(kmh) => Arg::Said(Box::new(Said::new("src-value-speed").with("kmh", Arg::Num(kmh)))),
        Value::Area(mm2) => Arg::Area(mm2),
        Value::Pace(mm_s) => Arg::Said(Box::new(Said::new("src-value-pace").with("length", Arg::Length(mm_s)))),
        Value::Seconds(s) => Arg::Said(Box::new(Said::new("src-value-seconds").with("seconds", Arg::Num(s)))),
        Value::Angle(deg) => Arg::Said(Box::new(Said::new("src-value-angle").with("degrees", Arg::Num(deg)))),
        Value::Number(n) => Arg::Num(n),
    };
    Said::new("src-figure-verified")
        .with("figure", Arg::Msg(f.label))
        .with("value", value)
        .with("title", Arg::Text(source(v.source).title.into()))
        .with("place", Arg::Said(Box::new(place_said(v.place))))
        .with("date", Arg::Said(Box::new(day_said(v.checked))))
}

/// The title of the document `id` of `SOURCES`.
pub fn title_of(id: &str) -> &'static str {
    source(id).title
}

/// Where in its document a figure stands, in words: "§ 5.4.3", "table 8.8–1".
pub fn place_said(place: Place) -> Said {
    let (key, number) = match place {
        Place::Section(n) => ("src-place-section", n),
        Place::Table(n) => ("src-place-table", n),
        Place::Drawing(n) => ("src-place-drawing", n),
        Place::Dimensions => return Said::new("src-place-dimensions"),
    };
    Said::new(key).with("number", Arg::Text(number.into()))
}

/// A day in words.
pub fn day_said(day: Day) -> Said {
    // The year is text, so that it is not grouped as a number.
    Said::new("src-date").with("year", Arg::Text(day.year.to_string())).with("month", Arg::Num(day.month.into())).with("day", Arg::Num(day.day.into()))
}

/// One source in words.
#[derive(Debug, PartialEq, Eq)]
pub struct NoteSource {
    /// Publisher, title and jurisdiction.
    pub text: String,
    pub url: Option<&'static str>,
    /// What the link is called for a screen reader, which says that it opens another tab.
    pub open: String,
}

/// A rule's sources in the page's language, ready to draw. Whatever draws it (a view, the report) reads this.
#[derive(Debug, PartialEq, Eq)]
pub struct Note {
    pub confidence: Confidence,
    /// `Source: placeholder, no source`.
    pub summary: String,
    pub applies: String,
    /// One line for each figure checked, or set by the profile.
    pub figures: Vec<String>,
    pub sources: Vec<NoteSource>,
}

/// The words of a rule's citation; watched, so a view is drawn again when the language changes.
/// `overridden` is the ids of the figures of the rule that the standards profile in force sets.
pub fn note(rule: &'static str, overridden: &[&'static str], i18n: &I18n, units: Units) -> Note {
    note_from(FIGURES, rule, overridden, i18n, units)
}

/// The same, read against a table of figures of the caller's.
pub(crate) fn note_from(figures: &[Figure], rule: &'static str, overridden: &[&'static str], i18n: &I18n, units: Units) -> Note {
    words(&cite_in(figures, rule, overridden), &|key, args| i18n.tr(key, args), &|said| say(i18n, units, said))
}

/// The words of a rule's citation for a command (the report): nothing is watched. `overridden` as for `note`.
pub fn note_now(rule: &'static str, overridden: &[&'static str], i18n: &I18n, units: Units) -> Note {
    words(&cite_in(FIGURES, rule, overridden), &|key, args| i18n.tr_now(key, args), &|said| say_now(i18n, units, said))
}

fn words(c: &Citation, tr: &dyn Fn(&str, &Args) -> String, said: &dyn Fn(&Said) -> String) -> Note {
    let status = tr(c.confidence.key(), &Args::new());
    Note {
        confidence: c.confidence,
        summary: tr("src-summary", &Args::new().str("status", status)),
        applies: said(&c.applies),
        figures: c.figures.iter().map(said).collect(),
        sources: c
            .sources
            .iter()
            .map(|s| NoteSource {
                text: tr("src-source", &Args::new().str("publisher", s.publisher).str("title", s.title).str("jurisdiction", said(&s.jurisdiction))),
                url: s.url,
                open: tr("src-open-label", &Args::new().str("title", s.title)),
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rule_without_an_entry_is_a_placeholder_with_no_source() {
        let c = citation("green-spacing");
        assert_eq!(c.confidence, Confidence::Placeholder);
        assert!(c.sources.is_empty());
        assert_eq!(c.applies, Said::new("src-applies-placeholder"));
    }

    #[test]
    fn a_rule_with_an_entry_names_its_sources_and_says_they_are_not_checked() {
        let c = citation("transition-room");
        assert_eq!(c.confidence, Confidence::Unchecked);
        assert_eq!(c.sources.len(), 1);
        assert_eq!(c.sources[0].publisher, "Regional Municipality of York");
        assert_eq!(c.sources[0].jurisdiction, Said::new("src-jurisdiction-ca"));
    }

    #[test]
    fn every_entry_cites_sources_that_exist_and_is_listed_once() {
        for (i, e) in ENTRIES.iter().enumerate() {
            assert!(!e.sources.is_empty(), "{} names no source: leave it out and it is a placeholder", e.rule);
            for id in e.sources {
                assert!(SOURCES.iter().any(|s| s.id == *id), "{} cites {id}, which is not in SOURCES", e.rule);
            }
            assert!(ENTRIES[..i].iter().all(|o| o.rule != e.rule), "{} is listed twice", e.rule);
        }
        for (i, s) in SOURCES.iter().enumerate() {
            assert!(SOURCES[..i].iter().all(|o| o.id != s.id), "{} is listed twice", s.id);
            assert!(
                ["src-jurisdiction-ca", "src-jurisdiction-qc", "src-jurisdiction-mtl", "src-jurisdiction-none"].contains(&s.jurisdiction),
                "{}: unknown jurisdiction {}",
                s.id,
                s.jurisdiction
            );
            assert!(s.url.is_none_or(|u| u.starts_with("https://")), "{}: a link must be https", s.id);
        }
    }

    #[test]
    fn a_note_is_worded_in_both_languages_and_a_placeholder_says_so() {
        for locale in [cityloom_util_text_model::i18n::Locale::En, cityloom_util_text_model::i18n::Locale::FrCa] {
            let i18n = cityloom_util_text_model::word_testing::i18n_for(locale);
            let placeholder = note("green-spacing", &[], &i18n, Units::Metres);
            assert!(placeholder.sources.is_empty() && !placeholder.summary.is_empty() && !placeholder.applies.is_empty());
            let cited = note("lane-drop", &[], &i18n, Units::Metres);
            assert_eq!(cited.sources.len(), 1);
            assert!(cited.sources[0].text.contains("Regional Municipality of York"));
            assert!(cited.sources[0].open.contains("Design Standard DS-100"));
            assert!(i18n.missing().is_empty(), "{:?}", i18n.missing());
        }
        let en = cityloom_util_text_model::word_testing::i18n_for(cityloom_util_text_model::i18n::Locale::En);
        assert_eq!(note("green-spacing", &[], &en, Units::Metres).summary, "Source: placeholder, no source");
    }

    #[test]
    fn the_checks_the_mtq_speaks_to_cite_the_chapter_they_were_read_in() {
        // The two clearances were checked against Tome I on 2026-12-21 (CLM-111); the others are not yet.
        for (rule, chapter, confidence) in [
            ("curb-bike", "chapitre 15", Confidence::Verified),
            ("curb-crossing", "chapitre 14", Confidence::Verified),
            ("curb-near", "chapitre 14", Confidence::Verified),
            ("crossing", "chapitre 8", Confidence::Unchecked),
            ("green-sightline", "chapitre 7", Confidence::Unchecked),
        ] {
            let c = citation(rule);
            assert_eq!(c.confidence, confidence, "{rule}");
            assert!(!c.sources.is_empty() && c.sources[0].title.contains(chapter) && c.sources[0].publisher.contains("Transports du Québec"), "{rule}");
        }
    }

    #[test]
    fn the_clearances_are_recorded_against_the_sections_of_tome_i_they_were_checked_in() {
        let day = Day { year: 2026, month: 12, day: 21 };
        let at = |id: &str| FIGURES.iter().find(|f| f.id == id).and_then(|f| f.verified);
        assert_eq!(
            at("crossing-clearance"),
            Some(Verification { source: "mtq-t1-c14", place: Place::Section("14.3.2.1"), value: Value::Length(5000), checked: day })
        );
        assert_eq!(at("door-buffer"), Some(Verification { source: "mtq-t1-c15", place: Place::Section("15.4.2.2"), value: Value::Length(500), checked: day }));
    }

    #[test]
    fn the_atlas_measures_cite_the_toolbox_as_the_source_of_their_names_only() {
        let c = citation("atlas-measure");
        assert_eq!(c.confidence, Confidence::Unchecked);
        assert_eq!(c.applies, Said::new("src-applies-atlas"));
        assert_eq!(c.sources.len(), 1);
        assert_eq!((c.sources[0].publisher, c.sources[0].url), ("Marron Institute", Some("https://tpa.transitcosts.com/atlas/toolbox")));
    }

    #[test]
    fn a_rule_the_ville_de_montreal_speaks_to_links_its_sheet() {
        let c = citation("calming-passage");
        assert_eq!(c.confidence, Confidence::Unchecked);
        assert_eq!(c.sources.len(), 1);
        assert_eq!(c.sources[0].publisher, "Ville de Montréal");
        assert_eq!(c.sources[0].url, Some("https://montreal-amenagement-rues.powerappsportals.com/Types/Velorue/"));
        assert_eq!(c.sources[0].jurisdiction, Said::new("src-jurisdiction-mtl"));
        assert!(citation("curb-bike").sources.iter().any(|s| s.publisher == "Ville de Montréal"));
    }

    #[test]
    fn the_checks_the_ville_de_montreal_speaks_to_cite_its_sheet_with_a_link() {
        for (rule, sheet) in [
            ("curb-crossing", "Dégagement visuel"),
            ("curb-near", "Dégagement visuel"),
            ("curb-bike", "Largeur de voies"),
            ("curb-sidewalk", "Café-terrasse"),
            ("green-sightline", "Hauteur des plantations"),
            ("green-clear-path", "corridors piétons"),
            ("access", "corridors piétons"),
            ("crossing", "Îlot refuge"),
            ("stop-length", "Arrêt d'autobus"),
            ("stop-width", "Arrêt d'autobus"),
            ("stop-bike", "Arrêt d'autobus"),
            ("calming-length", "Trottoir et piste cyclable traversants"),
        ] {
            let c = citation(rule);
            // The MTQ's clearances are checked; the Ville de Montréal's sheets are not.
            let verified = ["curb-crossing", "curb-near", "curb-bike"].contains(&rule);
            assert_eq!(c.confidence, if verified { Confidence::Verified } else { Confidence::Unchecked }, "{rule}");
            let s = c.sources.iter().find(|s| s.title.contains(sheet)).unwrap_or_else(|| panic!("{rule} does not cite {sheet}"));
            assert!(s.url.is_some_and(|u| u.starts_with("https://montreal-amenagement-rues.powerappsportals.com/")), "{rule}");
        }
    }

    const CHECKED: Day = Day { year: 2026, month: 12, day: 1 };

    /// `FIGURES` with the figures `ids` checked, each against `source`.
    fn checked(ids: &[&str], source: &'static str, value: Value) -> Vec<Figure> {
        let verification = Verification { source, place: Place::Section("15.4.2.2"), value, checked: CHECKED };
        FIGURES.iter().map(|f| Figure { verified: ids.contains(&f.id).then_some(verification), ..*f }).collect()
    }

    const TABLE: [&str; 6] = ["table-min", "plateau-min", "ramp", "chicane-buildout", "chicane-gap", "filter-min"];

    #[test]
    fn a_rule_is_verified_only_when_every_figure_it_reads_is() {
        let some = checked(&TABLE[..5], "mtl-traversant", Value::Length(6_000));
        assert_eq!(cite_in(&some, "calming-length", &[]).confidence, Confidence::Unchecked);
        assert!(cite_in(&some, "calming-length", &[]).figures.is_empty());
        let all = checked(&TABLE, "mtl-traversant", Value::Length(6_000));
        let c = cite_in(&all, "calming-length", &[]);
        assert_eq!((c.confidence, c.figures.len(), c.sources.len()), (Confidence::Verified, 6, 1));
    }

    #[test]
    fn a_rule_that_names_no_figure_or_no_source_is_never_verified() {
        let every: Vec<&str> = FIGURES.iter().map(|f| f.id).collect();
        let all = checked(&every, "mtq-t1-c15", Value::Number(1));
        assert_eq!(cite_in(&all, "curb-bike", &[]).confidence, Confidence::Verified);
        assert_eq!(cite_in(&all, "lane-drop", &[]).confidence, Confidence::Unchecked);
        assert_eq!(cite_in(&all, "green-spacing", &[]).confidence, Confidence::Placeholder);
    }

    #[test]
    fn a_rule_whose_figure_the_profile_sets_is_the_profiles_whatever_was_checked() {
        let all = checked(&["door-buffer"], "mtq-t1-c15", Value::Length(500));
        for figures in [FIGURES, &all[..]] {
            let c = cite_in(figures, "curb-bike", &["door-buffer"]);
            assert_eq!(c.confidence, Confidence::Profile);
            assert_eq!(c.figures, [Said::new("src-figure-profile").with("figure", Arg::Msg("standards-field-door-buffer"))]);
            assert_eq!(c.sources.len(), 3, "its sources are still named");
        }
        // A rule with no source is the profile's too, and no longer says that the figure is a placeholder of CityLoom's.
        let c = cite_in(FIGURES, "green-spacing", &["tree-spacing-s", "tree-spacing-l"]);
        assert_eq!((c.confidence, c.figures.len()), (Confidence::Profile, 2));
        assert_eq!(c.applies, Said::new("src-applies-profile"));
    }

    /// The rules Verified by `figures` whose words still call a figure a placeholder, in either language.
    fn called_placeholders(figures: &[Figure]) -> Vec<&'static str> {
        use cityloom_util_text_model::i18n::Locale;
        let says = |rule, locale, word: &str| {
            let n = note_from(figures, rule, &[], &cityloom_util_text_model::word_testing::i18n_for(locale), Units::Metres);
            n.confidence == Confidence::Verified && n.applies.to_lowercase().contains(word)
        };
        cited().map(|(rule, _)| rule).filter(|&rule| says(rule, Locale::En, "placeholder") || says(rule, Locale::FrCa, "provisoire")).collect()
    }

    #[test]
    fn the_words_of_a_verified_rule_do_not_call_its_figures_placeholders() {
        assert_eq!(called_placeholders(FIGURES), [""; 0], "these are Verified: write their src-applies-* message again, in both languages");
        // The check itself finds such words: a refuge island's say that its figures are placeholders, a door buffer's do not.
        let all = checked(&["crossing-stage", "refuge-island", "refuge-road", "door-buffer"], "mtq-t1-c15", Value::Number(1));
        assert_eq!(called_placeholders(&all), ["crossing"]);
    }

    #[test]
    fn a_verified_note_gives_the_value_the_document_the_section_and_the_day_in_both_languages() {
        let figures = checked(&["door-buffer"], "mtq-t1-c15", Value::Length(500));
        let words = |locale| {
            let i18n = cityloom_util_text_model::word_testing::i18n_for(locale);
            let n = note_from(&figures, "curb-bike", &[], &i18n, Units::Metres);
            assert!(i18n.missing().is_empty(), "{:?}", i18n.missing());
            (n.summary, n.figures)
        };
        let title = "Conception routière, Tome I, chapitre 15, Voies cyclables (2026-06-15)";
        let (summary, lines) = words(cityloom_util_text_model::i18n::Locale::En);
        assert_eq!(summary, "Source: named, figures verified");
        assert_eq!(lines.len(), 1);
        assert!(lines[0].ends_with(&format!("{title}, § 15.4.2.2; checked on December 1, 2026")), "{}", lines[0]);
        let (summary, lines) = words(cityloom_util_text_model::i18n::Locale::FrCa);
        assert_eq!(summary, "Source\u{a0}: citée, chiffres vérifiés");
        assert!(lines[0].ends_with(&format!("{title}, § 15.4.2.2; vérifié le 1er décembre 2026")), "{}", lines[0]);
    }

    #[test]
    fn every_place_and_every_kind_of_value_is_worded_in_both_languages() {
        for (locale, table, drawing) in [
            (cityloom_util_text_model::i18n::Locale::En, "table 8.10–1", "standard drawing 002"),
            (cityloom_util_text_model::i18n::Locale::FrCa, "tableau 8.10–1", "dessin normalisé 002"),
        ] {
            let i18n = cityloom_util_text_model::word_testing::i18n_for(locale);
            let line = |place, value| {
                let mut figures = checked(&["door-buffer"], "mtq-t1-c15", value);
                figures.iter_mut().filter_map(|f| f.verified.as_mut()).for_each(|v| v.place = place);
                note_from(&figures, "curb-bike", &[], &i18n, Units::Metres).figures.concat()
            };
            assert!(line(Place::Table("8.10–1"), Value::Speed(50)).contains(table));
            assert!(line(Place::Drawing("002"), Value::Speed(50)).contains(drawing));
            assert!(line(Place::Section("1"), Value::Speed(50)).contains("50\u{a0}km/h"));
            assert!(line(Place::Section("1"), Value::Area(3_500_000)).contains("m²"));
            assert!(line(Place::Section("1"), Value::Number(155)).contains("155"));
            assert!(line(Place::Section("1"), Value::Pace(1_000)).contains("m/s"));
            assert!(line(Place::Section("1"), Value::Seconds(120)).contains("120\u{a0}s"));
            assert!(line(Place::Section("1"), Value::Angle(10)).contains("10°"));
            assert!(i18n.missing().is_empty(), "{:?}", i18n.missing());
        }
    }

    #[test]
    fn a_profile_note_names_the_figures_it_sets_in_both_languages() {
        for (locale, status) in [
            (cityloom_util_text_model::i18n::Locale::En, "set by the standards profile"),
            (cityloom_util_text_model::i18n::Locale::FrCa, "fixés par le profil de normes"),
        ] {
            let i18n = cityloom_util_text_model::word_testing::i18n_for(locale);
            let n = note("calming-length", &["ramp", "table-min"], &i18n, Units::Metres);
            assert!(n.summary.contains(status), "{}", n.summary);
            assert_eq!(n.figures.len(), 2);
            for (line, label) in n.figures.iter().zip(["standards-field-ramp", "standards-field-table-min"]) {
                assert!(line.starts_with(&i18n.tr(label, &Args::new())), "{line}");
            }
            assert!(i18n.missing().is_empty(), "{:?}", i18n.missing());
        }
    }

    #[test]
    fn every_figure_is_listed_once_is_named_in_both_languages_and_the_rules_name_only_those() {
        for (i, f) in FIGURES.iter().enumerate() {
            assert!(FIGURES[..i].iter().all(|o| o.id != f.id), "{} is listed twice", f.id);
            for locale in [cityloom_util_text_model::i18n::Locale::En, cityloom_util_text_model::i18n::Locale::FrCa] {
                let i18n = cityloom_util_text_model::word_testing::i18n_for(locale);
                i18n.tr(f.label, &Args::new());
                assert!(i18n.missing().is_empty(), "{}: {:?}", f.id, i18n.missing());
            }
            if let Some(v) = f.verified {
                assert!((1..=12).contains(&v.checked.month) && (1..=31).contains(&v.checked.day) && v.checked.year >= 2026, "{}: {:?}", f.id, v.checked);
            }
        }
        for e in ENTRIES {
            for id in e.figures {
                let f = FIGURES.iter().find(|f| f.id == *id).unwrap_or_else(|| panic!("{} reads {id}, which is not in FIGURES", e.rule));
                assert!(f.verified.is_none_or(|v| e.sources.contains(&v.source)), "{id} was checked against a document {} does not cite", e.rule);
            }
        }
    }
}
