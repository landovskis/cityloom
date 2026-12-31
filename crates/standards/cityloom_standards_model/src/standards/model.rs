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

use cityloom_util_design_model::sources;
use cityloom_util_text_model::catalogue::{KINDS, StreetClass, kind_index};
use cityloom_util_text_model::said::{Arg, Said};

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

/// How long each ramp of a raised table is, in millimetres: 1 200 mm lifts the plateau's 150 mm at 12.5 %, the slope the
/// Ville de Montréal's raised-crossing sheet recommends (8 % at the least).
pub const RAMP_MM: i32 = 1_200;
/// The shortest a raised table should be, ramps included, in millimetres. A placeholder, UNVERIFIED; a shorter one
/// is allowed and fails its check.
pub const MIN_TABLE_MM: i32 = 6_000;
/// The shortest plateau between the two ramps, in millimetres. A placeholder, UNVERIFIED.
pub const MIN_PLATEAU_MM: i32 = 3_000;
/// The highest speed limit a raised table is meant for, in km/h. A placeholder, UNVERIFIED.
pub const MAX_TABLE_SPEED_KMH: u8 = 50;
/// How far from a transit stop's boarding area a table must stand, in millimetres. A placeholder, UNVERIFIED.
pub const CALMING_STOP_CLEAR_MM: i32 = 5_000;
/// How far from a junction's reach a table must stand, in millimetres. A placeholder, UNVERIFIED.
pub const CALMING_JUNCTION_CLEAR_MM: i32 = 5_000;
/// How long one build-out of a chicane is along the street, in millimetres. A placeholder, UNVERIFIED.
pub const CHICANE_BUILDOUT_MM: i32 = 4_000;
/// How far apart two build-outs of a chicane stand, one on each side, from the end of one to the start of the next,
/// in millimetres. A placeholder, UNVERIFIED.
pub const CHICANE_GAP_MM: i32 = 6_000;
/// The highest speed limit a chicane is meant for, in km/h: lower than a table's, since it bends the path. A
/// placeholder, UNVERIFIED.
pub const MAX_CHICANE_SPEED_KMH: u8 = 40;
/// The shortest a modal filter should be along the street, in millimetres. A placeholder, UNVERIFIED; a shorter one
/// is refused.
pub const MIN_FILTER_MM: i32 = 1_000;

/// The walkway a sidewalk keeps beside an element standing on it, in millimetres.
///
/// UNVERIFIED (placeholder): 1 800 mm, two people passing.
pub const CLEAR_PATH_MM: i32 = 1_800;
/// How far from a junction a tree or a bed keeps back, so that drivers and people crossing see each other, in
/// millimetres.
///
/// 5 000 mm, the Ville de Montréal's visual clearance from the end of the corner radius (its tool Dégagement visuel
/// minimal aux intersections), which the Code de la sécurité routière's 5 m no-stopping zone (art. 386) matches.
pub const SIGHTLINE_MM: i32 = 5_000;
/// The shortest a bioswale can be and still carry water, in millimetres.
///
/// UNVERIFIED (placeholder): 10 000 mm.
pub const BIOSWALE_MIN_MM: i32 = 10_000;
/// How far apart two trees of a size (small, medium, large) stand, trunk to trunk, so their canopies have room, in
/// millimetres. UNVERIFIED (placeholder).
pub const TREE_SPACING_MM: [i32; 3] = [6_000, 8_000, 10_000];
/// The least area of soil a pit gives a tree of a size (small, medium, large), in square millimetres.
///
/// UNVERIFIED (placeholder): 2.25, 3.5 and 5 square metres.
pub const TREE_SOIL_MM2: [i64; 3] = [2_250_000, 3_500_000, 5_000_000];

/// The boarding area a wheelchair ramp needs, in millimetres. Unverified (TAC / STM to check).
pub const BOARDING_MM: i32 = 2_400;
/// How deep a shelter stands on the boarding area, in millimetres. Unverified (TAC / STM to check).
pub const SHELTER_DEPTH_MM: i32 = 1_500;
/// The least a bike lane behind an island may be, in millimetres. Unverified (TAC / STM to check).
pub const ISLAND_BIKE_MM: i32 = 1_500;
/// How far past the end of a stop's reach the junction wants it, so a queue or a turn does not block it, in
/// millimetres. UNVERIFIED: the same value as the crossing clearance (`CROSSING_CLEARANCE_MM`), not taken from a
/// standard.
pub const STOP_CLEAR_MM: i32 = 5_000;

/// The speed a transition between zones is sized for when the street has none, in km/h.
pub const TRANSITION_SPEED_KMH: u16 = 50;

/// The longest a crossing may be walked in one go, in millimetres. Synthetic, as the junction figures below.
pub const MAX_STAGE_MM: i32 = 15_000;
/// How wide a refuge island is, in millimetres.
pub const ISLAND_MM: i32 = 2_000;
/// The most a turn may do beside a marked crossing, in km/h.
pub const MAX_TURN_KMH: u16 = 20;
/// The most a turn may do beside a crossing on a raised table, which slows traffic, in km/h. The fastest corner the
/// editor allows (15 m) does 23.9 km/h, so this still flags the widest corners.
pub const RAISED_TURN_KMH: u16 = 23;
/// The sidewalk a corner's curb leaves, in millimetres.
pub const MIN_SIDEWALK_AT_CORNER_MM: i32 = 1_800;
/// How fast a person walks across a street, in millimetres a second.
pub const WALK_SPEED_MM_S: i32 = 1_000;
/// The longest cycle a signal should keep, in seconds.
pub const MAX_CYCLE_S: u32 = 120;
/// The most streets of traffic one signal serves.
pub const MAX_SIGNAL_ARMS: u32 = 4;
/// An arm this far or more off its template direction, in degrees, is pointed out by the `turbo-square` check.
/// UNVERIFIED placeholder.
pub const TURBO_SKEW_DEG: u32 = 10;

