//! The streets as a graph: the roads the ways of OpenStreetMap are cut into, and the junctions they meet at.

mod cut;
mod fold;
mod join;
mod outline;
mod passage;
mod placement;
mod signals;
mod ways;

use std::collections::BTreeMap;
use std::rc::Rc;

use geom::{Distance, PolyLine, Polygon, Pt2D, Speed};
use osm2streets::MapConfig;
use osm2streets::osm::{NodeID, WayID};
use streets_reader::osm_reader::Document;

use super::Direction;
use super::lanes::{Kind, WayLane};

pub use placement::Placement;

/// The number of a road, in the order the ways are cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RoadNo(pub usize);

/// The number of a junction, in the order the ways meet it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeNo(pub usize);

/// A piece of street between two junctions.
#[derive(Clone, Debug)]
pub struct Road {
    pub id: RoadNo,
    pub from: NodeNo,
    pub to: NodeNo,
    /// The ways it was made of; its first one gave it all that is not its line.
    pub ways: Vec<WayID>,
    pub name: Option<String>,
    pub highway: String,
    pub layer: isize,
    pub speed: Option<Speed>,
    /// Left to right, looking from `from` to `to`.
    pub lanes: Rc<[WayLane]>,
    /// What its way's tags say of the lanes; two roads that differ in it are not joined.
    pub rules: Rc<BTreeMap<String, String>>,
    pub placement: Placement,
    /// The line as it is drawn, whole.
    pub line: PolyLine,
    /// How far the junction at each end cuts the road back; below zero where it makes it longer.
    pub cut_start: Distance,
    pub cut_end: Distance,
    /// The middle of the street, cut back at both ends.
    pub middle: PolyLine,
    /// Its junctions have cut it back to nothing at least once.
    pub swallowed: bool,
    /// Traffic that leaves by that end stops for a signal there.
    pub signals_start: bool,
    pub signals_end: bool,
}

/// Where roads meet or end.
#[derive(Clone, Debug)]
pub struct Junction {
    pub id: NodeNo,
    pub nodes: Vec<NodeID>,
    /// Clockwise.
    pub roads: Vec<RoadNo>,
    /// Not a node of OpenStreetMap, but a point where the area cuts a way.
    pub edge: bool,
    pub signals: bool,
    pub crossing: bool,
    pub outline: Polygon,
    /// Where the middle of each road ended before a road between two junctions was folded into this one; true for the
    /// road's start.
    pub kept_ends: BTreeMap<(RoadNo, bool), Pt2D>,
}

#[derive(Clone, Debug)]
pub struct Graph {
    /// Traffic drives on the left.
    pub left_hand: bool,
    pub roads: BTreeMap<RoadNo, Road>,
    pub junctions: BTreeMap<NodeNo, Junction>,
}

/// What has been done to the graph so far.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Step {
    /// The ways are cut into roads, and the junctions between them laid out.
    Cut,
    /// Signals are carried on to the junctions they face.
    Signals,
    /// The roads their junctions leave nothing of are folded.
    Fold,
    /// Pieces of one street that are alike are one road.
    Join,
    /// And the roads that joining left nothing of are folded.
    LastFold,
}

impl Graph {
    /// The graph of the document's streets, once the tags its lanes are read from are explicit (`prepare_ways`).
    pub fn build(doc: &Document, config: &MapConfig) -> Graph {
        let mut graph = None;
        Graph::steps(doc, config, &mut |step, made| {
            if step == Step::LastFold {
                graph = Some(made.clone());
            }
        });
        graph.expect("the last step is always taken")
    }

    /// Makes the graph of the document's streets, showing it to `seen` after each step.
    pub fn steps(doc: &Document, config: &MapConfig, seen: &mut dyn FnMut(Step, &Graph)) {
        let (mut graph, points) = cut::cut(doc, config);
        signals::place(&mut graph, doc, &points);
        graph.lay_out_all();
        seen(Step::Cut, &graph);
        signals::carry(&mut graph, doc);
        seen(Step::Signals, &graph);
        fold::fold(&mut graph);
        seen(Step::Fold, &graph);
        join::join(&mut graph);
        seen(Step::Join, &graph);
        fold::fold(&mut graph);
        seen(Step::LastFold, &graph);
    }
}

impl Road {
    pub fn width(&self) -> Distance {
        width_of(&self.lanes)
    }

    /// The middle of the street from one end of the line to the other.
    pub fn uncut_middle(&self, left_hand: bool) -> PolyLine {
        let aside = self.width() / 2.0 - self.placement.offset(&self.lanes, left_hand);
        self.line.shift_either_direction(aside).unwrap_or_else(|_| self.line.clone())
    }

    /// The direction all of its driving lanes run in; none where they run in both, or there is none.
    pub fn one_way(&self) -> Option<Direction> {
        let runs = |direction| self.lanes.iter().any(|lane| lane.kind == Kind::Driving && lane.direction == direction);
        match (runs(Direction::Forward), runs(Direction::Backward)) {
            (true, false) => Some(Direction::Forward),
            (false, true) => Some(Direction::Backward),
            _ => None,
        }
    }
}

/// The lanes' widths together, each to the tenth of a millimetre.
fn width_of(lanes: &[WayLane]) -> Distance {
    lanes.iter().map(|lane| Distance::meters(lane.width_m)).sum()
}

#[cfg(test)]
pub mod testing;

#[cfg(test)]
mod tests {
    use super::*;

    fn lane(kind: Kind, direction: Direction) -> WayLane {
        WayLane { kind, direction, width_m: 3.0 }
    }

    fn road(lanes: &[WayLane]) -> Road {
        let line = PolyLine::must_new(vec![Pt2D::new(0.0, 0.0), Pt2D::new(100.0, 0.0)]);
        Road {
            id: RoadNo(0),
            from: NodeNo(0),
            to: NodeNo(1),
            ways: vec![WayID(7)],
            name: None,
            highway: "residential".into(),
            layer: 0,
            speed: None,
            lanes: lanes.into(),
            rules: Rc::default(),
            placement: Placement::of(&BTreeMap::new()),
            middle: line.clone(),
            line,
            cut_start: Distance::ZERO,
            cut_end: Distance::ZERO,
            swallowed: false,
            signals_start: false,
            signals_end: false,
        }
    }

    #[test]
    fn the_middle_of_a_street_lies_beside_its_line_where_one_side_has_more() {
        let sidewalk = WayLane { width_m: 1.5, ..lane(Kind::Sidewalk, Direction::Forward) };
        let road = road(&[sidewalk, lane(Kind::Driving, Direction::Backward), lane(Kind::Driving, Direction::Forward)]);
        assert_eq!(road.width(), Distance::meters(7.5));
        let middle = road.uncut_middle(false);
        // y grows to the south, so the left of a line to the east is below zero
        assert_eq!((middle.first_pt(), middle.last_pt()), (Pt2D::new(0.0, -0.75), Pt2D::new(100.0, -0.75)));
    }

    #[test]
    fn a_street_is_one_way_by_its_driving_lanes_alone() {
        use Direction::{Backward, Forward};
        let one_way = |lanes: &[WayLane]| road(lanes).one_way();
        assert_eq!(one_way(&[lane(Kind::Bus, Backward), lane(Kind::Driving, Forward)]), Some(Forward));
        assert_eq!(one_way(&[lane(Kind::Driving, Backward), lane(Kind::Bike, Forward)]), Some(Backward));
        assert_eq!(one_way(&[lane(Kind::Driving, Backward), lane(Kind::Driving, Forward)]), None);
        assert_eq!(one_way(&[lane(Kind::Bike, Forward)]), None);
    }
}
