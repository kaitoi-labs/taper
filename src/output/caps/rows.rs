//! Simplify a completed planar transition without moving the sampled rim.
use super::*;

// Check the convex corners and both choices of display diagonal.
fn corner(v: &[Point], [a, b, c]: [u32; 3], sign: f64) -> f64 {
    let x = sub(v[b as usize], v[a as usize]);
    let y = sub(v[c as usize], v[b as usize]);
    let z = sign * cross(x, y)[2];
    z * z.abs() / (dot(x, x) * dot(y, y))
}
fn sound(v: &[Point], q: [u32; 4], sign: f64, min: f64) -> bool {
    (0..4).all(|i| {
        let [a, b, c] = [q[i], q[(i + 1) % 4], q[(i + 2) % 4]];
        let (area, sides) = assembly::angle_terms(v, [a, b, c]);
        corner(v, [a, b, c], sign) > min && area > 12f64.to_radians().sin().powi(2) * sides
    })
}

pub(super) fn simplify(
    v: &mut Vec<Point>,
    cells: &mut Vec<[u32; 4]>,
    width: usize,
    depth: usize,
    sign: f64,
) {
    let mut min = 1f64;
    for &q in cells.iter() {
        for i in 0..4 {
            min = min.min(corner(v, [q[i], q[(i + 1) % 4], q[(i + 2) % 4]], sign));
        }
    }
    let min = min.max(0.07);
    let first = cells.len() - depth * width;
    // Only remove a whole row. Its vertices were appended last and
    // have no other users. Keep the original square core.
    if depth >= 2 {
        let at = cells.len() - 2 * width;
        let join = |i: usize| {
            let [a, b, _, _] = cells[at + i];
            let [_, _, c, d] = cells[at + i + width];
            [a, b, c, d]
        };
        if (0..width).all(|i| sound(v, join(i), sign, min)) {
            for i in at..at + width {
                cells[i][2] = cells[i + width][2];
                cells[i][3] = cells[i + width][3];
            }
            cells.truncate(at + width);
            v.truncate(v.len() - width);
        }
    }
    // A 3-to-1 reduction ends in [a,x,y,b]. The next row begins
    // with [a,b,c,d]. Replace their common edge with x-c inside
    // the same six-sided patch. Each end of a-b loses one edge.
    let (outer, inner) = cells.split_at_mut(first);
    let mut at = 0;
    for q in &mut inner[..width] {
        let [a, b, c, d] = *q;
        while at < outer.len() && outer[at][3] != b {
            at += 1
        }
        if at == outer.len() {
            break;
        }
        let [old, x, y, _] = outer[at];
        if old == a {
            let left = [x, y, b, c];
            let right = [x, c, d, a];
            if sound(v, left, sign, min) && sound(v, right, sign, min) {
                outer[at] = left;
                *q = right;
            }
        }
        at += 1;
    }
}