/// A pedestrian crossing wider than this is unsuitable for the people crossing, in millimetres. UNVERIFIED (the junction
/// editor allows up to 6 m).
pub const MAX_CROSSING_WIDTH_MM: i32 = 4_500;
/// A street longer than this between its ends is a block too long to walk round, in millimetres. UNVERIFIED: a
/// placeholder, since the figure a design manual gives depends on the setting.
pub const MAX_BLOCK_MM: i32 = 250_000;
/// A lane count that changes by more than this many lanes where two streets join is abrupt. UNVERIFIED: a lane added or
/// dropped on its own is the usual way a street changes.
pub const MAX_LANE_STEP: u32 = 1;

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
    CrossingStage,
    RefugeIsland,
    TurnSpeed,
    RaisedTurnSpeed,
    CornerSidewalk,
    WalkSpeed,
    MaxCycle,
    SignalArms,
    TurboSkew,
    CrossingWidth,
    BlockLength,
    LaneStep,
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
    /// Millimetres a second.
    Pace,
    /// Seconds.
    Seconds,
    /// A number of things.
    Count,
    /// Degrees.
    Angle,
}

impl Measure {
    /// A value in the measure's unit, as a message is given it; the message adds the unit of a speed, a pace, seconds and
    /// an angle.
    pub fn arg(self, value: i64) -> Arg {
        match self {
            Measure::Length | Measure::Pace => Arg::Length(value as i32),
            Measure::Area => Arg::Area(value),
            Measure::Speed | Measure::Seconds | Measure::Count | Measure::Angle => Arg::Num(value),
        }
    }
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
    Junctions,
    Network,
}

impl Group {
    /// Every group, in the order the form shows them.
    pub const ALL: [Group; 8] =
        [Group::Street, Group::Curbside, Group::Stops, Group::Calming, Group::Green, Group::Transitions, Group::Junctions, Group::Network];

    /// The message that names the group.
    pub fn key(self) -> &'static str {
        match self {
            Group::Street => "standards-group-street",
            Group::Curbside => "standards-group-curbside",
            Group::Stops => "standards-group-stops",
            Group::Calming => "standards-group-calming",
            Group::Green => "standards-group-green",
            Group::Transitions => "standards-group-transitions",
            Group::Junctions => "standards-group-junctions",
            Group::Network => "standards-group-network",
        }
    }

    /// The one-value figures of the group, in the order the form lists them.
    pub fn fields(self) -> &'static [Field] {
        let (from, to) = match self {
            Group::Street => (0, 1),
            Group::Curbside => (1, 4),
            Group::Stops => (4, 9),
            Group::Calming => (9, 19),
            Group::Green => (19, 28),
            Group::Transitions => (28, 29),
            Group::Junctions => (29, 38),
            Group::Network => (38, 41),
        };
        &Field::FORM[from..to]
    }
}

impl Field {
    /// Every figure that is one length, in the order the form lists them.
    pub const LENGTHS: [Field; 5] = [Field::AccessLane, Field::CrossingClearance, Field::DoorBuffer, Field::PatioWalk, Field::StopMin];

    /// Every figure that is one value, group by group (`Group::ALL`), in the order the form lists them: the five of
    /// `LENGTHS` first.
    pub const FORM: [Field; 41] = [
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
        Field::CrossingStage,
        Field::RefugeIsland,
        Field::TurnSpeed,
        Field::RaisedTurnSpeed,
        Field::CornerSidewalk,
        Field::WalkSpeed,
        Field::MaxCycle,
        Field::SignalArms,
        Field::TurboSkew,
        Field::CrossingWidth,
        Field::BlockLength,
        Field::LaneStep,
    ];

    /// What the figure measures.
    pub fn measure(self) -> Measure {
        match self {
            Field::TableSpeed
            | Field::ChicaneSpeed
            | Field::TransitionSpeed
            | Field::SpeedChoices
            | Field::TargetSpeed
            | Field::TurnSpeed
            | Field::RaisedTurnSpeed => Measure::Speed,
            Field::TreeSoilS | Field::TreeSoilM | Field::TreeSoilL => Measure::Area,
            Field::WalkSpeed => Measure::Pace,
            Field::MaxCycle => Measure::Seconds,
            Field::SignalArms | Field::LaneStep => Measure::Count,
            Field::TurboSkew => Measure::Angle,
            _ => Measure::Length,
        }
    }

    /// The built-in figure, for a one-value figure, in its measure's unit.
    pub fn builtin(self) -> Option<i64> {
        Standards::default().figure(self)
    }

    /// The widest range a profile may give a one-value figure, in its measure's unit: the five figures of before keep
    /// their own, every other ranges from half (rounded up, so never under it) to double its built-in value.
    pub fn range(self) -> Option<(i64, i64)> {
        if Field::LENGTHS.contains(&self) {
            return self.range_mm().map(|(lo, hi)| (i64::from(lo), i64::from(hi)));
        }
        self.builtin().map(|b| ((b + 1) / 2, b * 2))
    }

    /// The figure's id in the table of the figures the rules read (`cityloom_util_design_model::sources::FIGURES`).
    pub fn figure_id(self) -> &'static str {
        let key = self.key();
        key.strip_prefix("standards-field-").unwrap_or(key)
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
            Field::CrossingStage => "standards-field-crossing-stage",
            Field::RefugeIsland => "standards-field-refuge-island",
            Field::TurnSpeed => "standards-field-turn-speed",
            Field::RaisedTurnSpeed => "standards-field-raised-turn-speed",
            Field::CornerSidewalk => "standards-field-corner-sidewalk",
            Field::WalkSpeed => "standards-field-walk-speed",
            Field::MaxCycle => "standards-field-max-cycle",
            Field::SignalArms => "standards-field-signal-arms",
            Field::TurboSkew => "standards-field-turbo-skew",
            Field::CrossingWidth => "standards-field-crossing-width",
            Field::BlockLength => "standards-field-block-length",
            Field::LaneStep => "standards-field-lane-step",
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
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StopFigures {
    pub boarding_mm: i32,
    pub shelter_depth_mm: i32,
    pub island_bike_mm: i32,
    pub junction_clear_mm: i32,
}

/// The figures of the transitions between zones (`transition-room`). Whatever a profile does not set is the built-in
/// figure.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TransitionFigures {
    pub assumed_kmh: u16,
}

/// The figures of the junction's checks: its crossings, corners, signal and turbo. Whatever a profile does not set is
/// the built-in figure.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct JunctionFigures {
    pub max_stage_mm: i32,
    pub island_mm: i32,
    pub turn_max_kmh: u16,
    pub raised_turn_max_kmh: u16,
    pub corner_sidewalk_mm: i32,
    pub walk_speed_mm_s: i32,
    pub max_cycle_s: u32,
    pub max_signal_arms: u32,
    pub turbo_skew_deg: u32,
}

