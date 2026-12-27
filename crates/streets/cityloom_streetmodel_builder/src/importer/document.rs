//! The OpenStreetMap data the importer works on: nodes and ways by id, with their places in metres.

use std::collections::BTreeMap;

use geom::{GPSBounds, LonLat, Pt2D};

use crate::osm::{self, Element, Member, NodeID, Tags, WayID};

pub struct Document {
    /// The box the places are in: the one the file names, else that of its nodes.
    pub bounds: GPSBounds,
    pub nodes: BTreeMap<NodeID, Node>,
    pub ways: BTreeMap<WayID, Way>,
    /// The bus routes and their route masters, by id; no other relation is used.
    pub relations: BTreeMap<i64, Relation>,
}

pub struct Relation {
    /// In the file's order.
    pub members: Vec<Member>,
    pub tags: Tags,
}

pub struct Node {
    /// Metres east and south of the box's north-west corner.
    pub pt: Pt2D,
    pub tags: Tags,
    pub version: Option<i32>,
}

/// A way and the nodes of it that the file holds, one at least.
pub struct Way {
    pub nodes: Vec<NodeID>,
    /// Where they are, each beside its node.
    pub pts: Vec<Pt2D>,
    pub tags: Tags,
    pub version: Option<i32>,
}

impl Document {
    /// Reads a file of OpenStreetMap, XML or PBF.
    pub fn read(osm: &[u8]) -> Result<Document, String> {
        let mut named = None;
        let mut read_nodes = Vec::new();
        let mut read_ways = Vec::new();
        let mut read_relations = Vec::new();
        osm::read(osm, |element| match element {
            Element::Bounds { south, west, north, east } => {
                named.get_or_insert_with(|| GPSBounds::from(vec![LonLat::new(west, south), LonLat::new(east, north)]));
            }
            Element::Node { id, lon, lat, tags, version } => read_nodes.push((id, LonLat::new(lon, lat), tags, version)),
            Element::Way { id, nodes, tags, version } => read_ways.push((id, nodes, tags, version)),
            Element::Relation { id, members, tags } => {
                if (tags.is("type", "route") && tags.is("route", "bus")) || (tags.is("type", "route_master") && tags.is("route_master", "bus")) {
                    read_relations.push((id, Relation { members, tags }));
                }
            }
        })?;

        // the places are measured from the box, which may be known only once every node is read
        let bounds = named.unwrap_or_else(|| GPSBounds::from(read_nodes.iter().map(|(_, at, ..)| *at).collect::<Vec<_>>()));
        if bounds.min_lon > bounds.max_lon {
            return Err("the data has no node, and names no box".into());
        }
        if bounds.min_lon == bounds.max_lon || bounds.min_lat == bounds.max_lat {
            return Err("the box of the data has no size".into());
        }
        let mut document = Document { bounds, nodes: BTreeMap::new(), ways: BTreeMap::new(), relations: BTreeMap::new() };
        for (id, at, tags, version) in read_nodes {
            let node = Node { pt: at.to_pt(&document.bounds), tags, version };
            if document.nodes.insert(id, node).is_some() {
                return Err(format!("node {} is in the data twice", id.0));
            }
        }
        for (id, mut nodes, tags, version) in read_ways {
            nodes.retain(|node| document.nodes.contains_key(node));
            if nodes.is_empty() {
                continue;
            }
            let pts = nodes.iter().map(|node| document.nodes[node].pt).collect();
            if document.ways.insert(id, Way { nodes, pts, tags, version }).is_some() {
                return Err(format!("way {} is in the data twice", id.0));
            }
        }
        for (id, relation) in read_relations {
            if document.relations.insert(id, relation).is_some() {
                return Err(format!("relation {id} is in the data twice"));
            }
        }
        Ok(document)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOX: &str = r#"<bounds minlat="45.5" minlon="-73.6" maxlat="45.51" maxlon="-73.59"/>"#;
    const NODES: &str = r#"<node id="1" lat="45.502" lon="-73.598"/><node id="2" lat="45.508" lon="-73.592" version="3"/>"#;

    fn read(inside: &str) -> Result<Document, String> {
        Document::read(format!(r#"<?xml version="1.0"?><osm>{inside}</osm>"#).as_bytes())
    }

    fn corners(document: &Document) -> [f64; 4] {
        let b = &document.bounds;
        [b.min_lat, b.min_lon, b.max_lat, b.max_lon]
    }

    #[test]
    fn places_are_in_the_box_the_file_names_and_else_in_that_of_its_nodes() {
        let named = read(&format!("{BOX}{NODES}")).unwrap();
        assert_eq!(corners(&named), [45.5, -73.6, 45.51, -73.59]);
        // a fifth of the box from its west and its south, which is 1112 m high
        let at = named.nodes[&NodeID(1)].pt;
        assert!((at.x() - 156.0).abs() < 1.0 && (at.y() - 889.5).abs() < 1.0, "{at:?}");
        assert_eq!(named.nodes[&NodeID(2)].version, Some(3));

        let found = read(NODES).unwrap();
        assert_eq!(corners(&found), [45.502, -73.598, 45.508, -73.592]);
        let (west, east) = (found.nodes[&NodeID(1)].pt, found.nodes[&NodeID(2)].pt);
        assert!(west.x() == 0.0 && east.y() == 0.0 && west.y() > 600.0 && east.x() > 400.0, "{west:?} {east:?}");
    }

    #[test]
    fn a_way_keeps_the_nodes_the_file_holds() {
        let ways = r#"<way id="10" version="4"><nd ref="1"/><nd ref="9"/><nd ref="2"/><tag k="highway" v="service"/></way><way id="11"><nd ref="9"/></way>"#;
        // the order of the file does not matter
        for file in [format!("{BOX}{NODES}{ways}"), format!("{ways}{NODES}{BOX}")] {
            let document = read(&file).unwrap();
            assert_eq!(document.ways.keys().copied().collect::<Vec<_>>(), [WayID(10)], "a way with none of its nodes is left out");
            let way = &document.ways[&WayID(10)];
            assert_eq!((way.nodes.as_slice(), way.version), ([NodeID(1), NodeID(2)].as_slice(), Some(4)));
            assert_eq!(way.pts, [document.nodes[&NodeID(1)].pt, document.nodes[&NodeID(2)].pt]);
            assert!(way.tags.is("highway", "service"));
            assert_eq!(corners(&document), [45.5, -73.6, 45.51, -73.59]);
        }
    }

    #[test]
    fn the_relations_of_bus_routes_are_kept_and_no_other() {
        let relation = |id, tags: &[(&str, &str)]| {
            let tags: String = tags.iter().map(|(k, v)| format!(r#"<tag k="{k}" v="{v}"/>"#)).collect();
            format!(r#"<relation id="{id}">{tags}</relation>"#)
        };
        let inside = [
            NODES.to_string(),
            relation(1, &[("type", "route"), ("route", "bus")]),
            relation(2, &[("type", "route_master"), ("route_master", "bus")]),
            relation(3, &[("type", "route"), ("route", "tram")]),
            relation(4, &[("type", "route"), ("route", "trolleybus")]),
            relation(5, &[("type", "restriction")]),
        ];
        let document = read(&inside.concat()).unwrap();
        assert_eq!(document.relations.keys().copied().collect::<Vec<_>>(), [1, 2]);
        let twice = format!("{NODES}{0}{0}", relation(1, &[("type", "route"), ("route", "bus")]));
        assert!(read(&twice).err().unwrap().contains("relation 1"));
    }

    #[test]
    fn an_id_that_comes_twice_is_an_error() {
        assert!(read(&format!("{NODES}{NODES}")).err().unwrap().contains("node 1"));
        let way = r#"<way id="10"><nd ref="1"/></way>"#;
        assert!(read(&format!("{NODES}{way}{way}")).err().unwrap().contains("way 10"));
    }

    #[test]
    fn data_with_no_box_to_lie_in_is_an_error() {
        for (inside, says) in [
            ("", "no node"),
            (r#"<node id="1" lat="45.5" lon="-73.6"/>"#, "no size"),
            (r#"<node id="1" lat="45.5" lon="-73.6"/><node id="2" lat="45.6" lon="-73.6"/>"#, "no size"),
            (r#"<node id="1" lat="45.5" lon="-73.6"/><node id="2" lat="45.5" lon="-73.5"/>"#, "no size"),
            (r#"<bounds minlat="45.5" minlon="-73.6" maxlat="45.5" maxlon="-73.5"/>"#, "no size"),
        ] {
            assert!(read(inside).err().unwrap().contains(says), "{inside}");
        }
        assert!(read(BOX).unwrap().ways.is_empty(), "a box with nothing in it is a place with no streets");
    }
}
