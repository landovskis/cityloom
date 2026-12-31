//! Geometry along a street centreline in layout millimetres. X runs east, Y runs south and positive offsets
//! run to the right looking from the first point to the last.

/// The point `d_mm` along a polyline, in layout millimetres, and the unit tangent of the segment it lies on. `None`
/// at the start or at or past the end, or on a segment of no length.
fn point_at(shape: &[[i32; 2]], d_mm: f64) -> Option<([f64; 2], [f64; 2])> {
    if d_mm <= 0.0 {
        return None;
    }
    let mut left = d_mm;
    for w in shape.windows(2) {
        let (dx, dy) = ((w[1][0] - w[0][0]) as f64, (w[1][1] - w[0][1]) as f64);
        let len = dx.hypot(dy);
        if left < len {
            let t = [dx / len, dy / len];
            return Some(([w[0][0] as f64 + t[0] * left, w[0][1] as f64 + t[1] * left], t));
        }
        left -= len;
    }
    None
}

/// The part of a polyline between `from_mm` and `to_mm` along it, in layout millimetres: the point at each end and the
/// polyline's own vertices between. Empty when it has no length or the span is empty.
pub fn stretch(shape: &[[i32; 2]], from_mm: f64, to_mm: f64) -> Vec<[f64; 2]> {
    let mut points: Vec<[f64; 2]> = Vec::new();
    let mut start = 0.0;
    for w in shape.windows(2) {
        let (dx, dy) = ((w[1][0] - w[0][0]) as f64, (w[1][1] - w[0][1]) as f64);
        let len = dx.hypot(dy);
        let end = start + len;
        if len > 0.0 && end > from_mm && start < to_mm {
            let at = |d: f64| {
                let k = (d - start) / len;
                [w[0][0] as f64 + dx * k, w[0][1] as f64 + dy * k]
            };
            if points.is_empty() {
                points.push(at(from_mm.max(start)));
            }
            points.push(at(to_mm.min(end)));
        }
        start = end;
    }
    points
}

/// The offset of each vertex of `line` from itself, `across_mm` to the right of the direction of travel, in layout
/// millimetres. A vertex between two segments moves along the normalised sum of their right normals, scaled by
/// `1 / cos(half the turn)` to keep the offset line `across_mm` from both, but by no more than 2, so a sharp turn
/// does not throw a spike.
fn offset_line(line: &[[f64; 2]], across_mm: f64) -> Vec<[f64; 2]> {
    let normal = |a: [f64; 2], b: [f64; 2]| {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = dx.hypot(dy);
        [-dy / len, dx / len]
    };
    line.iter()
        .enumerate()
        .map(|(i, &q)| {
            let before = (i > 0).then(|| normal(line[i - 1], q));
            let after = line.get(i + 1).map(|&next| normal(q, next));
            let (n, scale) = match (before, after) {
                (Some(a), Some(b)) => {
                    let sum = [a[0] + b[0], a[1] + b[1]];
                    let len = sum[0].hypot(sum[1]);
                    if len < 1e-9 {
                        (a, 1.0)
                    } else {
                        let m = [sum[0] / len, sum[1] / len];
                        (m, (1.0 / (m[0] * a[0] + m[1] * a[1])).min(2.0))
                    }
                }
                (Some(n), None) | (None, Some(n)) => (n, 1.0),
                (None, None) => ([0.0, 0.0], 1.0),
            };
            [q[0] + n[0] * across_mm * scale, q[1] + n[1] * across_mm * scale]
        })
        .collect()
}

/// The ring of the strip beside a polyline, between `from_mm` and `to_mm` along it (as `stretch` measures) and
/// `lo_mm` to `hi_mm` across it (positive to the right looking along the shape), in layout millimetres. Closed, and
/// wound clockwise in layout millimetres. Empty when the span has no length.
pub fn offset_ring(shape: &[[i32; 2]], from_mm: f64, to_mm: f64, lo_mm: f64, hi_mm: f64) -> Vec<[f64; 2]> {
    let line = stretch(shape, from_mm, to_mm);
    if line.len() < 2 {
        return Vec::new();
    }
    let (lo, hi) = (offset_line(&line, lo_mm), offset_line(&line, hi_mm));
    let mut ring: Vec<[f64; 2]> = vec![lo[0]];
    ring.extend(hi.iter().copied());
    ring.extend(lo.iter().rev().take(lo.len() - 1).copied());
    ring.push(lo[0]);
    ring
}

