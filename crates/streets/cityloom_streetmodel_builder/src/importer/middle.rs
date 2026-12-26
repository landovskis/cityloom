//! The middle of the area the ends of some streets enclose, which is where their junction lies.

/// A shape smaller than this has no middle of its own.
const NO_AREA_M2: f64 = 1e-6;

/// The end of a street at a junction.
pub struct StreetEnd {
    pub at: [f64; 2],
    /// The first other point of its line.
    pub next: [f64; 2],
    pub half_width_m: f64,
}

impl StreetEnd {
    /// Its two corners, half its width to each side; where the line has no direction, both are its end.
    fn corners(&self) -> [[f64; 2]; 2] {
        let [x, y] = self.at;
        let (dx, dy) = (self.next[0] - x, self.next[1] - y);
        let length = dx.hypot(dy);
        let aside = if length > 0.0 { self.half_width_m / length } else { 0.0 };
        [[x - dy * aside, y + dx * aside], [x + dy * aside, y - dx * aside]]
    }
}

/// The centre of area of the smallest convex shape round the ends' corners; the mean of the corners where that shape
/// has no area, and none for no end.
pub fn middle_of(ends: &[StreetEnd]) -> Option<[f64; 2]> {
    let origin = ends.first()?.at;
    // near the origin, so that the products below keep their digits
    let corners: Vec<[f64; 2]> = ends.iter().flat_map(StreetEnd::corners).map(|[x, y]| [x - origin[0], y - origin[1]]).collect();
    let [x, y] = centre_of_area(&hull(corners.clone())).unwrap_or_else(|| mean(&corners));
    Some([origin[0] + x, origin[1] + y])
}

fn mean(points: &[[f64; 2]]) -> [f64; 2] {
    let sum = points.iter().fold([0.0, 0.0], |[x, y], point| [x + point[0], y + point[1]]);
    sum.map(|total| total / points.len() as f64)
}

/// Twice the area of the triangle, above zero where it turns left.
fn turn(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

/// The corners of the smallest convex shape round some points, in order (Andrew's monotone chain).
fn hull(mut points: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    points.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    let half = |points: &mut dyn Iterator<Item = [f64; 2]>| {
        let mut side: Vec<[f64; 2]> = Vec::new();
        for point in points {
            while let [.., a, b] = side[..]
                && turn(a, b, point) <= 0.0
            {
                side.pop();
            }
            side.push(point);
        }
        // the last one starts the other half
        side.pop();
        side
    };
    let mut around = half(&mut points.iter().copied());
    around.extend(half(&mut points.iter().rev().copied()));
    around
}

/// None where the shape has no area to speak of.
fn centre_of_area(shape: &[[f64; 2]]) -> Option<[f64; 2]> {
    let (mut twice_area, mut sum) = (0.0, [0.0, 0.0]);
    for (i, a) in shape.iter().enumerate() {
        let b = shape[(i + 1) % shape.len()];
        let part = a[0] * b[1] - b[0] * a[1];
        twice_area += part;
        sum = [sum[0] + (a[0] + b[0]) * part, sum[1] + (a[1] + b[1]) * part];
    }
    (twice_area > 2.0 * NO_AREA_M2).then(|| sum.map(|s| s / (3.0 * twice_area)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An end 6 m wide.
    fn end(at: [f64; 2], next: [f64; 2]) -> StreetEnd {
        StreetEnd { at, next, half_width_m: 3.0 }
    }

    /// The ends of a crossing of two streets 6 m wide: west, east, south, north.
    fn crossing() -> Vec<StreetEnd> {
        vec![end([-3.0, 0.0], [-9.0, 0.0]), end([3.0, 0.0], [9.0, 0.0]), end([0.0, -3.0], [0.0, -9.0]), end([0.0, 3.0], [0.0, 9.0])]
    }

    #[track_caller]
    fn assert_middle(ends: &[StreetEnd], want: [f64; 2]) {
        let is = middle_of(ends).expect("there are ends");
        assert!((is[0] - want[0]).hypot(is[1] - want[1]) < 1e-9, "{is:?} is not {want:?}");
    }

    #[test]
    fn the_middle_of_a_square_crossing_is_its_centre() {
        assert_middle(&crossing(), [0.0, 0.0]);
    }

    #[test]
    fn the_middle_of_a_t_is_that_of_its_square() {
        assert_middle(&crossing()[..3], [0.0, 0.0]);
    }

    #[test]
    fn a_wide_junction_has_its_middle_by_area() {
        // the square of 6 m, and on its east side a trapezium 17 m long to an end as wide, so a rectangle of 23 m by 6
        let mut ends = crossing();
        ends.push(end([20.0, 0.0], [30.0, 0.0]));
        assert_middle(&ends, [8.5, 0.0]);
        ends.push(end([20.0, 0.0], [30.0, 0.0]));
        ends.push(end([20.0, 0.0], [30.0, 0.0]));
        assert_middle(&ends, [8.5, 0.0]);
    }

    #[test]
    fn a_shape_that_narrows_has_its_middle_nearer_the_wide_end() {
        // corners at (0, ±3) and (9, ±1.5): a trapezium, whose middle is 9 / 3 * (6 + 2 * 3) / (6 + 3) from its wide side
        let ends = [end([0.0, 0.0], [-9.0, 0.0]), StreetEnd { at: [9.0, 0.0], next: [20.0, 0.0], half_width_m: 1.5 }];
        assert_middle(&ends, [4.0, 0.0]);
    }

    #[test]
    fn the_middle_is_as_exact_far_from_the_origin() {
        let far = |[x, y]: [f64; 2]| [x + 40_000.0, y - 25_000.0];
        let ends: Vec<_> = crossing().into_iter().map(|e| StreetEnd { at: far(e.at), next: far(e.next), ..e }).collect();
        assert_middle(&ends, [40_000.0, -25_000.0]);
    }

    #[test]
    fn the_middle_of_two_streets_is_between_them() {
        assert_middle(&[end([-1.0, 0.0], [-9.0, 0.0]), end([1.0, 0.0], [9.0, 0.0])], [0.0, 0.0]);
    }

    #[test]
    fn ends_with_no_area_have_the_mean_of_their_corners() {
        assert_middle(&[end([0.0, 0.0], [1.0, 0.0]), end([0.0, 0.0], [-1.0, 0.0])], [0.0, 0.0]);
        assert_middle(&[end([5.0, 7.0], [5.0, 7.0])], [5.0, 7.0]);
    }

    #[test]
    fn no_end_has_no_middle() {
        assert_eq!(middle_of(&[]), None);
    }
}
