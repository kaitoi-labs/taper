//! Keep the opening fixed. Offset the floor outline in the metric of the
//! wall, then join the two independent sampling grids on the straight drop.
use super::*;
const TIGHT: &str = "groove round consumes the floor or folds at a corner. Reduce the radius";

fn delta(p: Pair, q: Pair) -> Pair {
    [p[0] - q[0], p[1] - q[1]]
}
fn mix(p: Pair, q: Pair, t: f64) -> Pair {
    std::array::from_fn(|i| p[i] + (q[i] - p[i]) * t)
}
fn edges(v: &[Pair]) -> impl Iterator<Item = (Pair, Pair)> + '_ {
    v.iter().copied().zip(v.iter().copied().cycle().skip(1))
}
fn intersects((a, b): (Pair, Pair), (p, q): (Pair, Pair)) -> bool {
    let side = |a, b, p| det(delta(b, a), delta(p, a));
    (0..2).all(|i| a[i].max(b[i]) + TOL >= p[i].min(q[i]) && p[i].max(q[i]) + TOL >= a[i].min(b[i]))
        && side(a, b, p) * side(a, b, q) <= 0.
        && side(p, q, a) * side(p, q, b) <= 0.
}
pub(super) fn inset(wall: &Wall, ring: &[Pair], radius: f64) -> Result<Vec<Pair>> {
    // Offset each complete edge in its midpoint metric. Intersect the
    // parallel lines at the corners. In particular, vertical ends remain
    // vertical so they cannot narrow to a sliver on a changing loft.
    let lines = edges(ring)
        .map(|(p, q)| {
            let [a, z] = mix(p, q, 0.5);
            let [_, _, x, y] = wall.differential(a, z);
            let [du, dv] = delta(q, p);
            let w =
                radius * norm(std::array::from_fn(|j| du * x[j] + dv * y[j])) / norm(cross(x, y));
            [du / w, dv / w]
        })
        .collect::<Vec<_>>();
    let n = ring.len();
    let mut out = Vec::with_capacity(n);
    for (i, p) in ring.iter().enumerate() {
        let a = lines[(i + n - 1) % n];
        let b = lines[i];
        let d = det(a, b);
        let offset = if d.abs() < 1e-10 {
            let k = 1. / (a[0] * a[0] + a[1] * a[1]);
            [-a[1] * k, a[0] * k]
        } else {
            [(b[0] - a[0]) / d, (b[1] - a[1]) / d]
        };
        let q = [p[0] + offset[0], p[1] + offset[1]];
        if !q.iter().all(|t| t.is_finite())
            || norm(sub(wall.sample(q[0], q[1])[0], wall.sample(p[0], p[1])[0])) > radius * 10.
        {
            return Err(TIGHT.into());
        }
        out.push(q)
    }
    // Repeated ends at one authored longitude can acquire almost the
    // same inset on a changing wall. Share the station if moving the
    // generated floor less than a micron avoids a near-zero sliver.
    for i in 0..n {
        let [a, z] = out[i];
        for j in 0..i {
            if ring[i][0] == ring[j][0]
                && (out[j][0] - a).abs() < 0.01
                && norm(sub(wall.sample(out[j][0], z)[0], wall.sample(a, z)[0])) < 0.001
            {
                out[i][0] = out[j][0];
                break;
            }
        }
    }
    for (i, ((a, b), (p, q))) in edges(ring).zip(edges(&out)).enumerate() {
        let [dx, dy] = delta(b, a);
        let [du, dv] = delta(q, p);
        if dx * du + dy * dv <= 0.
            || det([dx, dy], delta(p, a)) <= TOL
            || edges(ring).any(|e| intersects(e, (p, q)))
            || edges(&out).enumerate().any(|(j, e)| {
                j != i && (i + 1) % n != j && (j + 1) % n != i && intersects(e, (p, q))
            })
        {
            return Err(TIGHT.into());
        }
    }
    Ok(out)
}