fn offset(at: [f64; 2], tangent: [f64; 2], across_mm: f64) -> [f64; 2] {
    [at[0] - tangent[1] * across_mm, at[1] + tangent[0] * across_mm]
}

/// The point at a lateral offset from the centreline, where the street has a direction.
pub fn offset_point(shape: &[[i32; 2]], along_mm: f64, across_mm: f64) -> Option<[f64; 2]> {
    let (at, tangent) = point_at(shape, along_mm)?;
    Some(offset(at, tangent, across_mm))
}

/// A line across the street at `along_mm`, between the two offsets in the order given.
pub fn across_line(shape: &[[i32; 2]], along_mm: f64, from_mm: f64, to_mm: f64) -> Option<[[f64; 2]; 2]> {
    let (at, tangent) = point_at(shape, along_mm)?;
    Some([from_mm, to_mm].map(|d| offset(at, tangent, d)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_along_a_polyline_has_the_tangent_of_its_segment() {
        let shape = [[0, 0], [10_000, 0], [10_000, 10_000]];
        assert_eq!(point_at(&shape, 15_000.0), Some(([10_000.0, 5_000.0], [0.0, 1.0])));
        assert_eq!(point_at(&shape, 4_000.0), Some(([4_000.0, 0.0], [1.0, 0.0])));
        assert_eq!(point_at(&shape, 0.0), None);
        assert_eq!(point_at(&shape, 20_000.0), None);
        assert_eq!(point_at(&shape, 25_000.0), None);
        assert_eq!(point_at(&[[0, 0], [0, 0]], 1.0), None);
    }

    #[test]
    fn offsets_at_a_bend_follow_the_outgoing_segment_in_the_requested_order() {
        let shape = [[0, 0], [10_000, 0], [10_000, 10_000]];
        assert_eq!(across_line(&shape, 10_000.0, 2_000.0, -1_000.0), Some([[8_000.0, 0.0], [11_000.0, 0.0]]));
        assert_eq!(offset_point(&shape, 10_000.0, 2_000.0), Some([8_000.0, 0.0]));
    }

    #[test]
    fn a_bend_does_not_spike() {
        let shape = [[0, 0], [20_000, 0], [20_000, 20_000]];
        let ring = offset_ring(&shape, 10_000.0, 30_000.0, 3_500.0, 6_000.0);
        let near = |q: [f64; 2]| {
            shape
                .windows(2)
                .map(|w| {
                    let (ax, ay, bx, by) = (w[0][0] as f64, w[0][1] as f64, w[1][0] as f64, w[1][1] as f64);
                    let t = (((q[0] - ax) * (bx - ax) + (q[1] - ay) * (by - ay)) / ((bx - ax).powi(2) + (by - ay).powi(2))).clamp(0.0, 1.0);
                    (q[0] - (ax + t * (bx - ax))).hypot(q[1] - (ay + t * (by - ay)))
                })
                .fold(f64::INFINITY, f64::min)
        };
        assert!(ring.iter().all(|&q| near(q) <= 2.0 * 6_000.0 + 1e-6), "a vertex spikes: {ring:?}");
        assert_eq!(ring.first(), ring.last(), "closed");
        // layout y is south; the ring is wound anticlockwise on the map (y north), so clockwise in layout millimetres
        let layout_area: f64 = ring.windows(2).map(|w| w[0][0] * w[1][1] - w[1][0] * w[0][1]).sum::<f64>() / 2.0;
        assert!(layout_area < 0.0, "{layout_area}");
    }

    #[test]
    fn a_sharp_bend_is_held_at_twice_the_offset() {
        // a turn of about 166 degrees: 1 / cos(half the turn) is far above the cap of 2
        let line = [[0.0, 0.0], [20_000.0, 0.0], [0.0, 5_000.0]];
        let out = offset_line(&line, 3_000.0);
        let d = (out[1][0] - line[1][0]).hypot(out[1][1] - line[1][1]);
        assert!((d - 6_000.0).abs() < 1e-6, "{d}");
    }

    #[test]
    fn a_line_that_doubles_back_offsets_by_the_first_segments_normal() {
        let out = offset_line(&[[0.0, 0.0], [1_000.0, 0.0], [0.0, 0.0]], 3_000.0);
        assert_eq!(out[1], [1_000.0, 3_000.0], "the first segment's right normal, at scale 1");
    }
}
