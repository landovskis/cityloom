//! The figures a standards profile can change, what makes a profile valid, and the profile the street page reads.
//!
//! `Standards::default()` is today's built-in set, so a street with no profile chosen is checked exactly as before.
//! The model holds no wording: a refusal, a warning or the note a check carries is `Said` data.
//!
//! The active profile is a per-page value (`ACTIVE`, the wasm module is single-threaded and each test thread has its
//! own): the street page activates the browser's chosen profile when it opens (`store::activate`), and the street
//! model reads it through the accessors below, falling back to the built-in figure when none is active.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use serde::{Deserialize, Serialize};

use crate::shared::catalogue::{KINDS, StreetClass, kind_index};
use crate::shared::said::{Arg, Said};

/// How near a pedestrian crossing parking or loading may stand, in millimetres. The Code de la sécurité routière of
/// Québec forbids stopping within 5 m of a crosswalk; the article is UNVERIFIED.
pub const CROSSING_CLEARANCE_MM: i32 = 5_000;

/// The buffer a bike lane needs between it and the parking beside it, so that opening a door does not open it into
/// the lane, in millimetres: 500 mm, as the MTQ (Tome I, ch. 15, § 15.4.2.2) and the Ville de Montréal's lane-width
/// tool have it (the vélorue sheet suggests 1 m ideally beside a contra-flow lane, which is not modelled).
pub const DOOR_BUFFER_MM: i32 = 500;

/// The walkway a patio leaves on its sidewalk, in millimetres: 1 800 mm, the Ville de Montréal's café-terrasse sheet
/// for a local street (2 100 mm on a collector or an arterial, which is not modelled).
pub const PATIO_WALK_MM: i32 = 1_800;

/// The shortest stop: a boarding platform for one single-unit bus, 8 m in the Ville de Montréal's bus-stop sheet (an
/// articulated bus needs 16 m, which is not modelled; the length is to be checked with the STM).
pub const MIN_STOP_MM: i32 = 8_000;

/// The width an emergency vehicle needs: an unbroken lane (or, on a pedestrian street, run of sidewalk), in millimetres.
pub const ACCESS_LANE_MM: i32 = 3000;

/// The speed limits an editor sets, in kilometres an hour.
pub const SPEED_CHOICES: [u16; 12] = [10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 110, 120];

/// The longest name of a profile, in characters.
pub const MAX_NAME: usize = 60;
/// The most speed limits a profile offers.
pub const MAX_SPEEDS: usize = 24;
/// The slowest and fastest speed a profile may name, in kilometres an hour.
pub const SPEED_RANGE_KMH: (u16, u16) = (5, 130);
/// The narrowest and widest a piece may be made, whatever a profile says, in millimetres.
pub const WIDTH_RANGE_MM: (i32, i32) = (100, 30_000);

/// A figure a profile can change, which names it in a refusal, a warning or a note.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    AccessLane,
    CrossingClearance,
    DoorBuffer,
    PatioWalk,
    StopMin,
    SpeedChoices,
    Width,
    TargetSpeed,
    Ramp,
    TableMin,
    PlateauMin,
    TableSpeed,
    CalmingStopClear,
    CalmingJunctionClear,
    ChicaneBuildout,
    ChicaneGap,
    ChicaneSpeed,
    FilterMin,
    ClearPath,
    Sightline,
    BioswaleMin,
    TreeSpacingS,
    TreeSpacingM,
    TreeSpacingL,
    TreeSoilS,
    TreeSoilM,
    TreeSoilL,
    Boarding,
    ShelterDepth,
    IslandBike,
    StopJunctionClear,
    TransitionSpeed,
}

/// What a one-value figure measures, which says how it is typed, shown and refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Measure {
    /// Millimetres.
    Length,
    /// Kilometres an hour.
    Speed,
    /// Square millimetres.
    Area,
}

/// A family of checks, and the group of the profile's form that holds the figures they read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Street,
    Curbside,
    Stops,
    Calming,
    Green,
    Transitions,
}

impl Group {
    /// Every group, in the order the form shows them.
    pub const ALL: [Group; 6] = [Group::Street, Group::Curbside, Group::Stops, Group::Calming, Group::Green, Group::Transitions];

    /// The message that names the group.
    pub fn key(self) -> &'static str {
        todo!()
    }

    /// The one-value figures of the group, in the order the form lists them.
    pub fn fields(self) -> &'static [Field] {
        todo!()
    }
}

impl Field {
    /// Every figure that is one length, in the order the form lists them.
    pub const LENGTHS: [Field; 5] = [Field::AccessLane, Field::CrossingClearance, Field::DoorBuffer, Field::PatioWalk, Field::StopMin];

    /// Every figure that is one value, group by group (`Group::ALL`), in the order the form lists them: the five of
    /// `LENGTHS` first.
    pub const FORM: [Field; 29] = [
        Field::AccessLane,
        Field::CrossingClearance,
        Field::DoorBuffer,
        Field::PatioWalk,
        Field::StopMin,
        Field::Boarding,
        Field::ShelterDepth,
        Field::IslandBike,
        Field::StopJunctionClear,
        Field::Ramp,
        Field::TableMin,
        Field::PlateauMin,
        Field::TableSpeed,
        Field::CalmingStopClear,
        Field::CalmingJunctionClear,
        Field::ChicaneBuildout,
        Field::ChicaneGap,
        Field::ChicaneSpeed,
        Field::FilterMin,
        Field::ClearPath,
        Field::Sightline,
        Field::BioswaleMin,
        Field::TreeSpacingS,
        Field::TreeSpacingM,
        Field::TreeSpacingL,
        Field::TreeSoilS,
        Field::TreeSoilM,
        Field::TreeSoilL,
        Field::TransitionSpeed,
    ];

