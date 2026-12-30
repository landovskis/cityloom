//! The document the resident's edits are kept in: one for the whole metro area, its records keyed by the keys of
//! `city::keys`, so an edit follows its place whichever area or tile the place is read from.

use std::collections::{BTreeMap, BTreeSet};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::junction::model::State;
use crate::street::model::Street;
use cityloom_util_design_model::claims::{Choice, ClaimKind};

use super::scenario::Scenarios;

/// The shape of the document. Raised when the shape changes. What a document with no zone is written as.
pub const VERSION: u32 = 5;
/// What a document is written as while a street record holds zones: a build that does not know zones treats it as
/// a newer document and neither reads nor writes it, rather than dropping the zones on its next write.
pub const ZONES_VERSION: u32 = 6;
/// What a document is written as while a street record holds a speed limit (a number, or `null` for a road with
/// none): a build that does not know speeds treats it as a newer document and leaves it alone.
pub const SPEED_VERSION: u32 = 7;
/// What a document is written as while a street record holds curbside uses: a build that does not know them treats
/// it as a newer document and leaves it alone.
pub const CURB_VERSION: u32 = 8;
/// What a document is written as while a street record holds transit stops: a build that does not know them treats
/// it as a newer document and leaves it alone.
pub const STOP_VERSION: u32 = CURB_VERSION + 1;
/// What a document is written as while a junction record holds a signal plan the person edited (`State.signal_plan`):
/// a build that does not know it treats the document as a newer one and leaves it alone, rather than dropping the plan
/// on its next write. A junction record with no such plan reads as the suggested plan, with every `Arm.timing` kept.
pub const SIGNAL_VERSION: u32 = STOP_VERSION + 1;
/// What a document is written as while a street record holds green infrastructure (trees, beds, rain gardens,
/// bioswales): a build that does not know them treats it as a newer document and leaves it alone, rather than
/// dropping the elements on its next write.
pub const GREEN_VERSION: u32 = SIGNAL_VERSION + 1;
/// What a document is written as while a street record holds raised tables or crossings (`Street.calming`): a build
/// that does not know them treats the document as a newer one and leaves it alone.
pub const CALMING_VERSION: u32 = GREEN_VERSION + 1;
/// What a document is written as while a zone of a street record has a speed limit of its own (`Zone.speed`, written as
/// the zone's `speed_kmh`): a build that does not know it treats the document as a newer one and leaves it alone,
/// rather than dropping the speed on its next write.
pub const ZONE_SPEED_VERSION: u32 = CALMING_VERSION + 1;
/// What a document is written as while a street record holds a chicane (a `Street.calming` element of the kind
/// `chicane`): an older build would fail to read the kind and drop the element on its next write, so it must treat the
/// document as a newer one. Tables and crossings alone keep `CALMING_VERSION`.
pub const CHICANE_VERSION: u32 = ZONE_SPEED_VERSION + 1;
/// The newest version this build reads.
/// What a document is written as while a street record holds a modal filter (a `Street.calming` element of the kind
/// `modal_filter`): a build before it fails to read the kind, so it must treat the document as a newer one. Chicanes,
/// tables and crossings alone keep their own versions.
pub const FILTER_VERSION: u32 = CHICANE_VERSION + 1;
/// What a document is written as while a street or junction record keeps scenarios (`scenarios`, named alternative
/// designs beside the record's own, the baseline): a build that does not know them would drop them on its next write,
/// so it must treat the document as a newer one. A record without them is as before.
pub const SCENARIO_VERSION: u32 = FILTER_VERSION + 1;
/// What a document is written as while a street or junction record carries the importer it was made against (`import`):
/// a build that does not know the stamp would write records back without it, which this build then discards, so it
/// must treat the document as a newer one.
pub const IMPORT_STAMP_VERSION: u32 = SCENARIO_VERSION + 1;
/// What a document is written as while a junction record (its own state or a scenario's) holds a crossing on call
/// (`Arm.calls`, #60): a build that does not know it would drop the calls on its next write, so it must treat the
/// document as a newer one. A junction with no crossing on call is written as before.
pub const CALLS_VERSION: u32 = IMPORT_STAMP_VERSION + 1;
/// What a document is written as while a junction record (its own state or a scenario's) holds a crossing on call with
/// passive detection (`Arm.detection`, CLM-17): a build that does not know it would read the crossing as a push button
/// and drop the detection on its next write, so it must treat the document as a newer one. A junction whose crossings
/// on call all have push buttons is written as before.
pub const DETECTION_VERSION: u32 = CALLS_VERSION + 1;
/// What a document is written as while a junction record (its own state or a scenario's) holds an actuated street
/// (`Arm.actuation`, CLM-12): a build that does not know it would run the street's phase on recall and drop its
/// settings on its next write, so it must treat the document as a newer one. A junction with every street on recall is
/// written as before.
pub const ACTUATION_VERSION: u32 = DETECTION_VERSION + 1;
/// What a document is written as while a junction record (its own state or a scenario's) holds a bike movement on
/// detection (`Arm.cyclists`, CLM-13): a build that does not know it would run the movement on recall and drop its
/// cyclists on its next write, so it must treat the document as a newer one. A junction with every bike movement on
/// recall is written as before.
pub const BICYCLE_VERSION: u32 = ACTUATION_VERSION + 1;
/// What a document is written as while a junction record (its own state or a scenario's) holds a street given transit
/// priority (`Arm.transit_priority`, CLM-14): a build that does not know it would give the buses nothing and drop the
/// priority on its next write, so it must treat the document as a newer one. A junction with no street given priority
/// is written as before.
pub const TRANSIT_VERSION: u32 = BICYCLE_VERSION + 1;
/// What a document is written as while a junction record (its own state or a scenario's) holds a street with emergency
/// vehicle pre-emption on (`Arm.preemption`, CLM-15): a build that does not know it would pre-empt nothing and drop it
/// on its next write, so it must treat the document as a newer one. A junction with no street given pre-emption is
/// written as before.
pub const PREEMPTION_VERSION: u32 = TRANSIT_VERSION + 1;
/// What a document is written as while a junction record (its own state or a scenario's) holds time-of-day plans or a
/// schedule (`State.plans`, `State.schedule`, CLM-16): a build that does not know them would run the default plan all
/// week and drop them on its next write, so it must treat the document as a newer one. A junction with its default
/// plan alone is written as before.
pub const PLANS_VERSION: u32 = PREEMPTION_VERSION + 1;
/// What a document is written as while a street record (its own street, or a scenario's design) is `pieces_sourced` or holds a
/// piece, in its section or a zone's, with the OpenStreetMap it was read from (`Street.pieces_sourced`, `Segment.source`,
/// CLM-179): a build that does not know them would drop the sources on its next write, so it must treat the document as
/// a newer one. A street with none is written as before.
pub const SOURCE_VERSION: u32 = PLANS_VERSION + 1;
/// What a document is written as while a street or junction record (its baseline or a scenario) keeps the claims the
/// advocate chose (`claims`, CLM-121): a build that does not know them would drop them on its next write, so it must
/// treat the document as a newer one. A record with no choice is written as before.
pub const CLAIMS_VERSION: u32 = SOURCE_VERSION + 1;
/// What a document is written as while a street record (its own street, or a scenario's design) says that a person gave
/// its painted bike lanes their curb (`Street.curb_chosen`): a build that does not know it would drop it on its next
/// write, and the street would then be taken for one nobody changed, so it must treat the document as a newer one. A
/// street without it is written as before.
pub const CHOSEN_CURB_VERSION: u32 = CLAIMS_VERSION + 1;
/// What a document is written as while a street or junction record's choice of claims (its baseline's or a scenario's)
/// keeps a copy of the transit figures or chooses a transit claim (CLM-145): a build that does not know them cannot read
/// such a record, so it must treat the document as a newer one. Other choices are written as before.
pub const TRANSIT_CLAIMS_VERSION: u32 = CHOSEN_CURB_VERSION + 1;
pub const NEWEST: u32 = TRANSIT_CLAIMS_VERSION;
/// A record made against an importer older than this (or against none, as before the stamp) is stale: it is never
/// applied, listed or sent, put back from an archive, or restored from a milestone. A fixed cutoff, not the current
/// importer version: raising it discards everyone's edits again, so it is a decision, not a side effect of an
/// importer bump. Raising it also needs a new `shell-edits-cleared` wording: the current text names the rebuild that
/// set this cutoff.
pub const STALE_BEFORE_IMPORT: u32 = 11;

/// The staleness rule, kept once: a record is stale when its import stamp is none (as before the stamp) or below
/// `STALE_BEFORE_IMPORT`.
fn stale_import(import: Option<u64>) -> bool {
    import.is_none_or(|v| v < u64::from(STALE_BEFORE_IMPORT))
}

/// Whether a street or junction record, as JSON, is stale: its `import` is not a number of at least
/// `STALE_BEFORE_IMPORT`. A test keeps `is_stale_record` in agreement.
pub fn is_stale(record: &Value) -> bool {
    stale_import(record.get("import").and_then(Value::as_u64))
}

/// A typed street or junction record's import stamp, so the staleness rule reads the field rather than the JSON.
pub trait Stamped {
    fn import(&self) -> Option<u32>;
}

impl Stamped for StreetRecord {
    fn import(&self) -> Option<u32> {
        self.import
    }
}

impl Stamped for JunctionRecord {
    fn import(&self) -> Option<u32> {
        self.import
    }
}

/// The same rule as `is_stale` for a typed street or junction record.
pub fn is_stale_record(record: &impl Stamped) -> bool {
    stale_import(record.import().map(u64::from))
}
/// Where the document is kept.
pub const EDITS_KEY: &str = "cityloom-edits";
/// Where a document that could not be read is copied before the first write replaces it.
pub const DAMAGED_KEY: &str = "cityloom-edits-damaged";

/// An edited street: what it was made from (for matching it again) and the street itself.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StreetRecord {
    /// The OpenStreetMap ways the road was made from.
    pub ways: BTreeSet<i64>,
    /// The OpenStreetMap nodes of both its end junctions.
    pub nodes: BTreeSet<i64>,
    /// For each end that is an OpenStreetMap node, by that end's key node (its smallest), the way the street
    /// leaves it in whole degrees clockwise from north: which piece of a way the edit was made on.
    pub leaving: BTreeMap<i64, i32>,
    pub street: Street,
    /// Alternative designs of the street; `street` is the baseline.
    #[serde(default, skip_serializing_if = "Scenarios::is_empty")]
    pub scenarios: Scenarios<Street>,
    /// The claims the advocate chose for the baseline (`cityloom_util_design_model::claims`); none where they never chose.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claims: Option<cityloom_util_design_model::claims::Choice>,
    /// The `IMPORTER_VERSION` of the network the place came from; none in a record from before importer 11, which is
    /// stale.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub import: Option<u32>,
}

/// The street at an arm of a junction, as the record names it: its key where it has one, the ways it was made
/// from and the way it leaves the junction (whole degrees clockwise from north), so that the arm finds its street
/// again among those at the junction when the street's key changes (it is cut by another area's box, say).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ArmStreet {
    pub key: Option<String>,
    pub ways: BTreeSet<i64>,
    pub leaving: i32,
}

/// An edited junction: the nodes it was made from, its state (each arm's `edge` stored as 0) and the street at
/// each arm.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JunctionRecord {
    pub nodes: BTreeSet<i64>,
    pub state: State,
    /// Arm uid to the street it carries.
    pub arm_streets: BTreeMap<u32, ArmStreet>,
    /// Alternative states of the junction; `state` is the baseline.
    #[serde(default, skip_serializing_if = "Scenarios::is_empty")]
    pub scenarios: Scenarios<State>,
    /// The claims the advocate chose for the baseline (`cityloom_util_design_model::claims`); none where they never chose.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claims: Option<cityloom_util_design_model::claims::Choice>,
    /// The `IMPORTER_VERSION` of the network the place came from; none in a record from before importer 11, which is
    /// stale.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub import: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Edits {
    pub version: u32,
    pub streets: BTreeMap<String, StreetRecord>,
    pub junctions: BTreeMap<String, JunctionRecord>,
}

impl Edits {
    /// An empty document of the current version.
    pub fn new() -> Self {
        Edits { version: VERSION, ..Edits::default() }
    }

    /// The version the document is written as: the first that applies of `TRANSIT_CLAIMS_VERSION` (a record's choice of
    /// claims keeps a transit copy or a transit claim), `CHOSEN_CURB_VERSION` (a street record says
    /// the curb of its bike lanes was chosen), `CLAIMS_VERSION` (a record keeps a choice of claims), `SOURCE_VERSION` (a street record holds a
    /// sourced street or a piece with its source), `PLANS_VERSION` (a junction record holds
    /// time-of-day plans or a schedule), `PREEMPTION_VERSION` (a junction record holds a street with pre-emption on), `TRANSIT_VERSION` (a junction record holds a street given transit priority), `BICYCLE_VERSION` (a junction record holds a bike movement on detection), `ACTUATION_VERSION` (a junction record holds an actuated street), `DETECTION_VERSION` (a junction record holds a crossing with passive detection), `CALLS_VERSION` (a junction record holds a crossing on call), `IMPORT_STAMP_VERSION` (a street or junction record carries an import stamp),
    /// `SCENARIO_VERSION` (one keeps scenarios), `FILTER_VERSION` (a street record holds a modal filter),
    /// `CHICANE_VERSION` (a chicane), `ZONE_SPEED_VERSION` (a zone has a speed of its own), `CALMING_VERSION` (raised
    /// tables or crossings), `GREEN_VERSION` (green infrastructure), `SIGNAL_VERSION` (a junction's edited signal plan),
    /// `STOP_VERSION` (transit stops), `CURB_VERSION` (curbside uses), `SPEED_VERSION` (a speed, set or decided to have
    /// none), `ZONES_VERSION` (zones), else `VERSION`. Never below `IMPORT_STAMP_VERSION` once the document was at it
    /// (`written_as`).
    pub fn written_version(&self) -> u32 {
        let zones = self.streets.values().any(|r| !r.street.zones.is_empty());
        let speed = self.streets.values().any(|r| !r.street.speed.is_undecided());
        let curb = self.streets.values().any(|r| !r.street.curb.is_empty());
        let stops = self.streets.values().any(|r| !r.street.stops.is_empty());
        let signal = self.junctions.values().any(|r| r.state.signal_plan.is_some());
        let green = self.streets.values().any(|r| !r.street.green.is_empty());
        let calming = self.streets.values().any(|r| !r.street.calming.is_empty());
        let zone_speed = self.streets.values().any(|r| r.street.zones.iter().any(|z| !z.speed.is_undecided()));
        let chicane = self.streets.values().any(|r| r.street.calming.iter().any(|c| c.kind == crate::street::model::CalmingKind::Chicane));
        let filter = self.streets.values().any(|r| r.street.calming.iter().any(|c| c.kind == crate::street::model::CalmingKind::ModalFilter));
        let scenarios = self.streets.values().any(|r| !r.scenarios.is_empty()) || self.junctions.values().any(|r| !r.scenarios.is_empty());
        let import = self.streets.values().any(|r| r.import.is_some()) || self.junctions.values().any(|r| r.import.is_some());
        let on_call = |s: &State| s.arms.iter().any(|a| a.calls.is_some());
        let calls = self.junctions.values().any(|r| on_call(&r.state) || r.scenarios.iter().any(|sc| on_call(&sc.design)));
        let passive = |s: &State| s.arms.iter().any(|a| !crate::junction::model::calls::detection_of(a).is_push_button());
        let detection = self.junctions.values().any(|r| passive(&r.state) || r.scenarios.iter().any(|sc| passive(&sc.design)));
        let actuated = |s: &State| s.arms.iter().any(|a| a.actuation.is_some());
        let actuation = self.junctions.values().any(|r| actuated(&r.state) || r.scenarios.iter().any(|sc| actuated(&sc.design)));
        let detected = |s: &State| s.arms.iter().any(|a| a.cyclists.is_some());
        let bicycles = self.junctions.values().any(|r| detected(&r.state) || r.scenarios.iter().any(|sc| detected(&sc.design)));
        let given = |s: &State| s.arms.iter().any(|a| a.transit_priority.is_some());
        let transit = self.junctions.values().any(|r| given(&r.state) || r.scenarios.iter().any(|sc| given(&sc.design)));
        let preempting = |s: &State| s.arms.iter().any(|a| a.preemption.is_some());
        let preemption = self.junctions.values().any(|r| preempting(&r.state) || r.scenarios.iter().any(|sc| preempting(&sc.design)));
        let claims = self.streets.values().any(|r| r.claims.is_some() || r.scenarios.iter().any(|sc| sc.claims.is_some()))
            || self.junctions.values().any(|r| r.claims.is_some() || r.scenarios.iter().any(|sc| sc.claims.is_some()));
        let street_choices = self.streets.values().flat_map(|r| r.claims.iter().chain(r.scenarios.iter().filter_map(|sc| sc.claims.as_ref())));
        let junction_choices = self.junctions.values().flat_map(|r| r.claims.iter().chain(r.scenarios.iter().filter_map(|sc| sc.claims.as_ref())));
        let transit_claims = street_choices.chain(junction_choices).any(of_transit);
        let planned = |s: &State| !s.plans.is_empty() || !s.schedule.is_empty();
        let plans = self.junctions.values().any(|r| planned(&r.state) || r.scenarios.iter().any(|sc| planned(&sc.design)));
        let source_of = |s: &crate::street::model::Street| {
            s.pieces_sourced || s.segments.iter().any(|g| g.source.is_some()) || s.zones.iter().any(|z| z.segments.iter().flatten().any(|g| g.source.is_some()))
        };
        let sourced = self.streets.values().any(|r| source_of(&r.street) || r.scenarios.iter().any(|sc| source_of(&sc.design)));
        let chosen_curb = self.streets.values().any(|r| r.street.curb_chosen || r.scenarios.iter().any(|sc| sc.design.curb_chosen));
        written_as(
            self.version.into(),
            import,
            zones,
            speed,
            curb,
            stops,
            signal,
            green,
            calming,
            zone_speed,
            chicane,
            filter,
            scenarios,
            calls,
            detection,
            actuation,
            bicycles,
            transit,
            preemption,
            plans,
            sourced,
            claims,
            chosen_curb,
            transit_claims,
        )
    }

    pub fn to_json(&self) -> String {
        let written = Edits { version: self.written_version(), streets: self.streets.clone(), junctions: self.junctions.clone() };
        serde_json::to_string(&written).expect("the edits serialise")
    }
}

/// The least version a document read or written as `version` is written as again: once it has been at
/// `IMPORT_STAMP_VERSION`, never below it, even with no stamped record left (all discarded, say), or an older build's
/// tab would write unstamped records into it, which this build then discards again.
fn stamp_floor(version: u64) -> u32 {
    if version >= u64::from(IMPORT_STAMP_VERSION) { IMPORT_STAMP_VERSION } else { 0 }
}

/// The version a document last read or held as `held` is written as, from what its records hold (`version_for`), never
/// below `stamp_floor(held)`. The one place the floor is applied, so a writer cannot forget it.
#[allow(clippy::too_many_arguments)]
fn written_as(
    held: u64,
    import: bool,
    zones: bool,
    speed: bool,
    curb: bool,
    stops: bool,
    signal: bool,
    green: bool,
    calming: bool,
    zone_speed: bool,
    chicane: bool,
    filter: bool,
    scenarios: bool,
    calls: bool,
    detection: bool,
    actuation: bool,
    bicycles: bool,
    transit: bool,
    preemption: bool,
    plans: bool,
    sourced: bool,
    claims: bool,
    chosen_curb: bool,
    transit_claims: bool,
) -> u32 {
    version_for(
        import,
        zones,
        speed,
        curb,
        stops,
        signal,
        green,
        calming,
        zone_speed,
        chicane,
        filter,
        scenarios,
        calls,
        detection,
        actuation,
        bicycles,
        transit,
        preemption,
        plans,
        sourced,
        claims,
        chosen_curb,
        transit_claims,
    )
    .max(stamp_floor(held))
}

