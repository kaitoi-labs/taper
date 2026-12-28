//! Periodic cubic sections over the existing height rails. Convert the
//! B-spline control loops to Bernstein form once for all three consumers.
use super::*;
use crate::mesh::{Sampling, MAX_TRIANGLES};
use loft::Cubic;
mod normals;
mod refine;

fn block(r: &Route, level: usize, j: usize) -> [Cubic; 4] {
    let n = r.corners.len();
    let [a, b, c, d] = [n - 1, 0, 1, 2].map(|i| &r.curves[((i + j) % n) * r.spans() + level]);
    if !r.spline_widths().is_empty() {
        return refine::patch([a, b, c, d], r.spline_widths(), j);
    }
    let weighted = |p: &Cubic, q: &Cubic, s: &Cubic, w: f64| {
        let mut out = q.clone();
        for (k, v) in out.0.iter_mut().enumerate() {
            for (l, x) in v.iter_mut().enumerate().take(2) {
                *x += (p.0[k][l] - *x + s.0[k][l] - *x) * w;
            }
        }
        out
    };
    [
        weighted(a, b, c, 1. / 6.),
        weighted(b, b, c, 1. / 3.),
        weighted(b, c, c, 1. / 3.),
        weighted(b, c, d, 1. / 6.),
    ]
}

// If four consecutive controls have a shared X or Y at both ends
// of an interval, the straight span must not bow sideways halfway
// through it. Match the gentlest normal slope on both sides of the
// station, preserving monotonicity and the common height tangent.
fn match_lands(r: &mut Route) {
    let spans = r.spans();
    let Source::Sections(rows) = &r.source else {
        unreachable!()
    };
    let n = rows[0].len();
    for axis in 0..2 {
        for i in 1..spans {
            let linked = |j: usize| {
                let eq = |h: usize| rows[h][j % n][axis] == rows[h][(j + 1) % n][axis];
                eq(i) && (eq(i - 1) || eq(i + 1))
            };
            let first = (0..n).find(|&j| !linked(j)).unwrap_or(0) + 1;
            let index = |j: usize| (j % n) * spans + i;
            let mut a = first;
            while a < first + n {
                let mut b = a + 1;
                while b < first + n && linked(b - 1) {
                    b += 1
                }
                if b - a >= 4 {
                    let speed = |j| {
                        let c = &r.curves[index(j)].0;
                        (c[1][axis] - c[0][axis]).abs()
                    };
                    let k = index(
                        (a..b)
                            .min_by(|&x, &y| speed(x).total_cmp(&speed(y)))
                            .unwrap(),
                    );
                    for j in a..b {
                        let t = index(j);
                        r.curves[t - 1].0[2][axis] = r.curves[k - 1].0[2][axis];
                        r.curves[t].0[1][axis] = r.curves[k].0[1][axis];
                    }
                }
                a = b;
            }
        }
    }
}

// A clamped cubic in Z with simple knots at the supplied heights.
// Sample the control polygon at Greville abscissae so linear runs
// stay linear even when the heights are irregular. Insert the knots
// to reuse the same Bernstein spans for checking, STEP and meshing.
fn control_net(r: &mut Route) {
    let spans = r.spans();
    let Source::Sections(rows) = &mut r.source else {
        unreachable!()
    };
    let z: Vec<_> = rows.iter().map(|v| v[0][2]).collect();
    let blend =
        |a: [f64; 4], b: [f64; 4], t: f64| std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t);
    for (j, path) in r.curves.chunks_exact_mut(spans).enumerate() {
        let sample = |i: usize| {
            let prev = i.saturating_sub(1);
            let next = (i + 1).min(spans);
            let offset = ((z[next] - z[i]) - (z[i] - z[prev])) / 3.;
            let k = if offset < 0. { prev } else { i.min(spans - 1) };
            let t = ((z[i] - z[k]) + offset) / (z[k + 1] - z[k]);
            blend(path[k].0[0], path[k].0[3], t)
        };
        let poles: Vec<_> = (0..=spans).map(sample).collect();
        for (i, seg) in path.iter_mut().enumerate() {
            let a = z[i.saturating_sub(1)];
            let b = z[(i + 2).min(spans)];
            for k in 0..2 {
                seg.0[k + 1] = blend(poles[i], poles[i + 1], (z[i + k] - a) / (b - a));
            }
        }
        for i in 1..spans {
            let t = (z[i] - z[i - 1]) / (z[i + 1] - z[i - 1]);
            let p = blend(path[i - 1].0[2], path[i].0[1], t);
            path[i - 1].0[3] = p;
            path[i].0[0] = p;
            rows[i][j] = [p[0], p[1], z[i]];
            if j == 0 {
                r.centers[i] = [p[2], p[3]];
            }
        }
    }
}