    /// What the figure measures.
    pub fn measure(self) -> Measure {
        todo!()
    }

    /// The built-in figure, for a one-value figure, in its measure's unit.
    pub fn builtin(self) -> Option<i64> {
        todo!()
    }

    /// The widest range a profile may give a one-value figure, in its measure's unit.
    pub fn range(self) -> Option<(i64, i64)> {
        todo!()
    }

    /// The message that names the figure.
    pub fn key(self) -> &'static str {
        match self {
            Field::AccessLane => "standards-field-access-lane",
            Field::CrossingClearance => "standards-field-crossing-clearance",
            Field::DoorBuffer => "standards-field-door-buffer",
            Field::PatioWalk => "standards-field-patio-walk",
            Field::StopMin => "standards-field-stop-min",
            Field::SpeedChoices => "standards-field-speed-choices",
            Field::Width => "standards-field-width",
            Field::TargetSpeed => "standards-field-target-speed",
            Field::Ramp => "standards-field-ramp",
            Field::TableMin => "standards-field-table-min",
            Field::PlateauMin => "standards-field-plateau-min",
            Field::TableSpeed => "standards-field-table-speed",
            Field::CalmingStopClear => "standards-field-calming-stop-clear",
            Field::CalmingJunctionClear => "standards-field-calming-junction-clear",
            Field::ChicaneBuildout => "standards-field-chicane-buildout",
            Field::ChicaneGap => "standards-field-chicane-gap",
            Field::ChicaneSpeed => "standards-field-chicane-speed",
            Field::FilterMin => "standards-field-filter-min",
            Field::ClearPath => "standards-field-clear-path",
            Field::Sightline => "standards-field-sightline",
            Field::BioswaleMin => "standards-field-bioswale-min",
            Field::TreeSpacingS => "standards-field-tree-spacing-s",
            Field::TreeSpacingM => "standards-field-tree-spacing-m",
            Field::TreeSpacingL => "standards-field-tree-spacing-l",
            Field::TreeSoilS => "standards-field-tree-soil-s",
            Field::TreeSoilM => "standards-field-tree-soil-m",
            Field::TreeSoilL => "standards-field-tree-soil-l",
            Field::Boarding => "standards-field-boarding",
            Field::ShelterDepth => "standards-field-shelter-depth",
            Field::IslandBike => "standards-field-island-bike",
            Field::StopJunctionClear => "standards-field-stop-junction-clear",
            Field::TransitionSpeed => "standards-field-transition-speed",
        }
    }

    /// The widest range a profile may give a length figure, in millimetres; none for a figure that is no length.
    pub fn range_mm(self) -> Option<(i32, i32)> {
        match self {
            Field::AccessLane => Some((2_000, 6_000)),
            Field::CrossingClearance => Some((0, 15_000)),
            Field::DoorBuffer => Some((0, 2_000)),
            Field::PatioWalk => Some((1_000, 4_000)),
            Field::StopMin => Some((3_000, 30_000)),
            Field::Width => Some(WIDTH_RANGE_MM),
            _ => None,
        }
    }

    /// The built-in figure, for a length figure.
    pub fn builtin_mm(self) -> Option<i32> {
        match self {
            Field::AccessLane => Some(ACCESS_LANE_MM),
            Field::CrossingClearance => Some(CROSSING_CLEARANCE_MM),
            Field::DoorBuffer => Some(DOOR_BUFFER_MM),
            Field::PatioWalk => Some(PATIO_WALK_MM),
            Field::StopMin => Some(MIN_STOP_MM),
            _ => None,
        }
    }
}

/// The widths a kind of piece may take, in millimetres.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WidthRange {
    pub min_mm: i32,
    pub max_mm: i32,
}

/// The figures of the traffic-calming checks (`calming-*`). Whatever a profile does not set is the built-in figure.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CalmingFigures {
    pub ramp_mm: i32,
    pub table_min_mm: i32,
    pub plateau_min_mm: i32,
    pub table_max_kmh: u16,
    pub stop_clear_mm: i32,
    pub junction_clear_mm: i32,
    pub chicane_buildout_mm: i32,
    pub chicane_gap_mm: i32,
    pub chicane_max_kmh: u16,
    pub filter_min_mm: i32,
}

/// The figures of the trees and planting checks (`green-*`). Whatever a profile does not set is the built-in figure.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GreenFigures {
    pub clear_path_mm: i32,
    pub sightline_mm: i32,
    pub bioswale_min_mm: i32,
    pub tree_spacing_s_mm: i32,
    pub tree_spacing_m_mm: i32,
    pub tree_spacing_l_mm: i32,
    pub tree_soil_s_mm2: i64,
    pub tree_soil_m_mm2: i64,
    pub tree_soil_l_mm2: i64,
}

/// The figures of the transit stop checks (`stop-*`) besides the shortest stop. Whatever a profile does not set is the
/// built-in figure.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StopFigures {
    pub boarding_mm: i32,
    pub shelter_depth_mm: i32,
    pub island_bike_mm: i32,
    pub junction_clear_mm: i32,
}

/// The figures of the transitions between zones (`transition-room`). Whatever a profile does not set is the built-in
/// figure.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TransitionFigures {
    pub assumed_kmh: u16,
}