impl JunctionFigures {
    /// Whether every figure is the built-in one: the group is then not written, so a build from before it still reads
    /// the profile.
    pub fn is_built_in(&self) -> bool {
        *self == JunctionFigures::default()
    }
}

impl Default for JunctionFigures {
    fn default() -> Self {
        JunctionFigures {
            max_stage_mm: MAX_STAGE_MM,
            island_mm: ISLAND_MM,
            turn_max_kmh: MAX_TURN_KMH,
            raised_turn_max_kmh: RAISED_TURN_KMH,
            corner_sidewalk_mm: MIN_SIDEWALK_AT_CORNER_MM,
            walk_speed_mm_s: WALK_SPEED_MM_S,
            max_cycle_s: MAX_CYCLE_S,
            max_signal_arms: MAX_SIGNAL_ARMS,
            turbo_skew_deg: TURBO_SKEW_DEG,
        }
    }
}

/// The figures of the map's network checks (`cityloom_map_plugin::network`). Whatever a profile does not set is the built-in
/// figure.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct NetworkFigures {
    pub max_crossing_mm: i32,
    pub max_block_mm: i32,
    pub max_lane_step: u32,
}

impl NetworkFigures {
    /// Whether every figure is the built-in one: the group is then not written, as the junction's.
    pub fn is_built_in(&self) -> bool {
        *self == NetworkFigures::default()
    }
}

impl Default for NetworkFigures {
    fn default() -> Self {
        NetworkFigures { max_crossing_mm: MAX_CROSSING_WIDTH_MM, max_block_mm: MAX_BLOCK_MM, max_lane_step: MAX_LANE_STEP }
    }
}

impl Default for CalmingFigures {
    fn default() -> Self {
        CalmingFigures {
            ramp_mm: RAMP_MM,
            table_min_mm: MIN_TABLE_MM,
            plateau_min_mm: MIN_PLATEAU_MM,
            table_max_kmh: MAX_TABLE_SPEED_KMH.into(),
            stop_clear_mm: CALMING_STOP_CLEAR_MM,
            junction_clear_mm: CALMING_JUNCTION_CLEAR_MM,
            chicane_buildout_mm: CHICANE_BUILDOUT_MM,
            chicane_gap_mm: CHICANE_GAP_MM,
            chicane_max_kmh: MAX_CHICANE_SPEED_KMH.into(),
            filter_min_mm: MIN_FILTER_MM,
        }
    }
}

impl Default for GreenFigures {
    fn default() -> Self {
        let [spacing_s, spacing_m, spacing_l] = TREE_SPACING_MM;
        let [soil_s, soil_m, soil_l] = TREE_SOIL_MM2;
        GreenFigures {
            clear_path_mm: CLEAR_PATH_MM,
            sightline_mm: SIGHTLINE_MM,
            bioswale_min_mm: BIOSWALE_MIN_MM,
            tree_spacing_s_mm: spacing_s,
            tree_spacing_m_mm: spacing_m,
            tree_spacing_l_mm: spacing_l,
            tree_soil_s_mm2: soil_s,
            tree_soil_m_mm2: soil_m,
            tree_soil_l_mm2: soil_l,
        }
    }
}

impl Default for StopFigures {
    fn default() -> Self {
        StopFigures { boarding_mm: BOARDING_MM, shelter_depth_mm: SHELTER_DEPTH_MM, island_bike_mm: ISLAND_BIKE_MM, junction_clear_mm: STOP_CLEAR_MM }
    }
}

impl Default for TransitionFigures {
    fn default() -> Self {
        TransitionFigures { assumed_kmh: TRANSITION_SPEED_KMH }
    }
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
    /// The junction figures.
    #[serde(skip_serializing_if = "JunctionFigures::is_built_in")]
    pub junctions: JunctionFigures,
    /// The network checks' figures.
    #[serde(skip_serializing_if = "NetworkFigures::is_built_in")]
    pub network: NetworkFigures,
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
            junctions: JunctionFigures::default(),
            network: NetworkFigures::default(),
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
    /// A pace, a number of seconds, a count or an angle outside its range, in its measure's unit.
    Figure {
        field: Field,
        min: i64,
        max: i64,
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
    /// A profile that comes with CityLoom is never changed, renamed or removed: it is copied.
    Shipped,
    /// The page shows its project read-only (`Storage::read_only`): its profile is not chosen there (CLM-113).
    ReadOnly,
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
            Refusal::SpeedFigure { field, min_kmh, max_kmh } => Said::new("standards-refused-figure-speed")
                .with("field", Arg::Msg(field.key()))
                .with("min", Arg::Num((*min_kmh).into()))
                .with("max", Arg::Num((*max_kmh).into())),
            Refusal::Area { field, min_mm2, max_mm2 } => {
                Said::new("standards-refused-length").with("field", Arg::Msg(field.key())).with("min", Arg::Area(*min_mm2)).with("max", Arg::Area(*max_mm2))
            }
            Refusal::Figure { field, min, max } => {
                let measure = field.measure();
                let key = match measure {
                    Measure::Pace => "standards-refused-figure-pace",
                    Measure::Seconds => "standards-refused-figure-seconds",
                    Measure::Angle => "standards-refused-figure-angle",
                    _ => "standards-refused-length",
                };
                Said::new(key).with("field", Arg::Msg(field.key())).with("min", measure.arg(*min)).with("max", measure.arg(*max))
            }
            Refusal::Speed { min_kmh, max_kmh } => {
                Said::new("standards-refused-speed").with("min", Arg::Num((*min_kmh).into())).with("max", Arg::Num((*max_kmh).into()))
            }
            Refusal::SpeedsEmpty => Said::new("standards-refused-speeds-empty"),
            Refusal::SpeedsMany { max } => Said::new("standards-refused-speeds-many").with("max", Arg::Num(*max as i64)),
            Refusal::SpeedsOrder => Said::new("standards-refused-speeds-order"),
            Refusal::UnknownKind(id) => Said::new("standards-refused-kind").with("id", Arg::Text(id.clone())),
            Refusal::UnknownClass(id) => Said::new("standards-refused-class").with("id", Arg::Text(id.clone())),
            Refusal::WidthOrder { kind } => Said::new("standards-refused-width-order").with("kind", Arg::KindLower(kind)),
            Refusal::NotANumber => Said::new("standards-refused-number"),
            Refusal::Unknown => Said::new("standards-refused-unknown"),
            Refusal::TooMany { max } => Said::new("standards-refused-many").with("max", Arg::Num(*max as i64)),
            Refusal::Storage => Said::new("standards-refused-storage"),
            Refusal::Newer => Said::new("standards-refused-newer"),
            Refusal::ImportUnreadable => Said::new("standards-refused-import"),
            Refusal::ImportVersion { found } => Said::new("standards-refused-import-version").with("found", Arg::Num((*found).into())),
            Refusal::Shipped => Said::new("standards-refused-shipped"),
            // The shell's message, as every edit of a read-only page says.
            Refusal::ReadOnly => Said::new("read-only-refused"),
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
        Some(match self.slot(field)? {
            Slot::Mm(v) => i64::from(*v),
            Slot::Kmh(v) => i64::from(*v),
            Slot::Mm2(v) => *v,
            Slot::Whole(v) => i64::from(*v),
        })
    }