/// The version a document is written as, from what its street and junction records hold.
#[allow(clippy::too_many_arguments)]
fn version_for(
    import: bool,
    zones: bool,
    speed: bool,
    curb: bool,
    stops: bool,
    signal: bool,
    green: bool,
    calming: bool,
    zone_speed: bool,
    chicane: bool,
    filter: bool,
    scenarios: bool,
    calls: bool,
    detection: bool,
    actuation: bool,
    bicycles: bool,
    transit: bool,
    preemption: bool,
    plans: bool,
    sourced: bool,
    claims: bool,
    chosen_curb: bool,
    transit_claims: bool,
) -> u32 {
    if transit_claims {
        TRANSIT_CLAIMS_VERSION
    } else if chosen_curb {
        CHOSEN_CURB_VERSION
    } else if claims {
        CLAIMS_VERSION
    } else if sourced {
        SOURCE_VERSION
    } else if plans {
        PLANS_VERSION
    } else if preemption {
        PREEMPTION_VERSION
    } else if transit {
        TRANSIT_VERSION
    } else if bicycles {
        BICYCLE_VERSION
    } else if actuation {
        ACTUATION_VERSION
    } else if detection {
        DETECTION_VERSION
    } else if calls {
        CALLS_VERSION
    } else if import {
        IMPORT_STAMP_VERSION
    } else if scenarios {
        SCENARIO_VERSION
    } else if filter {
        FILTER_VERSION
    } else if chicane {
        CHICANE_VERSION
    } else if zone_speed {
        ZONE_SPEED_VERSION
    } else if calming {
        CALMING_VERSION
    } else if green {
        GREEN_VERSION
    } else if signal {
        SIGNAL_VERSION
    } else if stops {
        STOP_VERSION
    } else if curb {
        CURB_VERSION
    } else if speed {
        SPEED_VERSION
    } else if zones {
        ZONES_VERSION
    } else {
        VERSION
    }
}

/// Whether any street or junction record carries an `import` stamp (decided on the raw JSON).
fn holds_import(doc: &Map<String, Value>) -> bool {
    [STREETS, JUNCTIONS].iter().any(|section| {
        let mut records = doc.get(*section).and_then(Value::as_object).into_iter().flatten();
        records.any(|(_, r)| r.get("import").is_some())
    })
}

/// Whether any record of the streets section holds a speed limit: a `street.speed_kmh` key, a number or `null`
/// (a road decided to have none must lock older builds out too). Decided on the raw JSON.
fn holds_speed(doc: &Map<String, Value>) -> bool {
    let mut streets = doc.get(STREETS).and_then(Value::as_object).into_iter().flatten();
    streets.any(|(_, r)| r.pointer("/street/speed_kmh").is_some())
}

/// Whether any record of the streets section holds a non-empty list of curbside uses (decided on the raw JSON).
fn holds_curb(doc: &Map<String, Value>) -> bool {
    let mut streets = doc.get(STREETS).and_then(Value::as_object).into_iter().flatten();
    streets.any(|(_, r)| r.pointer("/street/curb").and_then(Value::as_array).is_some_and(|c| !c.is_empty()))
}

/// Whether any record of the junctions section holds a signal plan (decided on the raw JSON).
fn holds_signal(doc: &Map<String, Value>) -> bool {
    let mut junctions = doc.get(JUNCTIONS).and_then(Value::as_object).into_iter().flatten();
    junctions.any(|(_, r)| r.pointer("/state/signal_plan").is_some_and(|p| !p.is_null()))
}

/// Whether any record of the streets section holds a non-empty list of green elements (decided on the raw JSON).
fn holds_green(doc: &Map<String, Value>) -> bool {
    let mut streets = doc.get(STREETS).and_then(Value::as_object).into_iter().flatten();
    streets.any(|(_, r)| r.pointer("/street/green").and_then(Value::as_array).is_some_and(|g| !g.is_empty()))
}

/// Whether any record of the streets section holds a non-empty list of transit stops (decided on the raw JSON).
fn holds_stops(doc: &Map<String, Value>) -> bool {
    let mut streets = doc.get(STREETS).and_then(Value::as_object).into_iter().flatten();
    streets.any(|(_, r)| r.pointer("/street/stops").and_then(Value::as_array).is_some_and(|c| !c.is_empty()))
}

/// Whether any zone of any record of the streets section has a `speed_kmh` key, a number or `null` (decided on the raw JSON).
fn holds_zone_speed(doc: &Map<String, Value>) -> bool {
    let mut streets = doc.get(STREETS).and_then(Value::as_object).into_iter().flatten();
    streets.any(|(_, r)| r.pointer("/street/zones").and_then(Value::as_array).is_some_and(|zs| zs.iter().any(|z| z.get("speed_kmh").is_some())))
}

/// Whether any record of the streets section holds a chicane among its raised elements (decided on the raw JSON).
fn holds_chicane(doc: &Map<String, Value>) -> bool {
    let mut streets = doc.get(STREETS).and_then(Value::as_object).into_iter().flatten();
    streets.any(|(_, r)| {
        r.pointer("/street/calming").and_then(Value::as_array).is_some_and(|c| c.iter().any(|e| e.get("kind").and_then(Value::as_str) == Some("chicane")))
    })
}

/// Whether any record of the streets section holds a modal filter among its raised elements (decided on the raw JSON).
fn holds_filter(doc: &Map<String, Value>) -> bool {
    let mut streets = doc.get(STREETS).and_then(Value::as_object).into_iter().flatten();
    streets.any(|(_, r)| {
        r.pointer("/street/calming").and_then(Value::as_array).is_some_and(|c| c.iter().any(|e| e.get("kind").and_then(Value::as_str) == Some("modal_filter")))
    })
}

/// Whether any street or junction record holds a non-empty `scenarios` list (decided on the raw JSON).
fn holds_scenarios(doc: &Map<String, Value>) -> bool {
    [STREETS, JUNCTIONS].iter().any(|section| {
        let mut records = doc.get(*section).and_then(Value::as_object).into_iter().flatten();
        records.any(|(_, r)| r.get("scenarios").and_then(Value::as_array).is_some_and(|l| !l.is_empty()))
    })
}

/// Whether any junction record holds a crossing on call: an arm with `calls`, in its state or in one of its scenarios'
/// designs (decided on the raw JSON).
fn holds_calls(doc: &Map<String, Value>) -> bool {
    let on_call = |state: Option<&Value>| {
        state.and_then(|s| s.get("arms")).and_then(Value::as_array).is_some_and(|arms| arms.iter().any(|a| a.get("calls").is_some_and(|c| !c.is_null())))
    };
    let mut junctions = doc.get(JUNCTIONS).and_then(Value::as_object).into_iter().flatten();
    junctions
        .any(|(_, r)| on_call(r.get("state")) || r.get("scenarios").and_then(Value::as_array).is_some_and(|l| l.iter().any(|sc| on_call(sc.get("design")))))
}

/// Whether any junction record holds a crossing on call with passive detection: an arm with `calls` and a `detection`
/// other than the push button, in its state or in one of its scenarios' designs (decided on the raw JSON).
fn holds_detection(doc: &Map<String, Value>) -> bool {
    let passive = |state: Option<&Value>| {
        state.and_then(|s| s.get("arms")).and_then(Value::as_array).is_some_and(|arms| {
            arms.iter()
                .any(|a| a.get("calls").is_some_and(|c| !c.is_null()) && a.get("detection").is_some_and(|d| !d.is_null() && d.as_str() != Some("push_button")))
        })
    };
    let mut junctions = doc.get(JUNCTIONS).and_then(Value::as_object).into_iter().flatten();
    junctions
        .any(|(_, r)| passive(r.get("state")) || r.get("scenarios").and_then(Value::as_array).is_some_and(|l| l.iter().any(|sc| passive(sc.get("design")))))
}

/// Whether any junction record holds a bike movement on detection: an arm with `cyclists` that is not null, in its state
/// or in one of its scenarios' designs (decided on the raw JSON).
fn holds_bicycles(doc: &Map<String, Value>) -> bool {
    let detected = |state: Option<&Value>| {
        state.and_then(|s| s.get("arms")).and_then(Value::as_array).is_some_and(|arms| arms.iter().any(|a| a.get("cyclists").is_some_and(|x| !x.is_null())))
    };
    let mut junctions = doc.get(JUNCTIONS).and_then(Value::as_object).into_iter().flatten();
    junctions
        .any(|(_, r)| detected(r.get("state")) || r.get("scenarios").and_then(Value::as_array).is_some_and(|l| l.iter().any(|sc| detected(sc.get("design")))))
}

/// Whether any junction record holds time-of-day plans or a schedule: a `plans` list or a `schedule` object with a
/// day that is not empty, in its state or in one of its scenarios' designs (decided on the raw JSON).
fn holds_plans(doc: &Map<String, Value>) -> bool {
    let planned = |state: Option<&Value>| {
        let plans = state.and_then(|s| s.get("plans")).and_then(Value::as_array).is_some_and(|l| !l.is_empty());
        let schedule =
            state.and_then(|s| s.get("schedule")).and_then(Value::as_object).is_some_and(|d| d.values().any(|v| v.as_array().is_some_and(|l| !l.is_empty())));
        plans || schedule
    };
    let mut junctions = doc.get(JUNCTIONS).and_then(Value::as_object).into_iter().flatten();
    junctions
        .any(|(_, r)| planned(r.get("state")) || r.get("scenarios").and_then(Value::as_array).is_some_and(|l| l.iter().any(|sc| planned(sc.get("design")))))
}

/// Whether any street or junction record keeps a choice of claims: a `claims` key on the record or on one of its
/// scenarios (decided on the raw JSON).
fn holds_claims(doc: &Map<String, Value>) -> bool {
    [STREETS, JUNCTIONS].iter().any(|section| {
        let mut records = doc.get(*section).and_then(Value::as_object).into_iter().flatten();
        records.any(|(_, r)| {
            r.get("claims").is_some() || r.get("scenarios").and_then(Value::as_array).is_some_and(|l| l.iter().any(|sc| sc.get("claims").is_some()))
        })
    })
}

/// Whether a kind of claim is one of the transit ones (CLM-145), which an older build does not know.
fn is_transit_claim(kind: ClaimKind) -> bool {
    matches!(kind, ClaimKind::BusLane | ClaimKind::BusStops | ClaimKind::SignalPriority | ClaimKind::QueueJump)
}

/// Whether a choice keeps a copy of the transit figures or chooses a transit claim.
fn of_transit(choice: &Choice) -> bool {
    choice.transit.is_some() || choice.chosen.iter().any(|c| is_transit_claim(c.key.kind))
}

/// The same as `of_transit`, for any street or junction record's choice or a scenario's (decided on the raw JSON).
fn holds_transit_claims(doc: &Map<String, Value>) -> bool {
    let transit_kind = |c: &Value| c.pointer("/key/kind").is_some_and(|k| ClaimKind::deserialize(k).is_ok_and(is_transit_claim));
    let of_transit = |claims: Option<&Value>| {
        claims.is_some_and(|c| {
            c.get("transit").is_some_and(|t| !t.is_null()) || c.get("chosen").and_then(Value::as_array).is_some_and(|l| l.iter().any(transit_kind))
        })
    };
    [STREETS, JUNCTIONS].iter().any(|section| {
        let mut records = doc.get(*section).and_then(Value::as_object).into_iter().flatten();
        records.any(|(_, r)| {
            of_transit(r.get("claims")) || r.get("scenarios").and_then(Value::as_array).is_some_and(|l| l.iter().any(|sc| of_transit(sc.get("claims"))))
        })
    })
}

/// Whether any street record, its own street or a scenario's design, says the curb of its bike lanes was chosen (decided
/// on the raw JSON).
fn holds_chosen_curb(doc: &Map<String, Value>) -> bool {
    let chosen = |street: Option<&Value>| street.and_then(|s| s.get("curb_chosen")).and_then(Value::as_bool) == Some(true);
    let mut streets = doc.get(STREETS).and_then(Value::as_object).into_iter().flatten();
    streets.any(|(_, r)| chosen(r.get("street")) || r.get("scenarios").and_then(Value::as_array).is_some_and(|l| l.iter().any(|sc| chosen(sc.get("design")))))
}

/// Whether any junction record holds a street with pre-emption on: an arm with `preemption` that is not null, in its
/// state or in one of its scenarios' designs (decided on the raw JSON).
fn holds_preemption(doc: &Map<String, Value>) -> bool {
    let on = |state: Option<&Value>| {
        state.and_then(|s| s.get("arms")).and_then(Value::as_array).is_some_and(|arms| arms.iter().any(|a| a.get("preemption").is_some_and(|x| !x.is_null())))
    };
    let mut junctions = doc.get(JUNCTIONS).and_then(Value::as_object).into_iter().flatten();
    junctions.any(|(_, r)| on(r.get("state")) || r.get("scenarios").and_then(Value::as_array).is_some_and(|l| l.iter().any(|sc| on(sc.get("design")))))
}

/// Whether any street record, its own street or a scenario's design, is `pieces_sourced` or holds a piece with a `source`, in its
/// section or a zone's own (decided on the raw JSON).
fn holds_sourced(doc: &Map<String, Value>) -> bool {
    let has = |segments: Option<&Value>| segments.and_then(Value::as_array).is_some_and(|l| l.iter().any(|g| g.get("source").is_some()));
    let sourced = |street: Option<&Value>| {
        street.is_some_and(|s| {
            s.get("pieces_sourced").and_then(Value::as_bool) == Some(true)
                || has(s.get("segments"))
                || s.get("zones").and_then(Value::as_array).is_some_and(|z| z.iter().any(|z| has(z.get("segments"))))
        })
    };
    let mut streets = doc.get(STREETS).and_then(Value::as_object).into_iter().flatten();
    streets.any(|(_, r)| sourced(r.get("street")) || r.get("scenarios").and_then(Value::as_array).is_some_and(|l| l.iter().any(|sc| sourced(sc.get("design")))))
}

/// Whether any junction record holds a street given transit priority: an arm with `transit_priority` that is not null,
/// in its state or in one of its scenarios' designs (decided on the raw JSON).
fn holds_transit(doc: &Map<String, Value>) -> bool {
    let given = |state: Option<&Value>| {
        state
            .and_then(|s| s.get("arms"))
            .and_then(Value::as_array)
            .is_some_and(|arms| arms.iter().any(|a| a.get("transit_priority").is_some_and(|x| !x.is_null())))
    };
    let mut junctions = doc.get(JUNCTIONS).and_then(Value::as_object).into_iter().flatten();
    junctions.any(|(_, r)| given(r.get("state")) || r.get("scenarios").and_then(Value::as_array).is_some_and(|l| l.iter().any(|sc| given(sc.get("design")))))
}

/// Whether any junction record holds an actuated street: an arm with an `actuation` that is not null, in its state or in
/// one of its scenarios' designs (decided on the raw JSON).
fn holds_actuation(doc: &Map<String, Value>) -> bool {
    let actuated = |state: Option<&Value>| {
        state.and_then(|s| s.get("arms")).and_then(Value::as_array).is_some_and(|arms| arms.iter().any(|a| a.get("actuation").is_some_and(|x| !x.is_null())))
    };
    let mut junctions = doc.get(JUNCTIONS).and_then(Value::as_object).into_iter().flatten();
    junctions
        .any(|(_, r)| actuated(r.get("state")) || r.get("scenarios").and_then(Value::as_array).is_some_and(|l| l.iter().any(|sc| actuated(sc.get("design")))))
}

/// Whether any record of the streets section holds a non-empty list of raised elements (decided on the raw JSON).
fn holds_calming(doc: &Map<String, Value>) -> bool {
    let mut streets = doc.get(STREETS).and_then(Value::as_object).into_iter().flatten();
    streets.any(|(_, r)| r.pointer("/street/calming").and_then(Value::as_array).is_some_and(|c| !c.is_empty()))
}

/// Whether any record of the streets section holds a non-empty list of zones (decided on the raw JSON).
fn holds_zones(doc: &Map<String, Value>) -> bool {
    let mut streets = doc.get(STREETS).and_then(Value::as_object).into_iter().flatten();
    streets.any(|(_, r)| r.pointer("/street/zones").and_then(Value::as_array).is_some_and(|z| !z.is_empty()))
}

/// What the store held.
#[derive(Debug)]
pub enum Document {
    /// Nothing was kept.
    Empty,
    Current(Edits),
    /// Written by a newer build: not read, and never written over.
    Future,
    /// Not a document of this version; the text is kept so it can be copied aside.
    Damaged(String),
}

/// The kept text as a document of this version (its version, and `streets` and `junctions` objects where they are
/// there), or what it is instead.
fn object(stored: Option<&str>) -> Result<Map<String, Value>, Document> {
    let Some(raw) = stored.filter(|s| !s.trim().is_empty()) else { return Err(Document::Empty) };
    let damaged = || Document::Damaged(raw.to_string());
    let Ok(Value::Object(mut doc)) = serde_json::from_str::<Value>(raw) else { return Err(damaged()) };
    let read = doc.get("version").and_then(Value::as_u64);
    match read {
        Some(v) if v > u64::from(NEWEST) => return Err(Document::Future),
        // 4 and 5 are read as they are (the turbo field is additive), 6 is the same document with zones and 7 with
        // speeds, 8 with curbside uses and 9 with transit stops and 10 with a signal plan and 11 with green elements
        // and 12 with raised elements, 13 with a zone's speed, 14 with chicanes, 15 with modal filters, 16 with scenarios,
        // 17 with the import stamp, 18 with crossings on call, 19 with passive detection, 20 with actuated streets,
        // 21 with bike movements on detection, 22 with streets given transit priority, 23 with streets with
        // pre-emption on, 24 with time-of-day plans, 25 with the sources of a street's pieces, 26 with chosen claims
        // 27 with bike lanes given a curb and 28 with transit claims.
        Some(v) if v >= u64::from(VERSION) - 1 => {}
        _ => return Err(damaged()),
    }
    // The version the document would be written as, whichever it was read as.
    let written = written_as(
        read.unwrap_or_default(),
        holds_import(&doc),
        holds_zones(&doc),
        holds_speed(&doc),
        holds_curb(&doc),
        holds_stops(&doc),
        holds_signal(&doc),
        holds_green(&doc),
        holds_calming(&doc),
        holds_zone_speed(&doc),
        holds_chicane(&doc),
        holds_filter(&doc),
        holds_scenarios(&doc),
        holds_calls(&doc),
        holds_detection(&doc),
        holds_actuation(&doc),
        holds_bicycles(&doc),
        holds_transit(&doc),
        holds_preemption(&doc),
        holds_plans(&doc),
        holds_sourced(&doc),
        holds_claims(&doc),
        holds_chosen_curb(&doc),
        holds_transit_claims(&doc),
    );
    doc.insert("version".into(), written.into());
    if [STREETS, JUNCTIONS].iter().any(|section| doc.get(*section).is_some_and(|v| !v.is_object())) {
        return Err(damaged());
    }
    Ok(doc)
}

