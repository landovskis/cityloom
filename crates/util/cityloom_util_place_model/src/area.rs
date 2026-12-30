//! The area of the world a city is made from: where it is, and what to call it.

use cityloom_util_text_model::said::Said;

/// How far either way of its centre an area reaches, in metres.
pub const HALF_M: f64 = 400.0;

/// A box on the earth, in degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub south: f64,
    pub west: f64,
    pub north: f64,
    pub east: f64,
}

impl Bounds {
    /// The same box as a `cityloom_streetsmodel::Frame`.
    pub fn frame(&self) -> cityloom_streetsmodel::Frame {
        cityloom_streetsmodel::Frame { south: self.south, west: self.west, north: self.north, east: self.east }
    }

    /// The box `half_m` metres either way of a point.
    pub fn around(lat: f64, lon: f64, half_m: f64) -> Bounds {
        const M_PER_DEG_LAT: f64 = 111_320.0;
        let dlat = half_m / M_PER_DEG_LAT;
        let dlon = half_m / (M_PER_DEG_LAT * lat.to_radians().cos().max(0.01));
        Bounds { south: lat - dlat, west: lon - dlon, north: lat + dlat, east: lon + dlon }
    }
}

/// The catalogue id of the metropolitan area of Montréal.
pub const MONTREAL: &str = "montreal";

/// A metropolitan area a project can be made in: an entry of the catalogue. A project chooses one when it is made and
/// keeps it. The editor works on one place about 800 m across (`HALF_M`), not on a whole region at once, so a
/// metropolitan area is the box of degrees it covers and the place inside it that a new project's map opens on.
#[derive(Debug, PartialEq)]
pub struct Metro {
    /// Stable: the value of the create form's option.
    pub id: &'static str,
    /// The message that names it (`place/i18n`).
    name: &'static str,
    /// The province or territory it lies in (its postal abbreviation): which standards profile a new project in it
    /// starts on (`standards::shipped::for_province`).
    pub province: &'static str,
    /// What it covers, in degrees: an area whose centre lies in it belongs to it.
    south: f64,
    west: f64,
    north: f64,
    east: f64,
    /// The place a new project's map opens on: its name (data, as an area's name is) and centre.
    start: (&'static str, f64, f64),
    /// The folder of its network tiles, relative to the pages: `tiles` of its `cities/<id>.toml`, under `data/`.
    tiles: &'static str,
}

/// The metropolitan areas there are, the default first. Adding one is an entry here, the message naming it in both
/// languages, and its `cities/<id>.toml`, from which its tiles are made.
const METROS: &[Metro] = &[
    Metro {
        id: MONTREAL,
        name: "place-metro-montreal",
        province: "QC",
        // the island and its surroundings, from Saint-Jérôme to Saint-Jean-sur-Richelieu
        south: 45.2,
        west: -74.3,
        north: 45.8,
        east: -73.3,
        start: ("Plateau Mont-Royal, Montréal", 45.5261, -73.5978),
        tiles: "data/metro",
    },
    Metro {
        id: "toronto",
        name: "place-metro-toronto",
        province: "ON",
        // from Orangeville and Milton to Ajax and Lake Simcoe
        south: 43.36,
        west: -80.16,
        north: 44.35,
        east: -78.96,
        start: ("Kensington Market, Toronto", 43.6547, -79.4005),
        tiles: "data/metro-toronto",
    },
    Metro {
        id: "vancouver",
        name: "place-metro-vancouver",
        province: "BC",
        // from Bowen Island to Langley and Maple Ridge
        south: 49.0,
        west: -123.44,
        north: 49.59,
        east: -122.41,
        start: ("Mount Pleasant, Vancouver", 49.263, -123.1),
        tiles: "data/metro-vancouver",
    },
];

impl Metro {
    /// Its name, in the page's language.
    pub fn name(&self) -> Said {
        Said::new(self.name)
    }

    /// The place a new project's map opens on.
    pub fn start(&self) -> Area {
        let (name, lat, lon) = self.start;
        Area::new(name, lat, lon)
    }

    /// The folder of its network tiles, relative to the pages.
    pub fn tiles(&self) -> &'static str {
        self.tiles
    }

    /// Whether `area`'s centre lies in it.
    pub fn holds(&self, area: &Area) -> bool {
        (self.south..=self.north).contains(&area.lat) && (self.west..=self.east).contains(&area.lon)
    }
}

/// Every metropolitan area of the catalogue, the default first.
pub fn metros() -> &'static [Metro] {
    METROS
}

/// The metropolitan area a new project is offered first, and the one that stands in where none can be told.
pub fn default_metro() -> &'static Metro {
    &METROS[0]
}

