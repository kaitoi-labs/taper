//! Contacts beyond shared vertices or edges on a consistently wound mesh.
use super::{cross, dot, sub, Point};

type Triangle = [Point; 3];

fn edges([a, b, c]: Triangle) -> [(Point, Point); 3] {
    [(a, b), (b, c), (c, a)]
}

fn normal([a, b, c]: Triangle) -> Point {
    cross(sub(b, a), sub(c, a))
}

// With one common vertex, any additional intersection reaches the
// opposite edge of at least one face. Include coplanar contacts.
fn pierces(a: Triangle, b: Triangle) -> bool {
    let n = normal(b);
    let heights = a.map(|p| dot(n, sub(p, b[0])));
    let span2 = edges(b)
        .map(|(p, q)| {
            let edge = sub(q, p);
            dot(edge, edge)
        })
        .into_iter()
        .fold(0_f64, f64::max);
    let tol = 1e-12 * (dot(n, n) * span2).sqrt();
    if heights.iter().all(|&v| v > tol) || heights.iter().all(|&v| v < -tol) {
        return false;
    }
    for (i, (p, q)) in edges(a).into_iter().enumerate() {
        if b.contains(&p) || b.contains(&q) {
            continue;
        }
        let (u, v) = (heights[i], heights[(i + 1) % 3]);
        if u.min(v) > tol || u.max(v) < -tol {
            continue;
        }
        // Clip the segment against the three planes through the edges
        // perpendicular to the face, then test its remaining height range.
        let (mut lo, mut hi) = (0_f64, 1_f64);
        for (s, t) in edges(b) {
            let inward = cross(n, sub(t, s));
            let x = dot(sub(p, s), inward);
            let y = dot(sub(q, s), inward);
            if x < 0. && y < 0. {
                hi = -1.;
                break;
            }
            if x < 0. {
                lo = lo.max(x / (x - y))
            } else if y < 0. {
                hi = hi.min(x / (x - y))
            }
        }
        let d0 = u + (v - u) * lo;
        let d1 = u + (v - u) * hi;
        if lo <= hi && d0.min(d1) <= tol && d0.max(d1) >= -tol {
            return true;
        }
    }
    false
}

pub(crate) fn intersect(a: Triangle, b: Triangle) -> bool {
    match a.iter().filter(|p| b.contains(p)).count() {
        3 => true,
        2 => {
            // With opposite traversal of a shared edge only a fold
            // flat against the other face overlaps its interior.
            let (u, v) = (normal(a), normal(b));
            let axis = cross(u, v);
            dot(u, v) < 0. && dot(axis, axis) <= 1e-24 * dot(u, u) * dot(v, v)
        }
        _ => pierces(a, b) || pierces(b, a),
    }
}