/// The thresholds a profile sets. Whatever it does not set is the built-in figure (`Default`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Standards {
    /// The width an emergency vehicle needs (the `access` check).
    pub access_lane_mm: i32,
    /// How near a crossing parking or loading may stand (`curb-crossing`).
    pub curb_crossing_clearance_mm: i32,
    /// The buffer between a bike lane and the parking beside it (`curb-bike`).
    pub curb_door_buffer_mm: i32,
    /// The walkway a patio leaves (`curb-sidewalk`).
    pub curb_patio_walk_mm: i32,
    /// The shortest transit stop (`stop-length`).
    pub stop_min_mm: i32,
    /// The speed limits the street page offers, rising.
    pub speed_choices: Vec<u16>,
    /// The widths of the kinds of piece that differ from the catalogue's, by kind id.
    pub kind_widths: BTreeMap<String, WidthRange>,
    /// The speed a street of a class should not exceed (`speed-target`), by class id; a class with none is not checked.
    pub target_kmh: BTreeMap<String, u16>,
    /// The traffic-calming figures.
    pub calming: CalmingFigures,
    /// The trees and planting figures.
    pub green: GreenFigures,
    /// The transit stop figures.
    pub stops: StopFigures,
    /// The transition figures.
    pub transitions: TransitionFigures,
}

impl Default for Standards {
    fn default() -> Self {
        Standards {
            access_lane_mm: ACCESS_LANE_MM,
            curb_crossing_clearance_mm: CROSSING_CLEARANCE_MM,
            curb_door_buffer_mm: DOOR_BUFFER_MM,
            curb_patio_walk_mm: PATIO_WALK_MM,
            stop_min_mm: MIN_STOP_MM,
            speed_choices: SPEED_CHOICES.to_vec(),
            kind_widths: BTreeMap::new(),
            target_kmh: BTreeMap::new(),
            calming: CalmingFigures::default(),
            green: GreenFigures::default(),
            stops: StopFigures::default(),
            transitions: TransitionFigures::default(),
        }
    }
}

/// Why a profile, or one of its figures, is refused. Data only; `said` gives the reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    NameEmpty,
    NameTooLong {
        max: usize,
    },
    NameTaken,
    /// A length outside what is plausible (millimetres).
    Length {
        field: Field,
        min_mm: i32,
        max_mm: i32,
    },
    /// A one-value speed figure outside its range (kilometres an hour).
    SpeedFigure {
        field: Field,
        min_kmh: u16,
        max_kmh: u16,
    },
    /// An area figure outside its range (square millimetres).
    Area {
        field: Field,
        min_mm2: i64,
        max_mm2: i64,
    },
    /// A speed outside what is plausible (kilometres an hour).
    Speed {
        min_kmh: u16,
        max_kmh: u16,
    },
    SpeedsEmpty,
    SpeedsMany {
        max: usize,
    },
    SpeedsOrder,
    UnknownKind(String),
    UnknownClass(String),
    /// The smallest width is above the largest.
    WidthOrder {
        kind: &'static str,
    },
    /// The kind's own default width is outside the range.
    WidthDefault {
        kind: &'static str,
        default_mm: i32,
    },
    /// A figure typed that is no number.
    NotANumber,
    /// There is no such profile.
    Unknown,
    /// The browser keeps no more profiles (the limit) or will not keep them (storage blocked).
    TooMany {
        max: usize,
    },
    Storage,
    /// The profiles were written by a newer build, which this one leaves alone.
    Newer,
    /// The text is no exported profile.
    ImportUnreadable,
    /// The exported profile's schema version is not one this build reads.
    ImportVersion {
        found: u32,
    },
}

impl Refusal {
    pub fn said(&self) -> Said {
        match self {
            Refusal::NameEmpty => Said::new("standards-refused-name-empty"),
            Refusal::NameTooLong { max } => Said::new("standards-refused-name-long").with("max", Arg::Num(*max as i64)),
            Refusal::NameTaken => Said::new("standards-refused-name-taken"),
            Refusal::Length { field, min_mm, max_mm } => {
                Said::new("standards-refused-length").with("field", Arg::Msg(field.key())).with("min", Arg::Length(*min_mm)).with("max", Arg::Length(*max_mm))
            }
            Refusal::SpeedFigure { .. } | Refusal::Area { .. } => todo!(),
            Refusal::Speed { min_kmh, max_kmh } => {
                Said::new("standards-refused-speed").with("min", Arg::Num((*min_kmh).into())).with("max", Arg::Num((*max_kmh).into()))
            }
            Refusal::SpeedsEmpty => Said::new("standards-refused-speeds-empty"),
            Refusal::SpeedsMany { max } => Said::new("standards-refused-speeds-many").with("max", Arg::Num(*max as i64)),
            Refusal::SpeedsOrder => Said::new("standards-refused-speeds-order"),
            Refusal::UnknownKind(id) => Said::new("standards-refused-kind").with("id", Arg::Text(id.clone())),
            Refusal::UnknownClass(id) => Said::new("standards-refused-class").with("id", Arg::Text(id.clone())),
            Refusal::WidthOrder { kind } => Said::new("standards-refused-width-order").with("kind", Arg::KindLower(kind)),
            Refusal::WidthDefault { kind, default_mm } => {
                Said::new("standards-refused-width-default").with("kind", Arg::KindLower(kind)).with("default", Arg::Length(*default_mm))
            }
            Refusal::NotANumber => Said::new("standards-refused-number"),
            Refusal::Unknown => Said::new("standards-refused-unknown"),
            Refusal::TooMany { max } => Said::new("standards-refused-many").with("max", Arg::Num(*max as i64)),
            Refusal::Storage => Said::new("standards-refused-storage"),
            Refusal::Newer => Said::new("standards-refused-newer"),
            Refusal::ImportUnreadable => Said::new("standards-refused-import"),
            Refusal::ImportVersion { found } => Said::new("standards-refused-import-version").with("found", Arg::Num((*found).into())),
        }
    }
}

/// A name, trimmed: not empty and not longer than `MAX_NAME` characters.
pub fn clean_name(name: &str) -> Result<String, Refusal> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Refusal::NameEmpty);
    }
    if name.chars().count() > MAX_NAME {
        return Err(Refusal::NameTooLong { max: MAX_NAME });
    }
    Ok(name.to_string())
}

