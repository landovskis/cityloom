//! The places a project can be made in, found by typing part of a name: the pre-built cities and the list of the
//! metropolitan areas' places the server gives. Pure, so it is tested without a network.

use serde::Deserialize;

use cityloom_util_place_model::area::{Area, is_date, metro, metros};
use cityloom_util_text_model::said::{Arg, Said};
use cityloom_util_text_model::search::fold;

/// Where the server gives the list of places, relative to the pages.
pub const PLACES_URL: &str = "data/places.json";

/// How many places a search shows at most.
pub const SHOWN: usize = 8;

/// One place a search gives.
#[derive(Clone, PartialEq, Debug)]
pub struct Found {
    pub id: String,
    pub name: Said,
    pub kind: Option<Said>,
    pub near: Option<String>,
    pub area: Area,
    pub province: &'static str,
}

/// The provinces and territories, by their postal abbreviations.
const PROVINCES: [&str; 13] = ["AB", "BC", "MB", "NB", "NL", "NS", "NT", "NU", "ON", "PE", "QC", "SK", "YT"];

/// The list as the server gives it; what else it holds is passed over.
#[derive(Deserialize)]
struct List {
    /// The date of the OpenStreetMap data its places' streets are read from, `YYYY-MM-DD`.
    data: String,
    places: Vec<Listed>,
}

#[derive(Deserialize)]
struct Listed {
    name: String,
    /// Its other names: the French and the English one first.
    #[serde(default)]
    names: Vec<String>,
    kind: String,
    lat: f64,
    lon: f64,
    near: Option<String>,
    /// The pre-built city that holds it: its streets are in that city's tiles.
    city: Option<String>,
    /// The province it lies in.
    province: String,
}

/// A place as a search looks at it.
struct Entry {
    /// The name it is shown by and what it is near, as `key` writes them.
    name: String,
    near: String,
    /// Its other names, the same way: it is found by any of them.
    others: Vec<String>,
    /// Which comes first of the places a text matches as well: a pre-built city, a city, a town, the rest.
    class: u8,
    found: Found,
}

pub struct Gazetteer {
    /// The pre-built cities in the catalogue's order, then the list's places. A place's id is where it is here.
    entries: Vec<Entry>,
}

impl Gazetteer {
    /// The pre-built cities only, for when there is no list.
    pub fn cities() -> Gazetteer {
        let entries = metros().iter().enumerate().map(|(at, metro)| Entry {
            // A catalogue id is the city's name, folded, in both languages.
            name: key(metro.id),
            near: String::new(),
            others: Vec::new(),
            class: 0,
            found: Found { id: at.to_string(), name: metro.name(), kind: None, near: None, area: metro.start(), province: metro.province },
        });
        Gazetteer { entries: entries.collect() }
    }

    /// The pre-built cities and the places of the list `json`.
    pub fn parse(json: &[u8]) -> Result<Gazetteer, String> {
        let list: List = serde_json::from_slice(json).map_err(|e| e.to_string())?;
        // With no date a place's streets would be looked for in the pre-built tiles, which do not hold them.
        if !is_date(&list.data) {
            // The error is what stands where the date should.
            return Err(format!("{:?}", list.data));
        }
        let mut gazetteer = Gazetteer::cities();
        for place in list.places {
            // The list's own entry of a pre-built city (its centre) would be a second one of its name.
            if place.city.as_deref().and_then(metro).is_some_and(|city| key(city.id) == key(&place.name)) {
                continue;
            }
            let province = PROVINCES.iter().find(|p| **p == place.province).ok_or_else(|| format!("{:?}", place.province))?;
            let shown = shown_name(&place.name, &place.names);
            let name = key(&shown);
            let others = std::iter::once(&place.name).chain(&place.names).map(|other| key(other)).collect();
            let area = Area::new(&shown, place.lat, place.lon);
            let area = if place.city.is_some() { area } else { area.dated(&list.data) };
            let (kind, class) = match place.kind.as_str() {
                "city" => (Some("place-kind-city"), 1),
                "town" => (Some("place-kind-town"), 2),
                "village" => (Some("place-kind-village"), 3),
                "hamlet" => (Some("place-kind-hamlet"), 3),
                "neighbourhood" => (Some("place-kind-neighbourhood"), 3),
                "suburb" => (Some("place-kind-suburb"), 3),
                "quarter" => (Some("place-kind-quarter"), 3),
                "municipality" => (Some("place-kind-municipality"), 3),
                _ => (None, 3),
            };
            gazetteer.entries.push(Entry {
                name,
                near: place.near.as_deref().map(key).unwrap_or_default(),
                others,
                class,
                found: Found {
                    id: gazetteer.entries.len().to_string(),
                    name: Said::new("place-name").with("name", Arg::Text(shown)),
                    kind: kind.map(Said::new),
                    near: place.near,
                    area,
                    province,
                },
            });
        }
        Ok(gazetteer)
    }

