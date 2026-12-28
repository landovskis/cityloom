//! How a street is drawn on the Transit layer: by its buses per hour in a period, all routes and both directions
//! together. A period is an index, 0 to 5.

/// A bus route along a street.
#[derive(Debug, Clone, PartialEq)]
pub struct MapRoute {
    /// The feed's route id, or the OpenStreetMap relation's id (of the first, where several relations are one route).
    pub id: String,
    /// The route's number or short name, else its name; empty where it has neither.
    pub reference: String,
    pub agency: String,
    /// The day its feed was fetched (`YYYY-MM-DD`); `None` for OpenStreetMap.
    pub fetched: Option<String>,
    /// Both directions together, in each period; `None` where there is no timetable.
    pub buses_per_hour: Option<[f64; 6]>,
}

/// The bus routes of a street.
#[derive(Debug, Clone, PartialEq)]
pub struct MapStreet {
    pub routes: Vec<MapRoute>,
    /// The routes are OpenStreetMap's, so how often they run is not known.
    pub openstreetmap: bool,
}

/// A range of buses per hour, each from its figure up to the next one's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Band {
    Under5,
    From5,
    From10,
    From20,
}

/// How a street is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    Band(Band),
    /// Routes of unknown frequency.
    Unknown,
}

/// What a sum of per-route figures, each departures over a window's hours, can fall short of its true value by.
const ROUNDING: f64 = 1e-9;

/// The street's buses per hour in `period`; a route with no timetable adds nothing.
///
/// # Panics
///
/// If a route has a timetable and `period` is over 5.
pub fn buses(street: &MapStreet, period: usize) -> f64 {
    street.routes.iter().filter_map(|r| r.buses_per_hour).map(|per_hour| per_hour[period]).sum()
}

/// The line of `street` in `period`; `None` where none is drawn: no route, or a timetable with no bus then.
///
/// # Panics
///
/// As `buses`.
pub fn line(street: &MapStreet, period: usize) -> Option<Line> {
    if street.routes.is_empty() {
        return None;
    }
    if street.openstreetmap {
        return Some(Line::Unknown);
    }
    let buses = buses(street, period);
    if buses <= 0.0 {
        return None;
    }
    let band = match buses + ROUNDING {
        n if n >= 20.0 => Band::From20,
        n if n >= 10.0 => Band::From10,
        n if n >= 5.0 => Band::From5,
        _ => Band::Under5,
    };
    Some(Line::Band(band))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A street with a timetable, with a route for each figure, all its buses in the first period.
    fn street(per_hour: &[f64]) -> MapStreet {
        let routes = per_hour
            .iter()
            .enumerate()
            .map(|(i, &first)| MapRoute {
                id: i.to_string(),
                reference: i.to_string(),
                agency: "Agency".into(),
                fetched: Some("2026-12-01".into()),
                buses_per_hour: Some([first, 0.0, 0.0, 0.0, 0.0, 0.0]),
            })
            .collect();
        MapStreet { routes, openstreetmap: false }
    }

    #[test]
    fn bands_start_at_their_figure() {
        for (per_hour, band) in [(4.9, Band::Under5), (5.0, Band::From5), (10.0, Band::From10), (20.0, Band::From20)] {
            assert_eq!(line(&street(&[per_hour]), 0), Some(Line::Band(band)), "{per_hour}");
        }
    }

    #[test]
    fn a_sum_of_quotients_on_a_figure_is_in_its_band() {
        // departures in the 3 h morning peak, over its hours: 15, 30 and 60 in all
        for (departures, band) in [([4, 3, 4, 4], Band::From5), ([8, 7, 7, 8], Band::From10), ([16, 14, 14, 16], Band::From20)] {
            let per_hour = departures.map(|d| f64::from(d) / 3.0);
            assert_eq!(line(&street(&per_hour), 0), Some(Line::Band(band)), "{departures:?}");
        }
    }

    #[test]
    fn a_street_sums_its_routes() {
        let both = street(&[3.0, 4.0]);
        assert_eq!(buses(&both, 0), 7.0);
        assert_eq!(line(&both, 0), Some(Line::Band(Band::From5)));
    }

    #[test]
    fn no_bus_in_the_period_is_no_line() {
        assert_eq!(line(&street(&[6.0]), 1), None);
    }

    #[test]
    fn openstreetmap_routes_are_unknown() {
        let mut mapped = street(&[0.0]);
        mapped.routes[0].fetched = None;
        mapped.routes[0].buses_per_hour = None;
        mapped.openstreetmap = true;
        assert_eq!(line(&mapped, 0), Some(Line::Unknown));
    }

    #[test]
    fn a_street_with_only_stops_is_no_line() {
        for openstreetmap in [false, true] {
            assert_eq!(line(&MapStreet { routes: Vec::new(), openstreetmap }, 0), None, "openstreetmap: {openstreetmap}");
        }
    }
}
