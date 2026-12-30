//! What the inspector, the 2.5D and the importer share about drawing a piece: which pieces a curb stands beside, how
//! wide a curb is, and the arrow that says which way traffic goes.

use crate::street::model::SegView;
use cityloom_util_text_model::catalogue::KINDS;

/// The kinds a curb is drawn beside: road pieces.
pub const ROAD: [&str; 4] = ["travel", "bus", "parking", "loading"];

/// How wide a curb is, in millimetres of street: a planted curb is a strip of planting, a Kassel
/// kerb is wider with a sloped road face, a boarding island is a wide raised platform, a
/// bike-friendly curb is a low ramp a wheel can ride up.
pub fn curb_width_mm(curb: &str) -> f64 {
    match curb {
        "planted" => 600.0,
        "island" => 900.0,
        "kassel" => 250.0,
        "bikefriendly" => 300.0,
        _ => 150.0,
    }
}

/// The edges of the piece at `i` that carry its curb, each `true` for its right edge: those that
/// face a road piece. A bike lane's is looked for past the buffers beside it: its curb stands between
/// the lane and them, also where the network has it on their road side (240 of the 365 such lanes of
/// Montréal that have a curb). An island stands on one side only, the one facing the buses, and only right beside them.
pub fn curb_edges(segs: &[SegView], i: usize) -> Vec<bool> {
    let Some(s) = segs.get(i) else { return Vec::new() };
    let Some(curb) = s.curb else { return Vec::new() };
    let kind_of = |n: Option<&SegView>| n.map(|n| KINDS[n.kind].id);
    let past_buffers = KINDS[s.kind].id == "bike" && curb != "island";
    let faces = |n: &&SegView| !past_buffers || KINDS[n.kind].id != "buffer";
    let mut sides = vec![(segs[..i].iter().rev().find(faces), false), (segs[i + 1..].iter().find(faces), true)];
    sides.retain(|(nb, _)| kind_of(*nb).is_some_and(|id| ROAD.contains(&id)));
    if curb == "island" {
        let rank = |id: &str| ["bus", "travel"].iter().position(|k| *k == id).map_or(-1, |p| p as i32);
        sides.sort_by_key(|(nb, _)| std::cmp::Reverse(rank(kind_of(*nb).unwrap_or(""))));
        sides.truncate(1);
    }
    sides.into_iter().map(|(_, right)| right).collect()
}