type Station = (Length, Vec<[Length; 2]>);

fn rails(levels: &[Station], net: bool) -> Result<Route> {
    if levels.windows(2).any(|w| w[0].0 >= w[1].0)
        || levels
            .iter()
            .any(|l| !(4..=MAX_CORNERS).contains(&l.1.len()))
    {
        return Err("spline needs strictly rising profiles with 4 to 128 matching points".into());
    }
    let mut r = sections(levels, true, None, None, None)?;
    if net {
        control_net(&mut r)
    } else {
        match_lands(&mut r)
    }
    r.spline = Some(Box::default());
    Ok(r)
}

// Build each wall in isolation. Extend its endpoint Bezier handles in
// physical Z so the two partial derivatives agree at both boundaries.
// The periodic transverse conversion is linear, so this holds between
// rails too. The normal spline certification below checks the new span.
fn connect(left: &mut Route, right: Route) -> Result<()> {
    let (n, m) = (left.spans(), right.spans());
    let (Source::Sections(a), Source::Sections(b)) = (&mut left.source, right.source) else {
        unreachable!()
    };
    let gap = b[0][0][2] - a[n][0][2];
    if gap <= 0. {
        return Err("blendTo needs a positive gap in Z".into());
    }
    debug_assert_eq!(left.corners.len(), right.corners.len());
    let lower = gap / (a[n][0][2] - a[n - 1][0][2]);
    let upper = gap / (b[1][0][2] - b[0][0][2]);
    let mut curves = Vec::with_capacity((n + m + 1) * left.corners.len());
    for (lo, hi) in left
        .curves
        .chunks_exact(n)
        .zip(right.curves.chunks_exact(m))
    {
        let [_, _, before, start] = lo[n - 1].0;
        let [end, after, ..] = hi[0].0;
        let p: [f64; 4] = std::array::from_fn(|k| start[k] + lower * (start[k] - before[k]));
        let q = std::array::from_fn(|k| end[k] + upper * (end[k] - after[k]));
        // Almost coincident stations can extrapolate far outside the
        // model even though all authored coordinates are in range.
        if [p, q]
            .iter()
            .any(|v| v[..2].iter().any(|x| x.abs() > Length::MAX.mm()))
        {
            return Err(
                "blendTo control outside the length range. Ease the end slopes or shorten the gap"
                    .into(),
            );
        }
        left.extent = left.extent.max(p[0].abs()).max(q[0].abs());
        curves.extend_from_slice(lo);
        curves.push(Cubic([start, p, q, end], lo[n - 1].1));
        curves.extend_from_slice(hi);
    }
    left.curves = curves;
    a.extend(b);
    left.centers.extend(right.centers);
    left.sizes[1] = right.sizes[1];
    left.extent = left.extent.max(right.extent);
    left.planar_caps |= right.planar_caps;
    Ok(())
}

pub(crate) fn spline(levels: &[Station], net: bool, upper: Option<&[Station]>) -> Result<Route> {
    let mut r = rails(levels, net)?;
    if let Some(other) = upper {
        if levels.len() + other.len() > crate::turn::MAX_POINTS {
            return Err("blendTo accepts at most 64 levels in total".into());
        }
        let mut top = rails(other, net)?;
        refine::align(&mut r, &mut top);
        connect(&mut r, top)?;
    }
    let Source::Sections(rows) = &r.source else {
        unreachable!()
    };
    let mut volume = 0.;
    let mut budget = 1_000_000;
    for (i, pair) in rows.windows(2).enumerate() {
        let mut fan = true;
        let dz = pair[1][0][2] - pair[0][0][2];
        for j in 0..r.corners.len() {
            let patch = block(&r, i, j);
            // Positive angular order of all four controls about the moving
            // center certifies a regular fan for the entire cubic arc.
            // Integrate det(position, tangent) in u and then in height.
            for (a, b, w) in [
                (0, 1, 6.),
                (0, 2, 3.),
                (0, 3, 1.),
                (1, 2, 3.),
                (1, 3, 3.),
                (2, 3, 6.),
            ] {
                let rel = |[x, y, c, d]: [f64; 4]| [x - c, y - d];
                let co = patch[a].product(&patch[b], |p, q| det(rel(p), rel(q)));
                fan &= co.iter().all(|&s| s > 1e-10);
                volume += dz * w * co.iter().sum::<f64>() / 140.;
            }
        }
        if !fan {
            let strip: Vec<_> = (0..r.corners.len())
                .map(|j| block(&r, i, j).map(|c| c.0.map(|[x, y, ..]| [x, y])))
                .collect();
            if !separation::arcs(&strip, &mut budget) {
                if upper.is_some() && i + 1 == levels.len() {
                    return Err("cannot verify blendTo. Align the seams, ease the end slopes or shorten the gap".into());
                }
                return Err(format!(
                    "cannot verify spline span {}. Spread the controls or add a station",
                    i + 1
                ));
            }
            r.planar_caps = true;
        }
    }
    r.volume = volume;

    Ok(r)
}