impl Loop {
    /// Cubic quarter profile, tangent to the host and to the inward wall.
    /// Joins use a miter in the tangent plane, leaving the authored corners.
    pub(crate) fn profile(&self, wall: &Wall, i: usize, t: f64) -> [Point; 5] {
        let uv = |v: &[Pair]| mix(v[i], v[(i + 1) % v.len()], t);
        let [a, z] = uv(&self.edges);
        let [p, n] = wall.sample(a, z);
        let [x, y] = uv(&self.floor);
        let [q, m] = wall.sample(x, y);
        let chord = sub(q, p);
        let h = dot(chord, n);
        let k = 4. * (2f64.sqrt() - 1.) / 3.;
        let at = |d: f64| std::array::from_fn(|j| q[j] - m[j] * d);
        [
            p,
            std::array::from_fn(|j| p[j] + k * (chord[j] - h * n[j])),
            at((1. - k) * self.radius),
            at(self.radius),
            at(self.depth),
        ]
    }
}

// Sort one lap by edge number and fraction, irrespective of the seam.
fn order(grid: &Grid, ids: &[usize], ring: &[Pair], layer: usize) -> Result<Vec<(f64, u32)>> {
    let mut out = Vec::with_capacity(ids.len());
    for &id in ids {
        let [a, z] = grid.uv[id];
        let mut found = None;
        for (i, (p, q)) in edges(ring).enumerate() {
            let v = [a + 360. * (((p[0] + q[0]) * 0.5 - a) / 360.).round(), z];
            let [dx, dy] = delta(q, p);
            let [x, y] = delta(v, p);
            if x.abs().max(y.abs()) <= TOL {
                found = Some(i as f64);
                break;
            }
            let t = (dx * x + dy * y) / (dx * dx + dy * dy);
            if (0.0..1.0).contains(&t) && (x - dx * t).abs().max((y - dy * t).abs()) <= TOL {
                found = Some(i as f64 + t)
            }
        }
        let vertex = *grid.ids.get(&(id, layer)).ok_or(SEPARATE)?;
        out.push((found.ok_or(TIGHT)?, vertex));
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    if out.iter().filter(|v| v.0.fract() == 0.).count() != ring.len()
        || out.windows(2).any(|r| r[0].0 == r[1].0)
    {
        return Err(TIGHT.into());
    }
    Ok(out)
}

pub(super) fn bridge(
    grid: &mut Grid,
    c: &Loop,
    top: &[usize],
    bottom: &[usize],
    layer: usize,
    budget: &mut usize,
) -> Result<()> {
    let mut a = order(grid, top, &c.edges, 0)?;
    let mut b = order(grid, bottom, &c.floor, layer)?;
    const STEPS: usize = 6;
    *budget = budget.checked_sub(a.len() * STEPS).ok_or(LIMIT)?;
    let mut last = Vec::new();
    for &(u, _) in &a {
        let [p, q, r, s, _] = c.profile(&grid.wall, u as usize, u.fract());
        last.push((grid.mesh.vertices.len() + STEPS - 1) as u32);
        for j in 1..=STEPS {
            let t = j as f64 / STEPS as f64;
            let v = 1. - t;
            grid.mesh.vertices.push(std::array::from_fn(|k| {
                v * v * v * p[k] + 3. * v * t * (v * q[k] + t * r[k]) + t * t * t * s[k]
            }));
        }
    }
    for i in 0..a.len() {
        let j = (i + 1) % a.len();
        let (mut p, mut q) = (a[i].1, a[j].1);
        for k in (0..STEPS as u32).rev() {
            let (x, y) = (last[i] - k, last[j] - k);
            grid.mesh.faces.extend([[p, q, y], [p, y, x]]);
            (p, q) = (x, y);
        }
    }
    for (x, y) in a.iter_mut().zip(last) {
        x.1 = y
    }
    for ring in [&mut a, &mut b] {
        ring.push((c.edges.len() as f64, ring[0].1))
    }
    let (mut i, mut j) = (0, 0);
    while i + 1 < a.len() || j + 1 < b.len() {
        let (p, q) = (a[i].1, b[j].1);
        if j + 1 == b.len() || (i + 1 < a.len() && a[i + 1].0 <= b[j + 1].0) {
            i += 1;
            grid.mesh.faces.push([p, a[i].1, q]);
        } else {
            j += 1;
            grid.mesh.faces.push([p, b[j].1, q]);
        }
    }
    Ok(())
}