fn kind_static(id: &str) -> Option<&'static str> {
    kind_index(id).map(|k| KINDS[k].id)
}

impl Standards {
    /// The length figure `field` names, for the five that are one length.
    pub fn length_mm(&self, field: Field) -> Option<i32> {
        match field {
            Field::AccessLane => Some(self.access_lane_mm),
            Field::CrossingClearance => Some(self.curb_crossing_clearance_mm),
            Field::DoorBuffer => Some(self.curb_door_buffer_mm),
            Field::PatioWalk => Some(self.curb_patio_walk_mm),
            Field::StopMin => Some(self.stop_min_mm),
            _ => None,
        }
    }

    /// Sets the length figure `field` names; false for a figure that is no one length.
    pub fn set_length_mm(&mut self, field: Field, mm: i32) -> bool {
        let slot = match field {
            Field::AccessLane => &mut self.access_lane_mm,
            Field::CrossingClearance => &mut self.curb_crossing_clearance_mm,
            Field::DoorBuffer => &mut self.curb_door_buffer_mm,
            Field::PatioWalk => &mut self.curb_patio_walk_mm,
            Field::StopMin => &mut self.stop_min_mm,
            _ => return false,
        };
        *slot = mm;
        true
    }

    /// The one-value figure `field` names, in its measure's unit; none for a figure that is no one value.
    pub fn figure(&self, field: Field) -> Option<i64> {
        let _ = field;
        todo!()
    }

    /// Sets the one-value figure `field` names, in its measure's unit; false for a figure that is no one value.
    pub fn set_figure(&mut self, field: Field, value: i64) -> bool {
        let _ = (field, value);
        todo!()
    }

    /// Whether every figure is acceptable; the first that is not says why.
    pub fn validate(&self) -> Result<(), Refusal> {
        for field in Field::LENGTHS {
            let (Some((min_mm, max_mm)), Some(value)) = (field.range_mm(), self.length_mm(field)) else { continue };
            if !(min_mm..=max_mm).contains(&value) {
                return Err(Refusal::Length { field, min_mm, max_mm });
            }
        }
        let (lo, hi) = SPEED_RANGE_KMH;
        let speed = Refusal::Speed { min_kmh: lo, max_kmh: hi };
        if self.speed_choices.is_empty() {
            return Err(Refusal::SpeedsEmpty);
        }
        if self.speed_choices.len() > MAX_SPEEDS {
            return Err(Refusal::SpeedsMany { max: MAX_SPEEDS });
        }
        if self.speed_choices.iter().any(|n| !(lo..=hi).contains(n)) {
            return Err(speed);
        }
        if self.speed_choices.windows(2).any(|w| w[0] >= w[1]) {
            return Err(Refusal::SpeedsOrder);
        }
        let (wmin, wmax) = WIDTH_RANGE_MM;
        for (id, range) in &self.kind_widths {
            let kind = kind_static(id).ok_or_else(|| Refusal::UnknownKind(id.clone()))?;
            if range.min_mm < wmin || range.max_mm > wmax {
                return Err(Refusal::Length { field: Field::Width, min_mm: wmin, max_mm: wmax });
            }
            if range.min_mm > range.max_mm {
                return Err(Refusal::WidthOrder { kind });
            }
            let default_mm = kind_index(kind).map_or(0, |k| KINDS[k].default_mm);
            if !(range.min_mm..=range.max_mm).contains(&default_mm) {
                return Err(Refusal::WidthDefault { kind, default_mm });
            }
        }
        for (id, kmh) in &self.target_kmh {
            if !StreetClass::ALL.iter().any(|c| c.id() == id) {
                return Err(Refusal::UnknownClass(id.clone()));
            }
            if !(lo..=hi).contains(kmh) {
                return Err(speed);
            }
        }
        Ok(())
    }

    /// What is looser than the built-in figures, one warning for each: allowed, but shown.
    pub fn warnings(&self) -> Vec<Said> {
        let mut out = Vec::new();
        for field in Field::LENGTHS {
            let (Some(value), Some(builtin)) = (self.length_mm(field), field.builtin_mm()) else { continue };
            if value < builtin {
                out.push(
                    Said::new("standards-warn-length")
                        .with("field", Arg::Msg(field.key()))
                        .with("value", Arg::Length(value))
                        .with("builtin", Arg::Length(builtin)),
                );
            }
        }
        let fastest = SPEED_CHOICES[SPEED_CHOICES.len() - 1];
        if let Some(&top) = self.speed_choices.iter().filter(|&&n| n > fastest).max() {
            out.push(
                Said::new("standards-warn-speeds")
                    .with("field", Arg::Msg(Field::SpeedChoices.key()))
                    .with("value", Arg::Num(top.into()))
                    .with("builtin", Arg::Num(fastest.into())),
            );
        }
        for (id, range) in &self.kind_widths {
            let Some(k) = kind_index(id) else { continue };
            let kind = &KINDS[k];
            if range.min_mm < kind.min_mm || range.max_mm > kind.max_mm {
                out.push(
                    Said::new("standards-warn-width")
                        .with("field", Arg::Msg(Field::Width.key()))
                        .with("kind", Arg::KindLower(kind.id))
                        .with("min", Arg::Length(range.min_mm))
                        .with("max", Arg::Length(range.max_mm))
                        .with("builtin_min", Arg::Length(kind.min_mm))
                        .with("builtin_max", Arg::Length(kind.max_mm)),
                );
            }
        }
        out
    }
}

/// The profile in force: its name, and its figures.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Active {
    pub name: String,
    pub standards: Standards,
}