pub const STREETS: &str = "streets";
pub const JUNCTIONS: &str = "junctions";

/// The records of one section that this build can read; one it cannot (written by a build whose streets or
/// junctions have another shape) is left out, and left as it is in storage (`Draft`).
fn records<T: DeserializeOwned>(doc: &Map<String, Value>, section: &str) -> BTreeMap<String, T> {
    let kept = doc.get(section).and_then(Value::as_object).into_iter().flatten();
    kept.filter_map(|(key, value)| Some((key.clone(), T::deserialize(value).ok()?))).collect()
}

pub fn parse(stored: Option<&str>) -> Document {
    match object(stored) {
        Ok(doc) => Document::Current(Edits {
            version: doc["version"].as_u64().map_or(VERSION, |v| v as u32),
            streets: records(&doc, STREETS),
            junctions: records(&doc, JUNCTIONS),
        }),
        Err(other) => other,
    }
}

/// The document as kept, every record as it was written (one this build cannot read, a field it does not know),
/// for a write that changes some records and leaves the others exactly as they were.
pub struct Draft {
    doc: Map<String, Value>,
}

/// The kept text as a draft to change, or what it is when it is not a document of this version.
pub fn draft(stored: Option<&str>) -> Result<Draft, Document> {
    object(stored).map(|doc| Draft { doc })
}

impl Default for Draft {
    fn default() -> Draft {
        Draft::new()
    }
}

impl Draft {
    /// An empty document of this version.
    pub fn new() -> Draft {
        let mut doc = Map::new();
        doc.insert("version".into(), VERSION.into());
        Draft { doc }
    }

    fn put(&mut self, section: &str, key: &str, record: Result<Value, serde_json::Error>) -> bool {
        let Ok(record) = record else { return false };
        match self.doc.entry(section).or_insert_with(|| Value::Object(Map::new())) {
            Value::Object(records) => {
                records.insert(key.to_string(), record);
                true
            }
            _ => false,
        }
    }

    fn remove(&mut self, section: &str, key: &str) {
        if let Some(Value::Object(records)) = self.doc.get_mut(section) {
            records.remove(key);
        }
    }

    /// The record under `key` as the document holds it.
    pub fn get_raw(&self, section: &str, key: &str) -> Option<&Value> {
        self.doc.get(section)?.as_object()?.get(key)
    }

    /// Every key of a section.
    pub fn raw_keys(&self, section: &str) -> Vec<String> {
        self.doc.get(section).and_then(Value::as_object).map(|m| m.keys().cloned().collect()).unwrap_or_default()
    }

    /// Keeps `record` under `key` exactly as given (a newer build's fields too). Says whether it could be.
    pub fn put_raw(&mut self, section: &str, key: &str, record: Value) -> bool {
        self.put(section, key, Ok(record))
    }

    pub fn remove_raw(&mut self, section: &str, key: &str) {
        self.remove(section, key);
    }

    /// Keeps the document at `IMPORT_STAMP_VERSION` at least from now on, whatever its records hold: what discarding
    /// the stale records writes, so an older build's tab leaves it alone rather than writing unstamped records back.
    pub fn hold_import_stamp_version(&mut self) {
        let version = self.doc.get("version").and_then(Value::as_u64).unwrap_or_default().max(IMPORT_STAMP_VERSION.into());
        self.doc.insert("version".into(), version.into());
    }

    /// Keeps `record` under `key`. Says whether it could be.
    pub fn put_street(&mut self, key: &str, record: &StreetRecord) -> bool {
        self.put(STREETS, key, serde_json::to_value(record))
    }

    pub fn put_junction(&mut self, key: &str, record: &JunctionRecord) -> bool {
        self.put(JUNCTIONS, key, serde_json::to_value(record))
    }

    pub fn remove_street(&mut self, key: &str) {
        self.remove(STREETS, key);
    }

    pub fn remove_junction(&mut self, key: &str) {
        self.remove(JUNCTIONS, key);
    }

    /// The document as text, its version `TRANSIT_CLAIMS_VERSION` while any record's choice of claims keeps a transit copy
    /// or a transit claim, else `CHOSEN_CURB_VERSION` while any street record says the curb of its bike lanes was
    /// chosen, else `CLAIMS_VERSION` while any record keeps a choice of claims, else `SOURCE_VERSION` while any street record holds a sourced street or a piece with
    /// its source, else `PLANS_VERSION` while any junction record holds time-of-day plans or a
    /// schedule, else `PREEMPTION_VERSION` while any junction record holds a street with pre-emption on, else `TRANSIT_VERSION` while any junction record holds a street given transit priority, else `BICYCLE_VERSION` while any junction record holds a bike movement on detection, else `ACTUATION_VERSION` while any junction record holds an actuated street, else
    /// `DETECTION_VERSION` while any junction record holds a crossing with passive detection, else `CALLS_VERSION` while any junction record holds a crossing on call, else
    /// `IMPORT_STAMP_VERSION` while any street or junction record carries an import stamp, else `SCENARIO_VERSION` while
    /// any keeps scenarios, else `FILTER_VERSION` while any street record holds a modal filter, else
    /// `CHICANE_VERSION` while any holds a chicane, else
    /// `ZONE_SPEED_VERSION` while any zone has a speed of its own, else
    /// `CALMING_VERSION` while any street record holds raised elements, else
    /// `GREEN_VERSION` while any holds green elements, else
    /// `STOP_VERSION` while any holds transit stops, else
    /// `CURB_VERSION` while one holds curbside uses, else
    /// `SPEED_VERSION` while any holds a speed, else
    /// `ZONES_VERSION` while one holds zones (a record this build cannot read included), else `VERSION`; never below
    /// `IMPORT_STAMP_VERSION` once read at it (`written_as`).
    pub fn to_json(&self) -> String {
        let mut doc = self.doc.clone();
        let written = written_as(
            doc.get("version").and_then(Value::as_u64).unwrap_or_default(),
            holds_import(&doc),
            holds_zones(&doc),
            holds_speed(&doc),
            holds_curb(&doc),
            holds_stops(&doc),
            holds_signal(&doc),
            holds_green(&doc),
            holds_calming(&doc),
            holds_zone_speed(&doc),
            holds_chicane(&doc),
            holds_filter(&doc),
            holds_scenarios(&doc),
            holds_calls(&doc),
            holds_detection(&doc),
            holds_actuation(&doc),
            holds_bicycles(&doc),
            holds_transit(&doc),
            holds_preemption(&doc),
            holds_plans(&doc),
            holds_sourced(&doc),
            holds_claims(&doc),
            holds_chosen_curb(&doc),
            holds_transit_claims(&doc),
        );
        doc.insert("version".into(), written.into());
        Value::Object(doc).to_string()
    }
}

/// What identifies a place, or a stored record, when they are matched: its key, the OpenStreetMap ids it was
/// made from (a junction has no `ways`) and, for a street, the way it leaves each end that is an OpenStreetMap
/// node (as `StreetRecord::leaving`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ids {
    pub key: Option<String>,
    pub ways: BTreeSet<i64>,
    pub nodes: BTreeSet<i64>,
    pub leaving: BTreeMap<i64, i32>,
}

/// How far apart two bearings are, in degrees (0 to 180).
pub fn degrees_apart(a: i32, b: i32) -> i32 {
    let d = (a - b).rem_euclid(360);
    d.min(360 - d)
}

/// Two streets that leave a shared end less than this many degrees apart leave it the same way.
pub const SAME_WAY_DEG: i32 = 45;

impl Ids {
    pub fn from_street_record(key: &str, r: &StreetRecord) -> Ids {
        Ids { key: Some(key.to_string()), ways: r.ways.clone(), nodes: r.nodes.clone(), leaving: r.leaving.clone() }
    }

    pub fn from_junction_record(key: &str, r: &JunctionRecord) -> Ids {
        Ids { key: Some(key.to_string()), ways: BTreeSet::new(), nodes: r.nodes.clone(), leaving: BTreeMap::new() }
    }

    /// Whether a place and a record leave an end they share the same way: of the pieces of a way that meet at a
    /// junction, the one the edit was made on.
    fn same_way(&self, other: &Ids) -> bool {
        self.leaving.iter().any(|(node, &deg)| other.leaving.get(node).is_some_and(|&o| degrees_apart(deg, o) < SAME_WAY_DEG))
    }

    /// Whether a place and a record leave an end they share different ways: another piece of the way.
    fn other_way(&self, other: &Ids) -> bool {
        self.leaving.iter().any(|(node, &deg)| other.leaving.get(node).is_some_and(|&o| degrees_apart(deg, o) >= SAME_WAY_DEG))
    }

    /// How much a place and a record have in common. A street (it has ways) needs a shared way and a shared end.
    fn overlap(&self, other: &Ids) -> usize {
        let nodes = self.nodes.intersection(&other.nodes).count();
        if self.ways.is_empty() && other.ways.is_empty() {
            return nodes;
        }
        let ways = self.ways.intersection(&other.ways).count();
        if ways == 0 || nodes == 0 { 0 } else { ways + nodes }
    }
}

