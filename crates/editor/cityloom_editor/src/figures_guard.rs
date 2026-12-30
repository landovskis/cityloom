//! Holds the table of figures (`cityloom_util_design_model::sources::FIGURES`) against the figures the slices use: a figure recorded as
//! verified whose value in CityLoom is not the value recorded for it fails. It is here, at the crate's root, because
//! the utility crates use no slice, and in one place so that a figure no slice gives a value for fails too.

use crate::junction::model::ISLAND_MIN_ROAD_MM;
use crate::junction::model::read_model::RAMP_MM;
use crate::standards::model::{Field, Measure};
use crate::street::model::{BIKE_TAPER, LANE_ADDED, MERGE_FAST_HUNDREDTHS, MERGE_SLOW, Use, UseExt};
use cityloom_util_design_model::sources::{FIGURES, Figure, Value};

/// The value of every figure as CityLoom has it built in, by its id. The target speed has none: only a profile sets it.
fn built_in() -> Vec<(&'static str, Value)> {
    let fields = Field::FORM.into_iter().map(|f| {
        let v = f.builtin().unwrap_or_else(|| panic!("{f:?} has no built-in value"));
        let value = match f.measure() {
            Measure::Length => Value::Length(i32::try_from(v).unwrap()),
            Measure::Speed => Value::Speed(v),
            Measure::Area => Value::Area(v),
            Measure::Pace => Value::Pace(i32::try_from(v).unwrap()),
            Measure::Seconds => Value::Seconds(v),
            Measure::Count => Value::Number(v),
            Measure::Angle => Value::Angle(v),
        };
        (f.figure_id(), value)
    });
    let uses = [
        ("curb-parking", Use::Parking),
        ("curb-loading", Use::Loading),
        ("curb-tree", Use::Tree),
        ("curb-planting", Use::Planting),
        ("curb-rain-garden", Use::RainGarden),
        ("curb-patio", Use::Patio),
        ("curb-bike-parking", Use::BikeParking),
        ("curb-platform", Use::Platform),
    ];
    fields
        .chain(uses.map(|(id, u)| (id, Value::Length(u.min_mm()))))
        .chain([
            ("taper-merge-slow", Value::Number(MERGE_SLOW)),
            ("taper-merge-fast", Value::Number(MERGE_FAST_HUNDREDTHS)),
            ("taper-added-50", Value::Number(LANE_ADDED[0])),
            ("taper-added-60", Value::Number(LANE_ADDED[1])),
            ("taper-added-over", Value::Number(LANE_ADDED[2])),
            ("taper-bike", Value::Number(BIKE_TAPER)),
            ("refuge-road", Value::Length(ISLAND_MIN_ROAD_MM)),
            ("junction-ramp", Value::Length(RAMP_MM as i32)),
        ])
        .collect()
}

/// The verified figures whose recorded value is not CityLoom's, each with the value recorded and CityLoom's (none when
/// it has none).
fn differing(figures: &[Figure]) -> Vec<(&'static str, Value, Option<Value>)> {
    let built_in = built_in();
    let ours = |id: &str| built_in.iter().find(|(i, _)| *i == id).map(|(_, v)| *v);
    figures.iter().filter_map(|f| f.verified.map(|v| (f.id, v.value, ours(f.id)))).filter(|(_, recorded, ours)| *ours != Some(*recorded)).collect()
}

#[test]
fn a_verified_figure_has_the_value_recorded_for_it() {
    let differing = differing(FIGURES);
    assert!(differing.is_empty(), "check these against their documents again (figure, value recorded, value CityLoom uses): {differing:?}");
}

#[test]
fn every_figure_has_a_built_in_value_but_the_target_speed() {
    let built_in = built_in();
    let without: Vec<_> = FIGURES.iter().map(|f| f.id).filter(|id| built_in.iter().all(|(i, _)| i != id)).collect();
    assert_eq!(without, ["target-speed"]);
    for (id, _) in &built_in {
        assert!(FIGURES.iter().any(|f| f.id == *id), "{id} is not in FIGURES");
    }
}

#[test]
fn a_figure_that_differs_from_its_record_in_value_or_in_kind_is_found() {
    use cityloom_util_design_model::sources::{Day, Place, Verification};
    let record = |id: &str, value| {
        let verified = Some(Verification { source: "mtq-t1-c15", place: Place::Section("1"), value, checked: Day { year: 2026, month: 12, day: 1 } });
        let f = FIGURES.iter().find(|f| f.id == id).unwrap();
        Figure { verified, ..*f }
    };
    assert_eq!(differing(&[record("door-buffer", Value::Length(500)), record("taper-bike", Value::Number(5))]), []);
    let wrong = [record("door-buffer", Value::Length(600)), record("taper-bike", Value::Length(5)), record("target-speed", Value::Speed(30))];
    assert_eq!(
        differing(&wrong),
        [
            ("door-buffer", Value::Length(600), Some(Value::Length(500))),
            ("taper-bike", Value::Length(5), Some(Value::Number(5))),
            ("target-speed", Value::Speed(30), None),
        ]
    );
}
