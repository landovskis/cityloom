//! How wide a way's lanes are.

use super::{BufferType, Draft, Kind, Way};

impl Way<'_> {
    /// The width of each lane, in metres: its own, else its share of what the street's width leaves to those between the
    /// curbs, else what such lanes usually have.
    pub(super) fn widths(&self, lanes: &[Draft]) -> Vec<f64> {
        let street = self.length("width").or_else(|| self.length("est_width"));
        let between = || lanes.iter().filter_map(|l| Some((l.width_m, l.share?)));
        let taken: f64 = between().filter_map(|(own, _)| own).sum();
        let shares: f64 = between().filter(|(own, _)| own.is_none()).map(|(_, share)| share).sum();
        let of_street = |share: f64| street.map(|street| (street - taken) * share / shares);
        lanes.iter().map(|l| l.width_m.or_else(|| of_street(l.share?)).unwrap_or_else(|| self.usual_width(l.kind))).collect()
    }

    pub(super) fn usual_width(&self, kind: Kind) -> f64 {
        match kind {
            Kind::Driving | Kind::Parking(_) if self.is("highway", "service") => 2.0,
            Kind::Driving | Kind::Parking(_) | Kind::TurnBothWays | Kind::Construction | Kind::Rail | Kind::SharedPath => 3.0,
            Kind::Bus => 3.048, // 10 ft
            Kind::Bike | Kind::Sidewalk => 1.5,
            Kind::Footway => 2.0,
            Kind::Shoulder => 0.5,
            Kind::Buffer(BufferType::Curb) => 0.1,
            Kind::Buffer(BufferType::FlexPosts) => 0.5,
            Kind::Buffer(BufferType::Stripes | BufferType::JerseyBarrier) => 1.5,
            Kind::Buffer(BufferType::Planters | BufferType::Verge) => 2.0,
        }
    }

    /// The length a tag gives, in metres.
    fn length(&self, key: &str) -> Option<f64> {
        metres(self.get(key)?)
    }
}

/// A length as OpenStreetMap writes them, in metres: a plain decimal number, in metres unless a unit follows it. None
/// when it is anything else (`wide`, `12'6"`, `3;4`).
pub(super) fn metres(text: &str) -> Option<f64> {
    let digits = text.find(|c: char| !matches!(c, '0'..='9' | '.' | '-')).unwrap_or(text.len());
    let (number, unit) = text.split_at(digits);
    let in_metres = match unit.trim().to_lowercase().as_str() {
        "" | "m" | "metre" | "metres" | "meter" | "meters" => 1.0,
        "mm" => 0.001,
        "km" => 1000.0,
        "'" | "ft" | "foot" | "feet" => 0.3048,
        "\"" | "in" | "inch" | "inches" => 0.0254,
        "mi" => 1609.344,
        _ => return None,
    };
    Some(number.parse::<f64>().ok()? * in_metres)
}
