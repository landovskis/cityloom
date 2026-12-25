//! Area restrictions: a traffic rule over an outline the resident draws on the map, kept in its own document, and
//! the streets inside checked against it. The model, the drawing and the document live here; the map page's tab
//! is the map slice's (`map::vm::areas`), and the street page is given its area checks (`on_street`).

pub mod draw;
pub mod model;
pub mod on_street;
pub mod records;
pub mod store;

use crate::shared::i18n::Resources;

/// What an area restriction says, in both languages.
pub const RESOURCES: Resources = Resources { en: include_str!("i18n/en.ftl"), fr: include_str!("i18n/fr.ftl") };

/// Bendville, the one-street city the slice's tests (and the map's and street's restriction tests) are written
/// against.
#[cfg(test)]
pub(crate) mod fixtures {
    use std::rc::Rc;

    use cityloom_streetsmodel::{
        Control, Direction, Edge, Junction, Lane, LaneKind, Network, NodeId, NodeRef, Point, Provenance, Road, RoadId, RoadType, WayRef, Zone,
    };

    use crate::city::projection::{self, Projection};
    use crate::city::store::CityStore;
    use crate::restriction::model::{LonLat, midpoint};
    use crate::shared::area::Area;
    use crate::shared::ports::Storage;

    /// One street of two driving lanes that bends: east for 80 m, then north-east to 100 m east and 50 m north.
    pub fn bent_network() -> Network {
        let node = |id: u32, x_m, y_m| Junction {
            id: NodeId(id),
            provenance: Provenance::of_nodes([NodeRef::new(id as i64)]),
            position: Point::new(x_m, y_m),
            junction: false,
            control: Control::None,
        };
        let lane = |way| Lane {
            tracks: Vec::new(),
            ways: Vec::new(),
            kind: LaneKind::Driving,
            direction: way,
            width_m: 3.0,
            buffer_type: None,
            windows: vec![],
            shape: vec![],
        };
        Network {
            ways: Vec::new(),
            left_hand: false,
            corridors: vec![],
            junctions: vec![node(1, 0.0, 0.0), node(2, 100.0, 50.0)],
            roads: vec![Road {
                edge: Edge { id: RoadId(1), from: NodeId(1), to: NodeId(2) },
                provenance: Provenance::of_ways([WayRef::new(7)]),
                against: Vec::new(),
                name: "Bend Street".into(),
                road_type: RoadType::Local,
                zones: vec![Zone::whole(vec![lane(Direction::Forward), lane(Direction::Backward)])],
                points: vec![Point::new(0.0, 0.0), Point::new(80.0, 0.0), Point::new(100.0, 50.0)],
            }],
        }
    }

    pub fn bendville() -> Area {
        Area::new("Bendville", 45.5, -73.6)
    }

    /// Bendville's roads kept in `storage` and chosen, so `CityStore::current` opens it.
    pub fn bent_store(storage: Rc<dyn Storage>) -> CityStore {
        let store = CityStore::for_area(storage.clone(), bendville());
        assert!(store.keep_network(&bent_network()));
        assert!(CityStore::choose(&*storage, &bendville()));
        store
    }

    /// Where Bendville lies, and the longitude and latitude of its street's midpoint.
    pub fn bent_midpoint(store: &CityStore) -> (Projection, LonLat) {
        let v = store.open().view(0);
        let p = projection::for_store(store, v.origin_m).expect("Bendville's roads are kept");
        let [x, y] = midpoint(&v.edges[0].shape_mm).expect("the street has a shape");
        (p, p.lon_lat(x.round() as i32, y.round() as i32))
    }

    /// A square `half` degrees either way of `p`, its corners anticlockwise from the south-west.
    pub fn square(p: LonLat, half: f64) -> Vec<LonLat> {
        vec![[p[0] - half, p[1] - half], [p[0] + half, p[1] - half], [p[0] + half, p[1] + half], [p[0] - half, p[1] + half]]
    }
}

#[cfg(test)]
mod tests {
    use crate::shared::testing::parity_problems;

    #[test]
    fn the_restriction_ftl_files_have_the_same_messages_and_variables() {
        assert_eq!(parity_problems(super::RESOURCES.en, super::RESOURCES.fr), Vec::<String>::new());
    }
}