    /// The places of which `text` is, starts or starts a word of a name (the best of each place's names), the best
    /// first, at most `SHOWN`; and how many there are. With no text, the pre-built cities.
    pub fn search(&self, text: &str) -> (Vec<Found>, usize) {
        let text = key(text);
        if text.is_empty() {
            let cities = &self.entries[..metros().len()];
            return (cities.iter().map(|e| e.found.clone()).collect(), cities.len());
        }
        let word = format!(" {text}");
        let rank = |name: &str| {
            if name == text {
                Some(0)
            } else if name.starts_with(&text) {
                Some(1)
            } else {
                name.contains(&word).then_some(2)
            }
        };
        let best = |e: &Entry| std::iter::once(&e.name).chain(&e.others).filter_map(|name| rank(name)).min();
        let mut matches: Vec<(u8, &Entry)> = self.entries.iter().filter_map(|e| Some((best(e)?, e))).collect();
        matches.sort_by_key(|&(rank, e)| (rank, e.class, &e.name, &e.near));
        (matches.iter().take(SHOWN).map(|(_, e)| e.found.clone()).collect(), matches.len())
    }

    /// The place a search gave the id `id`.
    pub fn by_id(&self, id: &str) -> Option<Found> {
        Some(self.entries.get(id.parse::<usize>().ok()?)?.found.clone())
    }
}

/// The name a place of the list is shown by: its own; where that has no Latin letter, the first of its other names
/// that has one before it, `Kuujjuaq (ᑰᑦᔪᐊᖅ)`.
fn shown_name(name: &str, others: &[String]) -> String {
    let latin = |name: &str| name.chars().any(|c| c.is_alphabetic() && matches!(c, '\0'..='\u{24F}' | '\u{1E00}'..='\u{1EFF}'));
    match others.iter().find(|other| latin(other)) {
        Some(other) if !latin(name) => format!("{other} ({name})"),
        _ => name.to_string(),
    }
}

