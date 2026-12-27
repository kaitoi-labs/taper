//! All coaxial arcs share angular breaks through the entire height.
//! Preserve the exact center in the curve, independent of mesh sampling.
use super::*;
#[derive(Clone, Copy)]
pub(super) struct Circle {
    pub center: V,
    pub radius: f64,
}
impl Circle {
    pub fn arc(self, w: &[f64], z: f64) -> Edge {
        let [x, y] = self.center;
        let r = self.radius;
        let p = |a: f64| {
            if a == TAU {
                [x + r, y, z]
            } else {
                [x + r * a.cos(), y + r * a.sin(), z]
            }
        };
        Edge {
            a: p(w[0]),
            b: p(w[1]),
            angle: w[1] - w[0],
            center: self.center,
        }
    }
}
pub(super) struct Grid {
    pub center: V,
    pub angles: Vec<f64>,
    pub radius: f64,
    group: usize,
    pub refine: bool,
    corners: Vec<(f64, f64, f64)>,
}
impl Grid {
    pub fn new(center: V, radius: f64, group: usize) -> Self {
        Self {
            center,
            radius,
            group,
            refine: false,
            angles: (0..=4).map(|k| f64::from(k) * TAU / 4.).collect(),
            corners: vec![],
        }
    }
    pub fn protect(&mut self, r: f64, p: V, q: V, midpoint: V) {
        let [p, q] = [p, q].map(|a| sub(a, self.center));
        // A coarse inscribed chord can clip a nearby corner. Keep a
        // sample between the ends of a cut crossing one circle twice.
        for [x, y] in [p, q] {
            let gap = r - x.hypot(y);
            if gap > EPS && gap < r * (1. - (TAU / 24.).cos()) {
                self.corners
                    .push((y.atan2(x).rem_euclid(TAU), r, x.hypot(y)));
            }
        }
        if (norm(p) - r).abs() < EPS && (norm(q) - r).abs() < EPS {
            let [x, y] = sub(midpoint, self.center);
            if x.hypot(y) > EPS {
                self.corners
                    .push((y.atan2(x).rem_euclid(TAU), r, x.hypot(y)))
            }
        }
    }
    pub fn finish(&mut self) {
        let angles = &mut self.angles;
        angles.sort_by(f64::total_cmp);
        // Existing breaks may already keep a nearby corner inside the
        // polygon. Splitting that interval only expands the inscribed disk.
        let mut extra = vec![];
        for &(t, r, rho) in &self.corners {
            let i = angles.partition_point(|&a| a < t);
            if i > 0 && i < angles.len() {
                let (a, b) = (angles[i - 1], angles[i]);
                if rho * (t - (a + b) * 0.5).cos() >= r * ((b - a) * 0.5).cos() - EPS {
                    extra.push(t);
                }
            }
        }
        angles.extend(extra);
        angles.sort_by(f64::total_cmp);
        angles.dedup_by(|a, b| (*a - *b).abs() < 1e-12);
    }
}
// Only circles at risk of a collapsed gap share a sampling grid.
pub(super) fn align(grids: &mut [Grid]) {
    for i in 0..grids.len() {
        let mut group = grids
            .iter_mut()
            .filter(|v| v.group == i)
            .collect::<Vec<_>>();
        if group.len() < 2 {
            continue;
        }
        let radius = group.iter().map(|g| g.radius).fold(0., f64::max);
        let mut angles = group
            .iter()
            .flat_map(|g| g.angles.iter().copied())
            .collect::<Vec<_>>();
        angles.sort_by(f64::total_cmp);
        angles.dedup_by(|a, b| (*a - *b).abs() < 1e-12);
        for g in &mut group {
            g.radius = radius;
            g.angles.clone_from(&angles);
        }
    }
}
// Split both circles at their shared chord. A point on the line of
// centers keeps a narrow lens from collapsing to a pair of equal edges.
pub(super) fn split_pair(grids: &mut [Grid], (i, r): (usize, f64), (j, s): (usize, f64)) {
    if i == j {
        return;
    }
    let d = sub(grids[j].center, grids[i].center);
    let dist = norm(d);
    if dist > r + s + EPS {
        return;
    }
    let gap = (r - s).abs() - dist;
    if gap >= -EPS {
        // Parallel chords retain the gap between nested circles if a
        // common ray passes through their closest approach.
        if gap < r.max(s) * (1. - (TAU / 24.).cos()) {
            let (outer, inner, sign) = if r > s { (i, j, 1.) } else { (j, i, -1.) };
            grids[outer]
                .angles
                .push((sign * d[1]).atan2(sign * d[0]).rem_euclid(TAU));
            grids[outer].refine |= gap.abs() <= EPS;
            let (a, b) = (grids[outer].group, grids[inner].group);
            for grid in grids.iter_mut().filter(|v| v.group == b) {
                grid.group = a;
            }
        }
        return;
    }
    for (g, a, b, sign) in [(i, r, s, 1.), (j, s, r, -1.)] {
        let theta = (sign * d[1]).atan2(sign * d[0]);
        // At exact external contact, roundoff in acos can turn one
        // tangent into two spurious crossings on either side of it.
        let half = if (dist - (a + b)).abs() <= 8. * f64::EPSILON * dist {
            0.
        } else {
            (((a - b) * (a + b) + dist * dist) / (2. * a * dist))
                .clamp(-1., 1.)
                .acos()
        };
        for angle in [theta - half, theta + half, theta, theta + TAU / 2.] {
            grids[g].angles.push(angle.rem_euclid(TAU));
        }
    }
}