/// For each place, the index of the record it takes. An exact key wins; otherwise the record with the largest
/// overlap, and of two that overlap as much, the one that leaves a shared end the same way, if that is unique. A
/// place that leaves a shared end another way than the record (by `SAME_WAY_DEG` or more) does not overlap it. A
/// record wanted by several places goes to the one with the larger score; a tie gives it to nobody.
pub fn assign(places: &[Ids], records: &[Ids]) -> Vec<Option<usize>> {
    // An exact key outranks any overlap; places sharing a key are told apart by their overlap.
    let score = |p: &Ids, r: &Ids| {
        let exact = p.key.is_some() && p.key == r.key;
        // a piece that leaves a shared end another way than the record's is not the piece the edit was made on
        let overlap = if !exact && p.other_way(r) { 0 } else { p.overlap(r) };
        (exact, overlap, overlap > 0 && p.same_way(r))
    };
    let none = (false, 0, false);
    // only a record with the place's key or one of its nodes can score: the others are never looked at, so a load
    // is not places × records
    let mut by_key: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    let mut by_node: BTreeMap<i64, Vec<usize>> = BTreeMap::new();
    for (ri, r) in records.iter().enumerate() {
        if let Some(k) = &r.key {
            by_key.entry(k).or_default().push(ri);
        }
        for &n in &r.nodes {
            by_node.entry(n).or_default().push(ri);
        }
    }
    let candidates = |p: &Ids| -> BTreeSet<usize> {
        let keyed = p.key.as_deref().and_then(|k| by_key.get(k)).into_iter().flatten();
        let shared = p.nodes.iter().filter_map(|n| by_node.get(n)).flatten();
        keyed.chain(shared).copied().collect()
    };
    let mut want: Vec<Option<usize>> = places
        .iter()
        .map(|p| {
            let scored: Vec<(usize, _)> = candidates(p).into_iter().map(|ri| (ri, score(p, &records[ri]))).collect();
            let best = scored.iter().map(|&(_, s)| s).max().unwrap_or(none);
            if best == none {
                return None;
            }
            let mut top = scored.iter().filter(|&&(_, s)| s == best).map(|&(ri, _)| ri);
            let first = top.next()?;
            top.next().is_none().then_some(first)
        })
        .collect();
    let mut claimants: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (pi, w) in want.iter().enumerate() {
        if let Some(ri) = *w {
            claimants.entry(ri).or_default().push(pi);
        }
    }
    for (ri, claimants) in claimants.into_iter().filter(|(_, c)| c.len() > 1) {
        let top = claimants.iter().map(|&pi| score(&places[pi], &records[ri])).max().unwrap_or(none);
        let winners: Vec<usize> = claimants.iter().copied().filter(|&pi| score(&places[pi], &records[ri]) == top).collect();
        let keep = (winners.len() == 1).then(|| winners[0]);
        for &pi in &claimants {
            if Some(pi) != keep {
                want[pi] = None;
            }
        }
    }
    want
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::street::model::StreetExt;

    #[test]
    fn nothing_stored_is_an_empty_document() {
        assert!(matches!(parse(None), Document::Empty));
        assert!(matches!(parse(Some("")), Document::Empty));
    }

    #[test]
    fn a_document_comes_back_as_it_was_kept() {
        let mut e = Edits::new();
        e.streets.insert(
            "w1~n2~n3".into(),
            StreetRecord {
                ways: [1].into(),
                nodes: [2, 3].into(),
                leaving: [(2, 90)].into(),
                scenarios: Default::default(),
                claims: None,
                import: None,
                street: crate::street::model::Street::sample(0, cityloom_util_text_model::catalogue::Side::Right),
            },
        );
        let Document::Current(back) = parse(Some(&e.to_json())) else { panic!("not read back") };
        assert_eq!(back, e);
    }

    #[test]
    fn a_newer_version_is_told_apart_and_not_read() {
        let newer = format!(r#"{{"version":{},"streets":{{}},"junctions":{{}}}}"#, NEWEST + 1);
        assert!(matches!(parse(Some(&newer)), Document::Future));
    }

    #[test]
    fn what_is_not_a_document_is_damaged_and_keeps_its_text() {
        let Document::Damaged(raw) = parse(Some("{not json")) else { panic!("not damaged") };
        assert_eq!(raw, "{not json");
        assert!(matches!(parse(Some(&format!(r#"{{"version":{VERSION},"streets":5}}"#))), Document::Damaged(_)));
        let older = format!(r#"{{"version":{},"streets":{{}},"junctions":{{}}}}"#, VERSION - 2);
        let Document::Damaged(raw) = parse(Some(&older)) else { panic!("two versions back is not read") };
        assert!(raw.contains(&format!("\"version\":{}", VERSION - 2)), "its text is kept so that it can be copied aside");
        assert!(matches!(parse(Some(r#"{"version":2,"streets":{},"junctions":{}}"#)), Document::Damaged(_)), "an old shape is not this document");
    }

    #[test]
    fn a_version_4_document_is_read_and_the_next_write_says_5() {
        assert_eq!(VERSION, 5, "this test pins the move from 4 to 5");
        let city = crate::city::model::City::new();
        let junction = city.view(0).nodes.iter().find(|n| n.junction).unwrap().uid;
        // an unstamped record, as an older build wrote it
        let (key, record) = city.junction_record(junction).map(|(k, r)| (k, JunctionRecord { import: None, ..r })).unwrap();
        let mut e = Edits::new();
        e.streets.insert("w7~n1~n2".into(), street_record());
        e.junctions.insert(key.clone(), record);
        // The document as a version 4 build wrote it: the same records (none has a turbo), its number 4.
        let mut value: serde_json::Value = serde_json::from_str(&e.to_json()).unwrap();
        value["version"] = 4.into();
        let v4 = value.to_string();
        let Document::Current(read) = parse(Some(&v4)) else { panic!("a version 4 document is read, not discarded") };
        assert_eq!(read.version, 5);
        assert_eq!(read.streets, e.streets);
        assert_eq!(read.junctions[&key].state.turbo, None);
        // A write changes one record and says 5; the record it did not touch is kept as it was.
        let Ok(mut draft) = draft(Some(&v4)) else { panic!("a version 4 document is a draft") };
        assert!(draft.put_street("w8~n3~n4", &street_record()));
        let back: serde_json::Value = serde_json::from_str(&draft.to_json()).unwrap();
        assert_eq!(back["version"], 5);
        assert_eq!(back["junctions"][&key], value["junctions"][&key]);
    }

    fn scenario_record() -> StreetRecord {
        let mut record = street_record();
        let mut wider = record.street.clone();
        wider.segments[0].width_mm += 100;
        record.scenarios.create("Wider", wider).unwrap();
        record.scenarios.create("As is", record.street.clone()).unwrap();
        record
    }

    #[test]
    fn scenarios_are_kept_with_their_record_and_make_it_version_16() {
        assert_eq!(SCENARIO_VERSION, 16);
        let mut e = Edits::new();
        e.streets.insert("w7~n1~n2".into(), scenario_record());
        assert_eq!(e.written_version(), SCENARIO_VERSION);
        let Document::Current(back) = parse(Some(&e.to_json())) else { panic!("not read back") };
        assert_eq!(back.version, SCENARIO_VERSION);
        assert_eq!(back, Edits { version: SCENARIO_VERSION, ..e });
    }

    #[test]
    fn a_record_without_scenarios_is_written_as_before() {
        let mut e = Edits::new();
        e.streets.insert("w7~n1~n2".into(), street_record());
        let json = e.to_json();
        assert!(!json.contains("scenarios"));
        assert_eq!(e.written_version(), VERSION);
    }

    #[test]
    fn a_document_from_before_scenarios_reads_every_place_as_its_baseline() {
        let mut e = Edits::new();
        e.streets.insert("w7~n1~n2".into(), street_record());
        let Document::Current(back) = parse(Some(&e.to_json())) else { panic!("not read") };
        assert!(back.streets["w7~n1~n2"].scenarios.is_empty());
        assert_eq!(back.streets["w7~n1~n2"].street, street_record().street);
    }

    #[test]
    fn a_draft_holding_scenarios_is_written_as_16_and_a_junction_counts_too() {
        let mut e = Edits::new();
        e.streets.insert("w7~n1~n2".into(), scenario_record());
        let Ok(mut draft) = draft(Some(&e.to_json())) else { panic!("a draft") };
        assert!(draft.put_street("w8~n3~n4", &street_record()));
        let back: serde_json::Value = serde_json::from_str(&draft.to_json()).unwrap();
        assert_eq!(back["version"], SCENARIO_VERSION);
        assert_eq!(back["streets"]["w7~n1~n2"]["scenarios"].as_array().unwrap().len(), 2);
        let junction_only = r#"{"version":5,"streets":{},"junctions":{"n1":{"scenarios":[{"id":1,"name":"A","design":{}}]}}}"#;
        let Ok(draft) = super::draft(Some(junction_only)) else { panic!("a draft") };
        assert!(draft.to_json().contains(r#""version":16"#));
    }

    #[test]
    fn a_document_with_the_import_stamp_is_still_read_at_version_17() {
        assert_eq!(IMPORT_STAMP_VERSION + 1, CALLS_VERSION, "the version after the import stamp is the calls'");
        let newer = format!(r#"{{"version":{},"streets":{{}},"junctions":{{}}}}"#, IMPORT_STAMP_VERSION);
        assert!(matches!(parse(Some(&newer)), Document::Current(_)));
    }

    /// A junction record of the city on a signal, its first crossing on call when `calls` says how often.
    fn signal_record(calls: Option<u32>) -> (String, JunctionRecord) {
        let city = crate::city::model::City::new();
        let junction = city.view(0).nodes.iter().find(|n| n.junction).unwrap().uid;
        let (key, mut record) = city.junction_record(junction).unwrap();
        record.state.control = crate::junction::model::SIGNAL;
        record.state.arms[0].calls = calls;
        (key, record)
    }

    #[test]
    fn a_crossing_on_call_makes_its_document_version_18_and_one_with_none_is_written_as_before() {
        assert_eq!(CALLS_VERSION, 18);
        let (key, record) = signal_record(None);
        let mut e = Edits::new();
        e.junctions.insert(key.clone(), record);
        assert!(!e.to_json().contains("calls"));
        assert_eq!(e.written_version(), VERSION);
        let (_, on_call) = signal_record(Some(12));
        e.junctions.insert(key.clone(), on_call);
        assert_eq!(e.written_version(), CALLS_VERSION);
        let Document::Current(back) = parse(Some(&e.to_json())) else { panic!("not read back") };
        assert_eq!(back.version, CALLS_VERSION);
        assert_eq!(back.junctions[&key].state.arms[0].calls, Some(12));
        // The draft decides on the raw JSON, a junction's scenario included.
        let Ok(mut draft) = draft(Some(&e.to_json())) else { panic!("a draft") };
        assert!(draft.to_json().contains(r#""version":18"#), "{}", draft.to_json());
        // The import stamp's floor still holds once the calls go: never below it again.
        draft.remove_junction(&key);
        assert!(draft.to_json().contains(&format!("\"version\":{IMPORT_STAMP_VERSION}")), "{}", draft.to_json());
        let in_a_scenario = r#"{"version":5,"streets":{},"junctions":{"n1":{"scenarios":[{"id":1,"name":"A","design":{"arms":[{"calls":3}]}}]}}}"#;
        let Ok(draft) = super::draft(Some(in_a_scenario)) else { panic!("a draft") };
        assert!(draft.to_json().contains(r#""version":18"#), "{}", draft.to_json());
    }

    #[test]
    fn a_document_with_crossings_on_call_is_still_read_at_version_18() {
        assert_eq!(CALLS_VERSION + 1, DETECTION_VERSION, "the version after the calls is passive detection's");
        let older = format!(r#"{{"version":{},"streets":{{}},"junctions":{{}}}}"#, CALLS_VERSION);
        assert!(matches!(parse(Some(&older)), Document::Current(_)));
    }

    #[test]
    fn a_crossing_with_passive_detection_makes_its_document_version_19_and_push_buttons_are_written_as_before() {
        assert_eq!(DETECTION_VERSION, 19);
        // A crossing on call with a push button, as #60 saved it: still 18, and no detection is written.
        let (key, record) = signal_record(Some(12));
        let mut e = Edits::new();
        e.junctions.insert(key.clone(), record.clone());
        assert!(!e.to_json().contains("detection"));
        assert_eq!(e.written_version(), CALLS_VERSION);
        let mut passive = record;
        passive.state.arms[0].detection = crate::junction::model::calls::Detection::Passive;
        e.junctions.insert(key.clone(), passive);
        assert_eq!(e.written_version(), DETECTION_VERSION);
        let Document::Current(back) = parse(Some(&e.to_json())) else { panic!("not read back") };
        assert_eq!(back.version, DETECTION_VERSION);
        assert_eq!(back.junctions[&key].state.arms[0].detection, crate::junction::model::calls::Detection::Passive);
        // The draft decides on the raw JSON, a junction's scenario included; a push button written out is no decision.
        let Ok(draft) = draft(Some(&e.to_json())) else { panic!("a draft") };
        assert!(draft.to_json().contains(r#""version":19"#), "{}", draft.to_json());
        let in_a_scenario =
            r#"{"version":5,"streets":{},"junctions":{"n1":{"scenarios":[{"id":1,"name":"A","design":{"arms":[{"calls":3,"detection":"passive"}]}}]}}}"#;
        let Ok(draft) = super::draft(Some(in_a_scenario)) else { panic!("a draft") };
        assert!(draft.to_json().contains(r#""version":19"#), "{}", draft.to_json());
        let pushed = r#"{"version":5,"streets":{},"junctions":{"n1":{"state":{"arms":[{"calls":3,"detection":"push_button"}]}}}}"#;
        let Ok(draft) = super::draft(Some(pushed)) else { panic!("a draft") };
        assert!(draft.to_json().contains(r#""version":18"#), "{}", draft.to_json());
        // Only a crossing on call detects anyone: a detection on a crossing on recall is no reason to be a newer document.
        let on_recall = r#"{"version":5,"streets":{},"junctions":{"n1":{"state":{"arms":[{"detection":"passive"}]}}}}"#;
        let Ok(draft) = super::draft(Some(on_recall)) else { panic!("a draft") };
        assert!(!draft.to_json().contains(r#""version":19"#), "{}", draft.to_json());
        let (key, mut record) = signal_record(None);
        record.state.arms[0].detection = crate::junction::model::calls::Detection::Passive;
        let mut e = Edits::new();
        e.junctions.insert(key, record);
        assert!(e.written_version() < DETECTION_VERSION);
    }

    #[test]
    fn a_document_with_passive_detection_is_still_read_at_version_19() {
        assert_eq!(DETECTION_VERSION + 1, ACTUATION_VERSION, "the version after passive detection is actuation's");
        let older = format!(r#"{{"version":{},"streets":{{}},"junctions":{{}}}}"#, DETECTION_VERSION);
        assert!(matches!(parse(Some(&older)), Document::Current(_)));
    }

    #[test]
    fn an_actuated_street_makes_its_document_version_20_and_a_junction_on_recall_is_written_as_before() {
        assert_eq!(ACTUATION_VERSION, 20);
        // A signal with a crossing on call and no street actuated: still 18, and no actuation is written.
        let (key, record) = signal_record(Some(12));
        let mut e = Edits::new();
        e.junctions.insert(key.clone(), record.clone());
        assert!(!e.to_json().contains("actuation"));
        assert_eq!(e.written_version(), CALLS_VERSION);
        let mut actuated = record;
        actuated.state.arms[0].actuation = Some(crate::junction::model::actuation::Actuation::default());
        e.junctions.insert(key.clone(), actuated);
        assert_eq!(e.written_version(), ACTUATION_VERSION);
        let Document::Current(back) = parse(Some(&e.to_json())) else { panic!("not read back") };
        assert_eq!(back.version, ACTUATION_VERSION);
        assert_eq!(back.junctions[&key].state.arms[0].actuation, Some(crate::junction::model::actuation::Actuation::default()));
        // The draft decides on the raw JSON, a junction's scenario included; a street on recall (null) is no decision.
        let Ok(draft) = draft(Some(&e.to_json())) else { panic!("a draft") };
        assert!(draft.to_json().contains(r#""version":20"#), "{}", draft.to_json());
        let in_a_scenario = r#"{"version":5,"streets":{},"junctions":{"n1":{"scenarios":[{"id":1,"name":"A","design":{"arms":[{"actuation":{"min_green_s":7,"gap_s":3,"max_green_s":45,"vehicles":300}}]}}]}}}"#;
        let Ok(draft) = super::draft(Some(in_a_scenario)) else { panic!("a draft") };
        assert!(draft.to_json().contains(r#""version":20"#), "{}", draft.to_json());
        let on_recall = r#"{"version":5,"streets":{},"junctions":{"n1":{"state":{"arms":[{"calls":3,"actuation":null}]}}}}"#;
        let Ok(draft) = super::draft(Some(on_recall)) else { panic!("a draft") };
        assert!(draft.to_json().contains(r#""version":18"#), "{}", draft.to_json());
    }

    #[test]
    fn a_document_with_an_actuated_street_is_still_read_at_version_20() {
        assert_eq!(ACTUATION_VERSION + 1, BICYCLE_VERSION, "the version after actuation is bicycle detection's");
        let older = format!(r#"{{"version":{},"streets":{{}},"junctions":{{}}}}"#, ACTUATION_VERSION);
        assert!(matches!(parse(Some(&older)), Document::Current(_)));
    }

    #[test]
    fn a_bike_movement_on_detection_makes_its_document_version_21_and_a_junction_on_recall_is_written_as_before() {
        assert_eq!(BICYCLE_VERSION, 21);
        // A signal with a crossing on call and no bike movement on detection: still 18, and no cyclists are written.
        let (key, record) = signal_record(Some(12));
        let mut e = Edits::new();
        e.junctions.insert(key.clone(), record.clone());
        assert!(!e.to_json().contains("cyclists"));
        assert_eq!(e.written_version(), CALLS_VERSION);
        let mut detected = record;
        detected.state.arms[0].cyclists = Some(30);
        e.junctions.insert(key.clone(), detected);
        assert_eq!(e.written_version(), BICYCLE_VERSION);
        let Document::Current(back) = parse(Some(&e.to_json())) else { panic!("not read back") };
        assert_eq!(back.version, BICYCLE_VERSION);
        assert_eq!(back.junctions[&key].state.arms[0].cyclists, Some(30));
        // The draft decides on the raw JSON, a junction's scenario included; a movement on recall (null) is no decision.
        let Ok(draft) = draft(Some(&e.to_json())) else { panic!("a draft") };
        assert!(draft.to_json().contains(r#""version":21"#), "{}", draft.to_json());
        let in_a_scenario = r#"{"version":5,"streets":{},"junctions":{"n1":{"scenarios":[{"id":1,"name":"A","design":{"arms":[{"cyclists":30}]}}]}}}"#;
        let Ok(draft) = super::draft(Some(in_a_scenario)) else { panic!("a draft") };
        assert!(draft.to_json().contains(r#""version":21"#), "{}", draft.to_json());
        let on_recall = r#"{"version":5,"streets":{},"junctions":{"n1":{"state":{"arms":[{"calls":3,"cyclists":null}]}}}}"#;
        let Ok(draft) = super::draft(Some(on_recall)) else { panic!("a draft") };
        assert!(draft.to_json().contains(r#""version":18"#), "{}", draft.to_json());
    }

    #[test]
    fn a_document_with_a_bike_movement_on_detection_is_still_read_at_version_21() {
        assert_eq!(BICYCLE_VERSION + 1, TRANSIT_VERSION, "the version after bicycle detection is transit priority's");
        let older = format!(r#"{{"version":{},"streets":{{}},"junctions":{{}}}}"#, BICYCLE_VERSION);
        assert!(matches!(parse(Some(&older)), Document::Current(_)));
    }

    #[test]
    fn a_street_given_transit_priority_makes_its_document_version_22_and_one_with_none_is_written_as_before() {
        assert_eq!(TRANSIT_VERSION, 22);
        // A signal with a crossing on call and no street given priority: still 18, and no priority is written.
        let (key, record) = signal_record(Some(12));
        let mut e = Edits::new();
        e.junctions.insert(key.clone(), record.clone());
        assert!(!e.to_json().contains("transit_priority"));
        assert_eq!(e.written_version(), CALLS_VERSION);
        let mut given = record;
        let priority = crate::junction::model::transit::Priority { mode: crate::junction::model::transit::Mode::EarlyGreen, buses: 12 };
        given.state.arms[0].transit_priority = Some(priority);
        e.junctions.insert(key.clone(), given);
        assert_eq!(e.written_version(), TRANSIT_VERSION);
        let Document::Current(back) = parse(Some(&e.to_json())) else { panic!("not read back") };
        assert_eq!(back.version, TRANSIT_VERSION);
        assert_eq!(back.junctions[&key].state.arms[0].transit_priority, Some(priority));
        // The draft decides on the raw JSON, a junction's scenario included; no priority (null) is no decision.
        let Ok(draft) = draft(Some(&e.to_json())) else { panic!("a draft") };
        assert!(draft.to_json().contains(r#""version":22"#), "{}", draft.to_json());
        let in_a_scenario = r#"{"version":5,"streets":{},"junctions":{"n1":{"scenarios":[{"id":1,"name":"A","design":{"arms":[{"transit_priority":{"mode":"both","buses":12}}]}}]}}}"#;
        let Ok(draft) = super::draft(Some(in_a_scenario)) else { panic!("a draft") };
        assert!(draft.to_json().contains(r#""version":22"#), "{}", draft.to_json());
        let none = r#"{"version":5,"streets":{},"junctions":{"n1":{"state":{"arms":[{"calls":3,"transit_priority":null}]}}}}"#;
        let Ok(draft) = super::draft(Some(none)) else { panic!("a draft") };
        assert!(draft.to_json().contains(r#""version":18"#), "{}", draft.to_json());
    }

    #[test]
    fn a_document_with_a_street_given_transit_priority_is_still_read_at_version_22() {
        assert_eq!(TRANSIT_VERSION + 1, PREEMPTION_VERSION, "the version after transit priority is pre-emption's");
        let older = format!(r#"{{"version":{},"streets":{{}},"junctions":{{}}}}"#, TRANSIT_VERSION);
        assert!(matches!(parse(Some(&older)), Document::Current(_)));
    }

    #[test]
    fn a_street_with_pre_emption_makes_its_document_version_23_and_one_with_none_is_written_as_before() {
        assert_eq!(PREEMPTION_VERSION, 23);
        // A signal with a crossing on call and no street given pre-emption: still 18, and no pre-emption is written.
        let (key, record) = signal_record(Some(12));
        let mut e = Edits::new();
        e.junctions.insert(key.clone(), record.clone());
        assert!(!e.to_json().contains("preemption"));
        assert_eq!(e.written_version(), CALLS_VERSION);
        let mut on = record;
        on.state.arms[0].preemption = Some(2);
        e.junctions.insert(key.clone(), on);
        assert_eq!(e.written_version(), PREEMPTION_VERSION);
        let Document::Current(back) = parse(Some(&e.to_json())) else { panic!("not read back") };
        assert_eq!(back.version, PREEMPTION_VERSION);
        assert_eq!(back.junctions[&key].state.arms[0].preemption, Some(2));
        // The draft decides on the raw JSON, a junction's scenario included; none (null) is no decision.
        let Ok(draft) = draft(Some(&e.to_json())) else { panic!("a draft") };
        assert!(draft.to_json().contains(r#""version":23"#), "{}", draft.to_json());
        let in_a_scenario = r#"{"version":5,"streets":{},"junctions":{"n1":{"scenarios":[{"id":1,"name":"A","design":{"arms":[{"preemption":4}]}}]}}}"#;
        let Ok(draft) = super::draft(Some(in_a_scenario)) else { panic!("a draft") };
        assert!(draft.to_json().contains(r#""version":23"#), "{}", draft.to_json());
        let none = r#"{"version":5,"streets":{},"junctions":{"n1":{"state":{"arms":[{"calls":3,"preemption":null}]}}}}"#;
        let Ok(draft) = super::draft(Some(none)) else { panic!("a draft") };
        assert!(draft.to_json().contains(r#""version":18"#), "{}", draft.to_json());
    }

    #[test]
    fn a_document_with_a_street_with_pre_emption_is_still_read_at_version_23() {
        assert_eq!(PREEMPTION_VERSION + 1, PLANS_VERSION, "the version after pre-emption is time-of-day plans'");
        let older = format!(r#"{{"version":{},"streets":{{}},"junctions":{{}}}}"#, PREEMPTION_VERSION);
        assert!(matches!(parse(Some(&older)), Document::Current(_)));
    }

    #[test]
    fn a_junction_with_time_of_day_plans_or_a_schedule_makes_its_document_version_24_and_one_with_none_is_written_as_before() {
        use crate::junction::model::plans::{DayType, Period, TimingPlan};
        assert_eq!(PLANS_VERSION, 24);
        // A signal with a crossing on call and only its default plan: still 18, and no plan or schedule is written.
        let (key, record) = signal_record(Some(12));
        let mut e = Edits::new();
        e.junctions.insert(key.clone(), record.clone());
        let text = e.to_json();
        assert!(!text.contains("plans") && !text.contains("schedule"), "{text}");
        assert_eq!(e.written_version(), CALLS_VERSION);
        let mut planned = record.clone();
        planned.state.plans.push(TimingPlan { id: 1, name: "Night".into(), streets: Vec::new() });
        e.junctions.insert(key.clone(), planned);
        assert_eq!(e.written_version(), PLANS_VERSION);
        let Document::Current(back) = parse(Some(&e.to_json())) else { panic!("not read back") };
        assert_eq!(back.version, PLANS_VERSION);
        assert_eq!(back.junctions[&key].state.plans[0].name, "Night");
        // A schedule alone (the default from 07:00, say) is one too.
        let mut scheduled = record;
        scheduled.state.schedule.saturday.push(Period { start_min: 420, plan: 0 });
        e.junctions.insert(key.clone(), scheduled);
        assert_eq!(e.written_version(), PLANS_VERSION);
        assert_eq!(DayType::ALL.len(), 3);
        // The draft decides on the raw JSON, a junction's scenario included; an empty list or schedule is no decision.
        let Ok(draft) = draft(Some(&e.to_json())) else { panic!("a draft") };
        assert!(draft.to_json().contains(r#""version":24"#), "{}", draft.to_json());
        let in_a_scenario =
            r#"{"version":5,"streets":{},"junctions":{"n1":{"scenarios":[{"id":1,"name":"A","design":{"arms":[],"plans":[{"id":1,"name":"Night"}]}}]}}}"#;
        let Ok(draft) = super::draft(Some(in_a_scenario)) else { panic!("a draft") };
        assert!(draft.to_json().contains(r#""version":24"#), "{}", draft.to_json());
        let none = r#"{"version":5,"streets":{},"junctions":{"n1":{"state":{"arms":[{"calls":3}],"plans":[],"schedule":{}}}}}"#;
        let Ok(draft) = super::draft(Some(none)) else { panic!("a draft") };
        assert!(draft.to_json().contains(r#""version":18"#), "{}", draft.to_json());
    }

    #[test]
    fn a_build_before_time_of_day_plans_leaves_a_document_with_them_alone() {
        assert_eq!(NEWEST, TRANSIT_CLAIMS_VERSION);
        let newer = format!(r#"{{"version":{},"streets":{{}},"junctions":{{}}}}"#, PLANS_VERSION + 1);
        assert!(matches!(parse(Some(&newer)), Document::Current(_)), "24 + 1 is the source version, which this build reads");
    }

    /// A piece's source as the importer gives it, as small as it can be.
    fn a_source() -> cityloom_streetsmodel::street::PieceSource {
        use cityloom_streetsmodel::street::{PieceSource, RoadSide};
        PieceSource {
            kind: 0,
            read_width_mm: 3_000,
            width_mm: 3_000,
            direction: None,
            variants: Vec::new(),
            side: RoadSide::Right,
            lanes: Vec::new(),
            ways: Vec::new(),
            tracks: Vec::new(),
        }
    }

    /// A street record read with its sources, as the importer gives one.
    fn sourced_record() -> StreetRecord {
        let mut r = street_record();
        r.street.pieces_sourced = true;
        r.street.segments[0].source = Some(a_source());
        r
    }

    #[test]
    fn a_document_with_a_sourced_street_is_written_at_the_source_version() {
        assert_eq!(SOURCE_VERSION, 25);
        assert_eq!(PLANS_VERSION + 1, SOURCE_VERSION, "the version after time-of-day plans' is the sources'");
        let mut e = Edits::new();
        e.streets.insert("w7~n1~n2".into(), sourced_record());
        assert_eq!(e.written_version(), SOURCE_VERSION);
        let Document::Current(back) = parse(Some(&e.to_json())) else { panic!("not read back") };
        assert_eq!(back.version, SOURCE_VERSION);
        assert_eq!(back.streets["w7~n1~n2"], sourced_record());
        // either alone is enough: the flag, or a piece's source
        let mut flag = street_record();
        flag.street.pieces_sourced = true;
        e.streets.insert("w7~n1~n2".into(), flag);
        assert_eq!(e.written_version(), SOURCE_VERSION);
        let mut piece = street_record();
        piece.street.segments[0].source = Some(a_source());
        e.streets.insert("w7~n1~n2".into(), piece);
        assert_eq!(e.written_version(), SOURCE_VERSION);
        // a source in a zone's own section, or in a scenario's design, counts too
        let mut zoned = zoned_record();
        zoned.street.zones[1].segments.as_mut().unwrap()[0].source = Some(a_source());
        e.streets.insert("w7~n1~n2".into(), zoned);
        assert_eq!(e.written_version(), SOURCE_VERSION);
        let mut scenario = street_record();
        let mut design = scenario.street.clone();
        design.pieces_sourced = true;
        assert!(scenario.scenarios.create("A", design).is_ok());
        e.streets.insert("w7~n1~n2".into(), scenario);
        assert_eq!(e.written_version(), SOURCE_VERSION);
        // it outranks the plans' version, and the draft and a parsed document decide on the raw JSON alike
        let (key, planned) = signal_record(Some(12));
        let mut with_plans = planned;
        with_plans.state.plans.push(crate::junction::model::plans::TimingPlan { id: 1, name: "Night".into(), streets: Vec::new() });
        e.junctions.insert(key, with_plans);
        assert_eq!(e.written_version(), SOURCE_VERSION);
        let Ok(draft) = draft(Some(&e.to_json())) else { panic!("a draft") };
        assert!(draft.to_json().contains(r#""version":25"#), "{}", draft.to_json());
        let raw = r#"{"version":5,"streets":{"w7~n1~n2":{"street":{"pieces_sourced":true}}},"junctions":{}}"#;
        let Ok(draft) = super::draft(Some(raw)) else { panic!("a draft") };
        assert!(draft.to_json().contains(r#""version":25"#), "{}", draft.to_json());
        let raw = r#"{"version":5,"streets":{"w7~n1~n2":{"street":{"segments":[{"source":{}}]}}},"junctions":{}}"#;
        let Ok(draft) = super::draft(Some(raw)) else { panic!("a draft") };
        assert!(draft.to_json().contains(r#""version":25"#), "{}", draft.to_json());
        let raw = r#"{"version":5,"streets":{"w7~n1~n2":{"street":{"zones":[{"from_mm":0,"segments":[{"source":{}}]}]}}},"junctions":{}}"#;
        let Ok(draft) = super::draft(Some(raw)) else { panic!("a draft") };
        assert!(draft.to_json().contains(r#""version":25"#), "{}", draft.to_json());
        let raw = r#"{"version":5,"streets":{"w7~n1~n2":{"scenarios":[{"id":1,"name":"A","design":{"pieces_sourced":true}}]}},"junctions":{}}"#;
        let Ok(draft) = super::draft(Some(raw)) else { panic!("a draft") };
        assert!(draft.to_json().contains(r#""version":25"#), "{}", draft.to_json());
    }

    #[test]
    fn a_document_whose_streets_have_no_source_keeps_its_version() {
        let mut e = Edits::new();
        e.streets.insert("w7~n1~n2".into(), street_record());
        let text = e.to_json();
        assert!(!text.contains("pieces_sourced") && !text.contains("source\":{"), "{text}");
        assert_eq!(e.written_version(), VERSION);
        let (key, record) = signal_record(Some(12));
        let mut with_plans = record;
        with_plans.state.plans.push(crate::junction::model::plans::TimingPlan { id: 1, name: "Night".into(), streets: Vec::new() });
        e.junctions.insert(key, with_plans);
        assert_eq!(e.written_version(), PLANS_VERSION, "a document with plans and no source stays at 24");
        let raw = r#"{"version":5,"streets":{"w7~n1~n2":{"street":{"pieces_sourced":false,"segments":[{"kind":1}]}}},"junctions":{}}"#;
        let Ok(draft) = super::draft(Some(raw)) else { panic!("a draft") };
        assert!(draft.to_json().contains(r#""version":5"#), "{}", draft.to_json());
    }

    #[test]
    fn a_document_at_version_24_reads_its_streets_without_sources() {
        let mut e = Edits::new();
        e.streets.insert("w7~n1~n2".into(), street_record());
        let (key, record) = signal_record(Some(12));
        let mut with_plans = record;
        with_plans.state.plans.push(crate::junction::model::plans::TimingPlan { id: 1, name: "Night".into(), streets: Vec::new() });
        e.junctions.insert(key, with_plans);
        let text = e.to_json();
        assert!(text.contains(r#""version":24"#), "{text}");
        let Document::Current(back) = parse(Some(&text)) else { panic!("version 24 is read") };
        assert_eq!(back.version, PLANS_VERSION);
        let street = &back.streets["w7~n1~n2"].street;
        assert!(!street.pieces_sourced);
        assert!(street.segments.iter().all(|s| s.source.is_none()));
    }

    #[test]
    fn claims_version_follows_sources() {
        assert_eq!(CLAIMS_VERSION, 26);
        assert_eq!(SOURCE_VERSION + 1, CLAIMS_VERSION, "the version after the sources' is the claims'");
        assert_eq!(NEWEST, TRANSIT_CLAIMS_VERSION);
        let newer = format!(r#"{{"version":{},"streets":{{}},"junctions":{{}}}}"#, NEWEST + 1);
        assert!(matches!(parse(Some(&newer)), Document::Future));
        assert!(matches!(draft(Some(&newer)), Err(Document::Future)));
        let own = format!(r#"{{"version":{CLAIMS_VERSION},"streets":{{}},"junctions":{{}}}}"#);
        assert!(matches!(parse(Some(&own)), Document::Current(_)));
    }

    #[test]
    fn claims_make_the_document_the_claims_version() {
        use cityloom_util_design_model::claims::{Choice, Chosen, ClaimKey, ClaimKind};
        let choice = Choice { chosen: vec![Chosen { key: ClaimKey::of(ClaimKind::Walking), note: "Twice as wide".into() }], transit: None };
        let mut e = Edits::new();
        e.streets.insert("w7~n1~n2".into(), street_record());
        let plain = e.to_json();
        assert!(!plain.contains("claims"), "{plain}");
        assert_eq!(e.written_version(), VERSION);
        e.streets.insert("w7~n1~n2".into(), StreetRecord { claims: Some(choice.clone()), ..street_record() });
        assert_eq!(e.written_version(), CLAIMS_VERSION);
        let Document::Current(back) = parse(Some(&e.to_json())) else { panic!("not read back") };
        assert_eq!(back.streets["w7~n1~n2"].claims, Some(choice.clone()));
        // An explicit empty choice is a choice (none shown), kept and versioned as one.
        e.streets.insert("w7~n1~n2".into(), StreetRecord { claims: Some(Choice::default()), ..street_record() });
        assert_eq!(e.written_version(), CLAIMS_VERSION);
        // A junction scenario's choice is one too.
        let mut e = Edits::new();
        let (key, mut record) = signal_record(None);
        record.scenarios.create("A", record.state.clone()).unwrap();
        record.scenarios.set_claims(1, Some(choice)).unwrap();
        e.junctions.insert(key, record);
        assert_eq!(e.written_version(), CLAIMS_VERSION);
        // The draft decides on the raw JSON, a scenario included.
        let Ok(draft) = draft(Some(&e.to_json())) else { panic!("a draft") };
        assert!(draft.to_json().contains(r#""version":26"#), "{}", draft.to_json());
        let in_a_record = r#"{"version":5,"streets":{"w1~n1~n2":{"claims":{"chosen":[]}}},"junctions":{}}"#;
        let Ok(draft) = super::draft(Some(in_a_record)) else { panic!("a draft") };
        assert!(draft.to_json().contains(r#""version":26"#), "{}", draft.to_json());
    }

    /// A choice of one claim of `kind`, with no copy of the transit figures.
    fn choosing(kind: cityloom_util_design_model::claims::ClaimKind) -> cityloom_util_design_model::claims::Choice {
        use cityloom_util_design_model::claims::{Choice, Chosen, ClaimKey};
        Choice { chosen: vec![Chosen { key: ClaimKey::of(kind), note: String::new() }], transit: None }
    }

    /// A choice keeping a copy of the transit figures and no claim.
    fn copying() -> cityloom_util_design_model::claims::Choice {
        cityloom_util_design_model::claims::Choice { chosen: Vec::new(), transit: Some(Default::default()) }
    }

    /// What `e` is written as, after checking that it is read back the same and that a draft, deciding on the raw JSON,
    /// writes the same version.
    fn version_both_ways(e: &Edits) -> u32 {
        let version = e.written_version();
        let text = e.to_json();
        let Document::Current(back) = parse(Some(&text)) else { panic!("not read back: {text}") };
        // As saved: a junction state's label is not kept.
        let saved = |d: &Edits| serde_json::to_value((&d.streets, &d.junctions)).expect("the records serialise");
        assert_eq!(saved(&back), saved(e));
        let lower = text.replacen(&format!(r#""version":{version}"#), r#""version":5"#, 1);
        let Ok(draft) = draft(Some(&lower)) else { panic!("a draft") };
        assert!(draft.to_json().contains(&format!(r#""version":{version}"#)), "{}", draft.to_json());
        version
    }

    #[test]
    fn a_transit_claim_or_a_copy_raises_the_version() {
        use cityloom_util_design_model::claims::ClaimKind::{BusLane, BusStops, QueueJump, SignalPriority};
        assert_eq!(TRANSIT_CLAIMS_VERSION, 28);
        assert_eq!(CHOSEN_CURB_VERSION + 1, TRANSIT_CLAIMS_VERSION, "the version after the chosen curb's is the transit claims'");
        assert_eq!(NEWEST, TRANSIT_CLAIMS_VERSION);
        let choices = [BusLane, BusStops, SignalPriority, QueueJump].map(choosing).into_iter().chain([copying()]);
        for choice in choices {
            let mut e = Edits::new();
            e.streets.insert("w7~n1~n2".into(), StreetRecord { claims: Some(choice.clone()), ..street_record() });
            assert_eq!(version_both_ways(&e), TRANSIT_CLAIMS_VERSION, "a street's {choice:?}");
            let mut e = Edits::new();
            let (key, record) = signal_record(None);
            e.junctions.insert(key, JunctionRecord { claims: Some(choice.clone()), ..record });
            assert_eq!(version_both_ways(&e), TRANSIT_CLAIMS_VERSION, "a junction's {choice:?}");
        }
        // It outranks a chosen curb.
        let mut own = StreetRecord { claims: Some(copying()), ..street_record() };
        own.street.curb_chosen = true;
        let mut e = Edits::new();
        e.streets.insert("w7~n1~n2".into(), own);
        assert_eq!(version_both_ways(&e), TRANSIT_CLAIMS_VERSION);
    }

    #[test]
    fn a_scenarios_copy_raises_it_too() {
        use cityloom_util_design_model::claims::ClaimKind::QueueJump;
        for choice in [choosing(QueueJump), copying()] {
            let mut record = street_record();
            record.scenarios.create("A", record.street.clone()).unwrap();
            record.scenarios.set_claims(1, Some(choice.clone())).unwrap();
            let mut e = Edits::new();
            e.streets.insert("w7~n1~n2".into(), record);
            assert_eq!(version_both_ways(&e), TRANSIT_CLAIMS_VERSION, "a street scenario's {choice:?}");
            let (key, mut record) = signal_record(None);
            record.scenarios.create("A", record.state.clone()).unwrap();
            record.scenarios.set_claims(1, Some(choice.clone())).unwrap();
            let mut e = Edits::new();
            e.junctions.insert(key, record);
            assert_eq!(version_both_ways(&e), TRANSIT_CLAIMS_VERSION, "a junction scenario's {choice:?}");
        }
    }

    #[test]
    fn other_claims_keep_their_version() {
        use cityloom_util_design_model::claims::ClaimKind::*;
        let others = [Speed, Raised, Walking, Cycling, Planting, Transit, Driving, Parking, Crossing, LongestStage, CrossingsAdded, Corners, Control];
        for kind in others {
            let mut e = Edits::new();
            e.streets.insert("w7~n1~n2".into(), StreetRecord { claims: Some(choosing(kind)), ..street_record() });
            assert_eq!(version_both_ways(&e), CLAIMS_VERSION, "{kind:?}");
        }
    }

    #[test]
    fn the_raw_path_agrees() {
        let written = |raw: &str| {
            let Ok(draft) = draft(Some(raw)) else { panic!("a draft: {raw}") };
            let doc: serde_json::Value = serde_json::from_str(&draft.to_json()).unwrap();
            doc["version"].as_u64().unwrap() as u32
        };
        let claims = [
            r#"{"chosen":[{"key":{"kind":"bus-lane"}}]}"#,
            r#"{"chosen":[{"key":{"kind":"walking"}},{"key":{"kind":"bus-stops"}}]}"#,
            r#"{"chosen":[{"key":{"kind":"signal-priority"}}]}"#,
            r#"{"chosen":[{"key":{"kind":"queue-jump"}}]}"#,
            r#"{"chosen":[],"transit":{}}"#,
        ];
        for claims in claims {
            for section in ["streets", "junctions"] {
                let own = format!(r#"{{"version":5,"{section}":{{"k":{{"claims":{claims}}}}}}}"#);
                assert_eq!(written(&own), TRANSIT_CLAIMS_VERSION, "{own}");
                let scenario = format!(r#"{{"version":5,"{section}":{{"k":{{"scenarios":[{{"claims":{claims}}}]}}}}}}"#);
                assert_eq!(written(&scenario), TRANSIT_CLAIMS_VERSION, "{scenario}");
            }
        }
        // No copy, or a kind this build does not know: an ordinary choice.
        for claims in [r#"{"chosen":[],"transit":null}"#, r#"{"chosen":[{"key":{"kind":"transit"}},{"key":{"kind":"x"}},{}]}"#] {
            let raw = format!(r#"{{"version":5,"streets":{{"k":{{"claims":{claims}}}}}}}"#);
            assert_eq!(written(&raw), CLAIMS_VERSION, "{raw}");
        }
    }

    #[test]
    fn a_curb_chosen_for_a_painted_bike_lane_makes_the_document_the_chosen_curb_version() {
        assert_eq!(CHOSEN_CURB_VERSION, 27);
        assert_eq!(CLAIMS_VERSION + 1, CHOSEN_CURB_VERSION, "the version after the claims' is the chosen curb's");
        let mut e = Edits::new();
        let mut own = street_record();
        own.street.curb_chosen = true;
        let mut scenario = street_record();
        assert!(scenario.scenarios.create("A", own.street.clone()).is_ok());
        for record in [own, scenario] {
            e.streets.insert("w7~n1~n2".into(), record.clone());
            assert_eq!(e.written_version(), CHOSEN_CURB_VERSION);
            let Document::Current(back) = parse(Some(&e.to_json())) else { panic!("not read back") };
            assert_eq!(back.streets["w7~n1~n2"], record);
            // the draft decides on the raw JSON alike
            let Ok(draft) = draft(Some(&e.to_json().replace(r#""version":27"#, r#""version":5"#))) else { panic!("a draft") };
            assert!(draft.to_json().contains(r#""version":27"#), "{}", draft.to_json());
        }
        e.streets.insert("w7~n1~n2".into(), street_record());
        assert!(!e.to_json().contains("curb_chosen"));
        assert_eq!(e.written_version(), VERSION);
    }

    fn pedestrian_record() -> StreetRecord {
        use crate::street::model::{Piece, Street};
        use cityloom_util_text_model::catalogue::{Side, StreetClass, kind_index};
        let walk = Piece { kind: kind_index("sidewalk").unwrap(), width_mm: 3000, direction: None, variants: Vec::new() };
        StreetRecord {
            ways: [8].into(),
            nodes: [1, 2].into(),
            leaving: [(1, 90)].into(),
            scenarios: Default::default(),
            claims: None,
            import: None,
            street: Street::imported(StreetClass::Local, Side::Right, &[walk]).named("Rue Piétonne"),
        }
    }

    #[test]
    fn a_pedestrian_street_comes_back_with_the_class_it_had() {
        let mut e = Edits::new();
        e.streets.insert("w8~n1~n2".into(), pedestrian_record());
        let Document::Current(back) = parse(Some(&e.to_json())) else { panic!("not read back") };
        let street = &back.streets["w8~n1~n2"].street;
        assert_eq!(
            (street.class, street.class_before),
            (cityloom_util_text_model::catalogue::StreetClass::Pedestrian, Some(cityloom_util_text_model::catalogue::StreetClass::Local))
        );
        assert_eq!(back, e);
    }

    #[test]
    fn a_record_without_an_import_stamp_or_from_before_importer_11_is_stale() {
        use serde_json::json;
        assert!(is_stale(&json!({})));
        assert!(is_stale(&json!({"import": 10})));
        assert!(!is_stale(&json!({"import": 11})));
        assert!(!is_stale(&json!({"import": 12})));
        assert!(is_stale(&json!({"import": "11"})));
    }

    #[test]
    fn a_typed_record_is_stale_exactly_when_its_json_is() {
        let junction = || {
            let city = crate::city::model::City::new();
            let node = city.view(0).nodes.iter().find(|n| n.junction).unwrap().uid;
            city.junction_record(node).unwrap().1
        };
        for import in [None, Some(10), Some(11), Some(12)] {
            let street = StreetRecord { import, ..street_record() };
            assert_eq!(is_stale_record(&street), is_stale(&serde_json::to_value(&street).unwrap()), "street {import:?}");
            assert_eq!(Stamped::import(&street), import);
            let junction = JunctionRecord { import, ..junction() };
            assert_eq!(is_stale_record(&junction), is_stale(&serde_json::to_value(&junction).unwrap()), "junction {import:?}");
            assert_eq!(Stamped::import(&junction), import);
        }
    }

    #[test]
    fn a_document_holding_a_stamped_record_is_written_as_the_import_stamp_version() {
        let mut e = Edits::new();
        e.streets.insert("w7~n1~n2".into(), StreetRecord { import: None, ..street_record() });
        assert_eq!(e.written_version(), VERSION);
        e.streets.insert("w7~n1~n2".into(), StreetRecord { import: Some(11), ..street_record() });
        assert_eq!(e.written_version(), IMPORT_STAMP_VERSION);
        let Document::Current(back) = parse(Some(&e.to_json())) else { panic!("not read back") };
        assert_eq!(back, Edits { version: IMPORT_STAMP_VERSION, ..e.clone() });
        assert!(e.to_json().contains(&format!("\"version\":{IMPORT_STAMP_VERSION}")));
    }

    #[test]
    fn a_document_read_at_the_import_stamp_version_stays_there_when_its_last_record_goes() {
        let mut e = Edits::new();
        e.streets.insert("w7~n1~n2".into(), StreetRecord { import: Some(11), ..street_record() });
        let kept = e.to_json();
        assert!(kept.contains(&format!("\"version\":{IMPORT_STAMP_VERSION}")));
        let Ok(mut draft) = draft(Some(&kept)) else { panic!("a draft") };
        draft.remove_street("w7~n1~n2");
        let back: serde_json::Value = serde_json::from_str(&draft.to_json()).unwrap();
        assert_eq!(back["version"], IMPORT_STAMP_VERSION, "an older build must not write unstamped records into it again");
        // nor when no stamped record is left in a document read at it
        let unstamped = format!(r#"{{"version":{IMPORT_STAMP_VERSION},"streets":{{"w1~n1~n2":{{"ways":[1]}}}},"junctions":{{}}}}"#);
        let Document::Current(read) = parse(Some(&unstamped)) else { panic!("read") };
        assert_eq!(read.version, IMPORT_STAMP_VERSION);
        assert!(read.to_json().contains(&format!("\"version\":{IMPORT_STAMP_VERSION}")));
        let Ok(draft) = super::draft(Some(&unstamped)) else { panic!("a draft") };
        assert!(draft.to_json().contains(&format!("\"version\":{IMPORT_STAMP_VERSION}")));
    }

    fn street_record() -> StreetRecord {
        StreetRecord {
            ways: [7].into(),
            nodes: [1, 2].into(),
            leaving: [(1, 90)].into(),
            scenarios: Default::default(),
            claims: None,
            import: None,
            street: crate::street::model::Street::sample(0, cityloom_util_text_model::catalogue::Side::Right),
        }
    }

    /// A street of two zones, the second with a section of its own and a name, anchored at its last end.
    fn zoned_record() -> StreetRecord {
        let mut street =
            crate::street::model::zoned(crate::street::model::Street::sample(0, cityloom_util_text_model::catalogue::Side::Right), &[0, 20_000], 60_000);
        let mut own = street.segments.clone();
        own[0].width_mm += 100;
        street.zones[1].segments = Some(own);
        street.zones[1].name = Some("Market block".into());
        street.from_end = crate::street::model::ZoneEnd::Last;
        StreetRecord { street, ..street_record() }
    }

    #[test]
    fn a_document_with_no_zone_is_still_written_as_version_5_and_a_one_zone_street_record_is_byte_identical() {
        assert_eq!(VERSION, 5, "a document with no zone stays 5");
        assert_eq!(ZONES_VERSION, 6);
        assert_eq!(SPEED_VERSION, 7);
        assert_eq!(CURB_VERSION, 8);
        assert_eq!(STOP_VERSION, 9);
        assert_eq!(SIGNAL_VERSION, 10);
        assert_eq!(GREEN_VERSION, 11);
        assert_eq!(CALMING_VERSION, 12);
        assert_eq!(ZONE_SPEED_VERSION, 13);
        assert_eq!(CHICANE_VERSION, 14);
        assert_eq!(FILTER_VERSION, 15);
        assert_eq!(SCENARIO_VERSION, 16);
        assert_eq!(IMPORT_STAMP_VERSION, 17);
        assert_eq!(CALLS_VERSION, 18);
        assert_eq!(DETECTION_VERSION, 19);
        assert_eq!(ACTUATION_VERSION, 20);
        assert_eq!(BICYCLE_VERSION, 21);
        assert_eq!(TRANSIT_VERSION, 22);
        assert_eq!(PREEMPTION_VERSION, 23);
        assert_eq!(PLANS_VERSION, 24);
        assert_eq!(NEWEST, TRANSIT_CLAIMS_VERSION);
        let record = street_record();
        let text = serde_json::to_string(&record).unwrap();
        for absent in ["zones", "from_end", "length_mm", "speed_kmh"] {
            assert!(!text.contains(absent), "{absent} is written only for a zoned street: {text}");
        }
        let mut e = Edits::new();
        e.streets.insert("w7~n1~n2".into(), record.clone());
        assert!(e.to_json().starts_with(r#"{"version":5,"#), "{}", e.to_json());
        assert!(e.to_json().contains(&text), "the record is written byte for byte as before");
        let mut d = Draft::new();
        assert!(d.put_street("w7~n1~n2", &record));
        assert!(d.to_json().contains(r#""version":5"#));
        assert!(d.to_json().contains(&serde_json::to_value(&record).unwrap().to_string()), "the draft keeps it as a value, in the same bytes");
    }

    fn speed_record(speed: crate::street::model::Speed) -> StreetRecord {
        let mut r = street_record();
        r.street.speed = speed;
        r
    }

    fn curb_record() -> StreetRecord {
        let mut r = street_record();
        r.street.curb.push(crate::street::model::Instance {
            side: cityloom_util_text_model::catalogue::Side::Right,
            from_mm: 0,
            length_mm: 6_000,
            use_: crate::street::model::Use::Parking,
        });
        r
    }

    #[test]
    fn a_record_with_curb_uses_is_written_as_version_8() {
        let mut e = Edits::new();
        e.streets.insert("w7~n1~n2".into(), curb_record());
        assert_eq!(e.written_version(), 8);
        assert!(e.to_json().starts_with(r#"{"version":8,"#), "{}", e.to_json());
        assert!(e.to_json().contains(r#""use":"parking""#), "{}", e.to_json());
        // with a speed and zones too, the curbside's version is the newest
        e.streets.insert("w8~n1~n2".into(), speed_record(crate::street::model::Speed::Kmh(30)));
        e.streets.insert("w9~n1~n2".into(), zoned_record());
        assert_eq!(e.written_version(), 8);
        let Document::Current(back) = parse(Some(&e.to_json())) else { panic!("not read back") };
        assert_eq!(back.streets["w7~n1~n2"].street.curb, curb_record().street.curb);
        // the draft decides on the raw JSON
        let mut d = Draft::new();
        assert!(d.put_street("w7~n1~n2", &curb_record()));
        assert!(d.to_json().contains(r#""version":8"#), "{}", d.to_json());
        d.remove_street("w7~n1~n2");
        assert!(d.to_json().contains(r#""version":5"#));
        // an empty list is not curbside uses
        let mut empty = Edits::new();
        empty.streets.insert("w7~n1~n2".into(), street_record());
        assert_eq!(empty.written_version(), 5);
    }

    #[test]
    fn a_version_8_document_is_read() {
        let text = r#"{"version":8,"streets":{},"junctions":{}}"#;
        assert!(matches!(parse(Some(text)), Document::Current(_)));
        assert!(draft(Some(text)).is_ok());
    }

    fn calming_record() -> StreetRecord {
        let mut r = street_record();
        r.street.calming.push(crate::street::model::Calming { from_mm: 10_000, length_mm: 7_000, kind: crate::street::model::CalmingKind::Table, first: None });
        r
    }

    #[test]
    fn a_record_with_calming_is_written_as_calming_version() {
        let mut e = Edits::new();
        e.streets.insert("w7~n1~n2".into(), calming_record());
        assert_eq!(e.written_version(), CALMING_VERSION);
        assert!(e.to_json().starts_with(r#"{"version":12,"#), "{}", e.to_json());
        assert!(e.to_json().contains(r#""kind":"table""#), "{}", e.to_json());
        // with stops, curbside uses, a speed and zones too, the calming version is the newest
        e.streets.insert("w6~n1~n2".into(), stop_record());
        e.streets.insert("w8~n1~n2".into(), curb_record());
        e.streets.insert("w9~n1~n2".into(), zoned_record());
        assert_eq!(e.written_version(), CALMING_VERSION);
        let Document::Current(back) = parse(Some(&e.to_json())) else { panic!("not read back") };
        assert_eq!(back.streets["w7~n1~n2"].street.calming, calming_record().street.calming);
        // the draft decides on the raw JSON, and goes back to 5 when the record goes
        let mut d = Draft::new();
        assert!(d.put_street("w7~n1~n2", &calming_record()));
        assert!(d.to_json().contains(r#""version":12"#), "{}", d.to_json());
        d.remove_street("w7~n1~n2");
        assert!(d.to_json().contains(r#""version":5"#));
    }

    #[test]
    fn a_document_without_calming_keeps_its_version() {
        let mut e = Edits::new();
        e.streets.insert("w7~n1~n2".into(), stop_record());
        assert_eq!(e.written_version(), STOP_VERSION);
        let mut empty = Edits::new();
        empty.streets.insert("w7~n1~n2".into(), street_record());
        assert_eq!(empty.written_version(), VERSION);
        assert!(!empty.to_json().contains("calming"));
        let raw: Value = serde_json::from_str(r#"{"streets":{"a":{"street":{"calming":[]}}}}"#).unwrap();
        assert!(!holds_calming(raw.as_object().unwrap()), "an empty list is not calming");
    }

    fn chicane_record() -> StreetRecord {
        let mut r = street_record();
        r.street.calming.push(crate::street::model::Calming {
            from_mm: 10_000,
            length_mm: 24_000,
            kind: crate::street::model::CalmingKind::Chicane,
            first: Some(cityloom_util_text_model::catalogue::Side::Left),
        });
        r
    }

    #[test]
    fn a_chicane_is_written_as_chicane_version_and_tables_alone_keep_calming_version() {
        let mut e = Edits::new();
        e.streets.insert("w6~n1~n2".into(), calming_record());
        assert_eq!(e.written_version(), CALMING_VERSION, "a table is readable by the build before chicanes");
        e.streets.insert("w7~n1~n2".into(), chicane_record());
        assert_eq!(e.written_version(), CHICANE_VERSION);
        assert!(e.to_json().starts_with(r#"{"version":14,"#), "{}", e.to_json());
        assert!(e.to_json().contains(r#""kind":"chicane","first":"left""#), "{}", e.to_json());
        // newest over a zone's speed and the rest
        e.streets.insert("w8~n1~n2".into(), zone_speed_record());
        assert_eq!(e.written_version(), CHICANE_VERSION);
        let Document::Current(back) = parse(Some(&e.to_json())) else { panic!("not read back") };
        assert_eq!(back.streets["w7~n1~n2"].street.calming, chicane_record().street.calming);
        // the draft decides on the raw JSON, and drops back to the tables' version when the chicane goes
        let mut d = Draft::new();
        assert!(d.put_street("w6~n1~n2", &calming_record()));
        assert!(d.put_street("w7~n1~n2", &chicane_record()));
        assert!(d.to_json().contains(r#""version":14"#), "{}", d.to_json());
        d.remove_street("w7~n1~n2");
        assert!(d.to_json().contains(r#""version":12"#), "{}", d.to_json());
    }

    #[test]
    fn a_document_of_the_version_before_chicanes_is_read_and_rewritten_as_it_is() {
        let mut e = Edits::new();
        e.streets.insert("w7~n1~n2".into(), zone_speed_record());
        let text = e.to_json();
        assert!(text.contains(r#""version":13"#));
        let Document::Current(back) = parse(Some(&text)) else { panic!("not read") };
        assert_eq!(back.written_version(), ZONE_SPEED_VERSION);
    }

    fn filter_record() -> StreetRecord {
        let mut r = street_record();
        r.street.calming.push(crate::street::model::Calming {
            from_mm: 10_000,
            length_mm: 2_000,
            kind: crate::street::model::CalmingKind::ModalFilter,
            first: None,
        });
        r
    }

    #[test]
    fn a_modal_filter_is_written_as_filter_version_and_chicanes_alone_keep_theirs() {
        let mut e = Edits::new();
        e.streets.insert("w7~n1~n2".into(), chicane_record());
        assert_eq!(e.written_version(), CHICANE_VERSION, "a chicane is readable by the build before filters");
        e.streets.insert("w8~n1~n2".into(), filter_record());
        assert_eq!(e.written_version(), FILTER_VERSION);
        assert!(e.to_json().starts_with(r#"{"version":15,"#), "{}", e.to_json());
        assert!(e.to_json().contains(r#""kind":"modal_filter""#), "{}", e.to_json());
        let Document::Current(back) = parse(Some(&e.to_json())) else { panic!("not read back") };
        assert_eq!(back.streets["w8~n1~n2"].street.calming, filter_record().street.calming);
        // the draft decides on the raw JSON, and drops back when the filter goes
        let mut d = Draft::new();
        assert!(d.put_street("w7~n1~n2", &chicane_record()));
        assert!(d.put_street("w8~n1~n2", &filter_record()));
        assert!(d.to_json().contains(r#""version":15"#), "{}", d.to_json());
        d.remove_street("w8~n1~n2");
        assert!(d.to_json().contains(r#""version":14"#), "{}", d.to_json());
    }

    #[test]
    fn a_document_of_the_version_before_filters_is_read_and_rewritten_as_it_is() {
        let mut e = Edits::new();
        e.streets.insert("w7~n1~n2".into(), chicane_record());
        let text = e.to_json();
        assert!(text.contains(r#""version":14"#));
        let Document::Current(back) = parse(Some(&text)) else { panic!("not read") };
        assert_eq!(back.written_version(), CHICANE_VERSION);
    }

    fn zone_speed_record() -> StreetRecord {
        let mut r = zoned_record();
        r.street.zones[1].speed = crate::street::model::Speed::Kmh(30);
        r
    }

    #[test]
    fn a_zone_with_a_speed_is_written_as_zone_speed_version() {
        let mut e = Edits::new();
        e.streets.insert("w7~n1~n2".into(), zone_speed_record());
        assert_eq!(e.written_version(), ZONE_SPEED_VERSION);
        assert!(e.to_json().starts_with(r#"{"version":13,"#), "{}", e.to_json());
        assert!(e.to_json().contains(r#""speed_kmh":30"#), "{}", e.to_json());
        // newest over calming and the rest
        e.streets.insert("w6~n1~n2".into(), calming_record());
        assert_eq!(e.written_version(), ZONE_SPEED_VERSION);
        let Document::Current(back) = parse(Some(&e.to_json())) else { panic!("not read back") };
        assert_eq!(back.streets["w7~n1~n2"].street.zones[1].speed, crate::street::model::Speed::Kmh(30));
        // the draft decides on the raw JSON, and drops back when the record goes
        let mut d = Draft::new();
        assert!(d.put_street("w7~n1~n2", &zone_speed_record()));
        assert!(d.to_json().contains(r#""version":13"#), "{}", d.to_json());
        d.remove_street("w7~n1~n2");
        assert!(d.to_json().contains(r#""version":5"#));
    }

    #[test]
    fn a_zoned_street_whose_zones_follow_the_street_keeps_the_zones_version() {
        let mut e = Edits::new();
        e.streets.insert("w7~n1~n2".into(), zoned_record());
        assert_eq!(e.written_version(), ZONES_VERSION);
        let raw: Value = serde_json::from_str(r#"{"streets":{"a":{"street":{"zones":[{"from_mm":0}]}}}}"#).unwrap();
        assert!(!holds_zone_speed(raw.as_object().unwrap()));
        let raw: Value = serde_json::from_str(r#"{"streets":{"a":{"street":{"zones":[{"from_mm":0,"speed_kmh":null}]}}}}"#).unwrap();
        assert!(holds_zone_speed(raw.as_object().unwrap()), "a zone with no limit of its own is a decision too");
    }

    #[test]
    fn a_document_above_newest_is_not_read() {
        assert_eq!(NEWEST, TRANSIT_CLAIMS_VERSION);
        let text = format!(r#"{{"version":{},"streets":{{}},"junctions":{{}}}}"#, NEWEST + 1);
        assert!(matches!(parse(Some(&text)), Document::Future));
        assert!(matches!(draft(Some(&text)), Err(Document::Future)));
        let own = format!(r#"{{"version":{FILTER_VERSION},"streets":{{}},"junctions":{{}}}}"#);
        assert!(matches!(parse(Some(&own)), Document::Current(_)));
    }

    #[test]
    fn a_calming_record_cannot_be_read_under_an_older_version_number() {
        // an older build (newest SIGNAL_VERSION) treats the document as a newer one: the number is above its own.
        let mut e = Edits::new();
        e.streets.insert("w7~n1~n2".into(), calming_record());
        let written: Value = serde_json::from_str(&e.to_json()).unwrap();
        assert!(written["version"].as_u64().unwrap() > u64::from(SIGNAL_VERSION));
        // a record of a document that claims an older number is raised to the calming version on its next write
        let mut doc: Value = serde_json::from_str(&e.to_json()).unwrap();
        doc["version"] = SIGNAL_VERSION.into();
        let Document::Current(back) = parse(Some(&doc.to_string())) else { panic!("not read") };
        assert_eq!(back.written_version(), CALMING_VERSION);
        let mut d = draft(Some(&doc.to_string())).unwrap();
        assert!(d.to_json().contains(r#""version":12"#), "{}", d.to_json());
        d.remove_street("w7~n1~n2");
    }

    fn stop_record() -> StreetRecord {
        let mut r = street_record();
        r.street.stops.push(crate::street::model::Stop {
            side: cityloom_util_text_model::catalogue::Side::Right,
            from_mm: 0,
            length_mm: 12_000,
            kind: crate::street::model::StopKind::Curb,
            shelter: true,
            name: Some("Mont-Royal".into()),
        });
        r
    }

    #[test]
    fn a_record_with_stops_is_written_as_the_stop_version() {
        let mut e = Edits::new();
        e.streets.insert("w7~n1~n2".into(), stop_record());
        assert_eq!(e.written_version(), STOP_VERSION);
        assert!(e.to_json().starts_with(r#"{"version":9,"#), "{}", e.to_json());
        assert!(e.to_json().contains(r#""shelter":true"#), "{}", e.to_json());
        // with curbside uses, a speed and zones too, the stops' version is the newest
        e.streets.insert("w6~n1~n2".into(), curb_record());
        e.streets.insert("w8~n1~n2".into(), speed_record(crate::street::model::Speed::Kmh(30)));
        e.streets.insert("w9~n1~n2".into(), zoned_record());
        assert_eq!(e.written_version(), STOP_VERSION);
        let Document::Current(back) = parse(Some(&e.to_json())) else { panic!("not read back") };
        assert_eq!(back.streets["w7~n1~n2"].street.stops, stop_record().street.stops);
        // the draft decides on the raw JSON
        let mut d = Draft::new();
        assert!(d.put_street("w7~n1~n2", &stop_record()));
        assert!(d.to_json().contains(r#""version":9"#), "{}", d.to_json());
        d.remove_street("w7~n1~n2");
        assert!(d.to_json().contains(r#""version":5"#));
        // an empty list is not stops, and curbside uses alone stay version 8
        let mut empty = Edits::new();
        empty.streets.insert("w7~n1~n2".into(), street_record());
        assert_eq!(empty.written_version(), 5);
        empty.streets.insert("w6~n1~n2".into(), curb_record());
        assert_eq!(empty.written_version(), 8);
    }

    #[test]
    fn a_stop_version_document_is_read() {
        let text = r#"{"version":9,"streets":{},"junctions":{}}"#;
        assert!(matches!(parse(Some(text)), Document::Current(_)));
        assert!(draft(Some(text)).is_ok());
    }

    fn green_record() -> StreetRecord {
        use crate::street::model::{Green, GreenKind, TreeSize};
        let mut r = street_record();
        r.street.length_mm = Some(60_000);
        r.street.green.push(Green { kind: GreenKind::Tree, from_mm: 12_000, length_mm: 1_900, offset_mm: 1_000, width_mm: 1_900, size: Some(TreeSize::M) });
        r
    }

    #[test]
    fn a_record_with_green_is_written_as_the_green_version() {
        let mut e = Edits::new();
        e.streets.insert("w7~n1~n2".into(), green_record());
        assert_eq!(e.written_version(), GREEN_VERSION);
        assert!(e.to_json().starts_with(r#"{"version":11,"#), "{}", e.to_json());
        assert!(e.to_json().contains(r#""kind":"tree""#), "{}", e.to_json());
        // with stops, curbside uses, a speed, zones and a signal plan too, green's version is the newest
        e.streets.insert("w6~n1~n2".into(), stop_record());
        e.streets.insert("w8~n1~n2".into(), curb_record());
        assert_eq!(e.written_version(), GREEN_VERSION);
        let Document::Current(back) = parse(Some(&e.to_json())) else { panic!("not read back") };
        assert_eq!(back.streets["w7~n1~n2"].street.green, green_record().street.green);
        // the draft decides on the raw JSON
        let mut d = Draft::new();
        assert!(d.put_street("w7~n1~n2", &green_record()));
        assert!(d.to_json().contains(r#""version":11"#), "{}", d.to_json());
        d.remove_street("w7~n1~n2");
        assert!(d.to_json().contains(r#""version":5"#));
        // an empty list is not green: the stops' version stays
        let mut empty = Edits::new();
        empty.streets.insert("w7~n1~n2".into(), stop_record());
        assert_eq!(empty.written_version(), STOP_VERSION);
        // a street without green is written byte for byte as before
        assert!(!serde_json::to_string(&stop_record()).unwrap().contains("green"));
    }

    #[test]
    fn a_green_version_document_is_read() {
        let text = r#"{"version":11,"streets":{},"junctions":{}}"#;
        assert!(matches!(parse(Some(text)), Document::Current(_)));
        assert!(draft(Some(text)).is_ok());
    }

    #[test]
    fn a_newer_document_is_left_alone() {
        let text = format!(r#"{{"version":{},"streets":{{}},"junctions":{{}}}}"#, NEWEST + 1);
        assert!(matches!(parse(Some(&text)), Document::Future));
        assert!(matches!(draft(Some(&text)), Err(Document::Future)));
    }

    #[test]
    fn a_record_with_a_speed_is_written_as_version_7() {
        use crate::street::model::Speed;
        let mut e = Edits::new();
        e.streets.insert("w7~n1~n2".into(), speed_record(Speed::Kmh(30)));
        assert_eq!(e.written_version(), 7);
        assert!(e.to_json().starts_with(r#"{"version":7,"#), "{}", e.to_json());
        assert!(e.to_json().contains(r#""speed_kmh":30"#));
        // zones and a speed together: the speed's version is the newer
        e.streets.insert("w8~n1~n2".into(), zoned_record());
        assert_eq!(e.written_version(), 7);
        // the draft decides on the raw JSON
        let mut d = Draft::new();
        assert!(d.put_street("w7~n1~n2", &speed_record(Speed::Kmh(30))));
        assert!(d.to_json().contains(r#""version":7"#));
        d.remove_street("w7~n1~n2");
        assert!(d.to_json().contains(r#""version":5"#));
    }

    #[test]
    fn a_not_set_speed_also_writes_version_7() {
        use crate::street::model::Speed;
        let mut e = Edits::new();
        e.streets.insert("w7~n1~n2".into(), speed_record(Speed::NotSet));
        assert_eq!(e.written_version(), 7);
        assert!(e.to_json().contains(r#""speed_kmh":null"#), "{}", e.to_json());
        let mut d = Draft::new();
        assert!(d.put_street("w7~n1~n2", &speed_record(Speed::NotSet)));
        assert!(d.to_json().contains(r#""version":7"#), "{}", d.to_json());
        let Document::Current(back) = parse(Some(&e.to_json())) else { panic!("not read back") };
        assert_eq!(back.streets["w7~n1~n2"].street.speed, Speed::NotSet);
    }

    #[test]
    fn a_version_7_document_with_speeds_and_no_zones_is_read() {
        use crate::street::model::Speed;
        let mut e = Edits::new();
        e.streets.insert("w7~n1~n2".into(), speed_record(Speed::Kmh(30)));
        let Document::Current(read) = parse(Some(&e.to_json())) else { panic!("a version 7 document is read") };
        assert_eq!(read.version, 7);
        assert_eq!(read.streets["w7~n1~n2"].street.speed_kmh(), Some(30));
    }

    #[test]
    fn a_document_holding_a_zoned_street_is_written_as_version_6_and_back_to_5_when_the_last_zoned_record_goes() {
        let version = |text: &str| serde_json::from_str::<serde_json::Value>(text).unwrap()["version"].clone();
        let mut e = Edits::new();
        e.streets.insert("w7~n1~n2".into(), street_record());
        assert_eq!(version(&e.to_json()), 5);
        e.streets.insert("w8~n1~n2".into(), zoned_record());
        assert_eq!(version(&e.to_json()), 6);
        e.streets.remove("w8~n1~n2");
        assert_eq!(version(&e.to_json()), 5);

        let mut d = Draft::new();
        assert!(d.put_street("w7~n1~n2", &street_record()));
        assert_eq!(version(&d.to_json()), 5);
        assert!(d.put_street("w8~n1~n2", &zoned_record()));
        assert_eq!(version(&d.to_json()), 6);
        assert!(d.put_street("w9~n1~n2", &zoned_record()));
        d.remove_street("w8~n1~n2");
        assert_eq!(version(&d.to_json()), 6, "another zoned record is still held");
        d.remove_street("w9~n1~n2");
        assert_eq!(version(&d.to_json()), 5);
        // the draft decides on the raw JSON, a record this build cannot read included
        assert!(d.put_raw(STREETS, "w5~n1~n2", serde_json::json!({"street": {"class": "Hovercraft", "zones": [{"from_mm": 0}]}})));
        assert_eq!(version(&d.to_json()), 6);
        d.remove_raw(STREETS, "w5~n1~n2");
        assert_eq!(version(&d.to_json()), 5);
        assert!(d.put_raw(STREETS, "w5~n1~n2", serde_json::json!({"street": {"zones": []}})));
        assert_eq!(version(&d.to_json()), 5, "an empty list of zones is no zone");
    }

    #[test]
    fn versions_4_5_and_6_are_read_and_one_past_the_newest_is_a_newer_document_left_alone() {
        for v in [4, 5, 6] {
            let text = format!(r#"{{"version":{v},"streets":{{}},"junctions":{{}}}}"#);
            assert!(matches!(parse(Some(&text)), Document::Current(_)), "{v}");
            assert!(draft(Some(&text)).is_ok(), "{v}");
        }
        let seven = format!(r#"{{"version":{},"streets":{{}},"junctions":{{}}}}"#, NEWEST + 1);
        assert!(matches!(parse(Some(&seven)), Document::Future));
        assert!(matches!(draft(Some(&seven)), Err(Document::Future)));
        let three = r#"{"version":3,"streets":{},"junctions":{}}"#;
        assert!(matches!(parse(Some(three)), Document::Damaged(_)));
        assert!(matches!(draft(Some(three)), Err(Document::Damaged(_))));
    }

    #[test]
    fn a_zoned_record_round_trips_through_the_document() {
        let record = zoned_record();
        let mut e = Edits::new();
        e.streets.insert("w8~n1~n2".into(), record.clone());
        let text = e.to_json();
        let Document::Current(back) = parse(Some(&text)) else { panic!("not read") };
        assert_eq!(back.streets["w8~n1~n2"], record);
        assert_eq!(back.version, 6, "the document read is the one it would be written as");
        let Ok(mut d) = draft(Some(&text)) else { panic!("not a draft") };
        assert!(d.put_street("w7~n1~n2", &street_record()));
        let again: serde_json::Value = serde_json::from_str(&d.to_json()).unwrap();
        assert_eq!(again["version"], 6);
        assert_eq!(again["streets"]["w8~n1~n2"], serde_json::from_str::<serde_json::Value>(&text).unwrap()["streets"]["w8~n1~n2"]);
    }

    #[test]
    fn the_pinned_shape_of_a_zoned_record_adds_exactly_these_paths() {
        let mut one = Edits::new();
        one.streets.insert("w7~n1~n2".into(), street_record());
        let mut zoned = Edits::new();
        zoned.streets.insert("w7~n1~n2".into(), zoned_record());
        let paths = |e: &Edits| {
            let mut out = BTreeSet::new();
            shape(&serde_json::from_str(&e.to_json()).unwrap(), "", &mut out);
            out
        };
        let (before, after) = (paths(&one), paths(&zoned));
        let added: Vec<&str> = after.difference(&before).map(String::as_str).collect();
        let want = [
            ".streets.<key>.street.from_end: string",
            ".streets.<key>.street.length_mm: number",
            ".streets.<key>.street.zones: array",
            ".streets.<key>.street.zones[].from_mm: number",
            ".streets.<key>.street.zones[].name: string",
            ".streets.<key>.street.zones[].segments: array",
            ".streets.<key>.street.zones[].segments[].curb: null",
            ".streets.<key>.street.zones[].segments[].curb: number",
            ".streets.<key>.street.zones[].segments[].direction: null",
            ".streets.<key>.street.zones[].segments[].direction: number",
            ".streets.<key>.street.zones[].segments[].kind: number",
            ".streets.<key>.street.zones[].segments[].material: number",
            ".streets.<key>.street.zones[].segments[].tram: bool",
            ".streets.<key>.street.zones[].segments[].uid: number",
            ".streets.<key>.street.zones[].segments[].variants: array",
            ".streets.<key>.street.zones[].segments[].width_mm: number",
            ".streets.<key>.street.zones[].segments[]: object",
            ".streets.<key>.street.zones[]: object",
        ];
        // the zoned street's own sample may lack some piece types: only the listed paths may be added, and the core ones must be
        for a in &added {
            assert!(want.contains(a), "unexpected path {a}");
        }
        for core in want[..6].iter().chain(&want[15..]) {
            assert!(added.contains(core), "missing path {core}: {added:#?}");
        }
        assert!(before.is_subset(&after), "a zoned record drops no path of the one-zone record");
        assert_eq!(serde_json::from_str::<serde_json::Value>(&zoned.to_json()).unwrap()["version"], ZONES_VERSION);
    }

    #[test]
    fn a_record_that_cannot_be_read_is_left_out_and_the_others_are_read() {
        let mut e = Edits::new();
        e.streets.insert("w7~n1~n2".into(), street_record());
        let mut value: serde_json::Value = serde_json::from_str(&e.to_json()).unwrap();
        // written by a build whose streets have a class this one does not know
        let mut odd = value["streets"]["w7~n1~n2"].clone();
        odd["street"]["class"] = "Hovercraft".into();
        value["streets"]["w9~n1~n2"] = odd;
        let Document::Current(read) = parse(Some(&value.to_string())) else { panic!("the document is not read") };
        assert_eq!(read.streets.keys().collect::<Vec<_>>(), ["w7~n1~n2"]);
    }

    #[test]
    fn a_change_keeps_every_record_it_does_not_touch_as_it_was_kept_readable_or_not() {
        let mut e = Edits::new();
        e.streets.insert("w7~n1~n2".into(), street_record());
        let mut value: serde_json::Value = serde_json::from_str(&e.to_json()).unwrap();
        value["streets"]["w9~n1~n2"] = serde_json::json!({ "from": "a newer build", "street": { "class": "Hovercraft" } });
        value["streets"]["w7~n1~n2"]["note"] = "a field this build does not know".into();
        let Ok(mut draft) = draft(Some(&value.to_string())) else { panic!("not a document of this version") };
        assert!(draft.put_street("w8~n1~n2", &street_record()));
        draft.remove_street("w5~n1~n2");
        let back: serde_json::Value = serde_json::from_str(&draft.to_json()).unwrap();
        assert_eq!(back["streets"]["w9~n1~n2"], value["streets"]["w9~n1~n2"], "an unreadable record is written back unchanged");
        assert_eq!(back["streets"]["w7~n1~n2"], value["streets"]["w7~n1~n2"], "an unknown field of another record too");
        assert!(back["streets"]["w8~n1~n2"].is_object());
        assert_eq!(back["version"], VERSION);
    }

    /// Every field of a value, as `path: type`, arrays as `[]`.
    fn shape(value: &serde_json::Value, at: &str, out: &mut BTreeSet<String>) {
        use serde_json::Value::*;
        match value {
            Object(map) => {
                out.insert(format!("{at}: object"));
                for (k, v) in map {
                    // map keys that are ids or keys are data, not fields
                    let id = |k: &str| k.trim_start_matches('n').chars().all(|c| c.is_ascii_digit()) && !k.is_empty();
                    let field = if id(k) || k.contains('~') { "<key>" } else { k.as_str() };
                    shape(v, &format!("{at}.{field}"), out);
                }
            }
            Array(items) => {
                out.insert(format!("{at}: array"));
                items.iter().for_each(|v| shape(v, &format!("{at}[]"), out));
            }
            String(_) => drop(out.insert(format!("{at}: string"))),
            Number(_) => drop(out.insert(format!("{at}: number"))),
            Bool(_) => drop(out.insert(format!("{at}: bool"))),
            Null => drop(out.insert(format!("{at}: null"))),
        }
    }

    #[test]
    fn a_junction_record_with_signal_timing_round_trips_and_one_written_before_it_reads_as_untimed() {
        use crate::junction::model::{SIGNAL, Timing};
        let city = crate::city::model::City::new();
        let junction = city.view(0).nodes.iter().find(|n| n.junction).unwrap().uid;
        let (key, mut record) = city.junction_record(junction).unwrap();
        record.import = None; // as an older build wrote it
        assert!(record.state.arms.iter().all(|a| a.timing.is_none()), "an arm never timed has none to write");
        record.state.control = SIGNAL;
        let timing = Timing { green_s: 40, yellow_s: 4, all_red_s: 3, transit_lead_s: 6 };
        record.state.arms[0].timing = Some(timing);
        let mut e = Edits::new();
        e.junctions.insert(key.clone(), record);
        let text = e.to_json();
        assert!(text.contains("\"timing\""), "{text}");
        let Document::Current(back) = parse(Some(&text)) else { panic!("not a document of this version") };
        assert_eq!(back.junctions[&key].state.arms[0].timing, Some(timing));
        assert!(back.junctions[&key].state.arms[1..].iter().all(|a| a.timing.is_none()));
        // A record written before timing existed reads as untimed, and the document is still this version's.
        let mut value: serde_json::Value = serde_json::from_str(&text).unwrap();
        for arm in value["junctions"][&key]["state"]["arms"].as_array_mut().unwrap() {
            arm.as_object_mut().unwrap().remove("timing");
        }
        let Document::Current(old) = parse(Some(&value.to_string())) else { panic!("not a document of this version") };
        assert!(old.junctions[&key].state.arms.iter().all(|a| a.timing.is_none()));
        assert_eq!(old.version, VERSION);
    }

    #[test]
    fn a_junction_record_with_an_edited_signal_plan_is_written_as_the_signal_version_and_older_records_read_as_suggested() {
        use crate::junction::model::{SIGNAL, Timing};
        let city = crate::city::model::City::new();
        let junction = city.view(0).nodes.iter().find(|n| n.junction).unwrap().uid;
        let (key, mut record) = city.junction_record(junction).unwrap();
        record.import = None; // as an older build wrote it
        record.state.control = SIGNAL;
        let timing = Timing { green_s: 40, yellow_s: 4, all_red_s: 3, transit_lead_s: 6 };
        record.state.arms[0].timing = Some(timing);
        // Not edited: the document stays at the version it had, and nothing about a plan is written.
        let mut e = Edits::new();
        e.junctions.insert(key.clone(), record.clone());
        assert_eq!(e.written_version(), VERSION);
        assert!(!e.to_json().contains("signal_plan"));
        let before = e.to_json();
        // Edited: the version is raised so that an older build leaves the document alone.
        let uid = record.state.arms[0].uid;
        record.state.signal_plan = Some(crate::junction::model::signal::SignalPlan {
            phases: vec![crate::junction::model::signal::StoredPhase {
                moves: vec![crate::junction::model::signal::Move { from: uid, to: record.state.arms[1].uid }],
                walks: vec![uid],
                rides: vec![],
                arm: None,
            }],
        });
        e.junctions.insert(key.clone(), record);
        assert_eq!(e.written_version(), SIGNAL_VERSION);
        assert!(e.to_json().starts_with(r#"{"version":10,"#), "{}", e.to_json());
        let Document::Current(back) = parse(Some(&e.to_json())) else { panic!("not read back") };
        assert_eq!(back.junctions[&key].state.signal_plan, e.junctions[&key].state.signal_plan);
        assert_eq!(back.junctions[&key].arm_streets, e.junctions[&key].arm_streets);
        assert_eq!(back.junctions[&key].state.arms[0].timing, Some(timing), "the timing is kept beside the plan");
        // The draft decides on the raw JSON, and goes back to 5 when the record goes.
        let mut d = Draft::new();
        assert!(d.put_junction(&key, &e.junctions[&key]));
        assert!(d.to_json().contains(r#""version":10"#), "{}", d.to_json());
        d.remove_junction(&key);
        assert!(d.to_json().contains(r#""version":5"#));
        // A document written before the plan existed loads as suggested, timing included, and stays as it was.
        let Document::Current(old) = parse(Some(&before)) else { panic!("not read") };
        assert_eq!(old.junctions[&key].state.signal_plan, None);
        assert_eq!(old.junctions[&key].state.arms[0].timing, Some(timing));
        assert_eq!(old.written_version(), VERSION);
        // A build of this version reads the versions before it unchanged.
        for v in [VERSION - 1, VERSION, ZONES_VERSION, SPEED_VERSION, CURB_VERSION, STOP_VERSION, SIGNAL_VERSION, GREEN_VERSION] {
            let text = format!(r#"{{"version":{v},"streets":{{}},"junctions":{{}}}}"#);
            assert!(matches!(parse(Some(&text)), Document::Current(_)), "{v}");
        }
        let newer = format!(r#"{{"version":{},"streets":{{}},"junctions":{{}}}}"#, NEWEST + 1);
        assert!(matches!(parse(Some(&newer)), Document::Future));
    }

    /// Pins what a record is written as. When this fails, the shape of `Street`, `State` or a record changed:
    /// decide whether an older build can still read it, and if not raise `VERSION`, before changing this list.
    #[test]
    fn what_a_record_is_written_as_is_pinned_so_that_a_change_of_shape_is_a_decision_about_the_version() {
        let city = crate::city::model::City::new();
        let junction = city.view(0).nodes.iter().find(|n| n.junction).unwrap().uid;
        let mut e = Edits::new();
        e.streets.insert("w7~n1~n2".into(), street_record());
        let mut pedestrian = pedestrian_record();
        pedestrian.import = Some(STALE_BEFORE_IMPORT);
        pedestrian.street.speed = crate::street::model::Speed::Kmh(30);
        pedestrian.street.pieces_sourced = true;
        pedestrian.street.curb_chosen = true;
        let source = cityloom_streetsmodel::street::PieceSource {
            kind: 0,
            read_width_mm: 3_000,
            width_mm: 3_000,
            direction: Some(0),
            variants: vec![crate::street::model::Variant { kind: 0, material: 0, direction: Some(0), from_min: 360, to_min: 600, days: Some("Mo-Fr".into()) }],
            side: cityloom_streetsmodel::street::RoadSide::Right,
            lanes: vec![cityloom_streetsmodel::street::ReadLane {
                kind: cityloom_streetsmodel::LaneKind::Sidewalk,
                direction: cityloom_streetsmodel::Direction::Both,
                width_mm: 3_000,
                buffer_type: Some(cityloom_streetsmodel::BufferType::Curb),
            }],
            ways: vec![cityloom_streetsmodel::street::ReadWay { id: 8, version: Some(3), against: true }],
            tracks: vec![cityloom_streetsmodel::WayRef::new(9)],
        };
        pedestrian.street.segments[0].source = Some(source);
        pedestrian.street.curb.push(crate::street::model::Instance {
            side: cityloom_util_text_model::catalogue::Side::Right,
            from_mm: 0,
            length_mm: 6_000,
            use_: crate::street::model::Use::Parking,
        });
        pedestrian.street.stops.push(crate::street::model::Stop {
            side: cityloom_util_text_model::catalogue::Side::Left,
            from_mm: 0,
            length_mm: 12_000,
            kind: crate::street::model::StopKind::Bulb,
            shelter: true,
            name: Some("Mont-Royal".into()),
        });
        pedestrian.street.calming.push(crate::street::model::Calming {
            from_mm: 20_000,
            length_mm: 7_000,
            kind: crate::street::model::CalmingKind::Crossing,
            first: None,
        });
        pedestrian.claims = Some(cityloom_util_design_model::claims::Choice {
            chosen: vec![cityloom_util_design_model::claims::Chosen {
                key: cityloom_util_design_model::claims::ClaimKey::of(cityloom_util_design_model::claims::ClaimKind::Walking),
                note: "Twice as wide".into(),
            }],
            transit: None,
        });
        e.streets.insert("w8~n1~n2".into(), pedestrian);
        e.streets.insert("w9~n1~n2".into(), speed_record(crate::street::model::Speed::NotSet));
        let (key, mut record) = city.junction_record(junction).unwrap();
        record.import = Some(cityloom_streetsmodel::IMPORTER_VERSION);
        record.state.turbo = Some(crate::junction::model::turbo::Turbo { layout: 0, size: 0, main: vec![1, 3] });
        record.state.signal_plan = Some(crate::junction::model::signal::SignalPlan {
            phases: vec![crate::junction::model::signal::StoredPhase {
                moves: vec![crate::junction::model::signal::Move { from: 1, to: 2 }],
                walks: vec![2],
                rides: vec![1],
                arm: None,
            }],
        });
        e.junctions.insert(key, record);
        let mut out = BTreeSet::new();
        shape(&serde_json::from_str(&e.to_json()).unwrap(), "", &mut out);
        let got: Vec<&str> = out.iter().map(String::as_str).collect();
        assert_eq!(got, GOLDEN, "{got:#?}");
    }

    #[rustfmt::skip]
    const GOLDEN: &[&str] = &[
    ".junctions.<key>.arm_streets.<key>.key: string",
    ".junctions.<key>.arm_streets.<key>.leaving: number",
    ".junctions.<key>.arm_streets.<key>.ways: array",
    ".junctions.<key>.arm_streets.<key>.ways[]: number",
    ".junctions.<key>.arm_streets.<key>: object",
    ".junctions.<key>.arm_streets: object",
    ".junctions.<key>.import: number",
    ".junctions.<key>.nodes: array",
    ".junctions.<key>.nodes[]: number",
    ".junctions.<key>.state.arms: array",
    ".junctions.<key>.state.arms[].approach: number",
    ".junctions.<key>.state.arms[].approach_mm: number",
    ".junctions.<key>.state.arms[].banned: array",
    ".junctions.<key>.state.arms[].bearing: number",
    ".junctions.<key>.state.arms[].bike_box: bool",
    ".junctions.<key>.state.arms[].bulb: array",
    ".junctions.<key>.state.arms[].bulb[]: bool",
    ".junctions.<key>.state.arms[].bus_lane: bool",
    ".junctions.<key>.state.arms[].corner_mm: number",
    ".junctions.<key>.state.arms[].crossing.continuous: bool",
    ".junctions.<key>.state.arms[].crossing.island: bool",
    ".junctions.<key>.state.arms[].crossing.setback_mm: number",
    ".junctions.<key>.state.arms[].crossing.width_mm: number",
    ".junctions.<key>.state.arms[].crossing: object",
    ".junctions.<key>.state.arms[].edge: number",
    ".junctions.<key>.state.arms[].filter: bool",
    ".junctions.<key>.state.arms[].lanes: array",
    ".junctions.<key>.state.arms[].lanes[].to: array",
    ".junctions.<key>.state.arms[].lanes[].to[]: number",
    ".junctions.<key>.state.arms[].lanes[]: object",
    ".junctions.<key>.state.arms[].offset_mm: number",
    ".junctions.<key>.state.arms[].protected: bool",
    ".junctions.<key>.state.arms[].rule: number",
    ".junctions.<key>.state.arms[].stop: number",
    ".junctions.<key>.state.arms[].uid: number",
    ".junctions.<key>.state.arms[]: object",
    ".junctions.<key>.state.bus: null",
    ".junctions.<key>.state.control: number",
    ".junctions.<key>.state.cycle: null",
    ".junctions.<key>.state.raised: bool",
    ".junctions.<key>.state.ring_extra_mm: number",
    ".junctions.<key>.state.signal_plan.phases: array",
    ".junctions.<key>.state.signal_plan.phases[].moves: array",
    ".junctions.<key>.state.signal_plan.phases[].moves[].from: number",
    ".junctions.<key>.state.signal_plan.phases[].moves[].to: number",
    ".junctions.<key>.state.signal_plan.phases[].moves[]: object",
    ".junctions.<key>.state.signal_plan.phases[].rides: array",
    ".junctions.<key>.state.signal_plan.phases[].rides[]: number",
    ".junctions.<key>.state.signal_plan.phases[].walks: array",
    ".junctions.<key>.state.signal_plan.phases[].walks[]: number",
    ".junctions.<key>.state.signal_plan.phases[]: object",
    ".junctions.<key>.state.signal_plan: object",
    ".junctions.<key>.state.source: array",
    ".junctions.<key>.state.source[].id: number",
    ".junctions.<key>.state.source[].version: null",
    ".junctions.<key>.state.source[]: object",
    ".junctions.<key>.state.turbo.layout: number",
    ".junctions.<key>.state.turbo.main: array",
    ".junctions.<key>.state.turbo.main[]: number",
    ".junctions.<key>.state.turbo.size: number",
    ".junctions.<key>.state.turbo: object",
    ".junctions.<key>.state: object",
    ".junctions.<key>: object",
    ".junctions: object",
    ".streets.<key>.claims.chosen: array",
    ".streets.<key>.claims.chosen[].key.kind: string",
    ".streets.<key>.claims.chosen[].key: object",
    ".streets.<key>.claims.chosen[].note: string",
    ".streets.<key>.claims.chosen[]: object",
    ".streets.<key>.claims: object",
    ".streets.<key>.import: number",
    ".streets.<key>.leaving.<key>: number",
    ".streets.<key>.leaving: object",
    ".streets.<key>.nodes: array",
    ".streets.<key>.nodes[]: number",
    ".streets.<key>.street.calming: array",
    ".streets.<key>.street.calming[].from_mm: number",
    ".streets.<key>.street.calming[].kind: string",
    ".streets.<key>.street.calming[].length_mm: number",
    ".streets.<key>.street.calming[]: object",
    ".streets.<key>.street.class: string",
    ".streets.<key>.street.class_before: string",
    ".streets.<key>.street.curb: array",
    ".streets.<key>.street.curb[].from_mm: number",
    ".streets.<key>.street.curb[].length_mm: number",
    ".streets.<key>.street.curb[].side: string",
    ".streets.<key>.street.curb[].use: string",
    ".streets.<key>.street.curb[]: object",
    ".streets.<key>.street.curb_chosen: bool",
    ".streets.<key>.street.name: string",
    ".streets.<key>.street.next_uid: number",
    ".streets.<key>.street.pieces_sourced: bool",
    ".streets.<key>.street.row_mm: number",
    ".streets.<key>.street.segments: array",
    ".streets.<key>.street.segments[].curb: null",
    ".streets.<key>.street.segments[].curb: number",
    ".streets.<key>.street.segments[].direction: null",
    ".streets.<key>.street.segments[].direction: number",
    ".streets.<key>.street.segments[].kind: number",
    ".streets.<key>.street.segments[].material: number",
    ".streets.<key>.street.segments[].source.direction: number",
    ".streets.<key>.street.segments[].source.kind: number",
    ".streets.<key>.street.segments[].source.lanes: array",
    ".streets.<key>.street.segments[].source.lanes[].buffer_type: string",
    ".streets.<key>.street.segments[].source.lanes[].direction: string",
    ".streets.<key>.street.segments[].source.lanes[].kind: string",
    ".streets.<key>.street.segments[].source.lanes[].width_mm: number",
    ".streets.<key>.street.segments[].source.lanes[]: object",
    ".streets.<key>.street.segments[].source.read_width_mm: number",
    ".streets.<key>.street.segments[].source.side: string",
    ".streets.<key>.street.segments[].source.tracks: array",
    ".streets.<key>.street.segments[].source.tracks[].id: number",
    ".streets.<key>.street.segments[].source.tracks[]: object",
    ".streets.<key>.street.segments[].source.variants: array",
    ".streets.<key>.street.segments[].source.variants[].days: string",
    ".streets.<key>.street.segments[].source.variants[].direction: number",
    ".streets.<key>.street.segments[].source.variants[].from_min: number",
    ".streets.<key>.street.segments[].source.variants[].kind: number",
    ".streets.<key>.street.segments[].source.variants[].material: number",
    ".streets.<key>.street.segments[].source.variants[].to_min: number",
    ".streets.<key>.street.segments[].source.variants[]: object",
    ".streets.<key>.street.segments[].source.ways: array",
    ".streets.<key>.street.segments[].source.ways[].against: bool",
    ".streets.<key>.street.segments[].source.ways[].id: number",
    ".streets.<key>.street.segments[].source.ways[].version: number",
    ".streets.<key>.street.segments[].source.ways[]: object",
    ".streets.<key>.street.segments[].source.width_mm: number",
    ".streets.<key>.street.segments[].source: object",
    ".streets.<key>.street.segments[].tram: bool",
    ".streets.<key>.street.segments[].uid: number",
    ".streets.<key>.street.segments[].variants: array",
    ".streets.<key>.street.segments[].width_mm: number",
    ".streets.<key>.street.segments[]: object",
    ".streets.<key>.street.side: string",
    ".streets.<key>.street.speed_kmh: null",
    ".streets.<key>.street.speed_kmh: number",
    ".streets.<key>.street.stops: array",
    ".streets.<key>.street.stops[].from_mm: number",
    ".streets.<key>.street.stops[].kind: string",
    ".streets.<key>.street.stops[].length_mm: number",
    ".streets.<key>.street.stops[].name: string",
    ".streets.<key>.street.stops[].shelter: bool",
    ".streets.<key>.street.stops[].side: string",
    ".streets.<key>.street.stops[]: object",
    ".streets.<key>.street: object",
    ".streets.<key>.ways: array",
    ".streets.<key>.ways[]: number",
    ".streets.<key>: object",
    ".streets: object",
    ".version: number",
    ": object",
];

    fn ids(key: Option<&str>, ways: &[i64], nodes: &[i64]) -> Ids {
        Ids { key: key.map(str::to_string), ways: ways.iter().copied().collect(), nodes: nodes.iter().copied().collect(), leaving: BTreeMap::new() }
    }

    fn leaving(mut ids: Ids, node: i64, deg: i32) -> Ids {
        ids.leaving.insert(node, deg);
        ids
    }

    #[test]
    fn of_two_pieces_of_a_way_that_overlap_a_record_as_much_the_one_leaving_the_shared_end_the_same_way_takes_it() {
        // kept in an area where the street ran east from n2 to n3; here the box cuts the way on both sides of n2
        let record = [leaving(ids(Some("w7~n2~n3"), &[7], &[2, 3]), 2, 88)];
        let east = leaving(ids(Some("w7~n2~x~e"), &[7], &[2]), 2, 91);
        let west = leaving(ids(Some("w7~n2~x~w"), &[7], &[2]), 2, 271);
        assert_eq!(assign(&[west.clone(), east.clone()], &record), [None, Some(0)]);
        let unknown = [ids(Some("w7~n2~n3"), &[7], &[2, 3])];
        assert_eq!(assign(&[west, east], &unknown), [None, None], "nothing says which way it left: nobody's");
    }

    #[test]
    fn a_piece_of_the_way_that_leaves_the_shared_end_another_way_does_not_take_the_record_even_alone() {
        // kept on the piece running east from n2; here only the piece running west from n2 is in the area
        let record = [leaving(ids(Some("w7~n2~n3"), &[7], &[2, 3]), 2, 90)];
        let west = leaving(ids(Some("w7~n1~n2"), &[7], &[1, 2]), 2, 270);
        assert_eq!(assign(&[west], &record), [None]);
        let unknown = ids(Some("w7~n1~n2"), &[7], &[1, 2]);
        assert_eq!(assign(&[unknown], &record), [Some(0)], "nothing says which way the place leaves: the overlap decides");
        let exact = leaving(ids(Some("w7~n2~n3"), &[7], &[2, 3]), 2, 270);
        assert_eq!(assign(&[exact], &record), [Some(0)], "the exact key is not second-guessed");
    }

    #[test]
    fn the_halves_of_a_way_split_in_the_middle_both_leave_their_ends_the_same_way_and_are_nobodys() {
        let record = [leaving(leaving(ids(Some("w7~n1~n2"), &[7], &[1, 2]), 1, 90), 2, 270)];
        let first = leaving(ids(Some("w7~n1~n5"), &[7], &[1, 5]), 1, 90);
        let second = leaving(ids(Some("w7~n2~n5"), &[7], &[2, 5]), 2, 270);
        assert_eq!(assign(&[first, second], &record), [None, None]);
    }

    #[test]
    fn bearings_are_apart_by_the_shorter_way_round() {
        assert_eq!((degrees_apart(10, 350), degrees_apart(350, 10), degrees_apart(0, 180), degrees_apart(90, 90)), (20, 20, 180, 0));
    }

    #[test]
    fn a_record_goes_to_the_place_with_its_key() {
        let places = [ids(Some("n5"), &[], &[5]), ids(Some("n9"), &[], &[9])];
        let records = [ids(Some("n9"), &[], &[9]), ids(Some("n5"), &[], &[5])];
        assert_eq!(assign(&places, &records), [Some(1), Some(0)]);
    }

    #[test]
    fn a_junction_whose_key_changed_is_found_by_a_shared_osm_node() {
        // OSM merged node 5 into a cluster whose smallest id is now 3
        let places = [ids(Some("n3"), &[], &[3, 5])];
        let records = [ids(Some("n5"), &[], &[5])];
        assert_eq!(assign(&places, &records), [Some(0)]);
    }

    #[test]
    fn a_street_needs_a_shared_way_and_a_shared_end() {
        let record = [ids(Some("w7~n1~n2"), &[7], &[1, 2])];
        assert_eq!(
            assign(&[ids(Some("w7~n2~n9"), &[7], &[2, 9])], &record),
            [Some(0)],
            "the way was cut at a new junction: it still shares the way and an end"
        );
        assert_eq!(assign(&[ids(Some("w8~n1~n2"), &[8], &[1, 2])], &record), [None], "same ends, other way");
        assert_eq!(assign(&[ids(Some("w7~n8~n9"), &[7], &[8, 9])], &record), [None], "same way, other ends");
    }

    #[test]
    fn two_places_claiming_one_record_give_it_to_the_larger_overlap_or_to_nobody() {
        let record = [ids(Some("n1"), &[], &[1, 2, 3])];
        assert_eq!(assign(&[ids(Some("n7"), &[], &[1, 2]), ids(Some("n8"), &[], &[3])], &record), [Some(0), None]);
        assert_eq!(assign(&[ids(Some("n7"), &[], &[1]), ids(Some("n8"), &[], &[2])], &record), [None, None], "a tie is nobody's");
    }

    #[test]
    fn the_place_with_the_exact_key_beats_an_overlapping_one() {
        let record = [ids(Some("n1"), &[], &[1, 2, 3])];
        let places = [ids(Some("n9"), &[], &[1, 2, 3]), ids(Some("n1"), &[], &[1])];
        assert_eq!(assign(&places, &record), [None, Some(0)]);
    }

    #[test]
    fn a_place_overlapping_two_records_equally_takes_neither() {
        let records = [ids(Some("n1"), &[], &[1]), ids(Some("n2"), &[], &[2])];
        assert_eq!(assign(&[ids(Some("n9"), &[], &[1, 2])], &records), [None]);
    }

    #[test]
    fn a_place_without_a_key_matches_only_by_overlap_and_may_match_nothing() {
        assert_eq!(assign(&[ids(None, &[], &[])], &[ids(Some("n1"), &[], &[1])]), [None]);
        assert_eq!(assign(&[ids(None, &[], &[1])], &[ids(Some("n1"), &[], &[1])]), [Some(0)]);
    }

    #[test]
    fn a_record_read_from_the_store_carries_its_key_and_ids() {
        let street = StreetRecord {
            ways: [7].into(),
            nodes: [1, 2].into(),
            leaving: [(1, 90)].into(),
            scenarios: Default::default(),
            claims: None,
            import: None,
            street: crate::street::model::Street::sample(0, cityloom_util_text_model::catalogue::Side::Right),
        };
        assert_eq!(Ids::from_street_record("w7~n1~n2", &street), leaving(ids(Some("w7~n1~n2"), &[7], &[1, 2]), 1, 90));
        let junction = JunctionRecord {
            nodes: [4, 5].into(),
            scenarios: Default::default(),
            claims: None,
            import: None,
            state: State {
                label: crate::junction::model::unlabelled(),
                arms: vec![],
                control: 0,
                ring_extra_mm: 0,
                bus: None,
                cycle: None,
                raised: false,
                turbo: None,
                signal_plan: None,
                plans: Vec::new(),
                schedule: Default::default(),
                source: Default::default(),
            },
            arm_streets: BTreeMap::new(),
        };
        assert_eq!(Ids::from_junction_record("n4", &junction), ids(Some("n4"), &[], &[4, 5]));
    }

    #[test]
    fn places_with_the_same_key_are_told_apart_by_overlap_and_a_tie_is_nobodys() {
        let record = [ids(Some("n1"), &[], &[1, 2])];
        assert_eq!(assign(&[ids(Some("n1"), &[], &[1]), ids(Some("n1"), &[], &[1, 2])], &record), [None, Some(0)]);
        assert_eq!(assign(&[ids(Some("n1"), &[], &[1]), ids(Some("n1"), &[], &[2])], &record), [None, None]);
    }

    #[test]
    fn two_street_places_claiming_one_record_give_it_to_the_larger_overlap() {
        let record = [ids(Some("w7~n1~n2"), &[7], &[1, 2])];
        let places = [ids(Some("w7~n2~n9"), &[7], &[2, 9]), ids(Some("w7~n1~n2~x"), &[7], &[1, 2])];
        assert_eq!(assign(&places, &record), [None, Some(0)]);
        let tied = [ids(Some("w7~n2~n9"), &[7], &[2, 9]), ids(Some("w7~n1~n8"), &[7], &[1, 8])];
        assert_eq!(assign(&tied, &record), [None, None], "a tie is nobody's");
    }

    #[test]
    fn the_street_with_the_exact_key_beats_a_larger_overlap() {
        let record = [ids(Some("w7~n1~n2"), &[7], &[1, 2])];
        let places = [ids(Some("w7~n1~n2~cut"), &[7, 8], &[1, 2, 3]), ids(Some("w7~n1~n2"), &[7], &[1, 2])];
        assert_eq!(assign(&places, &record), [None, Some(0)]);
    }

    #[test]
    fn the_junction_with_the_exact_key_beats_a_larger_overlap_even_when_it_overlaps_little() {
        let record = [ids(Some("n1"), &[], &[1, 2, 3])];
        let places = [ids(Some("n9"), &[], &[1, 2, 3]), ids(Some("n1"), &[], &[7])];
        assert_eq!(assign(&places, &record), [None, Some(0)]);
    }

    #[test]
    fn a_record_can_be_read_written_and_removed_as_the_document_holds_it() {
        let mut d = Draft::new();
        let newer = serde_json::json!({"ways": [1], "from_a_newer_build": {"x": [1, 2]}});
        assert!(d.put_raw(STREETS, "w1~n2~n3", newer.clone()));
        assert_eq!(d.get_raw(STREETS, "w1~n2~n3"), Some(&newer));
        assert_eq!(d.raw_keys(STREETS), ["w1~n2~n3"]);
        assert_eq!(d.raw_keys(JUNCTIONS), Vec::<String>::new());
        let again = draft(Some(&d.to_json())).unwrap();
        assert_eq!(again.get_raw(STREETS, "w1~n2~n3"), Some(&newer), "through the document unchanged");
        d.remove_raw(STREETS, "w1~n2~n3");
        assert_eq!(d.get_raw(STREETS, "w1~n2~n3"), None);
    }
}
