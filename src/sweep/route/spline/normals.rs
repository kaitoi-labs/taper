//! Recover the parameters on the same bicubic patch that is sent to STEP.
//! No extra attributes on the mesh, and no dependence on its diagonals.
use super::*;

impl Route {
    pub(in crate::sweep::route) fn shade_spline(
        &self,
        rows: &[Vec<Point>],
        points: &[Point],
        normals: &mut [Point],
        limit: f64,
    ) {
        let count = self.corners.len();
        let top = rows
            .windows(2)
            .position(|w| w[0][2] == w[1][2])
            .unwrap_or(rows.len() - 1);
        let mut hint = 0;
        for (&[x, y, z], n) in points.iter().zip(normals) {
            if n[2].abs() > 1. - 1e-12 {
                continue;
            }
            let outside = rows[..=top]
                .partition_point(|r| r[0][2] < z)
                .saturating_sub(1)
                .min(top - 1);
            let inside = (top + 1 < rows.len()).then(|| {
                (top + rows[top + 1..].partition_point(|r| r[0][2] > z).max(1)).min(rows.len() - 2)
            });
            'wall: for i in std::iter::once(outside).chain(inside) {
                let dz = rows[i + 1][0][2] - rows[i][0][2];
                let t = (z - rows[i][0][2]) / dz;
                if !(-1e-8..=1. + 1e-8).contains(&t) {
                    continue;
                }
                for step in 0..count {
                    let j = (hint + step) % count;
                    let patch = block(self, i, j);
                    let section = Cubic(patch.each_ref().map(|c| c.at(t)), patch[0].1);
                    let Some(u) = locate(&section, [x, y]) else {
                        continue;
                    };
                    let tangent = section.derivative(u);
                    let rail = Cubic(patch.each_ref().map(|c| c.derivative(t)), patch[0].1).at(u);
                    let normal = unit(cross([tangent[0], tangent[1], 0.], [rail[0], rail[1], dz]));
                    if dot(*n, normal) > limit.max(0.8) {
                        *n = normal;
                        hint = j;
                        break 'wall;
                    }
                }
            }
        }
    }
}

// Reject other spans by the convex hull property. Accept a projection
// only on the surface itself. Keep the split normal at an ambiguous edge.
fn locate(c: &Cubic, p: Pair) -> Option<f64> {
    for (k, x) in p.iter().enumerate() {
        if c.0.iter().all(|v| v[k] < x - 1e-8) || c.0.iter().all(|v| v[k] > x + 1e-8) {
            return None;
        }
    }
    let mut u = 0.5;
    for _ in 0..8 {
        let [x, y, ..] = c.at(u);
        let [a, b] = [p[0] - x, p[1] - y];
        if a * a + b * b < 1e-18 {
            return Some(u);
        }
        let [du, dv, ..] = c.derivative(u);
        let next = (u + (a * du + b * dv) / (du * du + dv * dv)).clamp(0., 1.);
        if next == u {
            return None;
        }
        u = next;
    }
    None
}