/// Traffic direction as an arrow `h` tall and `0.64 h` across its head: up runs
/// away from you, down comes toward you. The paler outline under the arrow keeps
/// it readable over hatching.
pub fn dir_glyph(direction: &str, cx: f64, cy: f64, h: f64) -> String {
    let d = if direction == "toward" { 1.0 } else { -1.0 };
    let r = |v: f64| (v * 100.0).round() / 100.0;
    let (half, head) = (h / 2.0, r(h * 0.32));
    let path = format!(
        "M{cx},{} V{} M{},{} L{cx},{} L{},{}",
        cy - half * d,
        cy + half * d,
        r(cx - head),
        r(cy + (half - head) * d),
        cy + half * d,
        r(cx + head),
        r(cy + (half - head) * d)
    );
    format!("<path class=\"dir-halo\" d=\"{path}\"/><path class=\"dir\" d=\"{path}\"/>")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::street::model::Editor;

    /// The edges that carry the curb of the first bike lane, or else the first sidewalk, of a street of these kinds, left
    /// to right, when it has the curb `curb`.
    fn edges_of(ids: &[&str], curb: Option<&str>) -> Vec<bool> {
        use cityloom_util_text_model::catalogue::{CURBS, kind_index};
        let mut v = Editor::new(0).view();
        let any = v.segments[0].clone();
        v.segments = ids.iter().map(|id| SegView { kind: kind_index(id).unwrap(), curb: None, ..any.clone() }).collect();
        let i = ids.iter().position(|id| *id == "bike").or_else(|| ids.iter().position(|id| *id == "sidewalk")).unwrap();
        v.segments[i].curb = curb.map(|c| CURBS.iter().find(|x| x.id == c).unwrap().id);
        curb_edges(&v.segments, i)
    }

    #[test]
    fn a_bike_lane_s_curb_is_on_the_edge_that_faces_the_road_past_a_buffer() {
        let concrete = |ids: &[&str]| edges_of(ids, Some("concrete"));
        assert_eq!(concrete(&["sidewalk", "bike", "buffer", "travel"]), [true]);
        assert_eq!(concrete(&["travel", "buffer", "bike", "sidewalk"]), [false]);
        assert_eq!(concrete(&["sidewalk", "bike", "buffer", "buffer", "parking"]), [true], "two buffers in a row");
        assert_eq!(concrete(&["parking", "bike", "buffer", "travel"]), [false, true], "a road piece on each side, one past a buffer");
    }

    #[test]
    fn a_buffer_gives_no_curb_edge_to_a_sidewalk_an_island_or_where_no_road_follows() {
        assert!(edges_of(&["travel", "median", "bike", "buffer", "sidewalk"], Some("concrete")).is_empty(), "a sidewalk past the buffer");
        assert!(edges_of(&["sidewalk", "bike", "buffer"], Some("concrete")).is_empty(), "the street ends at the buffer");
        assert!(edges_of(&["buffer", "bike", "sidewalk"], Some("concrete")).is_empty(), "it starts with it");
        assert!(edges_of(&["sidewalk", "buffer", "travel"], Some("concrete")).is_empty(), "a sidewalk's own curb is where it was");
        assert!(edges_of(&["sidewalk", "bike", "buffer", "bus"], Some("island")).is_empty(), "an island needs the bus beside it");
        assert_eq!(edges_of(&["sidewalk", "bike", "bus"], Some("island")), [true]);
        assert!(edges_of(&["sidewalk", "bike", "buffer", "travel"], None).is_empty(), "paint stays paint");
    }

    #[test]
    fn a_curb_is_on_the_edges_that_face_a_road_piece_and_an_island_on_one_only() {
        use cityloom_util_text_model::catalogue::kind_index;
        let mut e = Editor::new(0);
        let v = e.view();
        // The left sidewalk faces parking on its right, the right one on its left; a driving lane has no curb.
        assert_eq!(curb_edges(&v.segments, 0), vec![true]);
        assert_eq!(curb_edges(&v.segments, 5), vec![false]);
        assert_eq!(curb_edges(&v.segments, 2), Vec::<bool>::new());
        assert_eq!(curb_edges(&v.segments, 99), Vec::<bool>::new());
        // A bike lane between parking and a driving lane has its curb on both edges, a boarding island on one.
        let u = e.add(kind_index("bike").unwrap(), 2);
        assert_eq!(curb_edges(&e.view().segments, 2), vec![false, true]);
        let island = cityloom_util_text_model::catalogue::CURBS.iter().position(|c| c.id == "island").unwrap();
        assert!(e.set_curb(u, Some(island)));
        // The island stands on the driving lane's side (the right), not the parking's.
        assert_eq!(curb_edges(&e.view().segments, 2), vec![true]);
        assert_eq!((curb_width_mm("granite"), curb_width_mm("planted"), curb_width_mm("island")), (150.0, 600.0, 900.0));
        assert_eq!((curb_width_mm("kassel"), curb_width_mm("bikefriendly")), (250.0, 300.0));
    }

    #[test]
    fn a_direction_arrow_points_up_away_from_you_and_down_toward_you() {
        assert_eq!(
            dir_glyph("away", 10.0, 20.0, 28.0),
            "<path class=\"dir-halo\" d=\"M10,34 V6 M1.04,14.96 L10,6 L18.96,14.96\"/><path class=\"dir\" d=\"M10,34 V6 M1.04,14.96 L10,6 L18.96,14.96\"/>"
        );
        assert!(dir_glyph("toward", 10.0, 20.0, 28.0).contains("d=\"M10,6 V34 M1.04,25.04 L10,34 L18.96,25.04\""));
    }
}