/// The metropolitan area the catalogue lists as `id`.
pub fn metro(id: &str) -> Option<&'static Metro> {
    METROS.iter().find(|m| m.id == id)
}

/// The metropolitan area `area` lies in, if the catalogue has one.
pub fn metro_of(area: &Area) -> Option<&'static Metro> {
    METROS.iter().find(|m| m.holds(area))
}

/// The folder of the network tiles `area` is looked for in: those of the metropolitan area that holds it, else the
/// default one's, whose tiles reach past its box.
pub fn tiles_of(area: &Area) -> &'static str {
    metro_of(area).unwrap_or_else(default_metro).tiles()
}

/// The area a visit begins with where no project names one: the starting place of the default metropolitan area. It
/// is made like any other: from the metro tiles that hold it.
pub fn default_area() -> Area {
    default_metro().start()
}

/// Whether `area` lies in the metropolitan area of Montréal.
pub fn is_montreal(area: &Area) -> bool {
    metro(MONTREAL).is_some_and(|m| m.holds(area))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    /// The date of the OpenStreetMap data its streets are read from, `YYYY-MM-DD`, where the place has its own.
    pub data: Option<String>,
}

impl Area {
    pub fn new(name: &str, lat: f64, lon: f64) -> Area {
        // A position is kept to the metre or so: four places of a degree. The same place found twice is one area.
        let round = |d: f64| (d * 1e4).round() / 1e4;
        Area { name: name.trim().to_string(), lat: round(lat), lon: round(lon), data: None }
    }

    /// The same place with its streets read from the data of the date `data`; a text that is not such a date leaves none.
    pub fn dated(self, data: &str) -> Area {
        Area { data: is_date(data).then(|| data.to_string()), ..self }
    }

    /// Where it is, which names it better than its name does: `45.5261,-73.5978`.
    pub fn position(&self) -> String {
        format!("{:.4},{:.4}", self.lat, self.lon)
    }

    /// What the area is kept under: its position, and the date of its data where it has one, so that two dates of one
    /// place are kept apart. No `@`: `cityloom_util_ports_model::scoped` splits a key on it.
    pub fn key(&self) -> String {
        match &self.data {
            Some(data) => format!("{}/{data}", self.position()),
            None => self.position(),
        }
    }

    pub fn bounds(&self) -> Bounds {
        Bounds::around(self.lat, self.lon, HALF_M)
    }

    /// The query string of a page that opens this area: `area=52.5010,13.4235&name=Kreuzberg`, then `&data=2026-04-23`
    /// where the area has its own date.
    pub fn to_query(&self) -> String {
        let data = self.data.as_ref().map(|data| format!("&data={data}")).unwrap_or_default();
        format!("area={}&name={}{data}", self.position(), encode(&self.name))
    }

    /// The area a query string names, if it names one. A name is optional.
    pub fn from_query(query: &str) -> Option<Area> {
        let mut at = None;
        let mut name = String::new();
        let mut data = "";
        for pair in query.trim_start_matches('?').split('&') {
            match pair.split_once('=') {
                Some(("area", v)) => at = v.split_once(',').and_then(|(a, o)| Some((a.parse::<f64>().ok()?, o.parse::<f64>().ok()?))),
                Some(("name", v)) => name = decode(v),
                Some(("data", v)) => data = v,
                _ => {}
            }
        }
        let (lat, lon) = at.filter(|(a, o)| (-90.0..=90.0).contains(a) && (-180.0..=180.0).contains(o))?;
        Some(Area::new(&name, lat, lon).dated(data))
    }
}

/// Whether `text` is written as a date, `YYYY-MM-DD`, with a month from 01 to 12 and a day from 01 to 31.
pub fn is_date(text: &str) -> bool {
    let written = text.len() == 10 && text.bytes().enumerate().all(|(i, c)| if i == 4 || i == 7 { c == b'-' } else { c.is_ascii_digit() });
    written && ("01"..="12").contains(&&text[5..7]) && ("01"..="31").contains(&&text[8..])
}

