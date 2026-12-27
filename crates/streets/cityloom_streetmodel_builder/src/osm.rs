//! Reads the files of OpenStreetMap, XML or PBF: their nodes, ways and relations, one after another.

mod pbf;
mod xml;

use std::collections::BTreeMap;
use std::ops::{Deref, DerefMut};

/// The id of an OpenStreetMap node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeID(pub i64);

/// The id of an OpenStreetMap way.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WayID(pub i64);

/// What a relation's member is, numbered as PBF numbers them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemberKind {
    Node,
    Way,
    Relation,
}

/// A member of a relation: what it is, its id and the part it plays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub kind: MemberKind,
    pub id: i64,
    pub role: String,
}

/// What OpenStreetMap says of a node, a way or a relation, by key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tags(pub BTreeMap<String, String>);

impl Tags {
    /// Whether the tag `key` is there and has this value.
    pub fn is(&self, key: &str, value: &str) -> bool {
        self.is_any(key, &[value])
    }

    /// Whether the tag `key` is there and has one of these values.
    pub fn is_any(&self, key: &str, values: &[&str]) -> bool {
        self.get(key).is_some_and(|v| values.contains(&v.as_str()))
    }

    /// Gives the tag `key` this value, whatever it had.
    pub fn set(&mut self, key: &str, value: &str) {
        self.insert(key.to_owned(), value.to_owned());
    }
}

impl FromIterator<(String, String)> for Tags {
    fn from_iter<T: IntoIterator<Item = (String, String)>>(tags: T) -> Tags {
        Tags(tags.into_iter().collect())
    }
}

