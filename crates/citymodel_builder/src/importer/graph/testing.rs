//! What the tests of the graph share: small maps written by hand.

use abstutil::Timer;
use osm2streets::MapConfig;
use streets_reader::osm_reader::Document;

use crate::importer::{config, open, prepare_ways};

/// A map being written: nodes by their place in metres east and north of a corner, and ways through them.
#[derive(Default)]
pub struct Map {
    nodes: String,
    ways: String,
}

pub fn tagged(tags: &[(&str, &str)]) -> String {
    tags.iter().map(|(k, v)| format!(r#"<tag k="{k}" v="{v}"/>"#)).collect()
}

/// Longitude and latitude of a place in metres east and north of the corner of a test's map.
pub fn place(x_m: f64, y_m: f64) -> (f64, f64) {
    (-73.6 + x_m / (111_320.0 * 45.5_f64.to_radians().cos()), 45.5 + y_m / 111_320.0)
}

impl Map {
    pub fn node(self, id: i64, x_m: f64, y_m: f64) -> Map {
        self.node_with(id, x_m, y_m, &[])
    }

    pub fn node_with(mut self, id: i64, x_m: f64, y_m: f64, tags: &[(&str, &str)]) -> Map {
        let (lon, lat) = place(x_m, y_m);
        self.nodes += &format!(r#"<node id="{id}" lat="{lat:.9}" lon="{lon:.9}">{}</node>"#, tagged(tags));
        self
    }

    /// A residential street with no sidewalk, unless `tags` say otherwise.
    pub fn way(mut self, id: i64, nodes: &[i64], tags: &[(&str, &str)]) -> Map {
        let nodes: String = nodes.iter().map(|n| format!(r#"<nd ref="{n}"/>"#)).collect();
        let plain = [("highway", "residential"), ("sidewalk", "none")];
        let plain = plain.into_iter().filter(|(key, _)| !tags.iter().any(|(k, _)| k == key));
        let tags: Vec<(&str, &str)> = plain.chain(tags.iter().copied()).collect();
        self.ways += &format!(r#"<way id="{id}">{nodes}{}</way>"#, tagged(&tags));
        self
    }

    /// The map as the graph reads it, cut to the area between two corners when they are given.
    pub fn read(&self, area: Option<[(f64, f64); 2]>) -> (Document, MapConfig) {
        let osm = format!(r#"<?xml version="1.0" encoding="UTF-8"?><osm version="0.6">{}{}</osm>"#, self.nodes, self.ways);
        let area = area.map(|[(west, south), (east, north)]| {
            let corners = [(west, south), (east, south), (east, north), (west, north), (west, south)];
            corners.map(|(x, y)| place(x, y)).map(|(lon, lat)| geom::LonLat::new(lon, lat)).to_vec()
        });
        let (streets, mut doc) = open(osm.as_bytes(), area, config(), &mut Timer::throwaway()).expect("a map of a test can be read");
        prepare_ways(&mut doc);
        (doc, streets.config)
    }
}

/// The graph of a map with every junction laid out.
pub fn laid_out(map: &Map) -> super::Graph {
    let (doc, config) = map.read(None);
    let (mut graph, _) = super::cut::cut(&doc, &config);
    graph.lay_out_all();
    graph
}

/// The junction of the OpenStreetMap node `node`.
pub fn at(graph: &super::Graph, node: i64) -> super::NodeNo {
    graph.junctions.values().find(|j| j.nodes.iter().any(|n| n.0 == node)).unwrap_or_else(|| panic!("no junction at {node}")).id
}

/// Every road's ends are junctions that list it once, and every road a junction lists is there and ends at it.
pub fn assert_whole(graph: &super::Graph) {
    for road in graph.roads.values() {
        for end in [road.from, road.to] {
            let listed = graph.junctions.get(&end).unwrap_or_else(|| panic!("{:?} ends at {end:?}, which is gone", road.id));
            assert_eq!(listed.roads.iter().filter(|r| **r == road.id).count(), 1, "{:?} at {end:?}", road.id);
        }
    }
    for junction in graph.junctions.values() {
        for id in &junction.roads {
            let road = graph.roads.get(id).unwrap_or_else(|| panic!("{:?} lists {id:?}, which is gone", junction.id));
            assert!([road.from, road.to].contains(&junction.id), "{id:?} does not end at {:?}", junction.id);
        }
    }
}