/// Percent-encodes `text` for a URL query value.
fn encode(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// The text a percent-encoded query value stands for; anything not valid is passed through as it is.
fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        match (bytes[i], bytes.get(i + 1).copied().and_then(hex), bytes.get(i + 2).copied().and_then(hex)) {
            (b'%', Some(h), Some(l)) => {
                out.push((h * 16 + l) as u8);
                i += 3;
            }
            (b'+', ..) => {
                out.push(b' ');
                i += 1;
            }
            (b, ..) => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_area_is_kept_under_its_position_to_the_metre() {
        let a = Area::new(" Kreuzberg ", 52.501_04, 13.423_46);
        assert_eq!((a.name.as_str(), a.key().as_str()), ("Kreuzberg", "52.5010,13.4235"));
        assert_eq!(Area::new("again", 52.50099, 13.42351).key(), a.key());
    }

    #[test]
    fn an_area_goes_into_a_query_and_comes_back() {
        let a = Area::new("Rue de l'Église, Paris", 48.8566, 2.3522);
        let q = a.to_query();
        assert_eq!(q, "area=48.8566,2.3522&name=Rue%20de%20l%27%C3%89glise%2C%20Paris");
        assert_eq!(Area::from_query(&format!("?{q}")), Some(a));
    }

    #[test]
    fn a_dated_area_carries_its_date_in_its_query_and_its_key() {
        let a = Area::new("Rimouski", 48.4489, -68.524).dated("2026-04-23");
        assert_eq!(a.to_query(), "area=48.4489,-68.5240&name=Rimouski&data=2026-04-23");
        assert_eq!(Area::from_query(&a.to_query()), Some(a.clone()));
        assert_eq!(a.position(), "48.4489,-68.5240");
        assert_eq!(a.key(), "48.4489,-68.5240/2026-04-23");
    }

    #[test]
    fn a_text_that_is_not_a_date_leaves_an_area_without_one() {
        let area = Area::new("Rimouski", 48.4489, -68.524);
        for text in [
            "",
            "soon",
            "2026-4-23",
            "2026-04-23x",
            "26-04-2026",
            "2026/04/23",
            "2026-00-10",
            "2026-13-01",
            "2026-04-00",
            "2026-04-32",
            "2026-04-2é",
            // ten bytes, as a date is, with a letter of two where the day is
            "2026-04-é",
            "202é-04-23",
        ] {
            assert_eq!(area.clone().dated(text), area, "{text}");
        }
        assert_eq!(area.clone().dated("2026-12-31").data.as_deref(), Some("2026-12-31"));
        assert_eq!(Area::from_query("area=48.4489,-68.5240&data=soon").unwrap().data, None);
    }

    #[test]
    fn a_query_without_a_usable_position_names_no_area() {
        assert_eq!(Area::from_query(""), None);
        assert_eq!(Area::from_query("name=Nowhere"), None);
        assert_eq!(Area::from_query("area=abc,def"), None);
        assert_eq!(Area::from_query("area=95,0"), None);
        assert_eq!(Area::from_query("area=1,2").unwrap().name, "");
    }

    #[test]
    fn the_default_area_is_the_plateau() {
        assert_eq!(default_area().key(), "45.5261,-73.5978");
        assert_eq!(default_area(), Area::from_query(&default_area().to_query()).unwrap());
    }

    #[test]
    fn the_catalogue_holds_three_metropolitan_areas_montreal_the_default() {
        assert_eq!(metros().iter().map(|m| m.id).collect::<Vec<_>>(), [MONTREAL, "toronto", "vancouver"]);
        let montreal = metro(MONTREAL).expect("Montréal is in the catalogue");
        assert_eq!(default_metro(), montreal);
        assert_eq!(metro("atlantis"), None);
        assert_eq!(metro(""), None);
    }

    #[test]
    fn a_metropolitan_area_opens_on_its_starting_place_which_is_the_default_area() {
        let montreal = metro(MONTREAL).unwrap();
        assert_eq!(montreal.start(), default_area());
        assert_eq!(montreal.start().key(), "45.5261,-73.5978", "the Plateau, as before: kept roads and edits stand");
        assert_eq!(metro_of(&montreal.start()), Some(montreal), "a metropolitan area holds its own starting place");
    }

    #[test]
    fn each_metropolitan_area_is_named_in_both_languages() {
        use cityloom_util_text_model::i18n::Locale;
        use cityloom_util_text_model::said::say_now;
        use cityloom_util_text_model::units::Units;
        for locale in [Locale::En, Locale::FrCa] {
            let names: Vec<_> = metros().iter().map(|m| say_now(&cityloom_util_text_model::word_testing::i18n_for(locale), Units::Metres, &m.name())).collect();
            assert_eq!(names, ["Montréal", "Toronto", "Vancouver"], "{locale:?}");
        }
    }

    #[test]
    fn each_metropolitan_area_alone_holds_its_starting_place() {
        for m in metros() {
            assert_eq!(metros().iter().filter(|other| other.holds(&m.start())).collect::<Vec<_>>(), [m]);
        }
        for (i, a) in metros().iter().enumerate() {
            for b in &metros()[i + 1..] {
                assert!(a.east < b.west || b.east < a.west || a.north < b.south || b.north < a.south, "{} and {} overlap", a.id, b.id);
            }
        }
    }

    #[test]
    fn each_metropolitan_area_reads_the_tiles_its_city_file_makes() {
        for m in metros() {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../cities").join(m.id).with_extension("toml");
            let config = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            let value = |key: &str| config.lines().find_map(|line| line.strip_prefix(key)?.trim_start().strip_prefix('=')).map(str::trim);
            let folder = value("tiles").map_or("metro", |quoted| quoted.trim_matches('"'));
            assert_eq!(m.tiles(), format!("data/{folder}"), "{}", m.id);

            // The area round any place of its box is inside the grid. Montréal's box, made before this was checked, ends
            // on its grid's south edge.
            let reach = if m.id == MONTREAL { 0.0 } else { HALF_M };
            let number = |key: &str| value(key).unwrap_or_else(|| panic!("{} has no {key}", m.id)).parse::<f64>().unwrap();
            let (west, south) = (number("west"), number("south"));
            let (east, north) = (west + number("tile_width") * number("columns"), south + number("tile_height") * number("rows"));
            let (low, high) = (Bounds::around(m.south, m.west, reach), Bounds::around(m.north, m.east, reach));
            assert!(west <= low.west && south <= low.south && high.east <= east && high.north <= north, "{}: {low:?} {high:?}", m.id);
        }
    }

    #[test]
    fn a_place_is_looked_for_in_the_tiles_of_the_city_that_holds_it() {
        assert_eq!(tiles_of(&Area::new("Oakville", 43.4474, -79.6667)), "data/metro-toronto");
        assert_eq!(tiles_of(&Area::new("Ladner", 49.0901, -123.0820)), "data/metro-vancouver");
    }

    #[test]
    fn an_area_belongs_to_the_metropolitan_area_that_holds_its_centre() {
        let montreal = metro(MONTREAL);
        for (name, lat, lon) in
            [("Mile End", 45.5246, -73.6011), ("Laval", 45.5699, -73.7500), ("Longueuil", 45.5312, -73.5181), ("Saint-Jérôme", 45.7800, -74.0030)]
        {
            let area = Area::new(name, lat, lon);
            assert_eq!(metro_of(&area), montreal, "{name}");
            assert!(is_montreal(&area), "{name}");
        }
        for (name, lat, lon) in [("Berlin", 52.5, 13.4), ("Québec", 46.8139, -71.2080), ("Sherbrooke", 45.4042, -71.8929)] {
            let area = Area::new(name, lat, lon);
            assert_eq!(metro_of(&area), None, "{name}");
            assert!(!is_montreal(&area), "{name}");
        }
    }

    #[test]
    fn a_place_no_city_holds_is_looked_for_in_the_default_citys_tiles() {
        assert_eq!(tiles_of(&default_area()), "data/metro");
        // in Montréal's tiles and west of its box
        assert_eq!(tiles_of(&Area::new("Rigaud", 45.5, -74.35)), "data/metro");
        assert_eq!(tiles_of(&Area::new("Berlin", 52.5, 13.4)), "data/metro");
    }

    #[test]
    fn the_bounds_reach_a_fixed_distance_either_way() {
        let b = Area::new("x", 0.0, 0.0).bounds();
        assert!(((b.north - b.south) * 111_320.0 - 2.0 * HALF_M).abs() < 1.0);
    }

    #[test]
    fn a_box_around_a_point_is_as_wide_as_it_is_high_in_metres() {
        let b = Bounds::around(51.5, -0.12, 500.0);
        let high = (b.north - b.south) * 111_320.0;
        let wide = (b.east - b.west) * 111_320.0 * 51.5_f64.to_radians().cos();
        assert!((high - 1000.0).abs() < 1.0 && (wide - 1000.0).abs() < 1.0, "{high} x {wide}");
        assert!(b.south < 51.5 && 51.5 < b.north && b.west < -0.12 && -0.12 < b.east);
    }

    #[test]
    fn encoded_text_is_decoded_and_what_is_not_valid_is_left() {
        assert_eq!(decode("Rue%20de%20l%27%C3%89glise%2C+Paris"), "Rue de l'Église, Paris");
        assert_eq!(decode("100%"), "100%");
        assert_eq!(decode("%zz"), "%zz");
    }

    #[test]
    fn text_is_encoded_for_a_query() {
        assert_eq!(encode("Rue de l'Église, Paris"), "Rue%20de%20l%27%C3%89glise%2C%20Paris");
        assert_eq!(encode("a-b_c.d~e9"), "a-b_c.d~e9");
    }
}