    /// Sets the one-value figure `field` names, in its measure's unit; false for a figure that is no one value. A
    /// value that does not fit the figure's type is clamped to it, which `validate` then refuses.
    pub fn set_figure(&mut self, field: Field, value: i64) -> bool {
        match self.slot_mut(field) {
            Some(SlotMut::Mm(v)) => *v = i32::try_from(value).unwrap_or(if value < 0 { i32::MIN } else { i32::MAX }),
            Some(SlotMut::Kmh(v)) => *v = u16::try_from(value).unwrap_or(if value < 0 { 0 } else { u16::MAX }),
            Some(SlotMut::Mm2(v)) => *v = value,
            Some(SlotMut::Whole(v)) => *v = u32::try_from(value).unwrap_or(if value < 0 { 0 } else { u32::MAX }),
            None => return false,
        }
        true
    }

    fn slot(&self, field: Field) -> Option<Slot<'_>> {
        let (c, g, st, t, j, n) = (&self.calming, &self.green, &self.stops, &self.transitions, &self.junctions, &self.network);
        Some(match field {
            Field::AccessLane => Slot::Mm(&self.access_lane_mm),
            Field::CrossingClearance => Slot::Mm(&self.curb_crossing_clearance_mm),
            Field::DoorBuffer => Slot::Mm(&self.curb_door_buffer_mm),
            Field::PatioWalk => Slot::Mm(&self.curb_patio_walk_mm),
            Field::StopMin => Slot::Mm(&self.stop_min_mm),
            Field::Ramp => Slot::Mm(&c.ramp_mm),
            Field::TableMin => Slot::Mm(&c.table_min_mm),
            Field::PlateauMin => Slot::Mm(&c.plateau_min_mm),
            Field::TableSpeed => Slot::Kmh(&c.table_max_kmh),
            Field::CalmingStopClear => Slot::Mm(&c.stop_clear_mm),
            Field::CalmingJunctionClear => Slot::Mm(&c.junction_clear_mm),
            Field::ChicaneBuildout => Slot::Mm(&c.chicane_buildout_mm),
            Field::ChicaneGap => Slot::Mm(&c.chicane_gap_mm),
            Field::ChicaneSpeed => Slot::Kmh(&c.chicane_max_kmh),
            Field::FilterMin => Slot::Mm(&c.filter_min_mm),
            Field::ClearPath => Slot::Mm(&g.clear_path_mm),
            Field::Sightline => Slot::Mm(&g.sightline_mm),
            Field::BioswaleMin => Slot::Mm(&g.bioswale_min_mm),
            Field::TreeSpacingS => Slot::Mm(&g.tree_spacing_s_mm),
            Field::TreeSpacingM => Slot::Mm(&g.tree_spacing_m_mm),
            Field::TreeSpacingL => Slot::Mm(&g.tree_spacing_l_mm),
            Field::TreeSoilS => Slot::Mm2(&g.tree_soil_s_mm2),
            Field::TreeSoilM => Slot::Mm2(&g.tree_soil_m_mm2),
            Field::TreeSoilL => Slot::Mm2(&g.tree_soil_l_mm2),
            Field::Boarding => Slot::Mm(&st.boarding_mm),
            Field::ShelterDepth => Slot::Mm(&st.shelter_depth_mm),
            Field::IslandBike => Slot::Mm(&st.island_bike_mm),
            Field::StopJunctionClear => Slot::Mm(&st.junction_clear_mm),
            Field::TransitionSpeed => Slot::Kmh(&t.assumed_kmh),
            Field::CrossingStage => Slot::Mm(&j.max_stage_mm),
            Field::RefugeIsland => Slot::Mm(&j.island_mm),
            Field::TurnSpeed => Slot::Kmh(&j.turn_max_kmh),
            Field::RaisedTurnSpeed => Slot::Kmh(&j.raised_turn_max_kmh),
            Field::CornerSidewalk => Slot::Mm(&j.corner_sidewalk_mm),
            Field::WalkSpeed => Slot::Mm(&j.walk_speed_mm_s),
            Field::MaxCycle => Slot::Whole(&j.max_cycle_s),
            Field::SignalArms => Slot::Whole(&j.max_signal_arms),
            Field::TurboSkew => Slot::Whole(&j.turbo_skew_deg),
            Field::CrossingWidth => Slot::Mm(&n.max_crossing_mm),
            Field::BlockLength => Slot::Mm(&n.max_block_mm),
            Field::LaneStep => Slot::Whole(&n.max_lane_step),
            Field::SpeedChoices | Field::Width | Field::TargetSpeed => return None,
        })
    }

    fn slot_mut(&mut self, field: Field) -> Option<SlotMut<'_>> {
        let (c, g, st, t, j, n) = (&mut self.calming, &mut self.green, &mut self.stops, &mut self.transitions, &mut self.junctions, &mut self.network);
        Some(match field {
            Field::AccessLane => SlotMut::Mm(&mut self.access_lane_mm),
            Field::CrossingClearance => SlotMut::Mm(&mut self.curb_crossing_clearance_mm),
            Field::DoorBuffer => SlotMut::Mm(&mut self.curb_door_buffer_mm),
            Field::PatioWalk => SlotMut::Mm(&mut self.curb_patio_walk_mm),
            Field::StopMin => SlotMut::Mm(&mut self.stop_min_mm),
            Field::Ramp => SlotMut::Mm(&mut c.ramp_mm),
            Field::TableMin => SlotMut::Mm(&mut c.table_min_mm),
            Field::PlateauMin => SlotMut::Mm(&mut c.plateau_min_mm),
            Field::TableSpeed => SlotMut::Kmh(&mut c.table_max_kmh),
            Field::CalmingStopClear => SlotMut::Mm(&mut c.stop_clear_mm),
            Field::CalmingJunctionClear => SlotMut::Mm(&mut c.junction_clear_mm),
            Field::ChicaneBuildout => SlotMut::Mm(&mut c.chicane_buildout_mm),
            Field::ChicaneGap => SlotMut::Mm(&mut c.chicane_gap_mm),
            Field::ChicaneSpeed => SlotMut::Kmh(&mut c.chicane_max_kmh),
            Field::FilterMin => SlotMut::Mm(&mut c.filter_min_mm),
            Field::ClearPath => SlotMut::Mm(&mut g.clear_path_mm),
            Field::Sightline => SlotMut::Mm(&mut g.sightline_mm),
            Field::BioswaleMin => SlotMut::Mm(&mut g.bioswale_min_mm),
            Field::TreeSpacingS => SlotMut::Mm(&mut g.tree_spacing_s_mm),
            Field::TreeSpacingM => SlotMut::Mm(&mut g.tree_spacing_m_mm),
            Field::TreeSpacingL => SlotMut::Mm(&mut g.tree_spacing_l_mm),
            Field::TreeSoilS => SlotMut::Mm2(&mut g.tree_soil_s_mm2),
            Field::TreeSoilM => SlotMut::Mm2(&mut g.tree_soil_m_mm2),
            Field::TreeSoilL => SlotMut::Mm2(&mut g.tree_soil_l_mm2),
            Field::Boarding => SlotMut::Mm(&mut st.boarding_mm),
            Field::ShelterDepth => SlotMut::Mm(&mut st.shelter_depth_mm),
            Field::IslandBike => SlotMut::Mm(&mut st.island_bike_mm),
            Field::StopJunctionClear => SlotMut::Mm(&mut st.junction_clear_mm),
            Field::TransitionSpeed => SlotMut::Kmh(&mut t.assumed_kmh),
            Field::CrossingStage => SlotMut::Mm(&mut j.max_stage_mm),
            Field::RefugeIsland => SlotMut::Mm(&mut j.island_mm),
            Field::TurnSpeed => SlotMut::Kmh(&mut j.turn_max_kmh),
            Field::RaisedTurnSpeed => SlotMut::Kmh(&mut j.raised_turn_max_kmh),
            Field::CornerSidewalk => SlotMut::Mm(&mut j.corner_sidewalk_mm),
            Field::WalkSpeed => SlotMut::Mm(&mut j.walk_speed_mm_s),
            Field::MaxCycle => SlotMut::Whole(&mut j.max_cycle_s),
            Field::SignalArms => SlotMut::Whole(&mut j.max_signal_arms),
            Field::TurboSkew => SlotMut::Whole(&mut j.turbo_skew_deg),
            Field::CrossingWidth => SlotMut::Mm(&mut n.max_crossing_mm),
            Field::BlockLength => SlotMut::Mm(&mut n.max_block_mm),
            Field::LaneStep => SlotMut::Whole(&mut n.max_lane_step),
            Field::SpeedChoices | Field::Width | Field::TargetSpeed => return None,
        })
    }

    /// Whether every figure is acceptable; the first that is not says why.
    pub fn validate(&self) -> Result<(), Refusal> {
        for field in Field::FORM {
            let (Some((lo, hi)), Some(value)) = (field.range(), self.figure(field)) else { continue };
            if !(lo..=hi).contains(&value) {
                // A range is within its figure's type, which holds the built-in value doubled.
                return Err(match field.measure() {
                    Measure::Length => Refusal::Length { field, min_mm: lo as i32, max_mm: hi as i32 },
                    Measure::Speed => Refusal::SpeedFigure { field, min_kmh: lo as u16, max_kmh: hi as u16 },
                    Measure::Area => Refusal::Area { field, min_mm2: lo, max_mm2: hi },
                    Measure::Pace | Measure::Seconds | Measure::Count | Measure::Angle => Refusal::Figure { field, min: lo, max: hi },
                });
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

/// Where a one-value figure is kept, by its type (`Mm` a pace too, `Whole` seconds, a count or degrees).
enum Slot<'a> {
    Mm(&'a i32),
    Kmh(&'a u16),
    Mm2(&'a i64),
    Whole(&'a u32),
}

enum SlotMut<'a> {
    Mm(&'a mut i32),
    Kmh(&'a mut u16),
    Mm2(&'a mut i64),
    Whole(&'a mut u32),
}

/// The profile in force: its name, its figures, and, for one that comes with CityLoom, its id in
/// `shipped::all`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Active {
    /// The person's own name for it (`Arg::Text`), or the message naming a shipped one (`Arg::Msg`).
    pub name: Arg,
    pub standards: Standards,
    pub shipped: Option<&'static str>,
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

/// What `read` gives with the built-in figures in force, whatever the profile: what is worked out from the map, and so
/// must be the same under every profile, is read this way.
pub fn with_built_in<T>(read: impl FnOnce() -> T) -> T {
    /// Puts the profile back however `read` ends.
    struct Back(Option<Rc<Active>>);
    impl Drop for Back {
        fn drop(&mut self) {
            ACTIVE.with(|a| *a.borrow_mut() = self.0.take());
        }
    }
    let _back = Back(ACTIVE.with(|a| a.borrow_mut().take()));
    read()
}

/// The name of the profile in force, when there is one.
pub fn active_name() -> Option<Arg> {
    current().map(|a| a.name.clone())
}

/// Which standard the checks use, as the street page's Profiles row says it: the profile in force by name, else the built-in set.
pub fn in_force() -> Said {
    match active_name() {
        Some(name) => Said::new("standards-active-profile").with("name", name),
        None => Said::new("standards-active-builtin"),
    }
}

/// The ids (`Field::figure_id`) of those of `fields` the profile in force sets apart from the built-in figures; none
/// with no profile. Read in place, never copying the profile: every junction check of a city asks.
pub fn set_apart(fields: &[Field]) -> Vec<&'static str> {
    read(|s| fields.iter().filter(|&&f| s.figure(f) != f.builtin()).map(|f| f.figure_id()).collect(), Vec::new)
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
    figure(field) as i32
}

/// The speed figure `field` in force, in kilometres an hour: the profile's, else the built-in one.
pub fn figure_kmh(field: Field) -> u16 {
    figure(field) as u16
}

/// The area figure `field` in force, in square millimetres: the profile's, else the built-in one.
pub fn figure_mm2(field: Field) -> i64 {
    figure(field)
}

/// The pace figure `field` in force, in millimetres a second: the profile's, else the built-in one.
pub fn figure_mm_s(field: Field) -> i32 {
    figure(field) as i32
}

/// The figure `field` in force that is a number of seconds: the profile's, else the built-in one.
pub fn figure_s(field: Field) -> u32 {
    figure(field) as u32
}

/// The figure `field` in force that is a count: the profile's, else the built-in one.
pub fn figure_count(field: Field) -> u32 {
    figure(field) as u32
}

/// The angle figure `field` in force, in degrees: the profile's, else the built-in one.
pub fn figure_deg(field: Field) -> u32 {
    figure(field) as u32
}

/// The one-value figure `field` in force, in its measure's unit (0 for a figure that is no one value). A figure read
/// from a profile was validated, so it fits its measure's accessor.
fn figure(field: Field) -> i64 {
    read(|s| s.figure(field), || field.builtin()).unwrap_or(0)
}

/// The narrowest and widest a piece of kind `kind` (an index into `KINDS`) may be, in millimetres.
pub fn kind_bounds(kind: usize) -> (i32, i32) {
    let k = &KINDS[kind];
    read(|s| s.kind_widths.get(k.id).map_or((k.min_mm, k.max_mm), |r| (r.min_mm, r.max_mm)), || (k.min_mm, k.max_mm))
}

/// The width a new piece of kind `kind` (an index into `KINDS`) starts at: its usual width, brought inside the widths the
/// profile in force allows (a profile may leave the usual width out, as Québec's 2.5 m parking lane does).
pub fn kind_default(kind: usize) -> i32 {
    let (min_mm, max_mm) = kind_bounds(kind);
    KINDS[kind].default_mm.clamp(min_mm, max_mm)
}

/// The speed a street of `class` should not exceed, when the profile in force names one.
pub fn target_kmh(class: StreetClass) -> Option<u16> {
    read(|s| s.target_kmh.get(class.id()).copied(), || None)
}

/// What a check that reads the one-value figure `field` says of its source: the profile's name, the figure it used and
/// the built-in one. None when no profile is in force: the check is the built-in one and says nothing of it.
pub fn note(field: Field) -> Option<Said> {
    let a = current()?;
    let (value, builtin) = (a.standards.figure(field)?, field.builtin()?);
    let measure = field.measure();
    let key = match measure {
        Measure::Length | Measure::Area | Measure::Count => "standards-note-length",
        Measure::Speed => "standards-note-speed",
        Measure::Pace => "standards-note-pace",
        Measure::Seconds => "standards-note-seconds",
        Measure::Angle => "standards-note-angle",
    };
    Some(Said::new(key).with("name", a.name.clone()).with("value", measure.arg(value)).with("builtin", measure.arg(builtin)))
}

/// The same for the widths of a kind of piece: the range in force and the built-in one. None with no profile, or for a
/// kind the profile leaves as it is.
/// Under a profile that comes with CityLoom, it also names where the narrowest width was checked.
pub fn note_width(kind: usize) -> Option<Said> {
    let a = current()?;
    let k = &KINDS[kind];
    let range = a.standards.kind_widths.get(k.id)?;
    let checked = a.shipped.and_then(crate::standards::shipped::shipped).and_then(|s| s.widths.iter().find(|w| w.kind == k.id)).map(|w| w.narrowest);
    let said = Said::new(if checked.is_some() { "standards-note-width-checked" } else { "standards-note-width" })
        .with("name", a.name.clone())
        .with("min", Arg::Length(range.min_mm))
        .with("max", Arg::Length(range.max_mm))
        .with("builtin_min", Arg::Length(k.min_mm))
        .with("builtin_max", Arg::Length(k.max_mm));
    Some(match checked {
        Some(v) => said
            .with("title", Arg::Text(sources::title_of(v.source).into()))
            .with("place", Arg::Said(Box::new(sources::place_said(v.place))))
            .with("date", Arg::Said(Box::new(sources::day_said(v.checked)))),
        None => said,
    })
}

/// The same for the speed target of a class. None with no profile or no target for the class.
pub fn note_target(class: StreetClass) -> Option<Said> {
    let a = current()?;
    let kmh = a.standards.target_kmh.get(class.id())?;
    Some(Said::new("standards-note-target").with("name", a.name.clone()).with("kmh", Arg::Num((*kmh).into())))
}

/// The same for the speed limits on offer. None with no profile.
pub fn note_speeds() -> Option<Said> {
    let a = current()?;
    let list = a.standards.speed_choices.iter().map(u16::to_string).collect::<Vec<_>>().join(", ");
    Some(Said::new("standards-note-speeds").with("name", a.name.clone()).with("list", Arg::Text(list)))
}

/// Puts the built-in figures back when dropped (a test that activates a profile holds one).
#[cfg(any(test, feature = "testing"))]
pub struct Restore;

#[cfg(any(test, feature = "testing"))]
impl Drop for Restore {
    fn drop(&mut self) {
        set_active(None);
    }
}

/// Activates a profile for the rest of the test.
#[cfg(any(test, feature = "testing"))]
pub fn activate_for_test(name: &str, standards: Standards) -> Restore {
    set_active(Some(Active { name: Arg::Text(name.to_string()), standards, shipped: None }));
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
        assert_eq!(active_name(), Some(Arg::Text("City of X".into())));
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
    fn in_force_says_the_profile_or_the_built_in_standards_as_the_profiles_row_does() {
        assert_eq!(super::in_force(), Said::new("standards-active-builtin"));
        let _guard = activate_for_test("City of X", Standards::default());
        assert_eq!(super::in_force(), Said::new("standards-active-profile").with("name", Arg::Text("City of X".into())));
        for (locale, text) in [
            (cityloom_util_text_model::i18n::Locale::En, "The checks use the standard \"City of X\"."),
            (cityloom_util_text_model::i18n::Locale::FrCa, "Les vérifications utilisent la norme « City of X »."),
        ] {
            let said = cityloom_util_text_model::said::say_now(
                &cityloom_util_text_model::word_testing::i18n_for(locale),
                cityloom_util_text_model::units::Units::Metres,
                &super::in_force(),
            );
            assert_eq!(said.replace(['\u{a0}', '\u{202f}'], " "), text);
        }
    }

    #[test]
    fn set_apart_names_only_the_figures_the_profile_in_force_changes() {
        let fields = [Field::AccessLane, Field::CrossingClearance, Field::StopJunctionClear];
        assert!(set_apart(&fields).is_empty(), "no profile");
        {
            let _guard = activate_for_test("Same", Standards::default());
            assert!(set_apart(&fields).is_empty(), "a profile of the built-in figures sets nothing apart");
        }
        let mut s = Standards { curb_crossing_clearance_mm: 8_000, ..Standards::default() };
        s.stops.junction_clear_mm = 7_000;
        let _guard = activate_for_test("Clear", s);
        assert_eq!(set_apart(&fields), ["crossing-clearance", "stop-junction-clear"]);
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
    fn a_width_range_is_plausible_and_in_order_and_may_leave_out_the_kinds_usual_width() {
        let travel = KINDS[kind_index("travel").unwrap()];
        let with = |min_mm, max_mm| {
            let mut s = Standards::default();
            s.kind_widths.insert("travel".into(), WidthRange { min_mm, max_mm });
            s.validate()
        };
        assert_eq!(with(3600, 3000), Err(Refusal::WidthOrder { kind: "travel" }));
        assert_eq!(with(travel.default_mm + 100, 4000), Ok(()));
        assert_eq!(with(2000, travel.default_mm - 100), Ok(()));
        assert_eq!(with(50, 4000), Err(Refusal::Length { field: Field::Width, min_mm: 100, max_mm: 30_000 }));
        assert_eq!(with(2500, 4200), Ok(()));
        let mut s = Standards::default();
        s.kind_widths.insert("nope".into(), WidthRange { min_mm: 2500, max_mm: 4200 });
        assert_eq!(s.validate(), Err(Refusal::UnknownKind("nope".into())));
    }

    #[test]
    fn a_kinds_usual_width_is_brought_inside_the_widths_the_profile_in_force_allows() {
        let parking = kind_index("parking").unwrap();
        let usual = KINDS[parking].default_mm;
        assert_eq!(kind_default(parking), usual);
        let mut s = Standards::default();
        s.kind_widths.insert("parking".into(), WidthRange { min_mm: usual + 100, max_mm: 3000 });
        let _p = activate_for_test("Wide parking", s);
        assert_eq!(kind_default(parking), usual + 100);
        let mut s = Standards::default();
        s.kind_widths.insert("parking".into(), WidthRange { min_mm: 2000, max_mm: usual - 200 });
        let _q = activate_for_test("Narrow parking", s);
        assert_eq!(kind_default(parking), usual - 200);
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
    const TODAY: [(Field, i64); 41] = [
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
        (Field::CrossingStage, 15_000),
        (Field::RefugeIsland, 2_000),
        (Field::TurnSpeed, 20),
        (Field::RaisedTurnSpeed, 23),
        (Field::CornerSidewalk, 1_800),
        (Field::WalkSpeed, 1_000),
        (Field::MaxCycle, 120),
        (Field::SignalArms, 4),
        (Field::TurboSkew, 10),
        (Field::CrossingWidth, 4_500),
        (Field::BlockLength, 250_000),
        (Field::LaneStep, 1),
    ];

    const SPEEDS: [Field; 5] = [Field::TableSpeed, Field::ChicaneSpeed, Field::TransitionSpeed, Field::TurnSpeed, Field::RaisedTurnSpeed];
    const AREAS: [Field; 3] = [Field::TreeSoilS, Field::TreeSoilM, Field::TreeSoilL];

    /// The figure in force, read through the accessor of its measure.
    fn in_force(field: Field) -> i64 {
        match field.measure() {
            Measure::Length => i64::from(figure_mm(field)),
            Measure::Speed => i64::from(figure_kmh(field)),
            Measure::Area => figure_mm2(field),
            Measure::Pace => i64::from(figure_mm_s(field)),
            Measure::Seconds => i64::from(figure_s(field)),
            Measure::Count => i64::from(figure_count(field)),
            Measure::Angle => i64::from(figure_deg(field)),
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
            let measure = match field {
                Field::WalkSpeed => Measure::Pace,
                Field::MaxCycle => Measure::Seconds,
                Field::SignalArms | Field::LaneStep => Measure::Count,
                Field::TurboSkew => Measure::Angle,
                f if SPEEDS.contains(&f) => Measure::Speed,
                f if AREAS.contains(&f) => Measure::Area,
                _ => Measure::Length,
            };
            assert_eq!(field.measure(), measure, "{field:?}");
            let (lo, hi) = ((value + 1) / 2, value * 2); // never under half: 12 km/h of 23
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
                Measure::Pace | Measure::Seconds | Measure::Count | Measure::Angle => Refusal::Figure { field, min: lo, max: hi },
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
    fn a_junction_figure_s_refusal_and_note_say_it_in_its_unit_in_both_languages() {
        use cityloom_util_text_model::word_testing::{en, fr};
        let plain = |said: &str| said.replace('\u{a0}', " ");
        let refused = |field: Field| {
            let mut s = Standards::default();
            assert!(s.set_figure(field, 100_000));
            let said = s.validate().unwrap_err().said();
            (plain(&en(&said)), plain(&fr(&said)))
        };
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(
            refused(Field::WalkSpeed),
            pair(
                "Walking speed across a street must be between 0.5 m/s and 2.0 m/s.",
                "Vitesse de marche pour traverser une rue doit se situer entre 0,5 m/s et 2,0 m/s."
            )
        );
        assert_eq!(
            refused(Field::MaxCycle),
            pair("Longest signal cycle must be between 60 and 240 s.", "Cycle de feux le plus long doit se situer entre 60 et 240 s.")
        );
        assert_eq!(
            refused(Field::SignalArms),
            pair("Most streets at a signal must be between 2 and 8.", "Nombre maximal de rues à des feux doit se situer entre 2 et 8.")
        );
        assert_eq!(
            refused(Field::TurboSkew),
            pair(
                "Off-square angle a turbo roundabout warns of must be between 5° and 20°.",
                "Écart à l’équerre signalé à un giratoire turbo doit se situer entre 5° et 20°."
            )
        );
        let mut s = Standards::default();
        for (field, value) in [(Field::WalkSpeed, 800), (Field::MaxCycle, 90), (Field::SignalArms, 5), (Field::TurboSkew, 8)] {
            assert!(s.set_figure(field, value));
        }
        let _guard = activate_for_test("X", s);
        let noted = |field: Field| {
            let said = note(field).unwrap();
            (plain(&en(&said)), plain(&fr(&said)))
        };
        assert_eq!(noted(Field::WalkSpeed), pair("Standard X: 0.8 m/s (built-in 1.0 m/s)", "Norme X : 0,8 m/s (de base : 1,0 m/s)"));
        assert_eq!(noted(Field::MaxCycle), pair("Standard X: 90 s (built-in 120 s)", "Norme X : 90 s (de base : 120 s)"));
        assert_eq!(noted(Field::SignalArms), pair("Standard X: 5 (built-in 4)", "Norme X : 5 (de base : 4)"));
        assert_eq!(noted(Field::TurboSkew), pair("Standard X: 8° (built-in 10°)", "Norme X : 8° (de base : 10°)"));
    }

    #[test]
    fn a_profile_that_leaves_the_junction_figures_is_written_as_before_them() {
        let mut s = Standards::default();
        assert!(serde_json::to_value(&s).unwrap().get("junctions").is_none(), "an older build reads it");
        assert!(s.set_figure(Field::MaxCycle, 90));
        let value = serde_json::to_value(&s).unwrap();
        assert_eq!(value["junctions"]["max_cycle_s"], 90);
        assert_eq!(serde_json::from_value::<Standards>(value).unwrap(), s);
    }

    #[test]
    fn a_network_figure_s_refusal_says_it_in_its_unit_in_both_languages() {
        use cityloom_util_text_model::word_testing::{en, fr};
        let refused = |field: Field| {
            let mut s = Standards::default();
            assert!(s.set_figure(field, 1_000_000));
            let said = s.validate().unwrap_err().said();
            (en(&said).replace('\u{a0}', " "), fr(&said).replace('\u{a0}', " "))
        };
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(
            refused(Field::CrossingWidth),
            pair(
                "Widest pedestrian crossing must be between 2.25 m and 9.0 m.",
                "Largeur maximale d’un passage pour piétons doit se situer entre 2,25 m et 9,0 m."
            )
        );
        assert_eq!(
            refused(Field::BlockLength),
            pair("Longest block must be between 125.0 m and 500.0 m.", "Longueur maximale d’un îlot doit se situer entre 125,0 m et 500,0 m.")
        );
        assert_eq!(
            refused(Field::LaneStep),
            pair(
                "Most lanes gained or lost from one street to the next must be between 1 and 2.",
                "Nombre maximal de voies gagnées ou perdues d’une rue à la suivante doit se situer entre 1 et 2."
            )
        );
    }

    #[test]
    fn a_profile_that_leaves_the_network_figures_is_written_as_before_them() {
        let mut s = Standards::default();
        assert!(s.set_figure(Field::MaxCycle, 90));
        assert!(serde_json::to_value(&s).unwrap().get("network").is_none(), "an older build reads it");
        assert!(s.set_figure(Field::BlockLength, 200_000));
        let value = serde_json::to_value(&s).unwrap();
        assert_eq!(value["network"]["max_block_mm"], 200_000);
        assert_eq!(serde_json::from_value::<Standards>(value).unwrap(), s);
    }

    #[test]
    fn built_in_figures_stand_in_for_the_profile_only_while_they_are_asked_for() {
        let mut s = Standards::default();
        assert!(s.set_figure(Field::TurnSpeed, 15));
        let _guard = activate_for_test("X", s);
        assert_eq!(with_built_in(|| figure_kmh(Field::TurnSpeed)), 20);
        assert_eq!(figure_kmh(Field::TurnSpeed), 15, "the profile is in force again");
    }

    #[test]
    fn a_version_1_profile_reads_with_the_built_in_new_figures() {
        let s: Standards = serde_json::from_str(r#"{"access_lane_mm":3500}"#).unwrap();
        assert_eq!(s.access_lane_mm, 3500);
        let builtin = Standards::default();
        assert_eq!(
            (&s.calming, &s.green, &s.stops, &s.transitions, &s.junctions, &s.network),
            (&builtin.calming, &builtin.green, &builtin.stops, &builtin.transitions, &builtin.junctions, &builtin.network)
        );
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
        assert_eq!(
            Group::ALL,
            [Group::Street, Group::Curbside, Group::Stops, Group::Calming, Group::Green, Group::Transitions, Group::Junctions, Group::Network]
        );
        assert_eq!(
            Group::ALL.map(Group::key),
            [
                "standards-group-street",
                "standards-group-curbside",
                "standards-group-stops",
                "standards-group-calming",
                "standards-group-green",
                "standards-group-transitions",
                "standards-group-junctions",
                "standards-group-network"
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
        assert_eq!(
            Group::Junctions.fields(),
            &[
                Field::CrossingStage,
                Field::RefugeIsland,
                Field::TurnSpeed,
                Field::RaisedTurnSpeed,
                Field::CornerSidewalk,
                Field::WalkSpeed,
                Field::MaxCycle,
                Field::SignalArms,
                Field::TurboSkew
            ]
        );
        assert_eq!(Group::Network.fields(), &[Field::CrossingWidth, Field::BlockLength, Field::LaneStep]);
        let flat: Vec<Field> = Group::ALL.iter().flat_map(|g| g.fields().iter().copied()).collect();
        assert_eq!(flat, Field::FORM.to_vec(), "the form is the groups one after the other");
        assert_eq!(Field::FORM[..5], Field::LENGTHS, "the five figures of before keep their places");
        for field in Field::FORM {
            assert_eq!(Group::ALL.iter().filter(|g| g.fields().contains(&field)).count(), 1, "{field:?} is in one group");
        }
    }
}