thread_local! {
    static ACTIVE: RefCell<Option<Rc<Active>>> = const { RefCell::new(None) };
}

/// Makes `active` the profile the street model reads (None: the built-in figures).
pub fn set_active(active: Option<Active>) {
    ACTIVE.with(|a| *a.borrow_mut() = active.map(Rc::new));
}

fn current() -> Option<Rc<Active>> {
    ACTIVE.with(|a| a.borrow().clone())
}

/// The name of the profile in force, when there is one.
pub fn active_name() -> Option<String> {
    current().map(|a| a.name.clone())
}

/// The figures in force: the profile's, else the built-in set.
pub fn standards() -> Standards {
    current().map_or_else(Standards::default, |a| a.standards.clone())
}

fn read<T>(from_profile: impl FnOnce(&Standards) -> T, builtin: impl FnOnce() -> T) -> T {
    match current() {
        Some(a) => from_profile(&a.standards),
        None => builtin(),
    }
}

/// The width an emergency vehicle needs, in millimetres.
pub fn access_lane_mm() -> i32 {
    read(|s| s.access_lane_mm, || ACCESS_LANE_MM)
}

/// How near a crossing parking or loading may stand, in millimetres.
pub fn crossing_clearance_mm() -> i32 {
    read(|s| s.curb_crossing_clearance_mm, || CROSSING_CLEARANCE_MM)
}

/// The buffer between a bike lane and parking, in millimetres.
pub fn door_buffer_mm() -> i32 {
    read(|s| s.curb_door_buffer_mm, || DOOR_BUFFER_MM)
}

/// The walkway a patio leaves, in millimetres.
pub fn patio_walk_mm() -> i32 {
    read(|s| s.curb_patio_walk_mm, || PATIO_WALK_MM)
}

/// The shortest transit stop, in millimetres.
pub fn stop_min_mm() -> i32 {
    read(|s| s.stop_min_mm, || MIN_STOP_MM)
}

/// The speed limits the page offers.
pub fn speed_choices() -> Vec<u16> {
    read(|s| s.speed_choices.clone(), || SPEED_CHOICES.to_vec())
}

/// The length figure `field` in force, in millimetres: the profile's, else the built-in one.
pub fn figure_mm(field: Field) -> i32 {
    let _ = field;
    todo!()
}

/// The speed figure `field` in force, in kilometres an hour: the profile's, else the built-in one.
pub fn figure_kmh(field: Field) -> u16 {
    let _ = field;
    todo!()
}

/// The area figure `field` in force, in square millimetres: the profile's, else the built-in one.
pub fn figure_mm2(field: Field) -> i64 {
    let _ = field;
    todo!()
}

/// The narrowest and widest a piece of kind `kind` (an index into `KINDS`) may be, in millimetres.
pub fn kind_bounds(kind: usize) -> (i32, i32) {
    let k = &KINDS[kind];
    read(|s| s.kind_widths.get(k.id).map_or((k.min_mm, k.max_mm), |r| (r.min_mm, r.max_mm)), || (k.min_mm, k.max_mm))
}

/// The speed a street of `class` should not exceed, when the profile in force names one.
pub fn target_kmh(class: StreetClass) -> Option<u16> {
    read(|s| s.target_kmh.get(class.id()).copied(), || None)
}

/// What a check that reads the length figure `field` says of its source: the profile's name, the figure it used and the
/// built-in one. None when no profile is in force: the check is the built-in one and says nothing of it.
pub fn note(field: Field) -> Option<Said> {
    let a = current()?;
    let (value, builtin) = (a.standards.length_mm(field)?, field.builtin_mm()?);
    Some(Said::new("standards-note-length").with("name", Arg::Text(a.name.clone())).with("value", Arg::Length(value)).with("builtin", Arg::Length(builtin)))
}

/// The same for the widths of a kind of piece: the range in force and the built-in one. None with no profile, or for a
/// kind the profile leaves as it is.
pub fn note_width(kind: usize) -> Option<Said> {
    let a = current()?;
    let k = &KINDS[kind];
    let range = a.standards.kind_widths.get(k.id)?;
    Some(
        Said::new("standards-note-width")
            .with("name", Arg::Text(a.name.clone()))
            .with("min", Arg::Length(range.min_mm))
            .with("max", Arg::Length(range.max_mm))
            .with("builtin_min", Arg::Length(k.min_mm))
            .with("builtin_max", Arg::Length(k.max_mm)),
    )
}

/// The same for the speed target of a class. None with no profile or no target for the class.
pub fn note_target(class: StreetClass) -> Option<Said> {
    let a = current()?;
    let kmh = a.standards.target_kmh.get(class.id())?;
    Some(Said::new("standards-note-target").with("name", Arg::Text(a.name.clone())).with("kmh", Arg::Num((*kmh).into())))
}

/// The same for the speed limits on offer. None with no profile.
pub fn note_speeds() -> Option<Said> {
    let a = current()?;
    let list = a.standards.speed_choices.iter().map(u16::to_string).collect::<Vec<_>>().join(", ");
    Some(Said::new("standards-note-speeds").with("name", Arg::Text(a.name.clone())).with("list", Arg::Text(list)))
}

/// Puts the built-in figures back when dropped (a test that activates a profile holds one).
#[cfg(test)]
pub struct Restore;

#[cfg(test)]
impl Drop for Restore {
    fn drop(&mut self) {
        set_active(None);
    }
}

