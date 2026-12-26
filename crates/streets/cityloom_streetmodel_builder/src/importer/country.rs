//! Which side of the road traffic drives on, by the country a place is in.

use country_boundaries::{BOUNDARIES_ODBL_60X30, CountryBoundaries, LatLon};

/// The countries and territories where traffic drives on the left, by their ISO 3166 codes.
const LEFT: [&str; 79] = [
    "AC", "AG", "AI", "AU", "BB", "BD", "BM", "BN", "BS", "BT", "BW", "CC", "CK", "CX", "CY", "DM", "FJ", "FK", "GB", "GD", "GG", "GS", "GY", "HK", "HM", "ID",
    "IE", "IM", "IN", "JE", "JM", "JP", "KE", "KI", "KN", "KY", "LC", "LK", "LS", "MO", "MS", "MT", "MU", "MV", "MW", "MY", "MZ", "NA", "NF", "NP", "NR", "NU",
    "NZ", "PG", "PK", "PN", "SB", "SC", "SG", "SH", "SR", "SZ", "TA", "TC", "TH", "TK", "TL", "TO", "TT", "TV", "TZ", "UG", "VC", "VG", "VI", "WS", "ZA", "ZM",
    "ZW",
];

/// Whether traffic drives on the left at a place. It drives on the right where there is no country.
pub fn drives_on_left(lat: f64, lon: f64) -> bool {
    let countries = CountryBoundaries::from_reader(BOUNDARIES_ODBL_60X30).expect("the boundaries the library ships can be read");
    let Ok(at) = LatLon::new(lat, lon) else { return false };
    // the smallest comes first: a part of a country (`CA-QC`), which says nothing here, a territory, its country
    countries.ids(at).into_iter().find(|code| !code.contains('-')).is_some_and(|code| LEFT.contains(&code))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn traffic_drives_on_the_side_of_the_country() {
        for (place, lat, lon) in
            [("London", 51.5, -0.12), ("Belfast", 54.6, -5.93), ("Dublin", 53.35, -6.26), ("Tokyo", 35.68, 139.7), ("Mumbai", 19.08, 72.88)]
        {
            assert!(drives_on_left(lat, lon), "{place}");
        }
        for (place, lat, lon) in
            [("Montréal", 45.5, -73.6), ("Vancouver", 49.26, -123.1), ("Berlin", 52.5, 13.4), ("Paris", 48.86, 2.35), ("Bangui", 4.37, 18.56)]
        {
            assert!(!drives_on_left(lat, lon), "{place}");
        }
    }

    #[test]
    fn a_territory_has_its_own_side() {
        assert!(drives_on_left(22.32, 114.17), "Hong Kong, in China");
        assert!(drives_on_left(18.34, -64.93), "Saint Thomas, of the United States");
        assert!(!drives_on_left(36.14, -5.35), "Gibraltar, of the United Kingdom");
        assert!(!drives_on_left(0.0, -30.0), "the Atlantic");
    }
}
