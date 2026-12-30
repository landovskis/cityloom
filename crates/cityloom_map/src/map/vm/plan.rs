//! The city in plan as the map page draws it, which the composition root hands the present page as its maps: neither
//! names the other.

use crate::city::model::CityView;
use crate::city::projection::Projection;
use crate::map::vm::{Design, overlay, style};
use cityloom_util_ports_model::ports::{CityDrawn, CityMaps, MapData, Mapper};

pub struct MapPlan;

impl MapPlan {
    /// The overlays of the city as it is (`before`) and as After, with `context`, the roads around the place, and each
    /// place's box.
    pub fn draw(&self, before: &CityView, after: &CityView, projection: &Projection, context: &[Vec<[f64; 2]>]) -> CityDrawn {
        let context = overlay::context(context);
        let data = |view: &CityView, design| MapData {
            // the design, with none of the editor's marks
            places: overlay::design_places(view, projection),
            pieces: overlay::pieces(view, projection, design),
            calming: overlay::calming(view, projection, design),
            context: context.clone(),
        };
        let maps = CityMaps { before: data(before, Design::Before), after: data(after, Design::After) };
        CityDrawn { maps, boxes: overlay::place_boxes(before, projection) }
    }

    /// Puts `data` on a canvas, its lines' widths those of the latitude `lat`.
    pub fn paint(&self, mapper: &dyn Mapper, lat: f64, data: &MapData) {
        mapper.set_context(&style::context_layers(), &data.context);
        mapper.set_places(&style::layers(lat), &data.places);
        mapper.set_pieces(&style::piece_layers(lat), &data.pieces);
        mapper.set_calming(&style::calming_layers(), &data.calming);
    }
}
