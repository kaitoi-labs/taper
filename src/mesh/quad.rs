//! Shared tests for rejoining triangulated cells without changing the surface.
use super::{cross, dot, sub, Mesh, QUAD_COSINE, QUAD_WARP};

// Mesh strips emit the two halves of a cell consecutively. Recover a
// four-sided face only if both diagonals are safe. Preserve the original
// diagonal as corners 0 and 2, including under a reflected placement.
pub(crate) fn cell(mesh: &Mesh, pair: &[[u32; 3]]) -> Option<[u32; 4]> {
    join(mesh, pair, false, QUAD_WARP)
}
pub(crate) fn join(mesh: &Mesh, pair: &[[u32; 3]], panel: bool, warp: f64) -> Option<[u32; 4]> {
    let mut abc = pair[0];
    let next = *pair.get(1)?;
    for _ in 0..3 {
        let [a, b, c] = abc;
        if let Some(i) = next.iter().position(|&v| v == a) {
            let d = next[(i + 2) % 3];
            if next[(i + 1) % 3] == c && b != d {
                let quad = [a, b, c, d];
                let p = quad.map(|j| mesh.vertices[j as usize]);
                let e = std::array::from_fn::<_, 4, _>(|j| sub(p[(j + 1) % 4], p[j]));
                // The panel sampler pairs only certified rectangular cells.
                if panel
                    && (0..2).any(|k| {
                        (0..4).all(|i| e[i][(i + k) % 2] == 0. && e[i][(i + k + 1) % 2] != 0.)
                    })
                {
                    return Some(quad);
                }
                let normal = cross(e[0], e[1]);
                let area = dot(normal, normal).sqrt();
                // A conservative 2 micrometre warp cap for readers that
                // triangulate the other way. Reject folds and acute corners.
                if area == 0. || dot(normal, sub(p[3], p[0])).abs() > warp * area {
                    return None;
                }
                for j in 0..4 {
                    let (u, v) = (e[j], e[(j + 1) % 4]);
                    let n = cross(u, v);
                    if dot(n, normal) <= QUAD_COSINE * area * dot(n, n).sqrt()
                        || dot(u, v).powi(2) > 0.93 * dot(u, u) * dot(v, v)
                    {
                        return None;
                    }
                }
                return Some(quad);
            }
        }
        abc.rotate_left(1);
    }
    None
}
// A positive corner cosine above cos(30°) marks a tight corner.
pub(crate) fn sharp(mesh: &Mesh, q: [u32; 4]) -> bool {
    let p = q.map(|i| mesh.vertices[i as usize]);
    (0..4).any(|i| {
        let a = sub(p[(i + 1) % 4], p[i]);
        let b = sub(p[(i + 3) % 4], p[i]);
        dot(a, b).max(0.).powi(2) > 0.75 * dot(a, a) * dot(b, b)
    })
}