/// Activates a profile for the rest of the test.
#[cfg(test)]
pub fn activate_for_test(name: &str, standards: Standards) -> Restore {
    set_active(Some(Active { name: name.to_string(), standards }));
    Restore
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_standards_are_the_built_in_figures() {
        let s = Standards::default();
        assert_eq!(s.access_lane_mm, ACCESS_LANE_MM);
        assert_eq!(s.speed_choices, SPEED_CHOICES.to_vec());
        assert!(s.kind_widths.is_empty() && s.target_kmh.is_empty());
        assert_eq!(s.validate(), Ok(()));
        assert!(s.warnings().is_empty());
    }

    #[test]
    fn nothing_is_active_until_a_profile_is_chosen() {
        assert_eq!(active_name(), None);
        assert_eq!(access_lane_mm(), ACCESS_LANE_MM);
        assert_eq!(speed_choices(), SPEED_CHOICES.to_vec());
        assert_eq!(kind_bounds(0), (KINDS[0].min_mm, KINDS[0].max_mm));
        assert_eq!(note(Field::AccessLane), None);
    }

    #[test]
    fn an_active_profile_changes_what_is_read_and_is_named() {
        let mut s = Standards::default();
        s.access_lane_mm = 3500;
        s.kind_widths.insert("travel".into(), WidthRange { min_mm: 2800, max_mm: 3600 });
        let _guard = activate_for_test("City of X", s);
        assert_eq!(active_name().as_deref(), Some("City of X"));
        assert_eq!(access_lane_mm(), 3500);
        let travel = kind_index("travel").unwrap();
        assert_eq!(kind_bounds(travel), (2800, 3600));
        let said = note(Field::AccessLane).unwrap();
        assert_eq!(said.key, "standards-note-length");
        assert_eq!(said.args[0], ("name", Arg::Text("City of X".into())));
        assert_eq!(said.args[1], ("value", Arg::Length(3500)));
        assert_eq!(said.args[2], ("builtin", Arg::Length(ACCESS_LANE_MM)));
    }

    #[test]
    fn the_guard_puts_the_built_in_figures_back() {
        {
            let _guard = activate_for_test("X", Standards { access_lane_mm: 3500, ..Standards::default() });
            assert_eq!(access_lane_mm(), 3500);
        }
        assert_eq!(access_lane_mm(), ACCESS_LANE_MM);
    }

    #[test]
    fn a_figure_out_of_its_range_is_refused_with_the_range() {
        let s = Standards { access_lane_mm: 500, ..Standards::default() };
        assert_eq!(s.validate(), Err(Refusal::Length { field: Field::AccessLane, min_mm: 2_000, max_mm: 6_000 }));
        let said = Refusal::Length { field: Field::AccessLane, min_mm: 2_000, max_mm: 6_000 }.said();
        assert_eq!(said.key, "standards-refused-length");
    }

    #[test]
    fn speed_choices_must_be_a_rising_list_of_plausible_speeds() {
        let with = |v: Vec<u16>| Standards { speed_choices: v, ..Standards::default() }.validate();
        assert_eq!(with(vec![]), Err(Refusal::SpeedsEmpty));
        assert_eq!(with(vec![30, 30]), Err(Refusal::SpeedsOrder));
        assert_eq!(with(vec![40, 30]), Err(Refusal::SpeedsOrder));
        assert_eq!(with(vec![2, 30]), Err(Refusal::Speed { min_kmh: 5, max_kmh: 130 }));
        assert_eq!(with(vec![30, 200]), Err(Refusal::Speed { min_kmh: 5, max_kmh: 130 }));
        assert_eq!(with((1..=30).map(|n| n * 4).collect()), Err(Refusal::SpeedsMany { max: 24 }));
        assert_eq!(with(vec![30, 50]), Ok(()));
    }

    #[test]
    fn a_width_range_keeps_the_kinds_own_default_inside_it() {
        let travel = KINDS[kind_index("travel").unwrap()];
        let with = |min_mm, max_mm| {
            let mut s = Standards::default();
            s.kind_widths.insert("travel".into(), WidthRange { min_mm, max_mm });
            s.validate()
        };
        assert_eq!(with(3600, 3000), Err(Refusal::WidthOrder { kind: "travel" }));
        assert_eq!(with(travel.default_mm + 100, 4000), Err(Refusal::WidthDefault { kind: "travel", default_mm: travel.default_mm }));
        assert_eq!(with(2000, travel.default_mm - 100), Err(Refusal::WidthDefault { kind: "travel", default_mm: travel.default_mm }));
        assert_eq!(with(50, 4000), Err(Refusal::Length { field: Field::Width, min_mm: 100, max_mm: 30_000 }));
        assert_eq!(with(2500, 4200), Ok(()));
        let mut s = Standards::default();
        s.kind_widths.insert("nope".into(), WidthRange { min_mm: 2500, max_mm: 4200 });
        assert_eq!(s.validate(), Err(Refusal::UnknownKind("nope".into())));
    }

    #[test]
    fn a_target_speed_names_a_known_class_and_a_plausible_speed() {
        let mut s = Standards::default();
        s.target_kmh.insert("local".into(), 30);
        assert_eq!(s.validate(), Ok(()));
        s.target_kmh.insert("lane".into(), 30);
        assert_eq!(s.validate(), Err(Refusal::UnknownClass("lane".into())));
        s.target_kmh.remove("lane");
        s.target_kmh.insert("arterial".into(), 3);
        assert_eq!(s.validate(), Err(Refusal::Speed { min_kmh: 5, max_kmh: 130 }));
    }

    #[test]
    fn looser_than_built_in_is_allowed_with_a_warning_for_each_figure() {
        let s = Standards { access_lane_mm: 2500, curb_door_buffer_mm: 200, stop_min_mm: 6000, speed_choices: vec![30, 140 - 20, 125], ..Standards::default() };
        assert_eq!(s.validate(), Ok(()));
        let keys: Vec<_> = s.warnings().iter().map(|w| w.args[0].1.clone()).collect();
        assert!(keys.contains(&Arg::Msg(Field::AccessLane.key())));
        assert!(keys.contains(&Arg::Msg(Field::DoorBuffer.key())));
        assert!(keys.contains(&Arg::Msg(Field::StopMin.key())));
        assert!(keys.contains(&Arg::Msg(Field::SpeedChoices.key())));
        assert!(!keys.contains(&Arg::Msg(Field::CrossingClearance.key())));
        // a stricter figure warns of nothing
        assert!(Standards { access_lane_mm: 3500, ..Standards::default() }.warnings().is_empty());
    }

    #[test]
    fn a_name_is_trimmed_and_must_be_short_and_not_empty() {
        assert_eq!(clean_name("  City of X "), Ok("City of X".to_string()));
        assert_eq!(clean_name("   "), Err(Refusal::NameEmpty));
        assert_eq!(clean_name(&"x".repeat(61)), Err(Refusal::NameTooLong { max: 60 }));
    }

    /// Every one-value figure and the value the code has held for it until now, in `Field::FORM` order.
    const TODAY: [(Field, i64); 29] = [
        (Field::AccessLane, 3_000),
        (Field::CrossingClearance, 5_000),
        (Field::DoorBuffer, 500),
        (Field::PatioWalk, 1_800),
        (Field::StopMin, 8_000),
        (Field::Boarding, 2_400),
        (Field::ShelterDepth, 1_500),
        (Field::IslandBike, 1_500),
        (Field::StopJunctionClear, 5_000),
        (Field::Ramp, 1_200),
        (Field::TableMin, 6_000),
        (Field::PlateauMin, 3_000),
        (Field::TableSpeed, 50),
        (Field::CalmingStopClear, 5_000),
        (Field::CalmingJunctionClear, 5_000),
        (Field::ChicaneBuildout, 4_000),
        (Field::ChicaneGap, 6_000),
        (Field::ChicaneSpeed, 40),
        (Field::FilterMin, 1_000),
        (Field::ClearPath, 1_800),
        (Field::Sightline, 5_000),
        (Field::BioswaleMin, 10_000),
        (Field::TreeSpacingS, 6_000),
        (Field::TreeSpacingM, 8_000),
        (Field::TreeSpacingL, 10_000),
        (Field::TreeSoilS, 2_250_000),
        (Field::TreeSoilM, 3_500_000),
        (Field::TreeSoilL, 5_000_000),
        (Field::TransitionSpeed, 50),
    ];

    const SPEEDS: [Field; 3] = [Field::TableSpeed, Field::ChicaneSpeed, Field::TransitionSpeed];
    const AREAS: [Field; 3] = [Field::TreeSoilS, Field::TreeSoilM, Field::TreeSoilL];

    /// The figure in force, read through the accessor of its measure.
    fn in_force(field: Field) -> i64 {
        match field.measure() {
            Measure::Length => i64::from(figure_mm(field)),
            Measure::Speed => i64::from(figure_kmh(field)),
            Measure::Area => figure_mm2(field),
        }
    }

    #[test]
    fn every_figure_s_built_in_value_is_today_s() {
        assert_eq!(TODAY.iter().map(|(f, _)| *f).collect::<Vec<_>>(), Field::FORM.to_vec(), "the table holds every figure of the form");
        set_active(None);
        let builtin = Standards::default();
        for (field, value) in TODAY {
            assert_eq!(field.builtin(), Some(value), "{field:?}");
            assert_eq!(builtin.figure(field), Some(value), "{field:?}");
            assert_eq!(in_force(field), value, "{field:?} with no profile");
        }
        for field in [Field::SpeedChoices, Field::Width, Field::TargetSpeed] {
            assert_eq!((field.builtin(), builtin.figure(field)), (None, None), "{field:?} is no one value");
        }
    }

    #[test]
    fn each_new_figure_ranges_from_half_to_double_its_built_in_value() {
        for (field, value) in &TODAY[5..] {
            let field = *field;
            let measure = if SPEEDS.contains(&field) {
                Measure::Speed
            } else if AREAS.contains(&field) {
                Measure::Area
            } else {
                Measure::Length
            };
            assert_eq!(field.measure(), measure, "{field:?}");
            let (lo, hi) = (value / 2, value * 2);
            assert_eq!(field.range(), Some((lo, hi)), "{field:?}");
            let with = |v: i64| {
                let mut s = Standards::default();
                assert!(s.set_figure(field, v), "{field:?}");
                s.validate()
            };
            assert_eq!(with(lo), Ok(()), "{field:?} at its lowest");
            assert_eq!(with(hi), Ok(()), "{field:?} at its highest");
            let refused = match measure {
                Measure::Length => Refusal::Length { field, min_mm: lo as i32, max_mm: hi as i32 },
                Measure::Speed => Refusal::SpeedFigure { field, min_kmh: lo as u16, max_kmh: hi as u16 },
                Measure::Area => Refusal::Area { field, min_mm2: lo, max_mm2: hi },
            };
            assert_eq!(with(lo - 1), Err(refused.clone()), "{field:?} just below");
            assert_eq!(with(hi + 1), Err(refused), "{field:?} just above");
        }
        // The five figures a profile could already set keep their ranges.
        for (field, range) in [
            (Field::AccessLane, (2_000, 6_000)),
            (Field::CrossingClearance, (0, 15_000)),
            (Field::DoorBuffer, (0, 2_000)),
            (Field::PatioWalk, (1_000, 4_000)),
            (Field::StopMin, (3_000, 30_000)),
        ] {
            assert_eq!(field.range(), Some(range), "{field:?}");
            assert_eq!(field.measure(), Measure::Length, "{field:?}");
        }
    }

    #[test]
    fn a_speed_or_area_refusal_says_the_figure_and_its_range() {
        let speed = Refusal::SpeedFigure { field: Field::TableSpeed, min_kmh: 25, max_kmh: 100 }.said();
        assert_eq!(
            speed,
            Said::new("standards-refused-figure-speed").with("field", Arg::Msg(Field::TableSpeed.key())).with("min", Arg::Num(25)).with("max", Arg::Num(100))
        );
        let area = Refusal::Area { field: Field::TreeSoilS, min_mm2: 1_125_000, max_mm2: 4_500_000 }.said();
        assert_eq!(
            area,
            Said::new("standards-refused-length")
                .with("field", Arg::Msg(Field::TreeSoilS.key()))
                .with("min", Arg::Area(1_125_000))
                .with("max", Arg::Area(4_500_000))
        );
    }

    #[test]
    fn a_version_1_profile_reads_with_the_built_in_new_figures() {
        let s: Standards = serde_json::from_str(r#"{"access_lane_mm":3500}"#).unwrap();
        assert_eq!(s.access_lane_mm, 3500);
        let builtin = Standards::default();
        assert_eq!((&s.calming, &s.green, &s.stops, &s.transitions), (&builtin.calming, &builtin.green, &builtin.stops, &builtin.transitions));
        for field in &Field::FORM[1..] {
            assert_eq!(s.figure(*field), field.builtin(), "{field:?}");
        }
        // A group that sets one figure takes the built-in one for the rest.
        let p: Standards = serde_json::from_str(r#"{"calming":{"ramp_mm":1500}}"#).unwrap();
        assert_eq!((p.figure(Field::Ramp), p.figure(Field::TableMin)), (Some(1_500), Some(6_000)));
        // A figure no build knows is refused, inside a group as at the top.
        assert!(serde_json::from_str::<Standards>(r#"{"calming":{"ramp_mm":1500,"unheard_of":1}}"#).is_err());
        assert!(serde_json::from_str::<Standards>(r#"{"unheard_of":1}"#).is_err());
    }

    #[test]
    fn an_active_profile_s_new_figures_are_read_and_noted() {
        let mut s = Standards::default();
        assert!(s.set_figure(Field::Ramp, 2_000));
        assert!(s.set_figure(Field::TableSpeed, 40));
        assert!(s.set_figure(Field::TreeSoilS, 3_000_000));
        assert!(!s.set_figure(Field::SpeedChoices, 30), "a list is no one value");
        let _guard = activate_for_test("City of X", s);
        assert_eq!(figure_mm(Field::Ramp), 2_000);
        assert_eq!(figure_kmh(Field::TableSpeed), 40);
        assert_eq!(figure_mm2(Field::TreeSoilS), 3_000_000);
        assert_eq!(figure_mm(Field::TableMin), 6_000, "what the profile leaves is the built-in figure");
        let name = || ("name", Arg::Text("City of X".into()));
        assert_eq!(
            note(Field::Ramp),
            Some(Said { key: "standards-note-length", args: vec![name(), ("value", Arg::Length(2_000)), ("builtin", Arg::Length(1_200))] })
        );
        assert_eq!(note(Field::TableSpeed), Some(Said { key: "standards-note-speed", args: vec![name(), ("value", Arg::Num(40)), ("builtin", Arg::Num(50))] }));
        assert_eq!(
            note(Field::TreeSoilS),
            Some(Said { key: "standards-note-length", args: vec![name(), ("value", Arg::Area(3_000_000)), ("builtin", Arg::Area(2_250_000))] })
        );
    }

    #[test]
    fn the_groups_hold_every_figure_once_in_form_order() {
        assert_eq!(Group::ALL, [Group::Street, Group::Curbside, Group::Stops, Group::Calming, Group::Green, Group::Transitions]);
        assert_eq!(
            Group::ALL.map(Group::key),
            [
                "standards-group-street",
                "standards-group-curbside",
                "standards-group-stops",
                "standards-group-calming",
                "standards-group-green",
                "standards-group-transitions"
            ]
        );
        assert_eq!(Group::Street.fields(), &[Field::AccessLane]);
        assert_eq!(Group::Curbside.fields(), &[Field::CrossingClearance, Field::DoorBuffer, Field::PatioWalk]);
        assert_eq!(Group::Stops.fields(), &[Field::StopMin, Field::Boarding, Field::ShelterDepth, Field::IslandBike, Field::StopJunctionClear]);
        assert_eq!(
            Group::Calming.fields(),
            &[
                Field::Ramp,
                Field::TableMin,
                Field::PlateauMin,
                Field::TableSpeed,
                Field::CalmingStopClear,
                Field::CalmingJunctionClear,
                Field::ChicaneBuildout,
                Field::ChicaneGap,
                Field::ChicaneSpeed,
                Field::FilterMin
            ]
        );
        assert_eq!(
            Group::Green.fields(),
            &[
                Field::ClearPath,
                Field::Sightline,
                Field::BioswaleMin,
                Field::TreeSpacingS,
                Field::TreeSpacingM,
                Field::TreeSpacingL,
                Field::TreeSoilS,
                Field::TreeSoilM,
                Field::TreeSoilL
            ]
        );
        assert_eq!(Group::Transitions.fields(), &[Field::TransitionSpeed]);
        let flat: Vec<Field> = Group::ALL.iter().flat_map(|g| g.fields().iter().copied()).collect();
        assert_eq!(flat, Field::FORM.to_vec(), "the form is the groups one after the other");
        assert_eq!(Field::FORM[..5], Field::LENGTHS, "the five figures of before keep their places");
        for field in Field::FORM {
            assert_eq!(Group::ALL.iter().filter(|g| g.fields().contains(&field)).count(), 1, "{field:?} is in one group");
        }
    }
}
