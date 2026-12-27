//! The plain street network that the importer of `cityloom_streetmodel_builder` (`cityloom_streetmodel_builder::importer`) produces and
//! the editor reads.
//! It stands between them so that the editor does not depend on the importer.
//!
//! It also holds the street as the city keeps it (`street`) and the catalogue its pieces name (`catalogue`): what
//! OpenStreetMap can say of a street, without the editor's rules for changing it.
//!
//! Positions in the network are metres from the south-west corner of the data: `x` east, `y` north.

mod bus;
pub mod catalogue;
mod corridor;
mod cut;
mod frame;
mod graph;
mod hours;
mod importer;
mod junction;
mod lane;
mod network;
mod osm;
mod point;
mod provenance;
mod road;
mod road_type;
pub mod street;
mod zone;

pub use bus::{BusRoute, BusUse};
pub use corridor::{Corridor, UserClass};
pub use cut::NetworkTile;
pub use frame::Frame;
pub use graph::{Edge, Node, NodeId, connected};
pub use hours::{Hours, Window};
pub use importer::{IMPORTER_VERSION, importer_of, with_importer, with_importer_version};
pub use junction::{Control, Junction};
pub use lane::{BufferType, Direction, Lane, LaneKind};
pub use network::Network;
pub use osm::{NodeRef, OsmRef, SourceRef, SourceWay, WayRef};
pub use point::{Coordinate, Local, Point, Street};
pub use provenance::Provenance;
pub use road::{Road, RoadId};
pub use road_type::RoadType;
pub use zone::Zone;