// Keep the same sample columns at all heights. Tangential motion along
// an edge costs no chord error. The derivative bound remains a safe
// upper limit even when a proposed projected chord fails this test.
fn width(patches: &[[Cubic; 4]], t: f64) -> usize {
    let mut delta = 0f64;
    for patch in patches {
        for q in patch.windows(3) {
            for k in 0..4 {
                let [x, y] = [0, 1].map(|a| q[0].0[k][a] + q[2].0[k][a] - 2. * q[1].0[k][a]);
                delta = delta.max(x.hypot(y));
            }
        }
    }
    spacing(
        patches,
        t,
        (0.75 * delta / t).sqrt().ceil().max(1.) as usize,
    )
}

fn spacing(patches: &[[Cubic; 4]], tol: f64, upper: usize) -> usize {
    if upper < 2 || upper > MAX_TRIANGLES / (2 * (patches.len() + 1)) {
        return upper;
    }
    // Limit the longest edge to a chord on a circle of the local radius.
    // This is a spacing floor for flat runs beside tightly rounded ones.
    let radius = patches
        .iter()
        .flat_map(|p| p.iter())
        .flat_map(|c| c.0)
        .map(|[x, y, a, b]| (x - a).hypot(y - b))
        .fold(0., f64::max);
    let max_sq = 8. * tol * radius;
    let fits = |count: usize| {
        let h = 1. / count as f64;
        patches.iter().all(|patch| {
            let curves =
                [0, 1, 2, 3].map(|z| Cubic([0, 1, 2, 3].map(|i| patch[i].0[z]), patch[0].1));
            (0..count).all(|i| {
                let a = i as f64 * h;
                let b = (i + 1) as f64 * h;
                let chord = curves.each_ref().map(|c| {
                    let p = c.at(a);
                    let q = c.at(b);
                    let d = [q[0] - p[0], q[1] - p[1]];
                    let tangent = |u| {
                        let v = c.derivative(u);
                        [v[0] * h / 3., v[1] * h / 3.]
                    };
                    (d, [tangent(a), tangent(b)])
                });
                // At any height let E be the chord and H either handle
                // measured inward from its end (sign chosen along E).
                // Bound the quadratic products coefficient by coefficient
                // in the nonnegative products of the height basis.
                // 0 <= E.H <= E.E keeps both projections on the chord.
                // The two inner cubic weights sum to at most 3/4.
                let dot = |a: Pair, b: Pair| a[0] * b[0] + a[1] * b[1];
                for (j, &(e, v)) in chord.iter().enumerate() {
                    if dot(e, e) > max_sq {
                        return false;
                    }
                    for &(f, w) in &chord[..=j] {
                        let length = dot(e, f);
                        for k in 0..2 {
                            let along = 0.5 * (dot(e, w[k]) + dot(f, v[k]));
                            let across = 0.375 * (det(e, w[k]) + det(f, v[k]));
                            if along < 0. || along > length || across * across > tol * tol * length
                            {
                                return false;
                            }
                        }
                    }
                }
                true
            })
        })
    };
    let (mut lo, mut hi) = (0, upper);
    while lo + 1 < hi {
        let mid = (lo + hi) / 2;
        if fits(mid) {
            hi = mid
        } else {
            lo = mid
        }
    }
    hi
}