/// A name, or what is typed, as the two are compared: folded, `œ` as `oe`, its words one space apart, `st` and `ste`
/// written out. Apostrophes, hyphens, dashes, slashes, parentheses and periods are between words as spaces are, but the
/// apostrophe of an English possessive is left out: `John's` is `johns`, as people type it.
fn key(text: &str) -> String {
    let folded = fold(text).replace('œ', "oe");
    let mut words = String::with_capacity(folded.len());
    let mut chars = folded.chars().peekable();
    while let Some(c) = chars.next() {
        let possessive = c == '\'' && chars.peek() == Some(&'s') && !chars.clone().nth(1).is_some_and(char::is_alphanumeric);
        if !possessive {
            words.push(c);
        }
    }
    words
        .split(|c: char| c.is_whitespace() || matches!(c, '\'' | '-' | '–' | '/' | '(' | ')' | '.'))
        .filter(|word| !word.is_empty())
        .map(|word| match word {
            "st" => "saint",
            "ste" => "sainte",
            word => word,
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use cityloom_util_text_model::i18n::Locale;

    const LIST: &str = r#"{"data":"2026-04-23","places":[
        {"name":"Montréal","kind":"city","lat":45.5032,"lon":-73.5698,"city":"montreal","province":"QC"},
        {"name":"Montréal-Ouest","kind":"town","lat":45.4534,"lon":-73.6470,"near":"Côte-Saint-Luc","city":"montreal","province":"QC"},
        {"name":"Rimouski-Est","kind":"neighbourhood","lat":48.4700,"lon":-68.4900,"near":"Rimouski","province":"QC"},
        {"name":"Rimouski","kind":"city","lat":48.4502,"lon":-68.5300,"province":"QC"},
        {"name":"Trois-Rivières","kind":"city","lat":46.3432,"lon":-72.5433,"province":"QC"},
        {"name":"L’Ancienne-Lorette","kind":"town","lat":46.7936,"lon":-71.3551,"near":"Québec","province":"QC"},
        {"name":"Saint-Georges","kind":"quarter","lat":49.2404,"lon":-68.1497,"near":"Baie-Comeau","province":"QC"},
        {"name":"Saint-Georges","kind":"suburb","lat":46.6237,"lon":-72.6577,"near":"Shawinigan","province":"QC"},
        {"name":"Saint-Georges","kind":"city","lat":46.1230,"lon":-70.6720,"province":"QC"},
        {"name":"Saint-Georges","kind":"neighbourhood","lat":48.5672,"lon":-71.6713,"near":"Alma","province":"QC"},
        {"name":"Sainte-Adèle","kind":"town","lat":45.9501,"lon":-74.1300,"province":"QC"},
        {"name":"Knowlton","kind":"neighbourhood","lat":45.2165,"lon":-72.5103,"near":"Lac-Brome","province":"QC"},
        {"name":"Knowlton","kind":"village","lat":45.2192,"lon":-72.5085,"near":"Lac-Brome","province":"QC"},
        {"name":"Twin","kind":"hamlet","lat":46.0,"lon":-72.0,"province":"QC"},
        {"name":"Twin","kind":"islet","lat":46.0,"lon":-72.0,"population":3,"province":"QC"},
        {"name":"Sacré-Cœur","kind":"municipality","lat":48.2300,"lon":-69.8000,"province":"QC"},
        {"name":"Chauveau (Sainte-Foy)","kind":"neighbourhood","lat":46.7700,"lon":-71.3000,"province":"QC"},
        {"name":"Université du Québec à Chicoutimi (UQAC)","kind":"neighbourhood","lat":48.4200,"lon":-71.0500,"province":"QC"},
        {"name":"Saint-Ange/Saint-Denis","kind":"neighbourhood","lat":46.7500,"lon":-71.3600,"province":"QC"},
        {"name":"Le Gendre–Chaudière","kind":"neighbourhood","lat":46.7400,"lon":-71.3700,"province":"QC"},
        {"name":"St-Cyr","kind":"hamlet","lat":45.7000,"lon":-72.3000,"province":"QC"},
        {"name":"ᐃᓄᒃᔪᐊᒃ Inukjuak","kind":"village","lat":58.4540,"lon":-78.1030,"province":"QC"}
    ]}"#;

    fn list() -> Gazetteer {
        Gazetteer::parse(LIST.as_bytes()).expect("the list is read")
    }

    fn words(said: &Said, locale: Locale) -> String {
        crate::place::say_now(&cityloom_util_text_model::word_testing::i18n_for(locale), said)
    }

    fn names(found: &[Found]) -> Vec<String> {
        found.iter().map(|f| words(&f.name, Locale::En)).collect()
    }

    fn first(text: &str) -> String {
        names(&list().search(text).0).first().cloned().unwrap_or_default()
    }

    #[test]
    fn blank_text_gives_the_three_cities_each_on_its_own_starting_place() {
        for text in ["", "   ", "-"] {
            let (found, matched) = list().search(text);
            assert_eq!((names(&found), matched), (vec!["Montréal".to_string(), "Toronto".into(), "Vancouver".into()], 3), "{text:?}");
        }
        let cities = Gazetteer::cities().search("").0;
        for (found, metro) in cities.iter().zip(cityloom_util_place_model::area::metros()) {
            assert_eq!((&found.area, found.province, &found.kind, &found.near), (&metro.start(), metro.province, &None, &None));
        }
        assert_eq!(cities.len(), 3);
        assert_eq!(Gazetteer::cities().search("rimouski"), (Vec::new(), 0));
    }

    #[test]
    fn each_city_is_found_by_its_name_in_both_languages() {
        let cities = Gazetteer::cities();
        for metro in cityloom_util_place_model::area::metros() {
            for locale in [Locale::En, Locale::FrCa] {
                let name = words(&metro.name(), locale);
                assert_eq!(cities.search(&name).0[0].area, metro.start(), "{name}");
            }
        }
    }

    #[test]
    fn case_accents_hyphens_and_saints_do_not_matter() {
        for (text, name) in [
            ("rimou", "Rimouski"),
            ("RIMOUSKI", "Rimouski"),
            ("Rimouski", "Rimouski"),
            ("trois rivieres", "Trois-Rivières"),
            ("l'ancienne", "L’Ancienne-Lorette"),
            ("L’Ancienne", "L’Ancienne-Lorette"),
            ("l ancienne", "L’Ancienne-Lorette"),
            ("ancienne", "L’Ancienne-Lorette"),
            ("st-georges", "Saint-Georges"),
            ("st. georges", "Saint-Georges"),
            ("Ste.Adèle", "Sainte-Adèle"),
            ("ste-adele", "Sainte-Adèle"),
            ("sacre coeur", "Sacré-Cœur"),
            ("cœur", "Sacré-Cœur"),
            ("saint-cyr", "St-Cyr"),
            ("st cyr", "St-Cyr"),
            ("ᐃᓄᒃᔪᐊᒃ", "ᐃᓄᒃᔪᐊᒃ Inukjuak"),
            ("inukjuak", "ᐃᓄᒃᔪᐊᒃ Inukjuak"),
        ] {
            assert_eq!(first(text), name, "{text}");
        }
    }

    #[test]
    fn a_word_after_a_slash_a_parenthesis_or_a_dash_is_the_start_of_a_word() {
        for (text, name) in [
            ("sainte-foy", "Chauveau (Sainte-Foy)"),
            ("ste-foy", "Chauveau (Sainte-Foy)"),
            ("uqac", "Université du Québec à Chicoutimi (UQAC)"),
            ("saint-denis", "Saint-Ange/Saint-Denis"),
            ("chaudiere", "Le Gendre–Chaudière"),
        ] {
            assert_eq!(first(text), name, "{text}");
        }
        assert_eq!(list().search("oy").1, 0, "the middle of a word is not looked at");
    }

    #[test]
    fn the_whole_name_comes_before_its_start_and_a_city_before_a_town_and_the_rest() {
        let (found, matched) = list().search("montreal");
        assert_eq!((names(&found), matched), (vec!["Montréal".to_string(), "Montréal-Ouest".into()], 2));
        assert_eq!(found[0].area, cityloom_util_place_model::area::default_area(), "the pre-built city");

        // A start of the name before a start of a word, whatever the kinds; a town before the rest.
        assert_eq!(names(&list().search("sainte").0), ["Sainte-Adèle", "Chauveau (Sainte-Foy)"]);
        assert_eq!(names(&list().search("rimouski").0), ["Rimouski", "Rimouski-Est"]);
        let (saints, _) = list().search("saint");
        assert_eq!(names(&saints)[..2], ["Saint-Georges", "Sainte-Adèle"], "a city, then a town");
    }

    #[test]
    fn how_the_name_matches_counts_before_the_kind_and_the_name_before_the_place_in_the_list() {
        let places = [("Grand Lac", "city"), ("Lac Vert", "hamlet"), ("Lac Bleu", "hamlet"), ("Lachute", "city"), ("Lac", "hamlet")]
            .map(|(name, kind)| format!(r#"{{"name":"{name}","kind":"{kind}","lat":46.0,"lon":-72.0,"province":"QC"}}"#));
        let json = format!(r#"{{"data":"2026-04-23","places":[{}]}}"#, places.join(","));
        let found = Gazetteer::parse(json.as_bytes()).unwrap().search("lac").0;
        assert_eq!(names(&found), ["Lac", "Lachute", "Lac Bleu", "Lac Vert", "Grand Lac"]);
    }

    #[test]
    fn a_place_is_found_by_any_of_its_names_ranked_by_the_best() {
        let places = [
            r#"{"name":"Québec","kind":"city","lat":46.8,"lon":-71.2,"names":["Quebec","Ville de Québec","Quebec City"],"province":"QC"}"#,
            r#"{"name":"Quebec Ouest","kind":"hamlet","lat":46.0,"lon":-72.0,"province":"QC"}"#,
            r#"{"name":"Ancien Fort","kind":"hamlet","lat":46.1,"lon":-72.0,"names":["Vieux-Quebec"],"province":"QC"}"#,
        ];
        let json = format!(r#"{{"data":"2026-04-23","places":[{}]}}"#, places.join(","));
        let gazetteer = Gazetteer::parse(json.as_bytes()).unwrap();
        for text in ["Quebec City", "ville de quebec"] {
            let (found, matched) = gazetteer.search(text);
            assert_eq!((names(&found), matched), (vec!["Québec".to_string()], 1), "{text}");
        }
        // The whole of one name, then a name's start, then the start of a word of one; each place once.
        let (found, matched) = gazetteer.search("quebec");
        assert_eq!((names(&found), matched), (vec!["Québec".to_string(), "Quebec Ouest".into(), "Ancien Fort".into()], 3));
    }

    #[test]
    fn a_name_with_no_latin_letter_is_shown_after_the_first_of_the_others_that_has_one() {
        // The list gives the French name first, then the English one, then the rest.
        let places = [
            r#"{"name":"ᑰᑦᔪᐊᖅ","kind":"village","lat":58.1,"lon":-68.4,"names":["ᑰᔾᔪᐊᖅ","Kuujjuaq","Fort Chimo"],"province":"QC"}"#,
            r#"{"name":"ᓇᖏᐊᕐᓇᑐᓕᒃ","kind":"hamlet","lat":59.0,"lon":-70.0,"province":"QC"}"#,
            r#"{"name":"ᐃᓄᒃᔪᐊᒃ Inukjuak","kind":"village","lat":58.45,"lon":-78.1,"names":["Port Harrison"],"province":"QC"}"#,
        ];
        let json = format!(r#"{{"data":"2026-04-23","places":[{}]}}"#, places.join(","));
        let gazetteer = Gazetteer::parse(json.as_bytes()).unwrap();
        for text in ["kuujjuaq", "ᑰᑦᔪᐊᖅ", "fort chimo"] {
            let found = gazetteer.search(text).0;
            assert_eq!(names(&found), ["Kuujjuaq (ᑰᑦᔪᐊᖅ)"], "{text}");
            assert_eq!(found[0].area, Area::new("Kuujjuaq (ᑰᑦᔪᐊᖅ)", 58.1, -68.4).dated("2026-04-23"), "the area's name too");
            // What stands in the field once it is chosen finds it again.
            assert_eq!(gazetteer.search(&words(&found[0].name, Locale::En)).0, found, "{text}");
        }
        assert_eq!(names(&gazetteer.search("ᓇᖏ").0), ["ᓇᖏᐊᕐᓇᑐᓕᒃ"], "no other name");
        assert_eq!(names(&gazetteer.search("port harrison").0), ["ᐃᓄᒃᔪᐊᒃ Inukjuak"], "a name with a Latin letter is shown alone");
    }

    #[test]
    fn an_empty_list_leaves_the_three_cities() {
        let gazetteer = Gazetteer::parse(br#"{"data":"2026-04-23","places":[]}"#).unwrap();
        assert_eq!(gazetteer.search(""), Gazetteer::cities().search(""));
        assert_eq!(gazetteer.search("a"), Gazetteer::cities().search("a"));
    }

    #[test]
    fn a_possessive_s_is_part_of_its_word() {
        let json = r#"{"data":"2026-04-23","places":[{"name":"St. John's","kind":"city","lat":47.5615,"lon":-52.7126,"province":"NL"}]}"#;
        let gazetteer = Gazetteer::parse(json.as_bytes()).unwrap();
        for typed in ["st john", "st johns", "st. john's", "St John’s", "saint john's", "johns"] {
            assert_eq!(gazetteer.search(typed).1, 1, "{typed}");
        }
    }

    #[test]
    fn the_lists_entry_of_a_pre_built_city_is_left_out_and_another_place_of_that_name_stays() {
        let places = [("MONTREAL", Some("montreal")), ("Montréal", None), ("Montréal", Some("toronto")), ("Toronto", Some("toronto"))].map(|(name, city)| {
            let city = city.map(|city| format!(r#","city":"{city}""#)).unwrap_or_default();
            format!(r#"{{"name":"{name}","kind":"hamlet","lat":46.0,"lon":-72.0,"province":"QC"{city}}}"#)
        });
        let json = format!(r#"{{"data":"2026-04-23","places":[{}]}}"#, places.join(","));
        let gazetteer = Gazetteer::parse(json.as_bytes()).unwrap();
        let (found, matched) = gazetteer.search("montreal");
        assert_eq!((names(&found), matched), (vec!["Montréal".to_string(); 3], 3));
        assert_eq!(found.iter().map(|f| f.area.data.as_deref()).collect::<Vec<_>>(), [None, Some("2026-04-23"), None]);
        assert_eq!(gazetteer.search("toronto").1, 1);
        for found in found {
            assert_eq!(gazetteer.by_id(&found.id).as_ref(), Some(&found));
        }
    }

    #[test]
    fn the_list_the_server_is_tested_with_is_read() {
        // The server's own test list: if the shape of the list changes on one side, this fails.
        let gazetteer = Gazetteer::parse(include_bytes!("../../../../server/cityloom_api/tests/data/places/places.json")).expect("the list is read");
        let (found, matched) = gazetteer.search("plateau mont royal");
        assert_eq!((names(&found), matched), (vec!["Le Plateau-Mont-Royal".to_string()], 1));
        assert_eq!(found[0].area, Area::new("Le Plateau-Mont-Royal", 45.5258, -73.5982).dated("2026-04-23"));
        assert!(found[0].kind.is_some());
        // What a place may also have: another name, what it is near and the pre-built city that holds it.
        let (found, matched) = gazetteer.search("ville de westmount");
        assert_eq!((names(&found), matched), (vec!["Westmount".to_string()], 1));
        assert_eq!(found[0].near.as_deref(), Some("Montréal"));
        assert_eq!(found[0].area, Area::new("Westmount", 45.484, -73.5995), "its city's tiles hold it: no date");
    }

    #[test]
    fn places_of_one_name_are_told_apart_by_what_they_are_near() {
        let (found, matched) = list().search("Saint-Georges");
        let near: Vec<_> = found.iter().map(|f| f.near.as_deref()).collect();
        assert_eq!((near, matched), (vec![None, Some("Alma"), Some("Baie-Comeau"), Some("Shawinigan")], 4));
        assert_eq!(words(found[0].kind.as_ref().unwrap(), Locale::En), "City");
    }

    #[test]
    fn places_of_one_name_near_one_place_are_told_apart_by_their_kind() {
        let found = list().search("knowlton").0;
        assert_eq!(found.iter().map(|f| f.near.as_deref()).collect::<Vec<_>>(), [Some("Lac-Brome"), Some("Lac-Brome")]);
        assert_ne!(found[0].kind, found[1].kind);
    }

    #[test]
    fn each_place_has_its_own_id_and_is_had_again_by_it() {
        let gazetteer = list();
        let twins = gazetteer.search("twin").0;
        assert_eq!(twins[0].area, twins[1].area);
        assert_ne!(twins[0].id, twins[1].id);
        // What any search finds is had by its id, which no other place has.
        let mut by_id = std::collections::HashMap::new();
        for text in ["", "twin", "montreal", "saint", "knowlton"] {
            for found in gazetteer.search(text).0 {
                assert_eq!(gazetteer.by_id(&found.id).as_ref(), Some(&found), "{text}");
                assert_eq!(by_id.entry(found.id.clone()).or_insert_with(|| found.clone()), &found, "{text}");
            }
        }
        assert_eq!(gazetteer.by_id("nothing"), None);
        assert_eq!(gazetteer.by_id("9999"), None);
    }

    #[test]
    fn a_place_of_a_prepared_city_has_no_date_and_another_has_the_lists() {
        let gazetteer = list();
        let prepared = gazetteer.search("montreal-ouest").0.remove(0);
        assert_eq!((prepared.area.data.as_deref(), prepared.province), (None, "QC"));
        let served = gazetteer.search("rimouski").0.remove(0);
        assert_eq!((served.area.data.as_deref(), served.province), (Some("2026-04-23"), "QC"));
        assert_eq!(served.area, Area::new("Rimouski", 48.4502, -68.53).dated("2026-04-23"));
    }

    #[test]
    fn a_place_has_the_lists_province() {
        let json = br#"{"data":"2026-04-23","places":[
            {"name":"Vanier","kind":"neighbourhood","lat":45.4386,"lon":-75.6630,"near":"Ottawa","province":"ON"},
            {"name":"Hull","kind":"neighbourhood","lat":45.4287,"lon":-75.7130,"near":"Gatineau","province":"QC"}]}"#;
        let gazetteer = Gazetteer::parse(json).unwrap();
        let province = |text: &str| gazetteer.search(text).0.remove(0).province;
        assert_eq!((province("vanier"), province("hull"), province("toronto"), province("montreal")), ("ON", "QC", "ON", "QC"));
    }

    #[test]
    fn a_list_without_a_province_of_canada_is_refused() {
        for province in [r#","province":"ZZ""#, ""] {
            let json = format!(r#"{{"data":"2026-04-23","places":[{{"name":"Truro","kind":"town","lat":45.36,"lon":-63.28{province}}}]}}"#);
            let error = Gazetteer::parse(json.as_bytes()).err().unwrap();
            assert!(error.contains("province") || error.contains("ZZ"), "{error}");
        }
    }

    #[test]
    fn at_most_eight_places_are_shown_and_all_that_match_are_counted() {
        let places: Vec<String> = (0..12).map(|i| format!(r#"{{"name":"Lac {i:02}","kind":"hamlet","lat":46.0,"lon":-72.0,"province":"QC"}}"#)).collect();
        let json = format!(r#"{{"data":"2026-04-23","places":[{}]}}"#, places.join(","));
        let (found, matched) = Gazetteer::parse(json.as_bytes()).unwrap().search("lac");
        assert_eq!((found.len(), matched), (SHOWN, 12));
        assert_eq!(names(&found)[0], "Lac 00");
    }

    #[test]
    fn an_unknown_kind_has_no_word_and_an_extra_field_is_passed_over() {
        let twins = list().search("twin").0;
        assert_eq!(twins.iter().filter(|f| f.kind.is_none()).count(), 1);
    }

    #[test]
    fn each_kind_of_place_is_named_in_both_languages() {
        let kinds = ["city", "town", "village", "hamlet", "neighbourhood", "suburb", "quarter", "municipality"];
        let places: Vec<String> = kinds.iter().map(|kind| format!(r#"{{"name":"x {kind}","kind":"{kind}","lat":46.0,"lon":-72.0,"province":"QC"}}"#)).collect();
        let json = format!(r#"{{"data":"2026-04-23","places":[{}]}}"#, places.join(","));
        let gazetteer = Gazetteer::parse(json.as_bytes()).unwrap();
        for kind in kinds {
            let said = gazetteer.search(&format!("x {kind}")).0.remove(0).kind.unwrap_or_else(|| panic!("{kind} has no word"));
            for locale in [Locale::En, Locale::FrCa] {
                assert_ne!(words(&said, locale), said.key, "{kind} {locale:?}");
            }
        }
    }

    #[test]
    fn a_list_that_is_not_json_or_has_no_date_is_an_error() {
        for text in ["", "<!doctype html>", r#"{"places":[]}"#, r#"{"data":"soon","places":[]}"#] {
            assert!(Gazetteer::parse(text.as_bytes()).is_err(), "{text}");
        }
    }
}