impl Deref for Tags {
    type Target = BTreeMap<String, String>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for Tags {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

/// What a file holds, positions in degrees.
#[derive(Clone, Debug, PartialEq)]
pub enum Element {
    /// The box the file says its data is of.
    Bounds {
        south: f64,
        west: f64,
        north: f64,
        east: f64,
    },
    Node {
        id: NodeID,
        lon: f64,
        lat: f64,
        tags: Tags,
        version: Option<i32>,
    },
    Way {
        id: WayID,
        nodes: Vec<NodeID>,
        tags: Tags,
        version: Option<i32>,
    },
    Relation {
        id: i64,
        /// In the relation's order, which a route's ways are listed in.
        members: Vec<Member>,
        tags: Tags,
    },
}

/// Hands each element of a file to `each`, in the file's order. A file that is damaged, or that lacks part of an
/// element, is an error, met once the elements before it are handed on; so is a PBF file with every version of its
/// elements, or with no nodes but their positions in the ways. A PBF file cut between two of its blocks cannot be told
/// from a whole one.
pub fn read(osm: &[u8], each: impl FnMut(Element)) -> Result<(), String> {
    // a PBF file starts with the length of a short header, whose first byte is 0
    let text = osm.strip_prefix("\u{feff}".as_bytes()).unwrap_or(osm).trim_ascii_start();
    if text.starts_with(b"<") { xml::read(osm, each) } else { pbf::read(osm, each) }
}

/// The element, unless a position of it is not on the earth.
fn on_earth(element: Element) -> Result<Element, String> {
    let is_on = |lat: f64, lon: f64| (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon);
    match &element {
        Element::Bounds { south, west, north, east } if !(is_on(*south, *west) && is_on(*north, *east)) => {
            Err("the box of the data is not on the earth".into())
        }
        Element::Node { id, lon, lat, .. } if !is_on(*lat, *lon) => Err(format!("node {} is not on the earth", id.0)),
        _ => Ok(element),
    }
}

#[cfg(test)]
pub(crate) mod testing;

#[cfg(test)]
mod tests {
    use super::testing::{Pbf, pbf};
    use super::*;

    const XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<osm version="0.6">
 <bounds minlat="45.5" minlon="-73.6" maxlat="45.51" maxlon="-73.59"/>
 <node id="1" lat="45.501" lon="-73.599" version="4"><tag k="highway" v="stop"/><tag k="stop" v="all"/></node>
 <node id="-2" lat="45.502" lon="-73.598"/>
 <way id="10" version="7"><nd ref="1"/><nd ref="-2"/><tag k="name" v="Rue Émile &amp; fils"/></way>
 <relation id="20"><member type="way" ref="10" role=""/><member type="node" ref="1" role="stop"/><member type="relation" ref="21" role=""/><tag k="type" v="route"/></relation>
</osm>"#;

    fn tags(pairs: &[(&str, &str)]) -> Tags {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    fn elements(osm: &[u8]) -> Result<Vec<Element>, String> {
        let mut found = Vec::new();
        read(osm, |element| found.push(element))?;
        Ok(found)
    }

    fn expected() -> Vec<Element> {
        vec![
            Element::Bounds { south: 45.5, west: -73.6, north: 45.51, east: -73.59 },
            Element::Node { id: NodeID(1), lon: -73.599, lat: 45.501, tags: tags(&[("highway", "stop"), ("stop", "all")]), version: Some(4) },
            Element::Node { id: NodeID(-2), lon: -73.598, lat: 45.502, tags: tags(&[]), version: None },
            Element::Way { id: WayID(10), nodes: vec![NodeID(1), NodeID(-2)], tags: tags(&[("name", "Rue Émile & fils")]), version: Some(7) },
            Element::Relation {
                id: 20,
                members: vec![
                    Member { kind: MemberKind::Way, id: 10, role: String::new() },
                    Member { kind: MemberKind::Node, id: 1, role: "stop".into() },
                    Member { kind: MemberKind::Relation, id: 21, role: String::new() },
                ],
                tags: tags(&[("type", "route")]),
            },
        ]
    }

    /// Whether two positions are the same to a billionth of a degree, finer than a PBF file holds.
    fn same(a: &Element, b: &Element) -> bool {
        let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
        match (a, b) {
            (Element::Bounds { south, west, north, east }, Element::Bounds { south: s, west: w, north: n, east: e }) => {
                near(*south, *s) && near(*west, *w) && near(*north, *n) && near(*east, *e)
            }
            (Element::Node { id, lon, lat, tags, version }, Element::Node { id: i, lon: x, lat: y, tags: t, version: v }) => {
                near(*lon, *x) && near(*lat, *y) && (id, tags, version) == (i, t, v)
            }
            _ => a == b,
        }
    }

    #[test]
    fn a_file_gives_its_box_its_nodes_its_ways_and_its_relations() {
        assert_eq!(elements(XML.as_bytes()).unwrap(), expected());
    }

    #[test]
    fn both_formats_say_the_same() {
        // a node comes alone or with others in one list
        for dense in [false, true] {
            let mut file = Pbf { dense, ..Pbf::default() };
            let members = vec![(MemberKind::Way, 10, ""), (MemberKind::Node, 1, "stop"), (MemberKind::Relation, 21, "")];
            file.relations = vec![(20, members, vec![("type", "route")])];
            file.header_box = Some([45.5, -73.6, 45.51, -73.59]);
            file.nodes = vec![(1, 45.501, -73.599, vec![("highway", "stop"), ("stop", "all")], 4), (-2, 45.502, -73.598, vec![], 0)];
            file.ways = vec![(10, vec![1, -2], vec![("name", "Rue Émile & fils")], 7)];
            let found = elements(&pbf(&file)).unwrap();
            let mut wanted = expected();
            if dense {
                // every node of a list has a version
                let Element::Node { version, .. } = &mut wanted[2] else { unreachable!() };
                *version = Some(0);
            }
            assert!(found.len() == wanted.len() && found.iter().zip(&wanted).all(|(a, b)| same(a, b)), "dense {dense}: {found:#?}");
        }
    }

    #[test]
    fn a_pbf_file_that_is_cut_short_or_damaged_is_refused() {
        let file = include_bytes!("../../../../tests/e2e/fixtures/plateau.osm.pbf");
        assert!(elements(file).unwrap().len() > 1000);
        for part in [file.len() / 2, file.len() - 10] {
            assert!(elements(&file[..part]).unwrap_err().contains("PBF"), "cut at {part}");
        }
        let mut damaged = file.to_vec();
        let middle = damaged.len() / 2;
        damaged[middle] ^= 0xff;
        assert!(elements(&damaged).unwrap_err().contains("PBF"));
    }

    #[test]
    fn a_pbf_file_is_read_to_its_last_byte() {
        let file = pbf(&Pbf { nodes: vec![(1, 45.5, -73.6, vec![], 1)], ..Pbf::default() });
        assert_eq!(elements(&file).unwrap().len(), 1);
        for more in 1..=3 {
            // cut within the length of the block that follows
            let cut = [file.as_slice(), &[0, 0, 0][..more]].concat();
            assert!(elements(&cut).unwrap_err().contains("PBF"), "{more} bytes more");
        }
        assert!(elements(b"").is_err());
    }

    #[test]
    fn a_pbf_file_with_a_block_of_no_known_kind_is_refused() {
        let mut file = pbf(&Pbf { nodes: vec![(1, 45.5, -73.6, vec![], 1)], ..Pbf::default() });
        let kind = file.windows(7).position(|bytes| bytes == b"OSMData").unwrap();
        file[kind + 6] = b'b';
        assert!(elements(&file).unwrap_err().contains("OSMDatb"));
    }

    #[test]
    fn a_pbf_file_that_would_be_misread_is_refused() {
        // with its nodes' positions in the ways, or with every version of each element
        let locations = Pbf { optional: Some("LocationsOnWays"), ..Pbf::default() };
        assert!(elements(&pbf(&locations)).unwrap_err().contains("LocationsOnWays"));
        let history = Pbf { required: Some("HistoricalInformation"), ..Pbf::default() };
        assert!(elements(&pbf(&history)).unwrap_err().contains("HistoricalInformation"));
        assert_eq!(elements(&pbf(&Pbf { optional: Some("Sort.Type_then_ID"), ..Pbf::default() })), Ok(vec![]));
    }

    #[test]
    fn the_box_of_one_way_is_not_that_of_the_file() {
        let way = r#"<way id="10"><bounds minlat="45.5" minlon="-73.6" maxlat="45.5" maxlon="-73.59"/><nd ref="1"/></way>"#;
        let found = elements(format!(r#"<?xml version="1.0"?><osm>{way}</osm>"#).as_bytes()).unwrap();
        assert_eq!(found, [Element::Way { id: WayID(10), nodes: vec![NodeID(1)], tags: tags(&[]), version: None }]);
    }

    #[test]
    fn what_xml_says_was_deleted_is_left_out() {
        let inside = r#"<node id="1" visible="false" version="3"/><node id="2" lat="45.5" lon="-73.6" visible="true"/><way id="10" visible="false"/>"#;
        let found = elements(format!(r#"<?xml version="1.0"?><osm>{inside}</osm>"#).as_bytes()).unwrap();
        assert_eq!(found, [Element::Node { id: NodeID(2), lon: -73.6, lat: 45.5, tags: tags(&[]), version: None }]);
    }

    #[test]
    fn xml_is_known_behind_a_byte_order_mark_or_a_blank_line() {
        assert_eq!(elements(format!("\u{feff}{XML}").as_bytes()).unwrap(), expected());
        assert!(elements(format!("\n{XML}").as_bytes()).unwrap_err().contains("XML"));
    }

    #[test]
    fn a_tag_whose_text_a_pbf_file_lacks_is_an_error() {
        for dense in [false, true] {
            let nodes = vec![(1, 45.5, -73.6, vec![("highway", "stop")], 1)];
            let lost = elements(&pbf(&Pbf { dense, nodes, no_texts: true, ..Pbf::default() }));
            assert!(lost.unwrap_err().contains("node 1"), "dense {dense}");
        }
        let lost = elements(&pbf(&Pbf { ways: vec![(10, vec![1], vec![("name", "Rue A")], 1)], no_texts: true, ..Pbf::default() }));
        assert!(lost.unwrap_err().contains("way 10"));
        let lost = elements(&pbf(&Pbf { relations: vec![(20, vec![], vec![("type", "route")])], no_texts: true, ..Pbf::default() }));
        assert!(lost.unwrap_err().contains("relation 20"));
        let relations = vec![(20, vec![(MemberKind::Way, 10, "stop")], vec![])];
        let lost = elements(&pbf(&Pbf { relations, no_texts: true, ..Pbf::default() }));
        assert!(lost.unwrap_err().contains("relation 20"), "a role's text");
    }

    #[test]
    fn xml_that_is_not_whole_is_an_error() {
        let cut = &XML[..XML.len() - 20];
        assert!(elements(cut.as_bytes()).unwrap_err().contains("XML"));
        assert!(elements(b"<?xml version=\"1.0\"?><osm>\xff</osm>").unwrap_err().contains("XML"));
        assert!(elements(b"no file of OpenStreetMap at all").is_err());
    }

    #[test]
    fn an_attribute_that_is_missing_or_cannot_be_read_is_an_error() {
        let osm = |inside: &str| format!(r#"<?xml version="1.0"?><osm>{inside}</osm>"#);
        for (inside, named) in [
            (r#"<node lat="45.5" lon="-73.6"/>"#, "id"),
            (r#"<node id="x" lat="45.5" lon="-73.6"/>"#, "id"),
            (r#"<node id="1" lon="-73.6"/>"#, "lat"),
            (r#"<node id="1" lat="45.5" lon="west"/>"#, "lon"),
            (r#"<node id="1" lat="45.5" lon="-73.6"><tag v="stop"/></node>"#, "k"),
            (r#"<node id="1" lat="45.5" lon="-73.6"><tag k="highway"/></node>"#, "v"),
            (r#"<way id="10"><nd/></way>"#, "ref"),
            (r#"<relation><tag k="type" v="route"/></relation>"#, "id"),
            (r#"<relation id="20"><member type="way" role=""/></relation>"#, "ref"),
            (r#"<relation id="20"><member type="area" ref="1" role=""/></relation>"#, "type"),
            (r#"<bounds minlat="45.5" minlon="-73.6" maxlat="45.51"/>"#, "maxlon"),
        ] {
            let error = elements(osm(inside).as_bytes()).unwrap_err();
            assert!(error.contains(&format!("`{named}`")), "{inside}: {error}");
        }
    }

    #[test]
    fn a_position_off_the_earth_is_an_error() {
        for (lat, lon) in [("NaN", "-73.6"), ("45.5", "inf"), ("90.1", "-73.6"), ("45.5", "-180.1")] {
            let node = format!(r#"<?xml version="1.0"?><osm><node id="1" lat="{lat}" lon="{lon}"/></osm>"#);
            assert!(elements(node.as_bytes()).unwrap_err().contains("node 1"), "{lat}, {lon}");
            let bounds = format!(r#"<?xml version="1.0"?><osm><bounds minlat="{lat}" minlon="{lon}" maxlat="46" maxlon="-73"/></osm>"#);
            assert!(elements(bounds.as_bytes()).unwrap_err().contains("box"), "{lat}, {lon}");
        }
        let far = Pbf { nodes: vec![(1, 95.0, 0.0, vec![], 1)], ..Pbf::default() };
        assert!(elements(&pbf(&far)).unwrap_err().contains("node 1"));
    }
}