impl Route {
    pub fn is_spline(&self) -> bool {
        self.spline.is_some()
    }
    pub(crate) fn spline_widths(&self) -> &[u16] {
        self.spline.as_deref().unwrap_or_default()
    }
    // Returns one transverse cubic at a specified height control.
    pub(crate) fn transverse(&self, i: usize, j: usize, pole: usize) -> [Point; 4] {
        let Source::Sections(rows) = &self.source else {
            unreachable!()
        };
        let span = i.min(self.spans() - 1);
        let k = if i == self.spans() { 3 } else { pole };
        let a = rows[span][0][2];
        let z = a + (rows[span + 1][0][2] - a) * (k as f64 / 3.);
        block(self, span, j).map(|c| [c.0[k][0], c.0[k][1], z])
    }

    pub(crate) fn column_counts(&self, sag: f64) -> Vec<usize> {
        (0..self.corners.len())
            .map(|j| {
                let patches: Vec<_> = (0..self.spans()).map(|i| block(self, i, j)).collect();
                width(&patches, sag * 0.5)
            })
            .collect()
    }

    pub(crate) fn spline_mesh(
        &self,
        n: usize,
        sag: Option<f64>,
        mode: Sampling,
        minimum: &[usize],
    ) -> Result<Mesh> {
        let Source::Sections(src) = &self.source else {
            unreachable!()
        };
        let mut r = self.clone();
        let spans = self.spans();
        let half = sag.map(|s| s * 0.5);
        let graded = half.is_some() && matches!(mode, Sampling::Assembly);
        let mut best: Option<Mesh> = None;
        // Each normal retry halves perimeter spacing. In assemblies also
        // try the intermediate grade, keeping the cheaper converged grid.
        for grade in (0..=8).step_by(if graded { 1 } else { 2 }) {
            if grade > 0 && !minimum.is_empty() {
                break;
            }
            let tol = half.map(|s| s / (1 << grade) as f64);
            r.curves.clear();
            let mut rows = vec![vec![]; src.len()];
            for j in 0..self.corners.len() {
                let patches: Vec<_> = (0..spans).map(|i| block(self, i, j)).collect();
                // The second derivative is a convex combination of six
                // times the second differences. Reserve half the error for u.
                let count = if let Some(t) = tol {
                    width(&patches, t).max(minimum.get(j).copied().unwrap_or(0))
                } else {
                    n.div_ceil(self.corners.len()).max(2)
                };
                if count > MAX_TRIANGLES / (2 * src.len()) - rows[0].len() {
                    if let Some(mesh) = best {
                        return Ok(mesh);
                    }
                    return Err(
                        "spline mesh exceeds triangle budget. Increase chord tolerance".into(),
                    );
                }
                for k in 0..count {
                    let u = k as f64 / count as f64;
                    let v = 1. - u;
                    let weights = [v * v * v, 3. * v * v * u, 3. * u * u * v, u * u * u];
                    for (i, patch) in patches.iter().enumerate() {
                        let mut c = patch[0].clone();
                        for (h, p) in c.0.iter_mut().enumerate() {
                            for (a, x) in p.iter_mut().enumerate().take(2) {
                                *x = (0..4).map(|s| weights[s] * patch[s].0[h][a]).sum();
                            }
                        }
                        rows[i].push([c.0[0][0], c.0[0][1], src[i][0][2]]);
                        if i + 1 == spans {
                            rows[i + 1].push([c.0[3][0], c.0[3][1], src[i + 1][0][2]]);
                        }
                        r.curves.push(c);
                    }
                }
            }
            r.corners = rows[0]
                .iter()
                .map(|v| [v[0] - r.centers[0][0], v[1] - r.centers[0][1]])
                .collect();
            r.source = Source::Sections(rows);
            // Allow the longitudinal grid to start one grade coarser
            // within the original half-budget. Extra perimeter samples
            // can save many more rows on thin sections.
            let rail = if graded && grade > 0 {
                tol.map(|t| 2. * t)
            } else {
                tol
            };
            let next = r.sample_rails(n, rail, mode, if graded && grade > 0 { 5 } else { 4 });
            if let Some(prev) = best {
                return Ok(match next {
                    Ok(Some(m)) if m.faces.len() < prev.faces.len() => m,
                    _ => prev,
                });
            }
            best = next?;
            if grade % 2 == 0 {
                if let Some(m) = best {
                    return Ok(m);
                }
            }
        }
        Err("spline volume failed to converge".into())
    }
}
